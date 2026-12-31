//! Sinewave's engine layer: a small JSON API over MarmotKit.
//!
//! The UI calls [`Core::call`] with a method name and JSON arguments, and
//! refetches what it shows whenever [`Core::changes`] reports a change. No
//! private key, signer URI or message text is ever logged here.

mod api;
mod report;
mod signer;
mod view;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

use marmot_uniffi as mk;
use serde::Serialize;
use tokio::sync::broadcast;

pub use marmot_uniffi::SecretStore;

/// Messaging relays for new accounts, and what an account with fewer than
/// [`INBOXES`] is offered. The first two take events up to 2 MiB. nos.lol stops
/// at 64 KiB, so it backs up ordinary messages and invitations but not the
/// large one that links a device.
pub const RELAYS: &[&str] = &[
    "wss://relay.eu.whitenoise.chat",
    "wss://relay.us.whitenoise.chat",
    "wss://nos.lol",
];
/// How many inbox relays an account should have, so that losing one doesn't
/// cut it off.
pub const INBOXES: usize = 3;
/// Relays remote signers commonly listen on. They carry only the encrypted
/// sign-in exchange. `relay.powr.build` is the one Clave (iPhone) watches to
/// wake itself, so without it requests wait until Clave is opened.
const SIGNER_RELAYS: &[&str] = &[
    "wss://relay.powr.build",
    "wss://relay.nsec.app",
    "wss://relay.primal.net",
];

pub type Result<T> = std::result::Result<T, String>;

/// Something changed; the UI refetches the matching view.
#[derive(Clone, Debug, Serialize)]
pub struct Change {
    /// `chats`, `messages`, `link`, `devices` or `history`.
    pub what: &'static str,
    pub account: String,
    pub group: Option<String>,
}

/// How to open the engine. [`Config::production`] is what the app uses.
pub struct Config {
    pub data_dir: std::path::PathBuf,
    pub relays: Vec<String>,
    pub signer_relays: Vec<String>,
    /// Test-only: permits `ws://127.0.0.1` relays.
    pub allow_loopback: bool,
    /// `None` keeps keys in the operating system's keychain.
    pub secrets: Option<Arc<dyn SecretStore>>,
}

impl Config {
    pub fn production(data_dir: std::path::PathBuf) -> Self {
        let own = |list: &[&str]| list.iter().map(|r| r.to_string()).collect();
        Self {
            data_dir,
            relays: own(RELAYS),
            signer_relays: own(SIGNER_RELAYS),
            allow_loopback: false,
            secrets: None,
        }
    }
}

pub struct Core {
    kit: Arc<mk::Marmot>,
    relays: Vec<String>,
    /// Public relays where people's relay lists are found.
    indexers: Vec<String>,
    signer_relays: Vec<String>,
    /// The QR sign-in in progress. Replacing it cancels the previous one.
    pairing: Mutex<Option<Arc<mk::Nip46SessionFfi>>>,
    /// Chats known to include an agent, as (account, group).
    agents: Mutex<HashSet<(String, String)>>,
    /// The inbox relays each account had when this process first used it. The
    /// engine keeps listening on those, whatever the account publishes later.
    inboxes: Mutex<HashMap<String, Vec<String>>>,
    changes: broadcast::Sender<Change>,
    started: OnceLock<()>,
}

impl Core {
    pub fn open(config: Config) -> Result<Arc<Self>> {
        report::listen();
        std::fs::create_dir_all(&config.data_dir).map_err(|e| e.to_string())?;
        let mut deployment = mk::marmot_deployment_white_noise();
        // Our own keychain entry: never share or overwrite White Noise's.
        deployment.keychain_service = "chat.burrow.desktop".into();
        if config.allow_loopback {
            deployment.recovery_operated_relays = config.relays.clone();
            deployment.discovery_indexer_relays = config.relays.clone();
        }
        let indexers = deployment.discovery_indexer_relays.clone();
        let mut options = mk::MarmotOptions::for_deployment(deployment);
        options.client_name = Some("Sinewave".into());
        options.device_platform = Some(platform().into());
        options.secret_store = config.secrets;
        // Fetching public avatar URLs would show this computer's IP address
        // to whoever hosts them.
        options.disable_public_avatar_acquisition = true;
        if config.allow_loopback {
            options.relay_policy = Some(mk::RelayPolicyFfi::AllowLoopback);
        }
        let kit = mk::Marmot::new_with_configuration(
            config.data_dir.to_string_lossy().into_owned(),
            config.relays.clone(),
            options,
        )
        .map_err(api::explain)?;
        Ok(Arc::new(Self {
            kit,
            relays: config.relays,
            indexers,
            signer_relays: config.signer_relays,
            pairing: Mutex::new(None),
            agents: Mutex::default(),
            inboxes: Mutex::default(),
            changes: broadcast::channel(256).0,
            started: OnceLock::new(),
        }))
    }

    /// The engine itself, for tests that need a phone to do what this app can't.
    #[doc(hidden)]
    pub fn engine(&self) -> &Arc<mk::Marmot> {
        &self.kit
    }

    /// Start syncing. Returns once local data is readable.
    pub async fn start(self: &Arc<Self>) -> Result<()> {
        self.kit.start().await.map_err(api::explain)?;
        if self.started.set(()).is_err() {
            return Ok(());
        }
        let events = self.kit.subscribe_events();
        let core = Arc::downgrade(self);
        tokio::spawn(async move {
            while let Some(event) = events.next().await {
                let Some(core) = core.upgrade() else { return };
                if let Some(change) = view::change(event) {
                    let _ = core.changes.send(change);
                }
            }
        });
        Ok(())
    }

    pub fn changes(&self) -> broadcast::Receiver<Change> {
        self.changes.subscribe()
    }

    /// Alerts for messages that arrive, already filtered by mutes.
    pub async fn notifications(&self) -> Result<Arc<mk::subscriptions::NotificationsSubscription>> {
        self.kit
            .subscribe_notifications()
            .await
            .map_err(api::explain)
    }

    pub async fn shutdown(&self) {
        if let Some(session) = self.pairing.lock().unwrap().take() {
            session.cancel();
        }
        for account in self.kit.list_accounts().unwrap_or_default() {
            self.withdraw_link(&account.account_id_hex).await;
        }
        // Closing also releases the lock on the data folder, so that a restart
        // can open it while this process is still going away.
        if self.kit.shutdown_and_close().await.is_err() {
            self.kit.shutdown().await;
        }
    }
}

fn platform() -> &'static str {
    match std::env::consts::OS {
        "macos" => "macOS",
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    }
}

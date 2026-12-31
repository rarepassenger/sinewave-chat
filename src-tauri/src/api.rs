//! The methods the UI can call.

use std::sync::Arc;
use std::time::Duration;

use marmot_uniffi as mk;
use mk::conversions::RelayStatusFfi;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::{Core, INBOXES, Result, report, signer::opens_large, view};

/// Whether two relay addresses name the same one.
fn same_relay(a: &str, b: &str) -> bool {
    a.trim_end_matches('/')
        .eq_ignore_ascii_case(b.trim_end_matches('/'))
}

/// Plain words for the failures people meet; the engine's text for the rest.
pub fn explain(error: mk::MarmotKitError) -> String {
    use mk::MarmotKitError as E;
    match error {
        E::InvalidIdentity { .. } => "That key isn't valid. Check it and try again.".into(),
        E::DuplicateIdentity { .. } => "You're already signed in with that account.".into(),
        E::MissingKeyPackage { .. } => {
            "They haven't set up White Noise yet, so you can't start an encrypted chat.".into()
        }
        E::MissingMemberInboxRoute { .. } => "Couldn't find where to deliver their invite.".into(),
        E::KeystoreUnavailable { .. } => "Sinewave keeps your key in your system's keychain, and couldn't open it. Unlock it, or on Linux install one such as GNOME Keyring or KWallet, then try again.".into(),
        E::RuntimeBusy => "Sinewave is already open.".into(),
        E::NoUsableRelay | E::TransportClosed => "Can't reach any relays. Check your internet.".into(),
        E::Nip46 { reason } => signer(reason),
        other => other.to_string(),
    }
}

fn signer(error: mk::Nip46ErrorFfi) -> String {
    use mk::Nip46ErrorFfi as E;
    match error {
        E::Rejected => "Your signer app declined the request.".into(),
        E::Timeout => "Your signer app didn't answer in time. Try a new code.".into(),
        E::Cancelled => "Sign-in was cancelled.".into(),
        E::Invalid => "That signer link isn't valid.".into(),
        E::Unavailable | E::RelayPublish | E::Disconnected => {
            "Couldn't reach your signer app. Check that it's online.".into()
        }
        other => other.to_string(),
    }
}

fn args<T: DeserializeOwned>(value: Value) -> Result<T> {
    serde_json::from_value(value).map_err(|e| format!("Bad request: {e}"))
}

#[derive(Deserialize)]
struct Account {
    account: String,
}
#[derive(Deserialize)]
struct Inbox {
    account: String,
    relays: Vec<String>,
}
#[derive(Deserialize)]
struct Group {
    account: String,
    group: String,
}
#[derive(Deserialize)]
struct Message {
    account: String,
    group: String,
    message: String,
}
#[derive(Deserialize)]
struct Page {
    account: String,
    group: String,
    before: Option<u64>,
    before_id: Option<String>,
}
#[derive(Deserialize)]
struct Send {
    account: String,
    group: String,
    text: String,
    reply_to: Option<String>,
}
#[derive(Deserialize)]
struct React {
    account: String,
    group: String,
    message: String,
    emoji: String,
    on: bool,
}
#[derive(Deserialize)]
struct SignIn {
    secret: String,
}
#[derive(Deserialize)]
struct Create {
    name: String,
}
#[derive(Deserialize)]
struct NewChat {
    account: String,
    people: Vec<String>,
    name: Option<String>,
}
#[derive(Deserialize)]
struct Pin {
    account: String,
    group: String,
    on: bool,
}
#[derive(Deserialize)]
struct Device {
    account: String,
    device: String,
}
#[derive(Deserialize)]
struct Prompt {
    account: String,
    prompt: String,
    name: Option<String>,
}
#[derive(Deserialize)]
struct Answer {
    account: String,
    group: String,
    agent: String,
    message: String,
    choice: String,
    label: String,
}
#[derive(Deserialize)]
struct Stop {
    account: String,
    group: String,
    agent: String,
    message: Option<String>,
}
#[derive(Deserialize)]
struct File {
    account: String,
    group: String,
    message: String,
    at: u64,
    index: u32,
}

impl Core {
    /// Run one method. Errors are sentences to show the user.
    pub async fn call(self: &Arc<Self>, method: &str, a: Value) -> Result<Value> {
        // On the heap: this future is as large as its largest method.
        Box::pin(self.dispatch(method, a)).await
    }

    async fn dispatch(self: &Arc<Self>, method: &str, a: Value) -> Result<Value> {
        let kit = &self.kit;
        match method {
            "accounts" => {
                let list = kit.list_accounts().map_err(explain)?;
                Ok(list
                    .into_iter()
                    .filter(|a| !a.signed_out && (a.local_signing || a.external_signing))
                    .map(|a| self.account(&a.account_id_hex))
                    .collect())
            }

            // Sign in
            "qr_start" => self.qr_start().await,
            "qr_wait" => self.qr_wait().await,
            "signer_check" => {
                let session = self.connected()?.export().map_err(signer)?;
                let able = opens_large(&session, Duration::from_secs(25)).await;
                Ok(json!({ "brings_chats": able }))
            }
            "signer_finish" => self.adopt(self.connected()?).await,
            "qr_cancel" => {
                if let Some(session) = self.pairing.lock().unwrap().take() {
                    session.cancel();
                }
                Ok(Value::Null)
            }
            "sign_in" => {
                let SignIn { secret } = args(a)?;
                let secret = secret.trim().to_owned();
                if secret.starts_with("bunker://") {
                    return self.bunker(secret).await;
                }
                if secret.starts_with("ncryptsec1") {
                    return Err("That key is locked with a password. In White Noise, choose Show private key and copy that one.".into());
                }
                // An npub would add a watch-only account that can't chat.
                if !secret.starts_with("nsec1") {
                    return Err("Paste a private key (nsec) or a signer link (bunker://).".into());
                }
                let account = kit
                    .login(secret, self.relays.clone(), self.relays.clone(), vec![])
                    .await
                    .map_err(explain)?;
                Ok(self.account(&account.account_id_hex))
            }
            "create" => {
                let Create { name } = args(a)?;
                let name = name.trim().to_owned();
                if name.is_empty() {
                    return Err("Enter a name.".into());
                }
                let profile = mk::conversions::UserProfileMetadataFfi {
                    name: Some(name.clone()),
                    display_name: Some(name),
                    about: None,
                    picture: None,
                    banner: None,
                    nip05: None,
                    lud16: None,
                };
                let made = kit
                    .create_identity_with_initial_profile(
                        profile,
                        self.relays.clone(),
                        self.relays.clone(),
                        vec![],
                    )
                    .await
                    .map_err(explain)?;
                Ok(self.account(&made.account.account_id_hex))
            }
            "sign_out" => {
                let Account { account } = args(a)?;
                self.withdraw_link(&account).await;
                self.inboxes.lock().unwrap().remove(&account);
                // Leaving politely needs the signer, and the engine gives each
                // of those requests 90 seconds. If the signer app doesn't
                // answer, only clear this computer.
                if self.reachable(&account).await {
                    let done = kit.sign_out_and_wipe(account).await.map_err(explain)?;
                    if !done.local_cleanup.completed {
                        return Err("Your chats are still on this computer. Restart Sinewave, then sign out again.".into());
                    }
                } else {
                    kit.remove_account(account).await.map_err(explain)?;
                }
                Ok(Value::Null)
            }

            "report" => {
                let Account { account } = args(a)?;
                Ok(json!(self.report(&account).await?))
            }

            // Device linking
            "link" => {
                let Account { account } = args(a)?;
                let snapshot = kit.device_link_snapshot(account).await.map_err(explain)?;
                Ok(view::link(snapshot))
            }
            // Inbox relays
            "inbox_count" => {
                let Account { account } = args(a)?;
                let lists = kit.account_relay_lists(account).map_err(explain)?;
                Ok(json!({ "have": lists.inbox.relays.len(), "want": INBOXES }))
            }
            "inbox" => {
                let Account { account } = args(a)?;
                self.inbox(&account).await
            }
            // Publishes exactly the list the person approved.
            "inbox_set" => {
                let Inbox { account, relays } = args(a)?;
                if relays.is_empty() {
                    return Err("Keep at least one relay.".into());
                }
                let lists = kit.account_relay_lists(account.clone()).map_err(explain)?;
                let tell = [&self.relays[..], &lists.nip65.relays].concat();
                kit.set_account_inbox_relays(account, relays, tell)
                    .await
                    .map_err(explain)?;
                Ok(Value::Null)
            }
            "relays_refresh" => {
                let Account { account } = args(a)?;
                self.withdraw_link(&account).await;
                Ok(json!({ "changed": self.refresh_relays(&account).await? }))
            }
            "link_start" => {
                let Account { account } = args(a)?;
                self.wait_until_published(&account).await?;
                // Asking again replaces a request nobody has answered.
                let _ = kit.cancel_device_link(account.clone()).await;
                // A request that can't leave would go out later, next to a newer
                // one, and the phone refuses to choose between two.
                let down = self.dead_inbox(&account).await?;
                if !down.is_empty() {
                    return Ok(json!({ "self": { "state": "down", "relays": down } }));
                }
                let snapshot = kit.start_device_link(account).await.map_err(explain)?;
                Ok(view::link(snapshot))
            }
            "link_match" => {
                let Account { account } = args(a)?;
                let snapshot = kit
                    .confirm_device_link_match(account)
                    .await
                    .map_err(explain)?;
                Ok(view::link(snapshot))
            }
            "link_cancel" => {
                let Account { account } = args(a)?;
                let snapshot = kit.cancel_device_link(account).await.map_err(explain)?;
                Ok(view::link(snapshot))
            }
            "link_approve" => {
                let Prompt {
                    account,
                    prompt,
                    name,
                } = args(a)?;
                let label = name.unwrap_or_else(|| "New device".into());
                let snapshot = kit
                    .link_device(account, prompt, label, true, true)
                    .await
                    .map_err(explain)?;
                Ok(view::link(snapshot))
            }
            "link_decline" => {
                let Prompt {
                    account, prompt, ..
                } = args(a)?;
                let snapshot = kit
                    .decline_device_link(account, prompt)
                    .await
                    .map_err(explain)?;
                Ok(view::link(snapshot))
            }
            "devices" => {
                let Account { account } = args(a)?;
                let list = kit.linked_devices(account).await.map_err(explain)?;
                Ok(list.into_iter().map(view::device).collect())
            }
            "device_remove" => {
                let Device { account, device } = args(a)?;
                kit.remove_linked_device(account, device)
                    .await
                    .map_err(explain)?;
                Ok(Value::Null)
            }

            // Chats
            "chats" => {
                let Account { account } = args(a)?;
                let rows = kit.chat_list(account.clone(), false).map_err(explain)?;
                Ok(rows
                    .into_iter()
                    .map(|row| {
                        let agent = self.has_agent(&account, &row.group_id_hex);
                        view::chat(row, &account, agent)
                    })
                    .collect())
            }
            "new_chat" => {
                let NewChat {
                    account,
                    people,
                    name,
                } = args(a)?;
                let mut ids = Vec::new();
                for person in people {
                    let id = kit
                        .account_id_hex(person.trim().to_owned())
                        .ok_or("That isn't a valid public key (npub).")?;
                    if id == account {
                        return Err("That's your own key.".into());
                    }
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
                let group = match (ids.as_slice(), name.filter(|n| !n.trim().is_empty())) {
                    ([], _) => return Err("Add at least one person or agent.".into()),
                    ([peer], None) => kit
                        .start_direct_conversation(account, peer.clone())
                        .await
                        .map_err(explain)?,
                    (_, None) => return Err("Give the group a name.".into()),
                    (_, Some(name)) => kit
                        .create_group(account, name.trim().to_owned(), ids, None)
                        .await
                        .map_err(explain)?
                        .group_id_hex
                        .ok_or("The group couldn't be created.")?,
                };
                Ok(json!({ "group": group }))
            }
            "accept" => {
                let Group { account, group } = args(a)?;
                kit.accept_group_invite(account, group)
                    .await
                    .map_err(explain)?;
                Ok(Value::Null)
            }
            "decline" => {
                let Group { account, group } = args(a)?;
                kit.decline_group_invite(account, group)
                    .await
                    .map_err(explain)?;
                Ok(Value::Null)
            }
            "leave" => {
                let Group { account, group } = args(a)?;
                kit.leave_group(account, group).await.map_err(explain)?;
                Ok(Value::Null)
            }
            "pin" => {
                let Pin { account, group, on } = args(a)?;
                kit.set_chat_pinned(account, group, on).map_err(explain)?;
                Ok(Value::Null)
            }
            "members" => {
                let Group { account, group } = args(a)?;
                let roster = kit.group_roster(account, group).await.map_err(explain)?;
                Ok(roster
                    .members
                    .into_iter()
                    .map(|m| {
                        json!({
                            "id": m.member_id_hex,
                            "name": self.name(&m.member_id_hex),
                            "npub": m.npub,
                            "me": m.is_self,
                            "admin": m.is_admin,
                            "devices": m.device_count,
                        })
                    })
                    .collect())
            }

            // Messages
            "messages" => {
                let page: Page = args(a)?;
                let me = page.account.clone();
                let query = self.query(page.group, page.before, page.before_id, 60);
                let page = kit.timeline_messages(me.clone(), query).map_err(explain)?;
                let messages: Vec<Value> = page
                    .messages
                    .into_iter()
                    .map(|m| view::message(m, &me, |id| self.name(id)))
                    .collect();
                Ok(json!({ "messages": messages, "more": page.has_more_before }))
            }
            "send" => {
                let Send {
                    account,
                    group,
                    text,
                    reply_to,
                } = args(a)?;
                if text.trim().is_empty() {
                    return Err("Write a message first.".into());
                }
                match reply_to {
                    Some(to) => kit.reply_to_message(account, group, to, text).await,
                    None => kit.send_text(account, group, text).await,
                }
                .map_err(explain)?;
                Ok(Value::Null)
            }
            "react" => {
                let r: React = args(a)?;
                if r.on {
                    kit.react_to_message(r.account, r.group, r.message, r.emoji)
                        .await
                } else {
                    kit.unreact_from_message_matching(r.account, r.group, r.message, r.emoji)
                        .await
                }
                .map_err(explain)?;
                Ok(Value::Null)
            }
            "delete" => {
                let Message {
                    account,
                    group,
                    message,
                } = args(a)?;
                kit.delete_message(account, group, message)
                    .await
                    .map_err(explain)?;
                Ok(Value::Null)
            }
            "read" => {
                let Message {
                    account,
                    group,
                    message,
                } = args(a)?;
                kit.mark_timeline_message_read(account, group, message)
                    .map_err(explain)?;
                Ok(Value::Null)
            }
            "file" => self.file(args(a)?).await,

            // Agents (Marmot "agents in chats", kind 1202 requests)
            "agent_answer" => {
                let r: Answer = args(a)?;
                let details = json!({ "action": "choice", "choice": r.choice });
                self.agent(
                    r.account,
                    r.group,
                    r.agent,
                    Some(r.message),
                    details,
                    r.label,
                )
                .await
            }
            "agent_stop" => {
                let r: Stop = args(a)?;
                let details = json!({ "action": "interrupt" });
                self.agent(
                    r.account,
                    r.group,
                    r.agent,
                    r.message,
                    details,
                    "Stop".into(),
                )
                .await
            }
            _ => Err(format!("Unknown method {method}")),
        }
    }

    fn name(&self, id: &str) -> String {
        self.kit
            .display_name(id.to_owned())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| match self.kit.npub(id.to_owned()) {
                Some(npub) if npub.len() > 16 => {
                    format!("{}…{}", &npub[..10], &npub[npub.len() - 4..])
                }
                _ => "Unknown".into(),
            })
    }

    /// The account's inbox relays, when none of them can be reached.
    async fn dead_inbox(&self, account: &str) -> Result<Vec<String>> {
        let lists = self
            .kit
            .account_relay_lists(account.to_owned())
            .map_err(explain)?;
        let inbox = lists.inbox.relays;
        let dead = !inbox.is_empty() && self.answering(account, &inbox, 1).await?.is_empty();
        Ok(if dead { inbox } else { vec![] })
    }

    /// Which of the account's own `relays` connect, waiting up to 10 seconds
    /// for `enough` of them.
    async fn answering(
        &self,
        account: &str,
        relays: &[String],
        enough: usize,
    ) -> Result<Vec<String>> {
        for url in relays {
            // Starts a new attempt when there is no connection; it settles below.
            let connect = self.kit.reconnect_relay(account.to_owned(), url.clone());
            let _ = tokio::time::timeout(Duration::from_secs(3), connect).await;
        }
        let mut found = vec![];
        for _ in 0..20 {
            let live = self.kit.account_relay_liveness(account.to_owned()).await;
            let live = live.map_err(explain)?;
            let connected = |url: &String| {
                live.iter()
                    .any(|r| r.status == RelayStatusFfi::Connected && same_relay(url, &r.url))
            };
            found = relays
                .iter()
                .filter(|url| connected(url))
                .cloned()
                .collect();
            if found.len() >= enough {
                break;
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }
        Ok(found)
    }

    /// The inbox relays the account has, whether each answers, and the ones to
    /// add so that it has [`INBOXES`] that do.
    async fn inbox(&self, account: &str) -> Result<Value> {
        self.refresh_relays(account).await?;
        let lists = self
            .kit
            .account_relay_lists(account.to_owned())
            .map_err(explain)?;
        let now = lists.inbox.relays;
        let up = self.answering(account, &now, now.len()).await?;
        let missing = INBOXES.saturating_sub(up.len());
        let new = self
            .relays
            .iter()
            .filter(|url| !now.iter().any(|have| same_relay(have, url)))
            .take(missing);
        Ok(json!({
            "now": now.iter().map(|url| json!({ "url": url, "up": up.contains(url) })).collect::<Vec<_>>(),
            "add": new.collect::<Vec<_>>(),
        }))
    }

    /// Take back a link request before this computer stops answering for it.
    /// Left behind, it would stay on the phone for 10 minutes, and the phone
    /// refuses to link anything while two requests compete.
    pub(crate) async fn withdraw_link(&self, account: &str) {
        use mk::conversions::NewDeviceLinkStateFfi as State;
        let id = || account.to_owned();
        let active = self.kit.device_link_snapshot(id()).await.is_ok_and(|link| {
            matches!(
                link.new_device,
                Some(State::WaitingForAnswer | State::Comparing { .. })
            )
        });
        if active && self.kit.cancel_device_link(id()).await.is_ok() {
            // The engine sends the withdrawal in the background.
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    }

    /// Read the account's relays again: they may have been changed on another
    /// device. The engine listens on new inbox relays only from its next start.
    async fn refresh_relays(&self, account: &str) -> Result<bool> {
        let id = || account.to_owned();
        let before = self.kit.account_relay_lists(id()).map_err(explain)?;
        let mut ask = [&self.relays[..], &self.indexers, &before.nip65.relays].concat();
        ask.sort();
        ask.dedup();
        let read = self.kit.refresh_user_relay_lists(id(), ask);
        // Slow or unreachable relays only mean there is nothing new to use.
        match tokio::time::timeout(Duration::from_secs(15), read).await {
            Ok(Ok(now)) => {
                let inboxes = self.inboxes.lock().unwrap();
                Ok(inboxes
                    .get(account)
                    .is_some_and(|used| *used != now.inbox.relays))
            }
            _ => Ok(false),
        }
    }

    async fn report(&self, account: &str) -> Result<String> {
        let id = || account.to_owned();
        let kit = &self.kit;
        let lists = kit.account_relay_lists(id()).map_err(explain)?;
        let relays = kit.account_relay_liveness(id()).await.map_err(explain)?;
        let inbox = kit.check_account_relays(id()).await;
        let link = kit.device_link_snapshot(id()).await.map_err(explain)?;
        let ready = kit.account_setup_readiness(id()).map_err(explain)?;
        let link = view::link(link);
        let requests = link["prompts"].as_array().into_iter().flatten();
        let requests = requests.map(|p| p["link"]["state"].clone()).collect();
        let used = self.inboxes.lock().unwrap().get(account).cloned();
        let mut ask = [&self.relays[..], &lists.inbox.relays, &lists.nip65.relays].concat();
        ask.sort();
        ask.dedup();
        let held = report::on_relays(account, ask).await;
        let clock = nostr_sdk::prelude::Timestamp::now().as_secs();
        Ok(report::write(&[
            ("Version", json!(env!("CARGO_PKG_VERSION"))),
            ("Account", self.account(account)["npub"].clone()),
            ("Clock", json!(clock)),
            ("Setup", json!(format!("{ready:?}"))),
            ("Inbox relays", json!(lists.inbox.relays)),
            ("Inbox relays in use", json!(used)),
            ("General relays", json!(lists.nip65.relays)),
            (
                "Connections",
                relays
                    .iter()
                    .map(|r| json!([r.url, format!("{:?}", r.status), r.last_error]))
                    .collect(),
            ),
            (
                "Inbox check",
                match inbox {
                    Ok(health) => json!({
                        "warnings": health.warnings.iter().map(|w| format!("{:?} {:?}", w.kind, w.relays)).collect::<Vec<_>>(),
                        "uses_defaults": health.falls_back_to_defaults,
                    }),
                    Err(error) => json!(explain(error)),
                },
            ),
            ("On each relay", held),
            ("Link", link["self"]["state"].clone()),
            ("Requests from other devices", requests),
        ]))
    }

    /// Whether this account can sign now: its key is here, or its signer answers.
    async fn reachable(&self, account: &str) -> bool {
        let remote = self.kit.list_accounts().is_ok_and(|all| {
            all.iter()
                .any(|a| a.account_id_hex == account && a.external_signing)
        });
        let ping = async {
            match self.kit.nip46_resume(account.to_owned()).await {
                Ok(signer) => signer.ping().await.is_ok(),
                Err(_) => false,
            }
        };
        !remote
            || tokio::time::timeout(Duration::from_secs(15), ping)
                .await
                .unwrap_or(false)
    }

    fn account(&self, id: &str) -> Value {
        if let Ok(lists) = self.kit.account_relay_lists(id.to_owned()) {
            let mut inboxes = self.inboxes.lock().unwrap();
            inboxes.entry(id.to_owned()).or_insert(lists.inbox.relays);
        }
        json!({ "id": id, "name": self.name(id), "npub": self.kit.npub(id.to_owned()) })
    }

    fn query(
        &self,
        group: String,
        before: Option<u64>,
        before_id: Option<String>,
        limit: u32,
    ) -> mk::conversions::TimelineMessageQueryFfi {
        mk::conversions::TimelineMessageQueryFfi {
            group_id_hex: Some(group),
            search: None,
            sender: None,
            since: None,
            until: None,
            attachment_type: 0,
            search_wall_clock: false,
            cursor_group_id: None,
            before,
            before_message_id: before_id,
            after: None,
            after_message_id: None,
            limit: Some(limit),
        }
    }

    /// Whether an agent has recently worked in this chat. Remembered once true.
    fn has_agent(&self, account: &str, group: &str) -> bool {
        let key = (account.to_owned(), group.to_owned());
        if self.agents.lock().unwrap().contains(&key) {
            return true;
        }
        let query = self.query(group.to_owned(), None, None, 20);
        let found = self
            .kit
            .timeline_messages(account.to_owned(), query)
            .is_ok_and(|page| page.messages.iter().any(view::by_agent));
        if found {
            self.agents.lock().unwrap().insert(key);
        }
        found
    }

    /// Start listening for a signer and return the code to scan.
    async fn qr_start(&self) -> Result<Value> {
        let config = json!({ "relays": self.signer_relays, "name": "Sinewave" }).to_string();
        let session = self.kit.nip46_new(config).map_err(explain)?;
        self.approve(&session).await?;
        let uri = session.pairing_offer().await.map_err(signer)?;
        if let Some(old) = self.pairing.lock().unwrap().replace(session) {
            old.cancel();
        }
        let svg = qrcode::QrCode::with_error_correction_level(&uri, qrcode::EcLevel::L)
            .map_err(|e| e.to_string())?
            .render::<qrcode::render::svg::Color>()
            .quiet_zone(false)
            .min_dimensions(240, 240)
            .build();
        Ok(json!({ "uri": uri, "svg": svg }))
    }

    fn connected(&self) -> Result<Arc<mk::Nip46SessionFfi>> {
        let session = self.pairing.lock().unwrap().clone();
        session.ok_or_else(|| "Show a code first.".into())
    }

    /// Wait for the phone to scan and approve. The account is added by
    /// `signer_finish`, once the person has seen what the signer can do.
    async fn qr_wait(&self) -> Result<Value> {
        match self.connected()?.connect().await {
            Ok(_) => Ok(json!({ "signer": true })),
            Err(mk::Nip46ErrorFfi::Timeout) => Ok(json!({ "expired": true })),
            Err(error) => Err(signer(error)),
        }
    }

    async fn bunker(&self, uri: String) -> Result<Value> {
        let config = json!({ "uri": uri }).to_string();
        let session = self.kit.nip46_new(config).map_err(explain)?;
        self.approve(&session).await?;
        session.connect().await.map_err(signer)?;
        if let Some(old) = self.pairing.lock().unwrap().replace(session) {
            old.cancel();
        }
        Ok(json!({ "signer": true }))
    }

    /// The sign-in screen lists these permissions before it asks for a code.
    async fn approve(&self, session: &mk::Nip46SessionFfi) -> Result<()> {
        let wanted = session.review_permissions();
        session
            .approve_permissions(wanted.version, wanted.grants)
            .await
            .map_err(signer)
    }

    async fn adopt(&self, session: Arc<mk::Nip46SessionFfi>) -> Result<Value> {
        let account = self
            .kit
            .nip46_login(session, self.relays.clone(), self.relays.clone(), vec![])
            .await
            .map_err(explain)?;
        self.pairing.lock().unwrap().take();
        Ok(self.account(&account.account_id_hex))
    }

    /// A link request names this device's published KeyPackage, so setup has
    /// to finish first.
    async fn wait_until_published(&self, account: &str) -> Result<()> {
        use mk::conversions::AccountSetupReadinessFfi as Ready;
        for _ in 0..120 {
            match self
                .kit
                .account_setup_readiness(account.to_owned())
                .map_err(explain)?
            {
                Ready::NetworkReady => return Ok(()),
                Ready::RecoveryRequired => break,
                _ => tokio::time::sleep(Duration::from_millis(500)).await,
            }
        }
        Err(
            "Account setup hasn't reached the relays yet. Check your internet and try again."
                .into(),
        )
    }

    /// Download and decrypt one image as a `data:` URL.
    async fn file(&self, f: File) -> Result<Value> {
        use mk::conversions::MediaAttachmentOutcomeFfi as Media;
        const LIMIT: usize = 20 * 1024 * 1024;
        // Page from just after the message so that it is on the page.
        let query = self.query(f.group.clone(), Some(f.at + 1), None, 100);
        let page = self
            .kit
            .timeline_messages(f.account.clone(), query)
            .map_err(explain)?;
        let reference = page
            .messages
            .into_iter()
            .find(|m| m.message_id_hex == f.message)
            .and_then(|m| {
                m.media.into_iter().find_map(|outcome| match outcome {
                    Media::Accepted {
                        attachment_index,
                        reference,
                    } if attachment_index == f.index => Some(reference),
                    _ => None,
                })
            })
            .ok_or("That attachment is no longer available.")?;
        let file = self
            .kit
            .download_media(f.account, f.group, f.message, reference)
            .await
            .map_err(explain)?;
        let kind = image_type(&file.plaintext).ok_or("Only images can be shown here for now.")?;
        if file.plaintext.len() > LIMIT {
            return Err("That image is too large to show here.".into());
        }
        Ok(json!({ "url": format!("data:{kind};base64,{}", base64(&file.plaintext)) }))
    }

    async fn agent(
        &self,
        account: String,
        group: String,
        agent: String,
        item: Option<String>,
        details: Value,
        content: String,
    ) -> Result<Value> {
        let mut tags = vec![vec!["p".into(), agent]];
        if let Some(item) = item {
            tags.push(vec!["e".into(), item]);
        }
        tags.push(vec!["details".into(), details.to_string()]);
        self.kit
            .send_custom_event(account, group, 1202, tags, content)
            .await
            .map_err(explain)?;
        Ok(Value::Null)
    }
}

/// The image type its bytes show, whatever the sender claimed.
fn image_type(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("image/png"),
        [0xff, 0xd8, 0xff, ..] => Some("image/jpeg"),
        [b'G', b'I', b'F', b'8', ..] => Some("image/gif"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("image/webp"),
        _ => None,
    }
}

fn base64(bytes: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (*chunk.get(1).unwrap_or(&0) as u32) << 8
            | *chunk.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_pads_like_the_standard() {
        for (plain, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v")] {
            assert_eq!(base64(plain.as_bytes()), coded);
        }
    }

    #[test]
    fn image_type_reads_bytes_not_claims() {
        assert_eq!(image_type(b"\x89PNG\r\n"), Some("image/png"));
        assert_eq!(image_type(b"<svg onload=x>"), None);
    }
}

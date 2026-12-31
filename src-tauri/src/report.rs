//! A short report the person can copy when linking doesn't work. It names the
//! account's public key and relays, never a key, message or contact.

use std::collections::VecDeque;
use std::io;
use std::sync::{Mutex, Once};
use std::time::Duration;

use nostr_sdk::prelude::*;
use serde_json::{Value, json};
use tracing_subscriber::filter::LevelFilter;

const KEPT: usize = 40;
static RECENT: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());

struct Recent;

impl io::Write for Recent {
    fn write(&mut self, line: &[u8]) -> io::Result<usize> {
        let mut recent = RECENT.lock().unwrap_or_else(|e| e.into_inner());
        if recent.len() == KEPT {
            recent.pop_front();
        }
        recent.push_back(String::from_utf8_lossy(line).trim_end().to_owned());
        Ok(line.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Keep the engine's latest warnings in memory. Nothing is written to disk.
pub fn listen() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let _ = tracing_subscriber::fmt()
            .with_max_level(LevelFilter::WARN)
            .with_ansi(false)
            .with_writer(|| Recent)
            .try_init();
    });
}

pub fn write(rows: &[(&str, Value)]) -> String {
    let mut text = String::from("Sinewave connection report\n");
    for (name, value) in rows {
        text += &match value {
            Value::String(value) => format!("{name}: {value}\n"),
            value => format!("{name}: {value}\n"),
        };
    }
    text += "Recent warnings:\n";
    for line in RECENT.lock().unwrap_or_else(|e| e.into_inner()).iter() {
        text += line;
        text.push('\n');
    }
    text
}

/// What each relay holds for the account: the inbox list it serves, and how
/// many sealed messages wait there, link requests among them. A phone that
/// reads an old list, or a relay that hides messages, shows up here.
pub async fn on_relays(account: &str, relays: Vec<String>) -> Value {
    let Ok(account) = PublicKey::from_hex(account) else {
        return Value::Null;
    };
    let client = Client::default();
    let asks = relays.iter().map(|url| holds(&client, account, url));
    let found = futures::future::join_all(asks).await;
    client.shutdown().await;
    found.into()
}

#[allow(deprecated)] // the pinned nostr-sdk still has it, and its successor only streams
async fn holds(client: &Client, account: PublicKey, url: &str) -> Value {
    let read = async {
        client.add_relay(url).await.map_err(|e| e.to_string())?;
        let relay = client.relay(url).await.map_err(|e| e.to_string())?;
        let relay = relay.ok_or("not added")?;
        relay.connect();
        let list = Filter::new().author(account).kind(Kind::InboxRelays);
        let list = relay.fetch_events(list).await.map_err(|e| e.to_string())?;
        let list = list.into_iter().max_by_key(|event| event.created_at);
        let list = list.map(|event| {
            let urls: Vec<_> = event
                .tags
                .iter()
                .filter_map(|tag| tag.as_slice().get(1).cloned())
                .collect();
            json!([event.created_at.as_secs(), urls])
        });
        let sealed = Filter::new()
            .pubkey(account)
            .kind(Kind::GiftWrap)
            .limit(100);
        let sealed = match relay.fetch_events(sealed).await {
            Ok(events) => json!(events.len()),
            Err(error) => json!(error.to_string()),
        };
        Ok::<_, String>(json!({ "inbox_list": list, "sealed": sealed }))
    };
    let answer = tokio::time::timeout(Duration::from_secs(12), read).await;
    let answer = answer.unwrap_or_else(|_| Err("no answer in 12 s".into()));
    json!([url, answer.unwrap_or_else(|error| json!(error))])
}

//! Finds out whether a signer app can open messages as large as the ones
//! that carry a person's chats.

use std::time::Duration;

use nostr_sdk::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

/// The invitation that links a device is a post-quantum one, about 110 KB once
/// sealed. NIP-44 first stopped at 65,535 bytes, and signers that still do
/// ignore anything longer: sign-in works, then linking waits forever.
const LARGE: usize = 70_000;

#[derive(Deserialize)]
struct Session {
    client_secret: String,
    remote_signer_public_key: String,
    user_public_key: String,
    relays: Vec<String>,
}

/// Ask the connected signer to open one large sample, addressed to its own
/// account. `session` is the engine's export of the connection.
pub async fn opens_large(session: &str, wait: Duration) -> bool {
    let client = Client::default();
    let opened = tokio::time::timeout(wait, ask(&client, session)).await;
    client.shutdown().await;
    matches!(opened, Ok(Some(true)))
}

async fn ask(client: &Client, session: &str) -> Option<bool> {
    let session: Session = serde_json::from_str(session).ok()?;
    let keys = Keys::parse(&session.client_secret).ok()?;
    let signer = PublicKey::from_hex(&session.remote_signer_public_key).ok()?;
    let account = PublicKey::from_hex(&session.user_public_key).ok()?;
    let sample = "a".repeat(LARGE);
    let writer = Keys::generate();
    let v2 = nip44::Version::V2;
    let sealed = nip44::encrypt(writer.secret_key(), &account, &sample, v2).ok()?;

    for relay in session.relays {
        let _ = client.add_relay(relay).await;
    }
    client.connect().await;
    let mut inbox = client.notifications();
    let replies = Filter::new()
        .kind(Kind::NostrConnect)
        .author(signer)
        .pubkey(keys.public_key())
        .limit(0);
    client.subscribe(replies).await.ok()?;

    let id = writer.public_key().to_hex();
    let request = json!({ "id": id, "method": "nip44_decrypt", "params": [id, sealed] });
    let request = nip44::encrypt(keys.secret_key(), &signer, request.to_string(), v2).ok()?;
    let request = EventBuilder::new(Kind::NostrConnect, request)
        .tag(Tag::public_key(signer))
        .finalize(&keys)
        .ok()?;
    client.send_event(&request).await.ok()?;

    while let Some(notification) = inbox.next().await {
        let ClientNotification::Event { event, .. } = notification else {
            continue;
        };
        let reply = nip44::decrypt(keys.secret_key(), &signer, &event.content)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok());
        if let Some(reply) = reply
            && reply["id"] == id.as_str()
        {
            return Some(reply["result"] == sample.as_str());
        }
    }
    None
}

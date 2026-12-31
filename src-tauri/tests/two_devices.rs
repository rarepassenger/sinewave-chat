//! The whole promise, end to end, against a relay on this machine: scan a QR
//! with a signer, match emoji with the "phone", and see its chats here.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use burrow_core::{Config, Core, SecretStore};
use marmot_uniffi::MarmotKitError;
use nostr_sdk::prelude::*;
use serde_json::{Value, json};

#[derive(Default)]
struct Memory(Mutex<HashMap<String, String>>);

impl SecretStore for Memory {
    fn has_secret_for_label(&self, label: String) -> Result<bool, MarmotKitError> {
        Ok(self.0.lock().unwrap().contains_key(&label))
    }
    fn has_secret_for_account_id(&self, _: String) -> Result<bool, MarmotKitError> {
        Ok(false)
    }
    fn write_secret(&self, label: String, _: String, key: String) -> Result<(), MarmotKitError> {
        self.0.lock().unwrap().insert(label, key);
        Ok(())
    }
    fn load_secret(&self, label: String, _: String) -> Result<String, MarmotKitError> {
        let key = self.0.lock().unwrap().get(&label).cloned();
        key.ok_or(MarmotKitError::SecretNotFound {
            details: String::new(),
        })
    }
    fn remove_secret(&self, label: String, _: String) -> Result<(), MarmotKitError> {
        self.0.lock().unwrap().remove(&label);
        Ok(())
    }
}

async fn device(dir: &std::path::Path, name: &str, relay: &str) -> Arc<Core> {
    device_with(dir, name, relay, Arc::new(Memory::default())).await
}

async fn device_with(
    dir: &std::path::Path,
    name: &str,
    relay: &str,
    secrets: Arc<Memory>,
) -> Arc<Core> {
    let core = Core::open(Config {
        data_dir: dir.join(name),
        relays: relay.split(',').map(Into::into).collect(),
        signer_relays: vec![relay.into()],
        allow_loopback: true,
        secrets: Some(secrets),
    })
    .unwrap();
    core.start().await.unwrap();
    core
}

/// Call a method that must succeed.
async fn run(core: &Arc<Core>, method: &str, args: Value) -> Value {
    let start = Instant::now();
    let done = core.call(method, args).await;
    eprintln!("{method}: {:.1}s", start.elapsed().as_secs_f32());
    done.unwrap_or_else(|error| panic!("{method} failed: {error}"))
}

/// Poll `method` until `ready` returns something.
async fn until<T>(
    core: &Arc<Core>,
    what: &str,
    method: &str,
    args: Value,
    ready: impl Fn(&Value) -> Option<T>,
) -> T {
    let start = Instant::now();
    let mut last = Value::Null;
    while start.elapsed() < Duration::from_secs(40) {
        match core.call(method, args.clone()).await {
            Ok(value) => {
                if let Some(found) = ready(&value) {
                    eprintln!("{what}: {:.1}s", start.elapsed().as_secs_f32());
                    return found;
                }
                last = value;
            }
            Err(error) => last = error.into(),
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    panic!("gave up waiting for {what}; last saw {last}");
}

fn has_text(page: &Value, text: &str) -> Option<Value> {
    page["messages"]
        .as_array()?
        .iter()
        .find(|m| m["text"] == text)
        .cloned()
}

/// Links `new` to `old` by comparing the emoji both show.
async fn link(old: &Arc<Core>, new: &Arc<Core>, me: &str) {
    let account = json!({ "account": me });
    run(new, "link_start", account.clone()).await;
    let shown = until(new, "emoji on the computer", "link", account.clone(), |l| {
        (l["self"]["state"] == "comparing").then(|| l["self"]["code"].clone())
    })
    .await;
    let (prompt, code) = until(old, "emoji on the phone", "link", account.clone(), |l| {
        let p = l["prompts"].as_array()?.last()?;
        (p["link"]["state"] == "comparing").then(|| (p["id"].clone(), p["link"]["code"].clone()))
    })
    .await;
    assert_eq!(shown.as_array().unwrap().len(), 7);
    assert_eq!(shown, code, "both screens show the same emoji");
    run(new, "link_match", account.clone()).await;
    let approve = json!({ "account": me, "prompt": prompt, "name": "Computer" });
    run(old, "link_approve", approve).await;
    until(old, "phone finished", "link", account.clone(), |l| {
        let p = l["prompts"].as_array()?.last()?;
        (p["link"]["state"] == "linked").then_some(())
    })
    .await;
    until(new, "linked", "link", account, |l| {
        (l["self"]["state"] == "linked").then_some(())
    })
    .await;
}

fn relay() -> LocalRelay {
    relay_taking(512 * 1024)
}

fn relay_taking(max_event: usize) -> LocalRelay {
    // Setting up an account publishes a burst; the default of 60 a minute
    // would drop part of it. Post-quantum invitations are around 64 KB, the
    // default size limit, so that is raised too.
    LocalRelay::builder()
        .rate_limit(local_relay::RateLimit {
            max_reqs: 500,
            notes_per_minute: 6_000,
        })
        .max_event_size(max_event)
        .build()
}

async fn chat_history_arrives(qr: bool) {
    // RUST_LOG=info shows what the engine is doing.
    let _ = tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .with_writer(std::io::stderr)
        .try_init();
    let relay = relay();
    relay.run().await.unwrap();
    let url = relay.url().await.to_string();
    let dir = tempfile::tempdir().unwrap();

    let keys = Keys::generate();
    let nsec = keys.secret_key().to_bech32().unwrap();
    let phone = device(dir.path(), "phone", &url).await;
    let friend = device(dir.path(), "friend", &url).await;
    let me = run(&phone, "sign_in", json!({ "secret": nsec })).await;
    let me = me["id"].as_str().unwrap().to_owned();
    let ines = run(&friend, "create", json!({ "name": "Ines" })).await;
    let ines_id = ines["id"].as_str().unwrap().to_owned();

    // A chat that exists before the computer does.
    let made = until(
        &phone,
        "chat started",
        "new_chat",
        json!({ "account": me, "people": [ines["npub"]] }),
        |v| v["group"].as_str().map(str::to_owned),
    )
    .await;
    let invite = until(
        &friend,
        "invite",
        "chats",
        json!({ "account": ines_id }),
        |c| c.as_array()?.first().map(|c| c["id"].clone()),
    )
    .await;
    run(
        &friend,
        "accept",
        json!({ "account": ines_id, "group": invite }),
    )
    .await;
    let old = json!({ "account": me, "group": made, "text": "before the computer" });
    run(&phone, "send", old).await;

    // Sign in on the computer.
    let computer = device(dir.path(), "computer", &url).await;
    let signed_in = if qr {
        let code = run(&computer, "qr_start", json!({})).await;
        assert!(code["svg"].as_str().unwrap().contains("<svg"));
        let uri = code["uri"].as_str().unwrap().to_owned();
        tokio::spawn(signer(keys.clone(), uri, url.clone(), usize::MAX));
        run(&computer, "qr_wait", json!({})).await;
        let check = run(&computer, "signer_check", json!({})).await;
        assert_eq!(check["brings_chats"], true);
        run(&computer, "signer_finish", json!({})).await
    } else {
        run(&computer, "sign_in", json!({ "secret": nsec })).await
    };
    assert_eq!(signed_in["id"], me, "the same account");
    link(&phone, &computer, &me).await;

    // The existing chat and its earlier message come across.
    let here = json!({ "account": me, "group": made });
    let chats = json!({ "account": me });
    until(&computer, "chat on the computer", "chats", chats, |c| {
        c.as_array()?
            .iter()
            .find(|c| c["id"] == made.as_str())
            .map(|_| ())
    })
    .await;
    let old = until(&computer, "history", "messages", here.clone(), |p| {
        has_text(p, "before the computer")
    })
    .await;
    assert_eq!(old["mine"], true);

    // New messages flow both ways, and the friend sees one person.
    let new = json!({ "account": me, "group": made, "text": "from the computer" });
    run(&computer, "send", new).await;
    let theirs = json!({ "account": ines_id, "group": invite });
    let got = until(&friend, "friend reads it", "messages", theirs, |p| {
        has_text(p, "from the computer")
    })
    .await;
    assert_eq!(got["sender"], me.as_str());
    until(&phone, "phone sees it", "messages", here.clone(), |p| {
        has_text(p, "from the computer")
    })
    .await;
    let reply = json!({ "account": ines_id, "group": invite, "text": "hello both" });
    run(&friend, "send", reply).await;
    until(&computer, "reply on the computer", "messages", here, |p| {
        has_text(p, "hello both")
    })
    .await;
    for core in [phone, friend, computer] {
        core.shutdown().await;
    }
}

/// A stand-in for a signer app such as Amber: scans the code, approves
/// everything, and signs with the account's key. Requests over `limit` bytes
/// go unanswered, as they do in signers without NIP-44's long format.
async fn signer(keys: Keys, uri: String, relay: String, limit: usize) {
    let uri = Url::parse(&uri).unwrap();
    let client_key = PublicKey::from_hex(uri.host_str().unwrap()).unwrap();
    let secret = uri
        .query_pairs()
        .find(|(k, _)| k == "secret")
        .unwrap()
        .1
        .into_owned();
    let me = Keys::generate(); // the signer app's own connection key
    let client = Client::default();
    client.add_relay(relay).await.unwrap();
    client.connect().await;
    let requests = Filter::new()
        .kind(Kind::NostrConnect)
        .pubkey(me.public_key())
        .limit(0);
    client.subscribe(requests).await.unwrap();
    let mut inbox = client.notifications();
    let say = async |message: Value| {
        let sealed = nip44::encrypt(
            me.secret_key(),
            &client_key,
            message.to_string(),
            nip44::Version::V2,
        )
        .unwrap();
        let event = EventBuilder::new(Kind::NostrConnect, sealed)
            .tag(Tag::public_key(client_key))
            .finalize(&me)
            .unwrap();
        client.send_event(&event).await.unwrap();
    };
    // Scanning the code answers it with the secret inside.
    say(json!({ "id": "scan", "result": secret })).await;

    while let Some(notification) = inbox.next().await {
        let ClientNotification::Event { event, .. } = notification else {
            continue;
        };
        let text = nip44::decrypt(me.secret_key(), &client_key, &event.content).unwrap();
        if text.len() > limit {
            continue;
        }
        let request: Value = serde_json::from_str(&text).unwrap();
        let param = |i: usize| request["params"][i].as_str().unwrap_or_default().to_owned();
        let peer = || PublicKey::from_hex(&param(0)).unwrap();
        let result = match request["method"].as_str().unwrap() {
            "get_public_key" => keys.public_key().to_hex(),
            "sign_event" => {
                let mut draft: Value = serde_json::from_str(&param(0)).unwrap();
                draft["pubkey"] = keys.public_key().to_hex().into();
                let draft = UnsignedEvent::from_json(draft.to_string()).unwrap();
                draft.finalize(&keys).unwrap().as_json()
            }
            "nip44_encrypt" => {
                nip44::encrypt(keys.secret_key(), &peer(), param(1), nip44::Version::V2).unwrap()
            }
            "nip44_decrypt" => nip44::decrypt(keys.secret_key(), &peer(), param(1)).unwrap(),
            "connect" => "ack".into(),
            "ping" => "pong".into(),
            // Real signers refuse what they don't know, such as switch_relays.
            _ => {
                say(json!({ "id": request["id"], "error": "unsupported" })).await;
                continue;
            }
        };
        say(json!({ "id": request["id"], "result": result })).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn key_sign_in_brings_chats() {
    chat_history_arrives(false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn qr_sign_in_brings_chats() {
    chat_history_arrives(true).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn refuses_a_public_key() {
    let dir = tempfile::tempdir().unwrap();
    let core = device(dir.path(), "a", "ws://127.0.0.1:9").await;
    let npub = Keys::generate().public_key().to_bech32().unwrap();
    let error = core.call("sign_in", json!({ "secret": npub })).await;
    assert!(error.unwrap_err().contains("nsec"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn notices_a_signer_that_cannot_bring_chats() {
    let relay = relay();
    relay.run().await.unwrap();
    let url = relay.url().await.to_string();
    let dir = tempfile::tempdir().unwrap();
    let core = device(dir.path(), "a", &url).await;
    let code = run(&core, "qr_start", json!({})).await;
    let uri = code["uri"].as_str().unwrap().to_owned();
    tokio::spawn(signer(Keys::generate(), uri, url, 65_535));
    run(&core, "qr_wait", json!({})).await;
    let check = run(&core, "signer_check", json!({})).await;
    assert_eq!(check["brings_chats"], false);
    let accounts = run(&core, "accounts", json!({})).await;
    assert_eq!(
        accounts,
        json!([]),
        "nothing is added before the person decides"
    );
}

/// Signs in by QR, then the signer app stops answering.
async fn stranded(core: &Arc<Core>, keys: &Keys, url: String) -> Value {
    let code = run(core, "qr_start", json!({})).await;
    let uri = code["uri"].as_str().unwrap().to_owned();
    let app = tokio::spawn(signer(keys.clone(), uri, url, 65_535));
    run(core, "qr_wait", json!({})).await;
    let me = run(core, "signer_finish", json!({})).await;
    app.abort();
    me
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn signs_out_when_the_signer_is_gone() {
    let relay = relay();
    relay.run().await.unwrap();
    let url = relay.url().await.to_string();
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::generate();
    let core = device(dir.path(), "a", &url).await;
    let me = stranded(&core, &keys, url).await;
    let start = Instant::now();
    run(&core, "sign_out", json!({ "account": me["id"] })).await;
    assert!(
        start.elapsed() < Duration::from_secs(40),
        "sign-out must not hang"
    );
    assert_eq!(run(&core, "accounts", json!({})).await, json!([]));
    let nsec = keys.secret_key().to_bech32().unwrap();
    let again = run(&core, "sign_in", json!({ "secret": nsec })).await;
    assert_eq!(again["id"], me["id"]);
}

/// Moving the data folder away is the last resort for a stuck install, while
/// the system keychain still holds the old entries.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn starts_over_without_its_data_folder() {
    let relay = relay();
    relay.run().await.unwrap();
    let url = relay.url().await.to_string();
    let dir = tempfile::tempdir().unwrap();
    let keys = Keys::generate();
    let secrets = Arc::new(Memory::default());
    let core = device_with(dir.path(), "a", &url, secrets.clone()).await;
    stranded(&core, &keys, url.clone()).await;
    core.shutdown().await;
    drop(core);
    std::fs::rename(dir.path().join("a"), dir.path().join("old")).unwrap();
    let core = device_with(dir.path(), "a", &url, secrets).await;
    assert_eq!(run(&core, "accounts", json!({})).await, json!([]));
    let nsec = keys.secret_key().to_bech32().unwrap();
    run(&core, "sign_in", json!({ "secret": nsec })).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn asks_the_phone_again() {
    let relay = relay();
    relay.run().await.unwrap();
    let url = relay.url().await.to_string();
    let dir = tempfile::tempdir().unwrap();
    let nsec = Keys::generate().secret_key().to_bech32().unwrap();
    let phone = device(dir.path(), "phone", &url).await;
    let me = run(&phone, "sign_in", json!({ "secret": nsec })).await;
    let me = json!({ "account": me["id"] });
    let desk = device(dir.path(), "desk", &url).await;
    run(&desk, "sign_in", json!({ "secret": nsec })).await;
    println!(
        "{}",
        run(&desk, "report", me.clone()).await.as_str().unwrap()
    );
    // Both ask, so neither answers, until the phone cancels and the desktop asks again.
    run(&phone, "link_start", me.clone()).await;
    run(&desk, "link_start", me.clone()).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert_eq!(run(&phone, "link", me.clone()).await["prompts"], json!([]));
    run(&phone, "link_cancel", me.clone()).await;
    let link = run(&desk, "link_start", me.clone()).await;
    assert_eq!(link["self"]["state"], "waiting");
    for _ in 0..40 {
        let link = run(&phone, "link", me.clone()).await;
        if link["prompts"][0]["link"]["state"] == "comparing" {
            return;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    panic!("the second request never arrived");
}

async fn reopen(
    core: Arc<Core>,
    dir: &std::path::Path,
    name: &str,
    relay: &str,
    secrets: &Arc<Memory>,
) -> Arc<Core> {
    core.shutdown().await;
    drop(core);
    device_with(dir, name, relay, secrets.clone()).await
}

/// An account whose only inbox relay shut down can't link. Once the phone has
/// published a working one, a device listens there after it next opens.
async fn inbox_moves(phone_reopens: bool, new_sign_in: bool) -> bool {
    let relay = relay();
    relay.run().await.unwrap();
    let url = relay.url().await.to_string();
    let dir = tempfile::tempdir().unwrap();
    let nsec = Keys::generate().secret_key().to_bech32().unwrap();
    let (phone_keys, desk_keys) = (Arc::<Memory>::default(), Arc::<Memory>::default());
    let phone = device_with(dir.path(), "phone", &url, phone_keys.clone()).await;
    let id = run(&phone, "sign_in", json!({ "secret": nsec })).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let me = json!({ "account": id });
    let inbox = async |phone: &Arc<Core>, to: &str| {
        phone
            .engine()
            .set_account_inbox_relays(id.clone(), vec![to.into()], vec![url.clone()])
            .await
            .unwrap();
    };
    inbox(&phone, "ws://127.0.0.1:9").await;
    let mut phone = reopen(phone, dir.path(), "phone", &url, &phone_keys).await;
    let mut desk = device_with(dir.path(), "desk", &url, desk_keys.clone()).await;
    run(&desk, "sign_in", json!({ "secret": nsec })).await;
    assert_eq!(
        run(&desk, "relays_refresh", me.clone()).await,
        json!({ "changed": false })
    );
    run(&desk, "accounts", json!({})).await;
    let link = run(&desk, "link_start", me.clone()).await;
    assert_eq!(link["self"]["state"], "down");
    assert_eq!(link["self"]["relays"], json!(["ws://127.0.0.1:9"]));

    inbox(&phone, &url).await;
    if phone_reopens {
        phone = reopen(phone, dir.path(), "phone", &url, &phone_keys).await;
    }
    if new_sign_in {
        run(&desk, "sign_out", me.clone()).await;
        run(&desk, "sign_in", json!({ "secret": nsec })).await;
    } else {
        assert_eq!(
            run(&desk, "relays_refresh", me.clone()).await,
            json!({ "changed": true })
        );
        desk = reopen(desk, dir.path(), "desk", &url, &desk_keys).await;
    }
    run(&desk, "link_start", me.clone()).await;
    for _ in 0..40 {
        if run(&desk, "link", me.clone()).await["self"]["state"] == "comparing" {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    println!("phone: {}", run(&phone, "link", me.clone()).await);
    println!(
        "{}",
        run(&desk, "report", me.clone()).await.as_str().unwrap()
    );
    println!(
        "{}",
        run(&phone, "report", me.clone()).await.as_str().unwrap()
    );
    false
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn links_after_the_inbox_moves() {
    assert!(inbox_moves(true, false).await);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn links_after_the_inbox_moves_and_a_new_sign_in() {
    assert!(inbox_moves(true, true).await);
}

/// The advice to reopen White Noise after changing its relays is needed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_phone_left_open_misses_the_request() {
    assert!(!inbox_moves(false, true).await);
}

/// An account down to one dead inbox relay is offered three working ones. One
/// of them refuses large events, as nos.lol does, and linking still works.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn tops_up_to_three_inbox_relays() {
    let relays = [relay(), relay(), relay_taking(64 * 1024)];
    let mut urls = vec![];
    for relay in &relays {
        relay.run().await.unwrap();
        urls.push(relay.url().await.to_string());
    }
    let all = urls.join(",");
    let dir = tempfile::tempdir().unwrap();
    let nsec = Keys::generate().secret_key().to_bech32().unwrap();
    let (phone_keys, desk_keys) = (Arc::<Memory>::default(), Arc::<Memory>::default());
    let phone = device_with(dir.path(), "phone", &all, phone_keys.clone()).await;
    let id = run(&phone, "sign_in", json!({ "secret": nsec })).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let me = json!({ "account": id });
    // A new account starts with all three.
    let count = run(&phone, "inbox_count", me.clone()).await;
    assert_eq!(count, json!({ "have": 3, "want": 3 }));
    let gone = "ws://127.0.0.1:9";
    phone
        .engine()
        .set_account_inbox_relays(id.clone(), vec![gone.into()], urls.clone())
        .await
        .unwrap();

    let desk = device_with(dir.path(), "desk", &all, desk_keys.clone()).await;
    run(&desk, "sign_in", json!({ "secret": nsec })).await;
    let inbox = run(&desk, "inbox", me.clone()).await;
    assert_eq!(inbox["now"], json!([{ "url": gone, "up": false }]));
    assert_eq!(inbox["add"], json!(urls));
    let set = json!({ "account": id, "relays": inbox["add"] });
    run(&desk, "inbox_set", set).await;

    let phone = reopen(phone, dir.path(), "phone", &all, &phone_keys).await;
    let desk = reopen(desk, dir.path(), "desk", &all, &desk_keys).await;
    let inbox = run(&desk, "inbox", me.clone()).await;
    assert_eq!(inbox["add"], json!([]));
    assert!(
        inbox["now"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["up"] == true)
    );
    link(&phone, &desk, &id).await;
}

/// A relay behind a link that holds everything for `delay`.
async fn far_away(url: &str, delay: Duration) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let to = url
        .trim_start_matches("ws://")
        .trim_end_matches('/')
        .to_owned();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((near, _)) = listener.accept().await {
            let Ok(far) = tokio::net::TcpStream::connect(&to).await else {
                continue;
            };
            let (near_read, near_write) = near.into_split();
            let (far_read, far_write) = far.into_split();
            for (mut from, mut into) in [(near_read, far_write), (far_read, near_write)] {
                let (send, mut held) = tokio::sync::mpsc::unbounded_channel();
                tokio::spawn(async move {
                    let mut buffer = vec![0; 64 * 1024];
                    while let Ok(n @ 1..) = from.read(&mut buffer).await {
                        let due = tokio::time::Instant::now() + delay;
                        let _ = send.send((due, buffer[..n].to_vec()));
                    }
                });
                tokio::spawn(async move {
                    while let Some((due, bytes)) = held.recv().await {
                        tokio::time::sleep_until(due).await;
                        if into.write_all(&bytes).await.is_err() {
                            return;
                        }
                    }
                });
            }
        }
    });
    format!("ws://127.0.0.1:{port}")
}

/// The computer publishes working relays over a slow connection. The phone
/// picks them up from the relays when it next opens, and the two then link.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_far_phone_picks_up_relays_the_computer_published() {
    let relay = relay();
    relay.run().await.unwrap();
    let near = relay.url().await.to_string();
    let url = far_away(&near, Duration::from_millis(150)).await;
    let dir = tempfile::tempdir().unwrap();
    let nsec = Keys::generate().secret_key().to_bech32().unwrap();
    let (phone_keys, desk_keys) = (Arc::<Memory>::default(), Arc::<Memory>::default());
    let phone = device_with(dir.path(), "phone", &url, phone_keys.clone()).await;
    let id = run(&phone, "sign_in", json!({ "secret": nsec })).await["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let gone = "ws://127.0.0.1:9";
    phone
        .engine()
        .set_account_inbox_relays(id.clone(), vec![gone.into()], vec![url.clone()])
        .await
        .unwrap();
    let phone = reopen(phone, dir.path(), "phone", &url, &phone_keys).await;
    let desk = device_with(dir.path(), "desk", &url, desk_keys.clone()).await;
    run(&desk, "sign_in", json!({ "secret": nsec })).await;
    let set = json!({ "account": id, "relays": [url] });
    run(&desk, "inbox_set", set).await;
    let phone = reopen(phone, dir.path(), "phone", &url, &phone_keys).await;
    let desk = reopen(desk, dir.path(), "desk", &url, &desk_keys).await;
    link(&phone, &desk, &id).await;
}

/// A phone that asks to be linked ignores the computer's request, so the
/// computer has to see the phone's before it asks.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn sees_that_the_phone_is_asking_too() {
    let relay = relay();
    relay.run().await.unwrap();
    let url = relay.url().await.to_string();
    let dir = tempfile::tempdir().unwrap();
    let nsec = Keys::generate().secret_key().to_bech32().unwrap();
    let phone = device(dir.path(), "phone", &url).await;
    let desk = device(dir.path(), "desk", &url).await;
    let id = run(&phone, "sign_in", json!({ "secret": nsec })).await["id"].clone();
    run(&desk, "sign_in", json!({ "secret": nsec })).await;
    let me = json!({ "account": id });
    run(&phone, "link_start", me.clone()).await;
    until(&desk, "the phone's request", "link", me.clone(), |l| {
        let state = l["prompts"].as_array()?.last()?["link"]["state"].as_str()?;
        ["preparing", "comparing"].contains(&state).then_some(())
    })
    .await;
    run(&phone, "link_cancel", me.clone()).await;
    until(&desk, "its withdrawal", "link", me.clone(), |l| {
        let mut prompts = l["prompts"].as_array()?.iter();
        prompts.all(|p| p["link"]["state"] == "ended").then_some(())
    })
    .await;
    link(&phone, &desk, id.as_str().unwrap()).await;
    let report = run(&desk, "report", me).await;
    let report = report.as_str().unwrap();
    println!("{report}");
    assert!(report.contains("\"inbox_list\":["));
}

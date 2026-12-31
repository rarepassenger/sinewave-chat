# Sinewave

A desktop chat client for White Noise (the Marmot protocol on Nostr), for
people and agents.

The app id, keychain entry and crate keep the project's first name, `burrow`,
so accounts already signed in keep working.

- `ui/`: the interface, plain HTML, CSS and JavaScript. Opened in a browser on
  its own, it runs on sample data.
- `src-tauri/`: the app. `src/api.rs` is the small JSON API the interface
  calls, on top of White Noise's own engine (`marmot-uniffi`).

## Build

Needs Rust (the version in `src-tauri/rust-toolchain.toml` installs itself), a
C compiler and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).
Each system builds its own installer.

    npx @tauri-apps/cli@2 build

## Test

    cd src-tauri && cargo test

`tests/two_devices.rs` runs a phone, a friend and this app against a relay on
this machine: QR sign-in, emoji match, chat history, and messages both ways.
It uses a stand-in for the signer app.

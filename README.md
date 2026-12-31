# Sinewave

**Your White Noise chats, clear on the desktop.**

Sinewave is a desktop chat client for [White Noise](https://whitenoise.chat) — the
Marmot protocol on Nostr — built for people and agents. It brings your existing
White Noise account and conversations to the computer, keeps your keys in the
system keychain, and only ever puts sealed messages on relays.

![Sinewave sign-in screen](screenshots/sinewave_1.png)

## Screenshots

| | |
|---|---|
| ![Sign in with your White Noise key](screenshots/sinewave_1.png) | ![Linking this computer to your phone](screenshots/sinewave_2.png) |
| Sign in with your White Noise private key, a signer app, or a new account. | Link this computer from your phone and let your chats come over. |
| ![Chats and inbox relays](screenshots/sinewave_3.png) | ![Account and device settings](screenshots/sinewave_4.png) |
| Bring chats over, review inbox relays, and start a conversation. | Manage your public key, devices, relays and sign-out. |

## What it does

- **Bring your White Noise chats to the desktop.** Sign in with your existing
  White Noise private key (`nsec…`), or link the computer as a new device from
  your phone and approve the request there.
- **Start fresh.** Create a new identity from inside the app, or use a remote
  signer app with a `bunker://` connection instead of pasting a key.
- **One account, several devices.** The phone and computer link through the
  Marmot/White Noise device flow; chats sync over your inbox relays.
- **People and agents.** Chats are grouped for people and agents; each public
  key gets its own pixel-art avatar generated locally, so no avatar server ever
  sees your IP address.
- **Relays you can inspect.** Sinewave keeps up to three inbox relays for
  resilience and includes an on-demand connection report showing what each
  relay holds for the account.
- **Private by design.** Messages are end-to-end encrypted and sealed; relays
  only carry sealed messages and cannot read them. Your account secret lives in
  the operating system's keychain (macOS Keychain, GNOME Keyring/KWallet,
  Windows Credential Manager) — never in plaintext files.
- **A look of its own.** A dark neon pixel interface: the sign-in artwork is a
  monochrome static field with an S cut from it, animated row by row as if the
  signal is tuning in.

## Status

Sinewave 0.4.3 is a working desktop build for **macOS (Apple silicon)**, where it
has been built and its test suite passes. The code is a standard Tauri 2 app with
no Mac-only application logic; Linux (`.deb`, Arch via the included PKGBUILD) and
Windows builds are expected to work but have **not been built or tested yet** —
contributions and build reports for those platforms are welcome.

## Getting started

There are no prebuilt installers published yet, so for now you build the app
from source.

### Prerequisites

- [Rust](https://rustup.rs) — the pinned toolchain (`1.100.1`) is installed
  automatically by `rustup` from `src-tauri/rust-toolchain.toml`.
- A C compiler and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/)
  for your system.
- Node.js (`npx`) if you want to use the Tauri CLI; plain `cargo` works for the
  binary itself.
- An unlocked system keychain (on Linux: GNOME Keyring, KWallet or another
  Secret Service provider).

On Linux the usual Tauri packages are needed, including `webkit2gtk-4.1`,
`gtk3`, `libsoup-3`, `libssl-dev`, `pkg-config` and `librsvg2-dev`.

### Build

```bash
git clone https://github.com/rarepassenger/sinewave-chat.git
cd sinewave-chat

# Build and bundle with the Tauri CLI (output under src-tauri/target/release/bundle)
npx --yes @tauri-apps/cli@2 build
```

Or build just the executable with Cargo:

```bash
cd src-tauri
cargo build --release
# macOS: target/release/burrow  (the Tauri bundler names the app Sinewave)
```

The crate, app identifier and keychain entry keep the project's original name
`burrow` (`chat.burrow.desktop`) so accounts signed in with earlier builds keep
working. The packaged application is called **Sinewave**.

Because a locally built macOS app is signed ad-hoc (or with a local certificate),
rebuilding can change its code signature. macOS may then ask for your login
keychain password the first time the new build reads the saved key — enter your
Mac login password and choose **Allow**. For repeat builds, sign with a stable
local code-signing identity to avoid the prompt:

```bash
codesign --force --deep --sign "Your Local Signing Identity" --identifier chat.burrow.desktop /Applications/Sinewave.app
```

### Test

```bash
cd src-tauri
cargo test
```

The suite has 2 unit tests and 13 integration tests in `tests/two_devices.rs`. The
integration tests run a phone, a friend and this app against a local relay on the
machine: QR sign-in, emoji match, key sign-in, chat history, linking after inbox
relay changes, recovery without its data folder, and messages both ways. The
whole run takes roughly four minutes.

## How it is put together

```text
ui/                  Interface: plain HTML, CSS and JavaScript (no build step)
  app.js             App logic and screens
  art.js             Sign-in static artwork, icons, per-key avatars
  static.jpg         Static-noise artwork used by the sign-in scene
  style.css          Theme and layout
  fonts/             JetBrains Mono and Departure Mono (licences alongside)
  demo.js            Sample data; opening ui/index.html on its own runs a demo
src-tauri/           The Tauri 2 desktop app (Rust crate `burrow`, lib `burrow_core`)
  src/main.rs        Window, IPC bridge and notifications
  src/api.rs         JSON API the interface calls
  src/lib.rs         Core engine wrapper (Marmot engine sessions, update events)
  src/report.rs      Connection report and in-memory log capture
  src/view.rs        Presentation shaping for the UI
  src/signer.rs      Remote signer support
  tests/             Two-device integration suite
  icons/             App icons for macOS, Windows and Linux
  tauri.conf.json    Window, CSP and bundle configuration
packaging/arch/      Arch Linux PKGBUILD (repackages the .deb built on Linux)
packaging/mac-cross/ Helpers for cross-building the Mac app
artwork/             Icon concepts and the previous look, kept for reference
screenshots/         Images used in this README
.github/workflows/   GitHub Actions (manual macOS DMG build)
```

- **Interface:** plain HTML/CSS/JS served from `ui/`; no bundler or framework.
  Opened directly in a browser it runs on sample data (`ui/demo.js`).
- **Backend:** Rust/Tauri 2. The engine is White Noise's own
  [`marmot-uniffi`](https://github.com/marmot-protocol/mdk) (Marmot Kit v0.24.0),
  with `nostr-sdk` for relays and events. `src/api.rs` exposes a small JSON API
  to the interface: sign-in, accounts, chats, messages, relays, device linking
  and diagnostics.
- **Tests:** `tests/two_devices.rs` drives the real engine end-to-end against
  `nostr-sdk`'s local relay, including a delayed TCP relay proxy for the
  slow-connection case.

## Contributing

Contributions are welcome — bug reports, fixes, UI polish, docs and platform
builds especially.

1. Open an issue on GitHub describing the bug or idea (include your OS, the app
   version, and steps to reproduce).
2. Fork the repository and create a topic branch.
3. Keep the test suite green: `cd src-tauri && cargo test`.
4. Run `cargo fmt` and `cargo clippy` if you touch Rust code.
5. Open a pull request against `main` with a clear description of the change
   and how you tested it.

Useful areas right now:

- **Linux and Windows builds.** Getting `.deb`/Arch and Windows installers built
  and verified, then adding CI jobs for them.
- **Packaging.** A macOS DMG workflow exists under `.github/workflows/`; it is
  run manually from the Actions tab.
- **Interface.** Accessibility, keyboard navigation, layout at small sizes.
- **Documentation and screenshots.** Keeping this README accurate and helpful.

Please do not paste real private keys (`nsec…`), seed phrases, or personal chat
transcripts into issues or pull requests.

## Licence

Sinewave is released under the MIT licence (see `src-tauri/Cargo.toml`). Bundled
fonts are covered by their own licences in `ui/fonts/`.

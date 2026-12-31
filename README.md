# Sinewave

**Your White Noise chats, clear on the desktop.**

Sinewave is a desktop chat client for [White Noise](https://whitenoise.chat).
White Noise runs on the Marmot protocol over Nostr. Sinewave is built for people
and agents. It brings your White Noise account and chats to your computer. Your
keys stay in the system keychain. Relays only carry sealed messages.

![Sinewave sign-in screen](screenshots/sinewave_1.png)

## Screenshots

| | |
|---|---|
| ![Sign in with your White Noise key](screenshots/sinewave_1.png) | ![Linking this computer to your phone](screenshots/sinewave_2.png) |
| Sign in with your key, a signer app, or a new account. | Link this computer from your phone. Your chats come over. |
| ![Chats and inbox relays](screenshots/sinewave_3.png) | ![Account and device settings](screenshots/sinewave_4.png) |
| Bring chats over, review relays, and start a chat. | Manage your key, devices, relays and sign out. |

## What it does

- **Bring your chats to the desktop.** Sign in with your White Noise private key
  (`nsec...`). Or link this computer as a new device from your phone. Approve the
  request on your phone, and your chats come over.
- **Start fresh.** Create a new identity in the app. Or use a signer app with a
  `bunker://` connection, so you never paste your key.
- **One account, many devices.** Your phone and computer link through the White
  Noise device flow. Chats sync over your inbox relays.
- **People and agents.** Chat filters separate people from agents. Each key gets
  its own pixel avatar, drawn on your computer. No avatar server sees your IP.
- **Relays you can check.** Sinewave keeps up to three inbox relays. A
  connection report shows what each relay holds for your account.
- **Private by design.** Messages are encrypted and sealed. Relays cannot read
  them. Your account secret stays in your system keychain (macOS Keychain, GNOME
  Keyring, KWallet, Windows Credential Manager). It is never saved in a
  plaintext file.
- **A look of its own.** A dark neon pixel interface. The sign-in artwork is a
  black and white static field with an S cut out of it. The rows move one by one,
  as if the signal is tuning in.

## Status

Sinewave 0.4.3 is built and tested on **macOS (Apple silicon)**. It is a
standard Tauri 2 app. The app code is not tied to macOS. Linux and Windows builds
should work, but nobody has built or tested them yet. Build reports and fixes for
those platforms are welcome.

## Where to find it

Sinewave lives in two places:

- **GitHub:** https://github.com/rarepassenger/sinewave-chat
- **Nostr (ngit):** https://gitworkshop.dev/npub15jvnsk5r9hzatd0kuw74hd7v67974e3cqjrusk4sm8pe585kf2zsefvl9u/relay.ngit.dev/Sinewave-Chat

Clone from GitHub:

```bash
git clone https://github.com/rarepassenger/sinewave-chat.git
```

Or clone over Nostr (needs `ngit` and `git-remote-nostr` on your PATH):

```bash
git clone nostr://npub15jvnsk5r9hzatd0kuw74hd7v67974e3cqjrusk4sm8pe585kf2zsefvl9u/relay.ngit.dev/Sinewave-Chat
```

In a local clone made with `ngit init`, `origin` is the Nostr remote and
`github` is the GitHub remote. Push to both with:

```bash
git push github main && git push origin main
```

## Getting started

There are no prebuilt installers yet. For now you build the app from source.

### Prerequisites

- [Rust](https://rustup.rs). `rustup` installs the pinned toolchain (`1.100.1`)
  from `src-tauri/rust-toolchain.toml` for you.
- A C compiler and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/)
  for your system.
- Node.js (`npx`) for the Tauri CLI. You do not need it for plain `cargo` builds.
- An unlocked system keychain. On Linux, use GNOME Keyring, KWallet, or another
  Secret Service provider.

Linux also needs the usual Tauri packages: `webkit2gtk-4.1`, `gtk3`,
`libsoup-3`, `libssl-dev`, `pkg-config` and `librsvg2-dev`.

### Build

```bash
git clone https://github.com/rarepassenger/sinewave-chat.git
cd sinewave-chat

# Build and bundle with the Tauri CLI. Output goes to src-tauri/target/release/bundle.
npx --yes @tauri-apps/cli@2 build
```

Or build just the app binary with Cargo:

```bash
cd src-tauri
cargo build --release
# macOS: target/release/burrow. The Tauri bundler names the app Sinewave.
```

The crate, app id and keychain entry still use the old name `burrow`
(`chat.burrow.desktop`). This keeps existing accounts signed in. The packaged app
is called **Sinewave**.

A locally built Mac app uses ad-hoc signing, or a local certificate. A rebuild
can change its signature. The first time the new build reads your saved key,
macOS may ask for your login keychain password. Enter your Mac login password and
click **Allow**. To avoid this on later builds, sign with a stable local identity:

```bash
codesign --force --deep --sign "Your Local Signing Identity" --identifier chat.burrow.desktop /Applications/Sinewave.app
```

### Test

```bash
cd src-tauri
cargo test
```

The suite has 2 unit tests and 13 integration tests in `tests/two_devices.rs`.
The integration tests run a phone, a friend and this app against a local relay.
They cover QR sign in, emoji match, key sign in, chat history, links after inbox
relay changes, recovery without its data folder, and messages both ways. A full
run takes about four minutes.

## How it is put together

```text
ui/                  Interface: plain HTML, CSS and JavaScript, no build step
  app.js             App logic and screens
  art.js             Sign-in static art, icons, avatars
  static.jpg         Static-noise art for the sign-in scene
  style.css          Theme and layout
  fonts/             JetBrains Mono and Departure Mono, with licences
  demo.js            Sample data. Opening ui/index.html alone runs a demo
src-tauri/           The Tauri 2 app (crate burrow, lib burrow_core)
  src/main.rs        Window, IPC bridge and notifications
  src/api.rs         JSON API used by the interface
  src/lib.rs         Core engine wrapper (Marmot sessions, update events)
  src/report.rs      Connection report and log capture
  src/view.rs        Shapes data for the UI
  src/signer.rs      Remote signer support
  tests/             Two-device integration tests
  icons/             App icons for macOS, Windows and Linux
  tauri.conf.json    Window, CSP and bundle config
packaging/arch/      Arch Linux PKGBUILD. Repackages the .deb built on Linux
packaging/mac-cross/ Helpers for cross-building the Mac app
artwork/             Icon drafts and the previous look
screenshots/         Images used in this README
.github/workflows/   GitHub Actions. Manual macOS DMG build
```

- **Interface:** plain HTML, CSS and JavaScript in `ui/`. No framework and no
  bundler. Open `ui/index.html` in a browser to try it on sample data.
- **Backend:** Rust and Tauri 2. The engine is White Noise's own
  [`marmot-uniffi`](https://github.com/marmot-protocol/mdk) (Marmot Kit v0.24.0).
  Relays and events use `nostr-sdk`. `src/api.rs` gives the interface a small
  JSON API for sign in, accounts, chats, messages, relays, device linking and
  reports.
- **Tests:** `tests/two_devices.rs` runs the real engine end to end against
  `nostr-sdk`'s local relay. It also uses a slow TCP proxy to test slow links.

## Contributing

Contributions are welcome. Bug reports, fixes, UI polish, docs and platform
builds are all useful.

1. Open a GitHub issue for a bug or idea. Include your OS, app version, and steps
   to reproduce.
2. Fork the repo and make a topic branch.
3. Keep tests green: `cd src-tauri && cargo test`.
4. Run `cargo fmt` and `cargo clippy` if you change Rust code.
5. Open a pull request to `main`. Say what changed and how you tested it.

Good places to help right now:

- **Linux and Windows builds.** Build and test `.deb`, Arch and Windows
  installers. Add CI jobs for them.
- **Packaging.** A macOS DMG workflow is in `.github/workflows/`. Run it by hand
  from the Actions tab.
- **Interface.** Accessibility, keyboard use, and small window sizes.
- **Docs.** Keep this README clear and correct.

Please do not put real private keys (`nsec...`), seed phrases, or private chat
logs in issues or pull requests.

## Licence

Sinewave uses the MIT licence. See `src-tauri/Cargo.toml`. Bundled fonts have
their own licences in `ui/fonts/`.

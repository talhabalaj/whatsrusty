# WhatsRusty

A native macOS WhatsApp client in Rust with an iMessage-style UI. Website and downloads:
[whatsrusty.apps.balaj.me](https://whatsrusty.apps.balaj.me).

- **UI:** [GPUI](https://www.gpui.rs/) (Zed's GPU-accelerated UI framework) via [GPUI Kit](https://gpui-kit.com) 1.1.
- **Protocol:** [whatsapp-rust](https://github.com/jlucaso1/whatsapp-rust) 0.7 (multi-device WhatsApp Web protocol, Signal E2EE).
- **Local store:** SQLite for chats, messages and contacts (whatsapp-rust keeps only the session).
- **Updates:** [Sparkle 2](https://sparkle-project.org) with an EdDSA-signed feed.

> ⚠️ Unofficial client, not affiliated with WhatsApp or Meta. Using it may violate WhatsApp's Terms
> of Service and can get the account banned. Prefer a secondary number while this is experimental.

## Layout

```
crates/
  wa-backend/   whatsapp-rust + SQLite store; talks to the UI over channels (types.rs is the contract)
  app/          GPUI app (cargo package `whatsapp-gpui`): sidebar, transcript, composer, QR linking, mock backend
packaging/      Info.plist, entitlements, icon, Sparkle package, build/release scripts (see packaging/README.md)
project.yml     XcodeGen spec for WhatsRusty.xcodeproj (wraps the cargo build into an app bundle)
scripts/ci/     Release verification, Sparkle signing, GitHub Release publishing
site/           whatsrusty.apps.balaj.me (Cloudflare Worker): landing page, /appcast.xml, /downloads/*
reference/      (gitignored) Baileys + whatsapp-rust sources, for reading only
```

## Run

```sh
# UI with fake data, no WhatsApp account needed
WA_MOCK=1 cargo run -p whatsapp-gpui

# Real account (Debug: "WhatsRusty Dev"): shows a QR, scan it from WhatsApp → Settings → Linked Devices
cargo run -p whatsapp-gpui

# Backend only, QR in the terminal
cargo run -p wa-backend --example cli

# App bundle (notifications, Launch at Login and Sparkle need one)
packaging/build-app.sh [--release]
```

To test without anything appearing on screen, run hidden and drive the app over stdin (it
quits when stdin closes):

```sh
cargo build -p whatsapp-gpui --features driver
(sleep 3; echo "click 160 260"; sleep 2; echo "screenshot /tmp/chat.png"; sleep 1) |
  WA_MOCK=1 WA_HIDDEN=1 GPUI_KIT_DRIVER=stdin target/debug/whatsapp-gpui
```

A hidden window draws only when asked, so photos and other downloads need a second `screenshot`
a moment later. The pictures leave out Liquid Glass, which only the system draws. `WA_HIDDEN=edge` keeps a real
window with 2 points on screen, for `screencapture -l<window id>`.

Debug data lives in `~/Library/Application Support/WhatsRustyDev/`, release data in
`~/Library/Application Support/WhatsRusty/`. Delete the folder to unlink and start fresh.

## Releases

Push a `vX.Y.Z` tag: GitHub Actions builds, signs, notarizes, Sparkle-signs and publishes
(`packaging/publish.sh` does the same from a Mac). See [CI.md](CI.md) and [SIGNING.md](SIGNING.md).

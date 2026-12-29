# MYGEAR Gearo for Work

An AI chat app that runs on your own computer, written in Rust. After one model download it works without the Internet, and your chats do not leave the machine.

[Tiếng Việt](README.md)

**Status: technical beta, 0.1.0.** Tested only on macOS with Apple Silicon (M1, macOS 27). Linux and Windows are untested, and the Windows build does not compile yet. See the [platform matrix](docs/ma-tran.md) (in Vietnamese).

## In this version

- Downloads the AI engine and models from their official sources after asking, checks SHA-256, and can pause and resume.
- Chat with GGUF models: streaming, stop, answer again, edit a sent message, saved history.
- Offline lock: refuses every outside connection.
- Vietnamese and English, dark and light themes, 100–200% text size.

Documents, agents, meetings and images belong to later milestones; see the [roadmap](ROADMAP.md).

## Run from source

Requires Rust 1.95 or later and the Xcode Command Line Tools.

```bash
cargo run --release -p gfw-desktop
```

Build a macOS app bundle (ad hoc signature, not notarised):

```bash
scripts/bundle-macos.sh
```

Set `GEARO_WORK_DATA` to an empty folder to try the app without touching real data.

## Licence

MYGEAR code is MIT. For everything else see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

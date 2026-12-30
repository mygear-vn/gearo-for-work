# MYGEAR Gearo for Work

An AI chat app that runs on your own computer, written in Rust. After one model download it works without the Internet. Your chats stay on the machine unless you open it to your team.

[Tiếng Việt](README.md)

**Status: technical beta, 0.2.0.** Tested only on macOS with Apple Silicon (M1, macOS 27). Linux is untested and the Windows interface is not written yet. See the [platform matrix](docs/ma-tran.md) (in Vietnamese).

## In this version

- Downloads the AI engine and models from their official sources after asking, checks SHA-256, and can pause and resume.
- Chat with GGUF models: streaming, stop, answer again, edit a sent message, saved history.
- Picks the engine and model for each machine: OS, x64 or ARM64, GPU type, dedicated or unified memory.
- Native interface: SwiftUI on macOS, GPUI on Linux.
- Offline lock: refuses every outside connection.
- Vietnamese and English, dark and light themes, 100–200% text size.

### On macOS

- **Office tools:** write email, customer replies, memos, official letters, notices, reports, plans and agendas; translate, proofread, rewrite; summarise, build tables, find action items. Make your own templates with blanks to fill in.
- **Tasks:** add them by hand or take them from minutes and email, then save to Excel.
- **Compare two versions of a document:** the app compares sentence by sentence and marks the differences; AI can explain them if you ask.
- **Team access:** colleagues use Gearo on your Mac from a browser, through Tailscale or Cloudflare Tunnel. Everyone has their own code and you choose which workspaces are shared. Off by default. See [team access](docs/lam-viec-nhom.md#english).

On macOS there are also workspaces and cited answers over PDF, scans, images, recordings, Word, Excel and PowerPoint files, plus meeting recording and minutes. GGUF models already downloaded with Ollama, LM Studio, Jan, GPT4All, llama.cpp or Hugging Face are found and used in place. Give the assistant a folder and it reads and organises files and creates Word and Excel documents, asking before every change, with undo. Agents and images belong to later milestones; see the [roadmap](ROADMAP.md).

## Download the beta

For Apple Silicon Macs on macOS 15 or later: get the DMG from the [releases page](https://github.com/mygear-vn/gearo-for-work/releases), open it and drag the app to Applications.

This build is not notarised by Apple, so macOS blocks the first launch. Open System Settings, Privacy & Security, scroll down and click Open Anyway.

## Run from source

Requires Rust 1.95 or later. On macOS you also need the Xcode Command Line Tools with the macOS 26 SDK or later.

macOS 15 or later on Apple Silicon. Builds the app into `dist` (ad hoc signature, not notarised):

```bash
scripts/bundle-macos.sh
```

Linux:

```bash
cargo run --release -p gfw-desktop
```

Set `GEARO_WORK_DATA` to an empty folder to try the app without touching real data.

## Contributing

See [CONTRIBUTING.md](CONTRIBUTING.md#english). Report security problems privately as described in [SECURITY.md](SECURITY.md).

## Licence

MYGEAR code is MIT. For everything else see [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

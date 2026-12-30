<div align="center">

<img src="src-tauri/icons/128x128.png" width="96" alt="">

# Cryptainer

**Lock your files in a container only you can open. Carry it anywhere.**

Free and open source. No account, no cloud, no tracking.

[![Release](https://img.shields.io/github/v/release/forked-online/Cryptainer)](https://github.com/forked-online/Cryptainer/releases/latest)
[![CI](https://github.com/forked-online/Cryptainer/actions/workflows/ci.yml/badge.svg)](https://github.com/forked-online/Cryptainer/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

[Download](#download) · [Website](https://cryptainer.forked.online) · [How the encryption works](docs/CRYPTO.md) · [Contribute](CONTRIBUTING.md)

</div>

## Why

Private files end up in many places: synced folders, old phones, lost laptops, USB sticks, breached accounts.
Modern attacks, now sped up by AI, can copy and search through all of it quickly. A file that was never
encrypted is readable the moment someone gets a copy.

Cryptainer makes the copy useless. Your files go into a sealed container that needs your password, and the
container works like a battery: take it out of one device, put it in another, and it just works. You don't have to
trust the USB stick, the cloud drive or the person carrying it with what's inside.

## What it does

- **Locks any kind of file** with a password: photos, long videos, documents. Large files don't fill up memory.
- **Opens quickly.** Watch a long video or read a PDF inside the app, without saving an unlocked copy first.
- **Moves between devices** as a single `.ctnr` file.
- **Keeps working in the background**, with progress, time left and a Stop button.
- **Survives a crash.** Each new version is checked before it replaces the old one.
- **Stays offline.** The app makes no internet connections, and the Android release doesn't even ask for internet access.

There are also tags, search, password hints, automatic locking, an activity history and a damage check.

## Download

| | | |
|---|---|---|
| **Android** 7 or newer, 64-bit | [APK](https://github.com/forked-online/Cryptainer/releases/download/v2.0.0/Cryptainer-android.apk) | Coming from 1.0? [Read this first](docs/MOVING-FROM-1.0-ANDROID.md) |
| **Linux** | [AppImage](https://github.com/forked-online/Cryptainer/releases/download/v2.0.0/Cryptainer-linux.AppImage) · [.deb](https://github.com/forked-online/Cryptainer/releases/download/v2.0.0/Cryptainer-linux-amd64.deb) | 64-bit Intel or AMD |
| **Windows, macOS** | [Build from source](docs/SETUP.md) | Compiled and tested automatically, not yet tried by hand |

Every release lists SHA-256 checksums, so you can check what you downloaded.

## Use it

1. Choose **New container**, name it, add files and pick a password.
2. Your originals stay where they are. Delete them yourself once you've opened the container and are happy.
3. Open the container with its password and pick a file to see it.
4. Lock it, or let it lock itself.

**There is no way to recover a forgotten password.** Keep a backup too: export the container and store the `.ctnr` somewhere else.

## What it protects, and what it can't

| Protects against | Doesn't protect against |
|---|---|
| A lost or stolen device, disk or USB stick, once the container is locked | Malware or another person at a device while the container is open |
| A leaked cloud folder or backup that holds the container | A weak password. Guessing is slowed down, not stopped |
| Someone changing the container's contents unnoticed | Someone putting back an *older copy* of the same container |
| | Unencrypted originals you left behind |

Files are sealed with AES-256-GCM, using a key made from your password by Argon2id. File contents, names and types are
encrypted. The container's own name, hint, tags, file count, total size and dates are **not**.

There has been no outside audit yet. If you can review cryptography, [your help is welcome](SECURITY.md).

## Use the engine in your own Rust project

The encryption, file format and storage are a separate crate that knows nothing about the app:

```toml
[dependencies]
cryptainer-core = { git = "https://github.com/forked-online/Cryptainer", tag = "v2.0.0" }
```

There's a working example at the top of [its source](crates/cryptainer-core/src/lib.rs). The API can still change between releases.

## Build and contribute

```bash
git clone https://github.com/forked-online/Cryptainer.git
cd Cryptainer
npm install
npm run tauri dev
```

| | |
|---|---|
| [docs/SETUP.md](docs/SETUP.md) | System packages, Android, tests, releases |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | How it's put together |
| [docs/CRYPTO.md](docs/CRYPTO.md) | Encryption and file format |
| [CONTRIBUTING.md](CONTRIBUTING.md) · [SECURITY.md](SECURITY.md) | Helping out, and reporting a weakness |
| [CHANGELOG.md](CHANGELOG.md) | What changed |

## License

[MIT](LICENSE): free to use, change and share. Built with [Tauri](https://tauri.app/) and [RustCrypto](https://github.com/RustCrypto) by [forked.online](https://platform.forked.online).

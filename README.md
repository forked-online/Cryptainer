# Cryptainer

> **Offline Encrypted Container Manager** — seal your files into portable, password-protected containers on your own device. AES-256-GCM + Argon2id, 100% offline, zero telemetry.

### 🌐 [cryptainer.forked.online](https://cryptainer.forked.online) · ⬇️ [Download](#download) · 📖 [Docs](docs/)

[![Website](https://img.shields.io/badge/Website-cryptainer.forked.online-00FF41?style=for-the-badge&logo=tauri&logoColor=black)](https://cryptainer.forked.online)
[![Release](https://img.shields.io/github/v/release/mrvigneshvt/Cryptainer?style=for-the-badge&color=00FF41)](https://github.com/mrvigneshvt/Cryptainer/releases/latest)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg?style=for-the-badge)](LICENSE)
[![Rust](https://img.shields.io/badge/Rust-000000?style=for-the-badge&logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Tauri](https://img.shields.io/badge/Tauri%20v2-24C8D8?style=for-the-badge&logo=tauri&logoColor=white)](https://tauri.app/)

## Download

Cryptainer is free and open source. Grab a build, or [compile from source](#build-from-source).

| Platform | Download | Notes |
|---|---|---|
| 🐧 **Linux** | [**AppImage**](https://github.com/mrvigneshvt/Cryptainer/releases/latest/download/Cryptainer-linux.AppImage) · [**.deb**](https://github.com/mrvigneshvt/Cryptainer/releases/latest/download/Cryptainer-linux-amd64.deb) | AppImage runs on any distro — no install |
| 🤖 **Android** | [**APK**](https://github.com/mrvigneshvt/Cryptainer/releases/latest/download/Cryptainer-android.apk) | universal, signed release |
| 🪟 Windows | _coming soon_ | [build from source](#build-from-source) |
| 🍎 macOS | _coming soon_ | [build from source](#build-from-source) |
| 📱 iOS | _coming soon_ | [build from source](#build-from-source) |

> All releases & checksums → **[github.com/mrvigneshvt/Cryptainer/releases](https://github.com/mrvigneshvt/Cryptainer/releases/latest)**

One Rust + Tauri core runs everywhere, so a `.ctnr` sealed on one platform opens, byte-for-byte, on another.

## What it does

- **Locks files in a container** with a password: photos, videos, documents, any size.
- **Previews without unpacking.** A ten-minute video starts at once and can be skipped through. Only the part on screen is decrypted, in memory.
- **Tells you how long it takes**, before and while it runs, and carries on in the background if you close it.
- **Can't lose your files to a crash.** A new version is written beside the old one and checked before it takes over.
- **Moves between devices** as one `.ctnr` file.
- Add and remove files, save copies, tags, hints, search, automatic locking, activity history, a damage check.
- Images, video, audio, PDF, code with highlighting, and a byte view for everything else.

Everything stays on the device. There is no account, no telemetry and no network use.

## Using it

1. **New container**: name it, add files, choose a password. There is no way to recover a forgotten one.
2. Your originals stay where they are. Delete them yourself once you're happy.
3. Open the container with its password and click a file to see it.
4. **Lock**, or let it lock itself.

Keep a backup: export a container and store the `.ctnr` somewhere else.

## Security

AES-256-GCM with a key made from your password by Argon2id. File contents and file names are encrypted.
The container's name, hint, tags, file count, size and dates are **not**. See [docs/CRYPTO.md](docs/CRYPTO.md)
for the format, and for what it doesn't protect against. It has had no outside audit.

## Build from source

```bash
git clone https://github.com/mrvigneshvt/Cryptainer.git
cd Cryptainer
npm install
npm run tauri dev      # or: npm run tauri build
```

System packages, Android and the test commands are in [docs/SETUP.md](docs/SETUP.md).

| | |
|---|---|
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | How it's put together |
| [docs/CRYPTO.md](docs/CRYPTO.md) | Encryption and file format |
| [docs/CHANGELOG.md](docs/CHANGELOG.md) | What changed |
| [docs/IDEA.md](docs/IDEA.md) | Where it started |
| [docs/agent-context/](docs/agent-context/README.md) | Status, plan and decisions |

## License

MIT License — see [LICENSE](LICENSE) for details.

## Acknowledgments

- [Tauri](https://tauri.app/) for the secure app framework
- [Argon2](https://github.com/P-H-C/phc-winner-argon2) for password hashing
- [AES-GCM](https://github.com/RustCrypto/AEADs) for authenticated encryption
- [Prism.js](https://prismjs.com/) for syntax highlighting

---

*Made with Rust + Tauri · [cryptainer.forked.online](https://cryptainer.forked.online) · built by [forked.online](https://platform.forked.online)*

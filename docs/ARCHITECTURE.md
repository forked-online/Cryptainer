# Architecture

```
src/                        the interface: React, one Zustand store, no file access of its own
  ipc.ts                    every call the page can make (this is the API reference)
  types.ts                  the data it gets back; checked against Rust by src-tauri/src/contract.rs
  store.ts, components/     state and screens
  demo.ts                   sample data, so `npm run dev` works in a plain browser
src-tauri/                  the app around the core
  src/lib.rs                commands, auto-lock, start and exit
  src/jobs.rs               long work: one job at a time, progress, time left
  src/media.rs              hands pieces of an open file to the page's players
  src/files.rs              opening and saving the user's files (paths, or Android content:// addresses)
  src/background.rs         what happens to a job when the window is gone
  src/android.rs            the Rust side of Background.kt and BridgePlugin.kt
  gen/android/.../com/cryptainer/app/
    Background.kt           what a job needs from Android; works without a window
    BridgePlugin.kt         what Rust asks of the window: folder picker, permission, screenshot protection
    MainActivity.kt         the window itself: Back button, screenshot protection, splash, bar colours
    JobService.kt           the foreground service and its notification
crates/cryptainer-core/     no Tauri and no interface; everything that touches encrypted data
  src/crypto.rs             AES-256-GCM, Argon2id
  src/format.rs             the encrypted file: read any part, write once, check
  src/store.rs              the SQLite list and the files beside it
  src/vault.rs              create, unlock, read, edit, export, import, check, save copies
  src/names.rs              turns any file name into a safe one
  migrations/               never edit one that has been released
```

## How a job runs

1. The page calls `start_job` and gets a status back at once. A second job is refused while one runs.
2. The core reads the sources a chunk at a time, seals each chunk and writes a **new** file next to the old one.
3. It reads the whole new file back and checks every byte of it.
4. It flushes the file to disk, then switches one database row to it. Only then is the old file removed.

A crash at any point leaves either the old version or the new one. Files that no row points to are
removed at the next start, and the user is told which job was interrupted.

Progress goes out as a `job` event five times a second. The status lives in Rust, so a page that
reloads, or a window that is reopened, shows the job where it is.

| | Window closed while a job runs |
|---|---|
| Linux | The window hides. Starting the app again shows it. When the job ends: a notification, then the app exits. |
| Windows, macOS | The same, plus a tray icon to reopen or stop. |
| Android | A foreground service keeps the job running, with progress and a Stop button in its notification. |

On Android, Tauri's plugin calls need a live activity. A job outlives it, so everything a job needs goes
through `Background.kt`, which Rust calls directly with JNI. Keep it that way.

## How a preview reads a file

Unlocking reads only the file list. A preview asks for byte ranges, and only the 2 MiB chunks that cover them
are decrypted. Four chunks are kept per open container, so memory does not grow with file size. Two exceptions:
a file locked by 1.0.0 is one long section, read through once to authenticate it before the first preview; and a
picture is sent whole, up to 256 MiB.

Limits: 10,000 files when adding, a file list of 50 MiB (hundreds of gigabytes of files), and 16 GiB for a file whose
size Android can't tell in advance.

Every file in an open container has a random address that stops working when the container locks.
Windows, macOS and Android serve it through a `media:` scheme. WebKitGTK can't play media from a
custom scheme, so Linux uses a small server on `127.0.0.1` that answers only those addresses.

SVG, HTML and similar files are never run: SVG is drawn as a picture, HTML is shown as text, and the
content policy blocks everything that isn't the app's own.

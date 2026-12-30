# Cryptainer V2: Rewrite Plan

> **State, 2026-12-28:** phases 1 to 7 are built, in one branch rather than one pull request each. What was run and what was not: [../STATUS.md](../STATUS.md), [../KNOWN-GAPS.md](../KNOWN-GAPS.md).

**Status:** draft for owner approval, 2026-12-28. No app code written.
**Base:** `origin/main` at `4ea6238`. Released version: tag `v.1.0.0`.
**This is the plan to follow.** It replaces the milestones, architecture and decisions in `app-v2-port-plan.md`, which stays as background only.
**Evidence:** `../research/v2-rewrite-findings.md`. **Design reference:** `../prototypes/directions/index.html#native/android`.

"V2" is the app version. "Format v1" and "format v2" are on-disk container formats.

## 1. Goal

Rewrite the interface completely and restructure the backend, so that:

1. No crash, full disk or overlapping action can lose or lock out a user's data.
2. Long jobs show an honest estimate, live progress and Stop, and keep running in the background.
3. It feels native on Android, Linux, Windows and macOS.
4. Every current feature is still there (Section 7).
5. Every existing container and `.ctnr` file still opens.

**Not in V2:** a new container format, encrypted index, iPhone, cloud sync, AI features, virtual drives.

## 2. What we keep, rewrite and delete

| Part | Decision | Why |
|---|---|---|
| Tauri 2, Rust, SQLite, React 18, TypeScript, Zustand, plain CSS | Keep the stack | It fits. The problems are in how it is used |
| Format v2 | Keep | A single-pass writer works within it (proved, finding E1) |
| `crypto.rs` primitives | Keep, add limits and hardware AES | Correct today |
| `commands.rs` (1,379 lines) | Split: logic to a Tauri-free core crate, thin command wrappers | Cannot be tested today |
| Save, create, import, export, save copies | Rewrite in the core | Data-loss paths, whole container held in RAM |
| `src/` | Rewrite screen by screen | One large component, modal-based flow, accessibility failures |
| v1 `SessionStore`, `save_edits_v1`, in-memory `.ctnr` (de)serialisers | Delete | Never reached in production |
| `react-dropzone`, `secrecy`, `anyhow`, `tauri-plugin-shell`, splash | Delete after confirming no uses | Unused, or removed on purpose |

## 3. Architecture

```
React UI            screens, one job store, no crypto, no file access
   |  commands (small JSON)   |  raw bytes / media scheme   ^ job updates
Tauri layer         src-tauri: wrappers, platform code, notifications
   |                          |
Core crate          crates/cryptainer-core: no Tauri imports
   |- crypto        keys, AES-GCM, limits
   |- format        read v1/v2, write v2, .ctnr
   |- store         SQLite, publish, recovery, sweep
   |- vault         sessions, per-container locks, operations
   `- job           progress, stop flag, time left
   |
Disk                cryptainer.db + blobs/<id>.<random>.enc
```

A separate crate, not a folder, so the compiler enforces "no Tauri here". The core takes open readers and writers, not paths, so Android's `content://` files and desktop files go through the same code.

### 3.1 Never overwrite a container

Every create, edit, import and v1 migration follows one path:

1. Take the per-container lock. A second writer waits or is refused.
2. Write `blobs/<id>.<random>.enc` with `create_new`, streaming, bounded memory.
3. Read it back once, decrypting every chunk and computing the SHA-256 in the same pass. This is the "Checking" stage.
4. fsync the file, then the directory where the OS supports it.
5. In one SQLite transaction, `UPDATE ... WHERE id = ? AND blob_path = ?` with the new path, SHA-256, counts, sizes and format version. Require exactly one row. Create and import use `INSERT`.
6. Swap the session's path and metadata together; clear its cache.
7. Delete the old file. Failure here is not an error; the sweep retries later.

If anything fails before step 5, delete the new file. The old container is untouched.

- SQLite: `journal_mode=WAL`, `synchronous=FULL`.
- **Sweep** at startup, before commands are accepted and only with the single-instance lock held. Removes only unreferenced files matching `<uuid>.<random>.enc`. Never touches legacy `<uuid>.enc`. Never runs on an empty or newly created database.
- **Recovery** for containers broken by today's crash windows: if the SHA-256 does not match, or the format differs from the database, detect the real format and try the password. If every section authenticates, repair the row.
- `blob_path` stays absolute; if missing, try the same file name in the current `blobs/`.
- Before V2's first migration, save a copy of the database with `VACUUM INTO`. **Downgrade is not supported:** v1.0.0 refuses to start on a newer database and cannot read chunked files.

### 3.2 Writing format v2 in one pass

Reserve space for the encrypted metadata, stream the encrypted chunks after it, then write the header and metadata at the front. The metadata JSON is padded with trailing spaces to the reserved length.

- Reserve for the longest possible JSON: known file count, chunk count and actual escaped name lengths, and 3-digit nonce bytes. Stay under the existing 50 MB metadata limit.
- Encrypt the final metadata exactly once.
- If a source grows beyond its reservation, stop with "This file changed while it was being locked." If a source has no known size, spool its encrypted chunks to a temporary file first.
- Chunks are encrypted on several threads with a bounded queue and written in index order. Each nonce travels with its ciphertext. Plaintext buffers are zeroised. Tests use different content per chunk so a swap cannot pass.
- Edits decrypt-check retained chunks before copying them. Today they are copied unchecked.

### 3.3 Unlock

Unlock derives the key and authenticates the metadata. It no longer hashes the whole file, so a 10 GB container unlocks as fast as a small one. Every chunk is still authenticated when read. A new **Check container** action decrypts everything and checks the total length, replacing the damage detection that unlock used to give.

The 8-character rule applies when creating, not when unlocking.

### 3.4 Limits on untrusted input

- KDF, enforced inside `derive_key`: Argon2id only; `8 x p <= memory <= 262144` KiB; `1 <= iterations <= 10`; `1 <= p <= 4`; `memory x iterations <= 2^21`. Fallible allocation. One derivation at a time.
- All sizes from files: `try_into`, `checked_add`, compare with the file length before allocating.
- Import: parse the ID as a UUID and use its canonical lowercase form. Treat only "not found" as new. The file name is always ours, never the header's.
- Save copies: last path component only; reject `..`, control and bidirectional characters and Windows reserved names; `create_new`; write to a temporary name and rename.

### 3.5 Jobs

One writing job at a time across the app; unlock and preview still work during it.

```
queued -> preparing -> working -> checking -> done
              |            |          |
              +------------+----------+--> stopping -> stopped
                                      `--> failed(reason)
```

- `start_job`, `job_status`, `stop_job`; updates over a Tauri `Channel`. The UI can close and reattach by calling `job_status`.
- A row in a new `jobs` table marks a running job. If the app was killed, the next start says "Locking Goa trip was interrupted. Your original files are unchanged."
- **Estimate:** derivation time plus bytes divided by speed. Speed comes from past jobs on this device; the first time, from a short measurement on this device. Unknown sizes show "Time not known yet". Never an invented number.
- **Time left** uses recent throughput, smoothed, and covers the checking stage.
- **Auto-lock during a job:** the UI locks and the session is dropped. The job keeps its own key and metadata snapshot, then wipes them. It cannot return file contents to the UI or restore the session. Delete and edit of that container are refused meanwhile.

### 3.6 Background running

| Platform | How it keeps running | What the user sees |
|---|---|---|
| Android | `dataSync` foreground service, wake lock, `prevent_exit()` while a job runs, `RunEvent::ActivityRequested` to reopen | Live notification with Stop |
| Windows | Window hides, tray icon | Tray tooltip, finished or failed notice. Taskbar progress only while the window is open |
| macOS | Window hides, Dock reopens it | Menu bar item, Dock progress, finished or failed notice |
| Linux | Window hides, relaunch reopens it | Finished or failed notice. Tray only where the desktop supports one; never relied on |

- **Requires Tauri 2.13.** On 2.10.3, swiping the app away ends the process.
- Android code lives in `src-tauri/gen/android/app`, which is tracked in git. No separate plugin crate.
- Open every input and create the output while the UI is alive, then start the service.
- `onTimeout` (6 hours in 24 on Android 15+) and Stop both set the stop flag and remove partial output.
- Single-instance protection on Linux and Windows. A second process could sweep a running job's files.
- macOS Quit may bypass Tauri's exit event, so use our own Quit item and rely on crash safety.

### 3.7 Previews

| | Windows, macOS, Android | Linux |
|---|---|---|
| Video, audio | Own media scheme with byte ranges; decrypts only the chunks needed | Blob URL up to a tested size limit; above it, offer to save a copy |
| Image | Media scheme or blob | Blob |
| PDF | pdf.js, drawn to canvas | Same |
| Text, code | Raw bytes. Highlight up to 200 KB, plain text up to 2 MB, then cut with a notice | Same |
| Other | Hex, first 4 KB | Same |

- Container contents are never navigated to or put in a frame. HTML shows as source. SVG only through `<img>`.
- PDF: no scripting, no XFA, no clickable links.
- Media scheme: random IDs created at unlock and revoked at lock; allowed media types only; `nosniff`, `no-store`, `CSP: sandbox; default-src 'none'`.
- No loopback server on Linux: WebKitGTK may buffer the decrypted video to `/var/tmp`.
- CSP gains `connect-src ipc: http://ipc.localhost`. Without it, raw bytes probably fall back to slow JSON.

### 3.8 Permissions

- Replace `fs:*` and `shell:default` with only what is called. The interface uses `stat` alone today, but may delete and overwrite app data, Documents and Downloads.
- Android: remove all three storage permissions. Set `allowBackup=false` and `dataExtractionRules` excluding cloud and device transfer. `FLAG_SECURE` by default, switchable. Remove `INTERNET` from release if the phone test passes.
- Android saving: system "save to" picker, which works from Android 7 and needs no permission. Android 11+ does not allow the Downloads root itself, so the user picks a subfolder.
- "Hide from screenshots" is offered on Android and Windows. Not on Linux (unsupported) or macOS (unreliable on recent versions).

### 3.9 Speed

Set `--cfg aes_armv8 --cfg polyval_armv8` for `aarch64` Android. The released APK has no hardware AES instructions. The build check fails if `aese` is missing from the shipped library. Enable `aes-gcm`'s `zeroize` feature.

## 4. Frontend

```
src/
  main.tsx  App.tsx  platform.ts  ipc.ts  types.ts
  store/       vault.ts  settings.ts  job.ts
  hooks/       useAutoLock.ts
  lib/         format.ts  files.ts
  components/  Shell Home Create Container Edit SaveCopies Preview
               Settings Activity Dialog Progress PasswordField Icon
  styles/      tokens.css  app.css
```

- Platform comes from Rust, not window width. Today a narrow desktop window loses the folder picker.
- Native `<dialog>` for every dialog and sheet: focus trap, Escape and focus return for free.
- System window frames on Linux and Windows. Inset traffic lights on macOS. No custom title bar.
- Saved settings keep their keys (`cryptainer.theme`, `cryptainer_settings`) and every field is validated. Do not change the app identifier or `useHttpsScheme`: either can lose settings, and the identifier decides where the vault lives.
- IPC types: a Rust test writes sample JSON to a committed fixture and a TypeScript test checks the field names. No new dependency.
- Theme follows the system. Accent colours are the prototype's fixed ones; reading the system accent is left out.

## 5. Phases

Each phase ends in a pull request the owner merges. Tests first, always.

### Phase 0: v1.0.1, from the `v.1.0.0` tag
Not from `main`: file picking there hands `content://` addresses to code that cannot open them, so Android create, import and export fail.
- Import: require a UUID, use its canonical form, never overwrite a blob. In v1.0.0 a hostile ID can overwrite an existing container on any platform.
- Save copies: sanitise names; report missing files as errors.
- Password: 8 characters checked before any file is read.
- Remove the Google Fonts import and its CSP entries.
- Bump the version in all three files.
- **Exit:** failing tests shown first, then green. The Android build installs over v1.0.0 with data intact.
- **Blocked by:** the Android signing key (Section 8).

### Phase 1: Proofs, throwaway code
| ID | Question | Pass | If it fails |
|---|---|---|---|
| S1 | Tauri 2.13: does a job survive Back, swipe-away and 10 minutes of screen off, and does the app reopen properly? | All four on the owner's phone | Keep-app-open mode with a clear warning; revisit |
| S2 | Real speed on the phone, hardware AES on and off | Numbers recorded | Estimates use measured values anyway |
| S3 | Do opened `content://` files stay readable after a swipe, including from Drive? | Local files yes | Ask the user to keep the app open for cloud files |
| S4 | Linux: largest reliable video blob; is anything written to `/var/tmp`? | Limit chosen from data, nothing written | Lower the limit |
| S5 | Does the CSP change make previews arrive as raw bytes? | Yes on Linux and Android | Send in chunks |
| S6 | Does the 256 MiB Paranoid level survive on the phone? | Yes | Warn on low-memory devices |

### Phase 2: Safety net
- CI on Linux, Windows, macOS and an Android debug build. Fix the 18 clippy errors.
- Golden fixtures from the old code (Section 7.2), each opened by today's reader.
- Tests that reproduce every data-loss finding (D1 to D8) and fail for the right reason.
- Upgrade Tauri to 2.13 and its plugins together. Then sqlx, Vite and Vitest, each in its own pull request.

### Phase 3: Core
Core crate, storage rules 3.1, writer 3.2, unlock 3.3, limits 3.4. The old interface keeps working on top.
- **Exit:** every D test passes. Killing the process at each step of 3.1 leaves a container that opens. A 2 GB container is created with memory growth under 100 MB.

### Phase 4: Jobs and background
3.5, 3.6, 3.8, 3.9 and Android file access.
- **Exit:** a 1 GB, 10-file job on the owner's phone finishes with the screen off and the app swiped away. Stop leaves nothing behind.

### Phase 5: Finish the Native design, then the foundation
- Extend the prototype with every screen marked "No" or partial in Section 7. **Owner approves before it is built.**
- Shell, tokens, dialogs, progress, settings store, icons.
- **Exit:** keyboard-only use works; text contrast at least 4.5:1 measured in every theme.

### Phase 6: Screens
Home, Create, Unlock, Container, Edit, Save copies, Import, Export, Activity, Settings, About. One pull request per flow, each closing its parity rows.

### Phase 7: Previews
Media scheme, PDF, text, hex, hostile-file tests.

### Phase 8: Release 2.0.0
- Every parity row has evidence on Linux and the phone.
- Upgrade test from v1.0.0 with real old containers, on Linux and Android.
- README and docs match the code. LGPL notices for the AppImage.
- Windows and macOS: build in CI. Publish as unsigned previews with install instructions, unless the owner buys signing.

**Order:** 0 and 1 can run side by side. 2 before 3. 3 before 4. 5's design work can start any time. 6 needs 4 and 5.

## 6. Design: Native

**Owner decision, 2026-12-28: "Let's go with native."** Chosen over Drop and Library after trying all three in `../prototypes/directions/index.html`. Reference: `#native/android`, `#native/linux`, `#native/windows`, `#native/mac`. This replaces the emerald/stone themes, bundled fonts and card grid proposed earlier in this plan.

### Principle
One React codebase and one set of behaviours. Layout, control shapes, dialogs, wording and background surfaces follow the platform. Components stay shared; a `data-platform` attribute on the root selects tokens, and only the shell, dialog and progress surfaces get platform-specific layouts.

| | Android | Linux | Windows | macOS |
|---|---|---|---|---|
| Structure | Single list, search, New button | Sidebar and content, system window frame | Sidebar and content, system title bar | Sidebar and toolbar, inset window buttons |
| Dialog | Bottom sheet | Actions in the dialog header | Centred, two equal buttons | Sheet from the top of the window |
| Running in background | Live notification | Finished notice | Tray icon and finished notice | Menu bar item and finished notice |
| Font | Roboto | Adwaita Sans, Cantarell | Segoe UI Variable | System font |
| Accent, light | `#4a5a92` | `#1c71d8` | `#005fb8` | `#0060df` |

Full light and dark tokens: the "Platform tokens" CSS block in the prototype.

### Rules
- Installed system fonts only. No font files and no network requests.
- Prototype accents are fallbacks. Reading the user's real system accent or Android dynamic colour is optional and needs a feasibility check first.
- Follow the system light/dark setting, with a manual override.
- No emoji icons. Visible keyboard focus. Focus trapping, Escape and focus restoration in dialogs. Reduced motion respected. Touch targets at least 44px. Text contrast at least 4.5:1, measured in phase 5.
- Show a security setting only with its true status. Screen capture blocking is reported as unavailable on Linux.
- The prototype is a design reference, not code to copy. The parity table in Section 7 lists what it does not cover; design those in the same language before building them.
- Library's pixel tiles are not part of the chosen design.

**Changed after the desktop research:** no countdown in the Linux top bar, no live-updating desktop notifications, no Windows taskbar progress while the window is hidden, no imitation Adwaita header bar. The prototype still shows these; correct it in phase 5.

## 7. Parity

### 7.1 Features
V2 ships only when every row works on desktop and Android. Nothing is dropped without the owner's explicit approval.

| ID | Area | Feature | In prototype | Phase |
|---|---|---|---|---|
| P1 | Home | Container list with name, file count, size, created date, tags, algorithm, short SHA-256 | Partly | 6 |
| P2 | Home | Search by name and by tag, with a clear button | Name only | 6 |
| P3 | Home | Filter by tag, clear filter | No | 6 |
| P4 | Home | Sort by date, name, size, file count | No | 6 |
| P5 | Home | Totals: containers, files, size, algorithm | No | 6 |
| P6 | Home | Loading, empty vault, and no-results states | No-results only | 6 |
| P7 | Home | Export and Delete on each container; Delete asks for confirmation | No | 6 |
| P8 | Home | Import, including several `.ctnr` files at once, with a success/failure count (today the count appears only when something fails) | No | 6 |
| P9 | Home | Open a container by keyboard (Enter, Space) | Yes | 6 |
| P10 | Create | Name, native multi-file picker, remove a file, count and total size, skip duplicate paths | Partly | 6 |
| P11 | Create | Four protection levels: Fast, Standard, High, Paranoid, with today's parameters visible | Three levels only | 6 |
| P12 | Create | Password, confirm password, show/hide, strength indicator | Password only | 6 |
| P13 | Create | Optional password hint | No | 6 |
| P14 | Unlock | Hint shown, show/hide password, Enter to unlock, error shown in place | Partly | 6 |
| P15 | Open | File list with type icon and size; Lock button; locks when closed | Partly | 6 |
| P16 | Preview | Image, video, audio, PDF | Artwork only | 7 |
| P17 | Preview | Text, and highlighted code with line numbers | No | 7 |
| P18 | Preview | Hex view for other files: offset, hex, ASCII, first 4 KB, count of remaining bytes | No | 7 |
| P19 | Edit | Mark files for removal and undo, add files, confirm with password, re-encrypt | No | 6 |
| P20 | Save copies | Select some or all files; choose a folder on desktop. Android has no folder picker today and saves to an app-private folder, not public Downloads | Button only | 6 |
| P21 | Save copies | Result with written count, destination, and an error for each failed file (today shows an internal ID instead of the file name) | No | 6 |
| P22 | Activity | Latest 200 events: create, unlock, lock, edit, delete, export, import, download, with time and details | No | 6 |
| P23 | Settings | Default protection level | No | 6 |
| P24 | Settings | Auto-lock after 1, 5 or 15 minutes, or never (today a change needs an app restart) | Shown, not editable | 6 |
| P25 | Settings | Theme: Light, Dark, Terminal. Terminal today is also a separate Home layout | Light and Dark only | 6 |
| P26 | Settings | About: version, author link, contact | No | 6 |
| P27 | App | Byte progress for create, unlock, edit, preview, save copies, import, export | Create only | 5, 6 |
| P28 | App | Dismissible error messages | No | 5, 6 |
| P29 | App | Phone, tablet and desktop layouts | Yes | 5, 6 |
| P30 | Data | Existing vaults open unchanged; v1 containers migrate on unlock | Not a UI item | 2, 3 |
| P31 | Data | `.ctnr` files from v1.0.0 import, and files move between platforms | Not a UI item | 2, 3 |
| P32 | Data | Existing settings and theme choice carry over | Not a UI item | 2, 3 |
| P33 | Save copies | Name collisions become `name (1).ext`; nothing is overwritten | No | 6 |
| P34 | Home | Export never silently replaces an existing file | No | 6 |
| P35 | Create | Duplicate container names rejected; limits: name 256, hint 256, tags 1024 bytes | No | 6 |
| P36 | Activity | Event count | No | 6 |
| P37 | App | Browser preview mode with sample data, for development | Not a UI item | 5, 6 |
| P38 | Home | Container count in navigation | No | 6 |

**Broken today, to be finished rather than copied:**
- Tags can be filtered but not added.
- The default protection level is saved but ignored.
- `.rs`, `.ts`, `.py` and others open as hex; Java, C#, Ruby, PHP, Scala, R, shell, SCSS, Sass and Less have no highlighting grammar.
- Activity is unreachable on Android.
- Drag-and-drop is advertised but not built. Use Tauri's drop event and check that each path exists.
- Back from step 2 of Create loses the name and files.
- Enter on Export or Delete opens the container instead.
- Escape during unlock can leave the container unlocked. Escape in a preview closes the whole container.
- PDF and SVG previews probably do not render (CSP, missing type). Confirm by running.

**Intentional changes:** 8-character minimum in the UI; no strength meter on Unlock; no splash; Activity stops recording full folder paths.

### 7.2 Containers that must keep opening
| ID | Variant |
|---|---|
| F1 | Format v1, one encrypted JSON |
| F2 | v2 whole-file with wrong stored offsets |
| F3 | v2 whole-file, correct offsets (v1.0.0 writes this) |
| F4 | v2 chunked, file hash set |
| F5 | v2 chunked, file hash empty (current `main`) |
| F6 | v2 whole-file, hash empty (migrated) |
| F7 | v2 mixing whole and chunked files |
| F8 | Zero-byte files, both layouts |
| F9 | `.ctnr` without `format_version` |
| F10 | v2 data labelled as v1 |
| F11 | `.ctnr` with `format_version` 1 or 2 |
| F12 | Containers left broken by today's crash windows |

Never trust the stored file offset or the format label. Work out both from the data.

## 8. Decisions

### Owner decisions, 2026-12-28
"Implement everything, go with your recommendation."
| # | Decision |
|---|---|
| 1 | Android signing key (`CN=Cryptainer`): **still missing**. Not on the laptop, not on `agent-hub`, not in GitHub secrets. Blocks publishing Android updates, nothing else |
| 2 | Terminal theme: colours and monospace type on the shared layout |
| 3 | Dependencies approved. `jni` turned out not to be needed: Tauri's own Android plugin bridge does it |

If the key stays lost: ship V2 under a new app ID, installed beside the old app. v1.0.0's export probably fails on Android, but Save copies writes to the old app's own folder, reachable over USB. Users must copy those files out **before** uninstalling. Test this route before telling anyone.

### Changed while building
- **Linux streams video too.** Section 3.7 said no loopback server; the test in `research/v2-rewrite-findings.md` (S4) showed the reason was wrong for `preload="metadata"`.
- Auto-lock runs in Rust, not the page, so it works when the window is frozen or the computer sleeps.
- A damaged or cut-short container opens, names what is damaged, and lets the rest be saved. v1 refused the whole container.
- No tray on Linux: the library aborts the app when the desktop has none.

### Made here; say so to change
- Keep the Standard protection level. It already exceeds OWASP's minimums, and a stronger one slows every unlock.
- Version 2.0.0. No password-strength library; keep the simple meter.
- Leave PR #32 unmerged. It only adds a generated file. Stop tracking `src-tauri/gen/schemas/`.
- Lock on sleep or screen lock: Android in V2. Desktop later; it needs separate code for each system.
- React stays at 18.

## 9. Known gaps V2 will not close
- Names, tags, hints and dates are readable without a password, in the database and in `.ctnr` files.
- Someone who can replace files can put back an older version of a container unnoticed.
- Windows on ARM encrypts in software.
- Operating-system swap may hold decrypted data.

## 10. Working rules
- One worktree and branch per phase. Never commit to `main`.
- Failing test first, shown. Full Rust and TypeScript suites, clippy and `tsc` before any done claim.
- Anything visible is run on the real app; Android claims need the phone.
- Update this file's status and the parity evidence at the end of each phase.

> **SUPERSEDED 2026-12-28 by [v2-rewrite-plan.md](v2-rewrite-plan.md).** Background only. Known errors: several line numbers are wrong; the write design copies every container twice; the Windows, Linux and macOS background claims are too strong.

# Cryptainer App V2 — Complete Port Plan

> **Status:** Ready for owner review before implementation begins. Do NOT start writing application code until the owner approves the decisions in Section 9.  
> **Base commit audited:** `4ea6238` (`origin/main`).  
> **Companion documents:** [app-v2-audit.md](../research/app-v2-audit.md) · [app-v2-product-and-ux.md](../research/app-v2-product-and-ux.md) · [prototype](file:///home/vixyz/orca/workspaces/Cryptainer/cryptainer-app-v2/docs/agent-context/prototypes/app-v2/index.html)  
> **Naming convention:** "app V1" / "app V2" / "app V3" = application generations; "format v1" / "format v2" / "format v3" = on-disk container formats.

---

## 1. Strategic Decision: Hybrid Evolution + Clean Frontend Rebuild, Split into App V2 and App V3

### Verdict
- **Backend (`src-tauri`):** **Targeted architectural refactor** — keep Tauri 2, Rust, SQLite (`sqlx`), `aes-gcm`, `argon2`, and full format v1/v2 compatibility, while extracting a pure Tauri-free `cryptainer-core` module/crate, replacing 2×-RAM blob assembly with disk-backed streaming, moving all crypto/I/O to `spawn_blocking`, replacing JSON binary IPC with `tauri::ipc::Response` + custom `vault://` range-streaming, and fixing all security/correctness defects.
- **Frontend (`src/`):** **Clean rebuild** inside the existing Vite + React 18 + TypeScript + Zustand setup — replacing the fragmented 3-theme CSS, dead Settings wiring, broken MIME table, modal accessibility gaps, and duplicated state with a cohesive 2-theme design system, split-pane container workspace, Command Palette (`⌘K`), and accessible primitives.
- **Release split:** Ship **App V2** on format v2 (zero migration risk, immediate security + performance + UX transformation across all desktop & Android platforms). Defer **Format v3** (AEAD-chained STREAM + AAD + encrypted SQLite index + hardware keys + optional local-only AI search) to **App V3**.

### Why Not a Ground-Up Rewrite (New Framework or Format v3 Now)?
1. Tauri 2 + Rust + React/TS + SQLite is already the right stack for a small-binary, memory-safe, desktop+mobile offline vault. Switching to Flutter, Electron, or native-per-OS would throw away proven crypto bindings and double maintenance cost.
2. Changing the on-disk format simultaneously with rewriting the backend and UI compounds data-loss risk. Format v2 already supports per-file encryption, 2 MB chunks, lazy decryption, and verbatim-copy edits; its real bottlenecks in app V1 are **implementation bugs** (2× RAM buffering, JSON `number[]` IPC, blocking Tokio executor), not format v2 itself.

### Why Not Pure Incremental Patching?
1. `commands.rs` (1,379 lines) intertwines Tauri `AppHandle` calls with crypto and file I/O, which is why the streaming unlock, import, export, and download paths have **zero direct tests** today (existing integration tests only simulate the logic).
2. On the frontend, 3 diverging themes (`prism`, `cipher`, `terminal`), a separate `TerminalShell` component tree, broken WCAG contrast in every theme, missing tag creation, broken Settings persistence, and non-accessible `Modal` cannot be cleanly patched without leaving behind brittle CSS overrides.

### Rejected Alternatives

| Option Rejected | Why Rejected |
|---|---|
| **Electron rewrite** | 100+ MB bundle bloat, Node/Chromium memory overhead, no Android/iOS support. |
| **Flutter / Native-per-OS rewrite** | Throws away existing Tauri 2 desktop+Android foundation and doubles team surface area for no user benefit. |
| **Format v3 in App V2** | Forces dual-writer complexity and migration risk while fixing app V1's critical security/UX bugs; format v2 with disk-backed streaming solves the memory/UX ceilings today. |
| **FUSE / WinFsp virtual drive mounting** | Requires kernel drivers/admin installs on Windows/macOS, impossible on stock Android/iOS, and exposes mounted plaintext to OS/AI indexers (Recall, Spotlight). |
| **Keep a separate `TerminalShell` component tree** (superseded 2026-12-28: the Terminal theme itself stays, on the shared layout; see P25) | Doubles UI surface area, ships fake `"online / connected"` chrome that contradicts offline positioning, and creates perpetual feature drift (e.g. Activity Log / Settings mismatch). Replaced by unified 2-theme shell + `⌘K` Command Palette + Compact Table density toggle. |
| **Bundle local LLM / AI chat in App V2** | Inflates app from ~15 MB to 500 MB–4 GB, breaks Android memory limits, and distracts from core security/UX reliability. Deferred to App V3 as opt-in local plugin. |

---

## 2. Target Architecture (App V2)

```
┌─────────────────────────────────────────────────────────────────────────┐
│  React 18 + TypeScript Frontend (Clean Rebuild, 100% Offline CSP)       │
│  ┌─────────────┐ ┌──────────────┐ ┌───────────────┐ ┌────────────────┐ │
│  │ Vault Views │ │ Container    │ │ Accessible UI │ │ Command        │ │
│  │ Cards/Table │ │ Workspace    │ │ Primitives    │ │ Palette (⌘K)   │ │
│  │ Search/Tags │ │ SplitPreview │ │ FocusTrap     │ │ Keyboard Nav   │ │
│  └──────┬──────┘ └──────┬───────┘ └───────────────┘ └────────────────┘ │
│         │               │                                               │
│  ┌──────┴───────────────┴────────────────────────────────────────────┐ │
│  │ Zustand Stores: vaultStore · sessionStore · settingsStore · ui    │ │
│  └──────────────────────────┬────────────────────────────────────────┘ │
└─────────────────────────────┼───────────────────────────────────────────┘
                              │
        ┌─────────────────────┼─────────────────────┐
        ▼                     ▼                     ▼
  JSON IPC Commands    Binary IPC Response    Custom Protocol `vault://`
  (metadata, actions)  (`tauri::ipc::Response` (HTTP 206 Range streaming
   + Tauri Channels     for <25MB previews)     for Video / Audio / PDF)
        │                     │                     │
┌───────┴─────────────────────┴─────────────────────┴─────────────────────┐
│  Thin Tauri Adapter Layer (`src-tauri/src/commands.rs`, `protocol.rs`)  │
│  • Input validation + `tokio::task::spawn_blocking` for all CPU/I/O     │
│  • Android SAF `content://` URI adapter (`tauri-plugin-fs` reader)      │
│  • Window Shield (`set_content_protected`) + OS lifecycle lock hooks    │
└─────────────────────────────┬───────────────────────────────────────────┘
                              │
┌─────────────────────────────┴───────────────────────────────────────────┐
│  Pure Rust Core (`src-tauri/src/core/` — zero `tauri::AppHandle` deps)  │
│  • `crypto.rs`   AES-256-GCM, Argon2id, constant-time eq (`subtle`),    │
│                  streaming SHA-256, KDF bounds validation               │
│  • `format.rs`   Format v1 reader + v1→v2 migrator; Format v2 reader &  │
│                  disk-backed constant-RAM streaming writer              │
│  • `session.rs`  `SessionStoreV2` (`Zeroizing<Vec<u8>>` LRU cache with  │
│                  real `get()`, byte+entry bounds, cache invalidation)   │
│  • `export.rs`   Streaming `.ctnr` reader/writer with atomic tmp+rename │
│  • `download.rs` Strict filename sanitization + safe collision resolver │
│  • `storage.rs`  SQLite (`sqlx`) with checked conversions & migrations  │
│  • `progress.rs` Pure `ProgressSink` trait (Channel in prod, mock test) │
└─────────────────────────────┬───────────────────────────────────────────┘
                              ▼
             SQLite (`cryptainer.db`) + `.enc` blobs + `.ctnr` exports
```

### Key Architectural Upgrades
1. **Pure, Testable Core (`src-tauri/src/core/`):** Every operation—`create_container`, `unlock_container`, `get_file_data`, `save_edits`, `export_container`, `import_container`, `download_files`, `v1_to_v2_migrate`—accepts a `ProgressSink` trait + `Path`/`Read` sources and a `SqlitePool`, with **zero** `tauri::AppHandle` dependency. Integration tests run directly against the real functions instead of copy-pasted simulations.
2. **Constant-Memory Disk-Backed Format v2 Writer (~8 MB peak RAM):**
   - Step 1: Stream each input file in `2 MB` chunks into `<blobs_dir>/.<uuid>.payload.tmp`, sealing each chunk with AES-256-GCM (fresh random 12-byte nonce) and collecting only lightweight `FileMetadata` + `Vec<ChunkMetadata>` + `encrypted_len` in RAM.
   - Step 2: Run `compute_v2_layout_from_lengths(&key, &mut files_meta, &encrypted_lens)` (no ciphertext buffers in RAM!).
   - Step 3: Stream-write `<blobs_dir>/.<uuid>.enc.tmp`: write `salt(16) || meta_len(4) || meta_nonce(12) || enc_meta` through a streaming `Sha256` writer, then copy `<uuid>.payload.tmp` through the same `Sha256` writer in 64 KB chunks.
   - Step 4: `flush()` + `sync_all()`, drop file handles (mandatory for Windows!), remove `.payload.tmp`, atomically `rename(.enc.tmp → <uuid>.enc)`.
   - Same pattern for `save_edits_v2`: retained files copy chunk-by-chunk from the old `.enc` into `.payload.tmp`, then **close the old `.enc` file handle BEFORE renaming `.enc.tmp` over it** (fixing the Windows sharing violation!).
3. **Zero-Bloat Binary Previews & Video Streaming:**
   - Replace `invoke<number[]>('get_file_data')` with `tauri::ipc::Response` returning raw `Vec<u8>` (arrives in JS as `ArrayBuffer` — eliminates ~10× JSON expansion and UI freezes).
   - Register a custom asynchronous URI scheme protocol `vault://localhost/<container_id>/<file_id>` scoped with a per-session random bearer token in header/query (preventing cross-context guessing) that serves HTTP `206 Partial Content` byte ranges by decrypting **only the 2 MB chunk(s) intersecting the requested byte range**! A 1 GB MP4 streams and seeks instantly with ~4 MB RAM and zero plaintext on disk.
4. **Non-Blocking Tokio Executor + Tauri Channels:**
   - Wrap all Argon2id, encryption, decryption, and disk I/O calls in `tokio::task::spawn_blocking`.
   - Replace global `"cryptainer://progress"` event listeners (which race with `invoke()` registration) with per-invocation Tauri v2 `Channel<ProgressEvent>` passed into each command—zero race condition, cleanly supports concurrent operations, and adds cancellation via `AtomicBool` token.
5. **Android SAF (`content://`) Compatibility:**
   - Remove `MANAGE_EXTERNAL_STORAGE`, `READ_EXTERNAL_STORAGE`, `WRITE_EXTERNAL_STORAGE`, and `requestLegacyExternalStorage="true"` from `AndroidManifest.xml`.
   - On Android, open picker URIs (`content://...`) via `tauri-plugin-fs` (`app.fs().open(FilePath::from(uri), ...)`) or `tauri-plugin-android-fs`, passing a `Box<dyn Read + Send>` into the core chunked encryptor/importer so Android never calls `std::fs::File::open("content://...")`.
   - Set `android:allowBackup="false"` and `FLAG_SECURE` on `MainActivity`.
6. **Strict Offline CSP & System Fonts:**
   - Remove `@import url('https://fonts.googleapis.com/...')` from CSS.
   - Lock `tauri.conf.json` CSP to:
     `"default-src 'self'; img-src 'self' data: blob: vault:; media-src 'self' blob: vault:; frame-src 'self' blob: vault:; style-src 'self' 'unsafe-inline'; font-src 'self'; connect-src 'none'"`.
   - Bundle WOFF2 font subsets locally in `src/assets/fonts/` (or use system stack if bundle budget is tight — see Owner Decision #3).

---

## 3. Threat Model (App V2)

### Assets Protected
- File contents, file names, MIME types, sizes, and chunk structure inside `.enc` blobs and exported `.ctnr` files.
- Derived 256-bit AES keys held in memory during unlocked sessions.
- Decrypted file bytes in the bounded LRU preview cache and WebView.

### Threats Mitigated in App V2
| Threat | Mitigation in App V2 |
|---|---|
| **Offline brute-force on stolen `.enc` / `.ctnr`** | Argon2id (`v0x13`) with 16-byte `OsRng` salt; default Standard preset upgraded to **64 MiB, t=3, p=1** (RFC 9106 memory-constrained profile, [RFC 9106 §4](https://datatracker.ietf.org/doc/html/rfc9106)); Fast/High/Paranoid presets retained. |
| **Ciphertext tampering / bit-flipping** | AES-256-GCM 128-bit auth tag per metadata section and per file/chunk ([NIST SP 800-38D](https://csrc.nist.gov/pubs/sp/800/38/d/final)) + streaming blob SHA-256 verification on unlock and import. |
| **Path traversal via hostile shared `.ctnr`** | Strict filename sanitization in `download_files`: extract `file_name()` only, strip `..`, `/`, `\`, NUL, control chars, Windows reserved names (`CON`, `PRN`, `AUX`, `NUL`, `COM1-9`, `LPT1-9`), and assert canonical parent == canonical `dest_dir` before writing. |
| **DoS / OOM via crafted `.ctnr` or blob** | Validate KDF bounds on import & unlock (`memory_kb <= 512_000` configurable cap, `iterations <= 20`, `parallelism <= 8`), cap header/metadata at 50 MB, bounds-check all lengths against file size BEFORE allocating, and replace all `as usize`/`as u32` casts on untrusted inputs with `try_into()` + `checked_add()`. |
| **OS AI screen-scrapers (Recall) & app-switcher leaks** | Enable `window.set_content_protected(true)` on Windows (`WDA_EXCLUDEFROMCAPTURE`) & macOS (`NSWindowSharingNone`), `FLAG_SECURE` on Android, plus auto-lock on idle, OS sleep, and app backgrounding. (User-togglable in Settings with clear warning.) |
| **Cloud phone backup leakage** | `android:allowBackup="false"` prevents Android Auto Backup from uploading `cryptainer.db` or `.enc` blobs to Google Drive. |
| **Network/telemetry leakage** | Strict CSP (`connect-src 'none'`), zero external font/CDN URLs, unused `tauri-plugin-shell` removed. |
| **Residual plaintext in RAM after lock/eviction** | Replace hand-rolled `Vec::fill(0)` with `zeroize::Zeroizing<Vec<u8>>` everywhere (keys, passwords, cached files, decrypted buffers); evict removed files from LRU cache on edit; constant-time key comparison via `subtle::ConstantTimeEq`. |

### Explicitly Out-of-Scope / Residual Risks (Documented Honestly to Users)
1. **Plaintext local metadata in App V2:** Container names, tags, password hints, creation dates, file counts, total sizes, and local audit log actions remain unencrypted in SQLite (and `.ctnr` headers) so the vault list renders without a master password. Audit log will **stop storing full host filesystem paths (`src_path`/`dest_path`)** in App V2 to reduce metadata leakage. Full encrypted SQLite index is planned for **App V3**.
2. **No GCM AAD in format v2:** Format v2 does not pass header/file_id/chunk_index as AAD. Maintaining format v2 byte compatibility means AAD binding and STREAM chunk chaining are introduced in **format v3 (App V3)**. (Within format v2, metadata GCM tag authenticates the ordered list of per-chunk random nonces, preventing chunk reorder/drop without breaking metadata auth.)
3. **Compromised host OS / active keylogger / root memory dump while unlocked:** Application-level encryption cannot defeat root malware on an unlocked machine.
4. **`mlock`:** Not guaranteed cross-platform (especially Android / unprivileged Linux `RLIMIT_MEMLOCK`). Documented honestly instead of claimed.
5. **96-bit random GCM nonce ceiling:** Per [NIST SP 800-38D §8.3](https://csrc.nist.gov/pubs/sp/800/38/d/final), a single key must stay well below $2^{32}$ random-nonce encryptions. App V2 rotates the container salt+key if a container ever exceeds a conservative chunk-edit threshold (or on password change), and documents this limit.

---

## 4. Format Compatibility & Migration Strategy

### Hard Guarantee
Every container created by any prior version of Cryptainer MUST remain readable in App V2—zero silent data loss, zero mandatory destructive migrations.

| Container Type | Read in App V2? | Write / Migration Behavior in App V2 |
|---|---|---|
| **Format v1 (legacy single-blob, local or `.ctnr`)** | **Yes** | Transactional v1→v2 migration on unlock: write new v2 blob to `.enc.tmp` + `sync_all()`, start SQLite transaction updating `format_version=2` + `blob_sha256` + `file_count` + `total_size`, rename `.enc.tmp` over `.enc`, commit DB, and **reuse the already-derived v2 key** (fixes app V1's triple Argon2id run and non-transactional partial migration!). Optionally keep `.enc.v1.bak` until first clean lock or let user confirm. |
| **Format v2 — whole-file legacy (`chunks: None`, including buggy two-pass wrong-offset blobs)** | **Yes** | Read-side offset recovery via `checked_file_encrypted_len` preserved verbatim and covered by golden fixture tests. |
| **Format v2 — chunked (`chunks: Some`, `sha256: ""` or populated)** | **Yes** | Read via `decrypt_file` and range-streaming `decrypt_file_range`. New writes continue producing format v2 with `chunks: Some` and `ENCRYPT_CHUNK_SIZE = 2 MiB`. |
| **Format v2 — `.ctnr` export/import** | **Yes** | Identical magic `CNTR\0\x01`, u32 LE header length, JSON header, raw blob body. Verified with round-trip golden fixtures from app V1 (`4ea6238`). |

### Per-File `sha256` Policy Decision (Resolving Lead #4)
In app V1 (`4ea6238`), PR #43 stopped computing per-file `sha256` (writing `""`) because AES-256-GCM already authenticates every chunk/section, yet `docs/CRYPTO.md` and `vault.rs` doc comments still claimed per-file SHA-256 verification.
- **Plan for App V2:** Keep `FileMetadata.sha256` as `""` for new files (avoiding redundant hashing CPU pass; AES-GCM 128-bit tags + encrypted chunk manifest already prove integrity), **update all docs and comments** to state the truth, and when reading legacy files with a non-empty `sha256`, optionally verify it on full-file read (or log mismatch as `IntegrityFailure`).

---

## 5. App V2 Design System: Native

**Owner decision, 2026-12-28: "Let's go with native."** Chosen over Drop and Library after trying all three in `../prototypes/directions/index.html`. Reference: `#native/android`, `#native/linux`, `#native/windows`, `#native/mac`. This replaces the emerald/stone themes, bundled fonts and card grid proposed earlier in this plan.

### Principle
One React codebase and one set of behaviours. Layout, control shapes, dialogs, wording and background surfaces follow the platform. Components stay shared; a `data-platform` attribute on the root selects tokens, and only the shell, dialog and progress surfaces get platform-specific layouts.

| | Android | Linux | Windows | macOS |
|---|---|---|---|---|
| Structure | Single list, search, New button | Sidebar and header bar | Sidebar and title bar | Sidebar and toolbar |
| Dialog | Bottom sheet | Actions in the dialog header | Centred, two equal buttons | Sheet from the top of the window |
| Running in background | Ongoing notification | Notification | Taskbar progress and notification | Menu bar item and notification |
| Font | Roboto | Adwaita Sans, Cantarell | Segoe UI Variable | System font |
| Accent, light | `#4a5a92` | `#1c71d8` | `#005fb8` | `#0060df` |

Full light and dark tokens: the "Platform tokens" CSS block in the prototype.

### Rules
- Installed system fonts only. No font files and no network requests.
- Prototype accents are fallbacks. Reading the user's real system accent or Android dynamic colour is optional and needs a feasibility check first.
- Follow the system light/dark setting, with a manual override.
- No emoji icons. Visible keyboard focus. Focus trapping, Escape and focus restoration in dialogs. Reduced motion respected. Touch targets at least 44px. Text contrast at least 4.5:1, measured during M5.
- Show a security setting only with its true status. Screen capture blocking is reported as unavailable on Linux.
- The prototype is a design reference, not code to copy. The parity table in Section 6 lists what it does not cover; design those in the same language before building them.
- Library's pixel tiles are not part of the chosen design.

---

## 6. Screen-by-Screen UX Specification

> Section 5 (Native) wins on layout. Where this section says cards, a bottom tab bar, a stats strip or a two-step create overlay, use the Native layout and the three-step create flow. The behaviour and error-state requirements below still apply.

1. **First-Run / Empty Vault:** Instant launch (no artificial 1.8s splash). Clear value framing ("Sealed on your device. Invisible to clouds and AI scrapers."), primary actions (**Create First Container**, **Import `.ctnr`**), and a compact 3-point offline trust strip (`AES-256-GCM + Argon2id`, `Zero Network Requests`, `Screen Shield Ready`).
2. **Vault Home (Desktop & Mobile):**
   - Left rail (desktop) / bottom 4-tab bar (mobile: `Vault`, `+ New`, `Activity`, `Settings`).
   - Top command bar: Search input (`/` shortcut), `⌘K` Command Palette trigger, View toggle (**Cards** / **Compact Table**), Sort dropdown, and primary `+ New Container` button.
   - Compact inline summary strip (Vault count, Total files, Encrypted size, Active unlocked sessions with one-click **Lock All** button) — replaces bulky 4-card stats header so containers appear immediately above the fold.
   - Horizontal scrollable tag filter chips.
   - Container cards/rows: Name, Lock status pill (`Locked` / `Unlocked`), file count, total size, modified date, tags, short SHA-256 fingerprint, and always-accessible action menu (Export, Delete — visible on touch/tablet without hover!).
   - Explicit **Loading** (skeleton cards), **Empty Search** ("Clear filters"), and **Error** (actionable inline banner + retry) states.
3. **Create Container Flow (3 steps: files, protection, progress; state preserved on Back):**
   - Step 1 (Files & Identity): Container name (1–256 chars, duplicate check), **Tags input** (chip builder with autocomplete from existing tags — fixing the missing-tags bug!), native **Add Files** button + desktop drag-and-drop (`onDragDropEvent`), file list with accurate Rust-verified sizes and individual remove buttons.
   - Step 2 (Security & Seal): 4 Argon2id presets with honest device-calibrated unlock time estimates (default pulled from `settingsStore.defaultPreset`!), Password + Confirm (8-char minimum enforced in UI matching Rust!), entropy-based strength meter (`@zxcvbn-ts/core`), optional plaintext hint (with explicit note: *"Stored unencrypted so you can read it before unlocking"*), **Create & Seal** button.
   - Live byte-weighted progress overlay powered by Tauri `Channel` with throughput (MB/s), current file, and **Cancel** button.
4. **Unlock View:**
   - Container name, file count, size, algorithm/KDF badge, optional hint callout, integrity status indicator.
   - Password input (auto-focused, show/hide toggle, Enter to unlock) — **NO password strength meter on unlock**.
   - Clear error differentiation: wrong password vs corrupted/tampered blob (`IntegrityFailure`) vs missing blob file.
5. **Unlocked Container Workspace (Browse + Split Preview):**
   - Header: Container name, `Unlocked` badge with auto-lock countdown, actions: **Edit**, **Download**, **Export `.ctnr`**, **Lock**.
   - Left pane (or full screen on mobile): Searchable/filterable file list with accurate MIME icons, file sizes, and multi-select checkboxes for quick download.
   - Right pane (desktop) / full preview sheet (mobile): Live preview router supporting:
     - **Images** (zoom/pan, EXIF-safe)
     - **Video & Audio** (instant range-streamed playback via `vault://` protocol — zero OOM, seekable)
     - **PDF** (sandboxed / embedded viewer with fallback notice on Android WebView)
     - **Code & Text** (45+ extensions mapped in `pathinfo.ts`, theme-matched Prism light/dark themes, copy button with optional auto-clear warning)
     - **Binary** (paged Hex + ASCII inspector)
     - **Loading & Error states** per file.
6. **Edit Mode:**
   - Clear diff summary: `+N added`, `-M removed`, `K retained (fast verbatim copy)`.
   - Re-confirm password to save (with instant feedback on wrong password).
   - After save, updates workspace state directly from the returned `ContainerMeta` + updated file list — **no redundant `unlockContainer` round-trip**.
7. **Download & Export / Import Flows:**
   - **Download:** Select files (or pre-populated from multi-select), pick folder (desktop) or Downloads/SAF folder (Android), live byte progress, and an explicit per-file results table distinguishing succeeded vs failed files — **never shows a green success banner for 0 files**.
   - **Export `.ctnr`:** Native save dialog, atomic streaming export with real byte progress, never leaves partial files on failure.
   - **Import `.ctnr`:** Multi-file import with inline SHA-256 verification, KDF bounds check, and clear per-file summary toast/sheet.
8. **Settings & Activity Log:**
   - **Settings (reactive Zustand store persisted to localStorage / Tauri store):** Theme (Light / Dark / System), Density (Comfortable / Compact Table), Default KDF Preset, Auto-Lock Timeout (1m / 5m / 15m / Never + Lock on Sleep/Background toggle), Screen Shield toggle (`set_content_protected` / `FLAG_SECURE`, default ON), Clipboard clear timeout, About (correct version synced from `Cargo.toml`/`package.json`!).
   - **Activity Log (reachable on both desktop rail and mobile bottom bar):** Filterable chronological feed of vault events (create, unlock, lock, edit, export, import, download, delete) with **sanitized details** (no raw host filesystem paths persisted) and a "Clear Log" confirmation action.

### Feature Parity (owner requirement, 2026-12-28)

**V2 ships only when every row works on desktop and Android.** Nothing on this list is dropped, merged away or postponed without the owner's explicit approval. Inventory taken from the code on `main` at 4ea6238, not from the README. "In prototype" shows what still needs a Native design before it is built.

| ID | Area | Feature today | In prototype | Milestone |
|---|---|---|---|---|
| P1 | Home | Container list with name, file count, size, created date, tags, algorithm, short SHA-256 | Partly | M6 |
| P2 | Home | Search by name and by tag, with a clear button | Name only | M6 |
| P3 | Home | Filter by tag, clear filter | No | M6 |
| P4 | Home | Sort by date, name, size, file count | No | M6 |
| P5 | Home | Totals: containers, files, size, algorithm | No | M6 |
| P6 | Home | Loading, empty vault, and no-results states | No-results only | M6 |
| P7 | Home | Export and Delete on each container; Delete asks for confirmation | No | M6 |
| P8 | Home | Import, including several `.ctnr` files at once, with a success/failure count | No | M6 |
| P9 | Home | Open a container by keyboard (Enter, Space) | Yes | M6 |
| P10 | Create | Name, native multi-file picker, remove a file, count and total size, skip duplicate paths | Partly | M6 |
| P11 | Create | Four protection levels: Fast, Standard, High, Paranoid, with today's parameters visible | Three levels only | M6 |
| P12 | Create | Password, confirm password, show/hide, strength indicator | Password only | M6 |
| P13 | Create | Optional password hint | No | M6 |
| P14 | Unlock | Hint shown, show/hide password, Enter to unlock, error shown in place | Partly | M7 |
| P15 | Open | File list with type icon and size; Lock button; locks when closed | Partly | M7 |
| P16 | Preview | Image, video, audio, PDF | Artwork only | M7 |
| P17 | Preview | Text, and highlighted code with line numbers | No | M7 |
| P18 | Preview | Hex view for other files: offset, hex, ASCII, first 4 KB, count of remaining bytes | No | M7 |
| P19 | Edit | Mark files for removal and undo, add files, confirm with password, re-encrypt | No | M7 |
| P20 | Save copies | Select some or all files, choose a folder on desktop, Downloads on Android | Button only | M7 |
| P21 | Save copies | Result with written count, destination, and an error for each failed file | No | M7 |
| P22 | Activity | Latest 200 events: create, unlock, lock, edit, delete, export, import, download, with time and details | No | M6 |
| P23 | Settings | Default protection level | No | M6 |
| P24 | Settings | Auto-lock after 1, 5 or 15 minutes, or never | Shown, not editable | M6 |
| P25 | Settings | Theme: Light, Dark, Terminal | Light and Dark only | M5 |
| P26 | Settings | About: version, author link, contact | No | M6 |
| P27 | App | Byte progress for create, unlock, edit, preview, save copies, import, export | Create only | M4 to M7 |
| P28 | App | Dismissible error messages | No | M5 |
| P29 | App | Phone, tablet and desktop layouts | Yes | M5 |
| P30 | Data | Existing vaults open unchanged; v1 containers migrate on unlock | Not a UI item | M0, M2 |
| P31 | Data | `.ctnr` files from v1.0.0 import, and files move between platforms | Not a UI item | M0, M2 |
| P32 | Data | Existing settings and theme choice carry over | Not a UI item | M5 |

**Present in the app or README but not working today. Finish these rather than copy the gap:**
- Tags can be shown and filtered, but no screen lets you add them. The backend accepts tags.
- The default protection level is saved, but Create always starts on Standard.
- Code highlighting exists, but most code files (`.rs`, `.ts`, `.py`) are not recognised by `src/utils/pathinfo.ts` and open as hex. `.ogg` audio has the same problem.
- Android has no way to open Activity: the bottom bar leaves it out.
- The README advertises drag-and-drop. No component implements it.

**Intentional behaviour changes:** minimum password length in the UI goes from 4 to 8 to match the backend; the strength indicator leaves the Unlock screen, where it hints at the password's length; the startup splash goes.

**Acceptance:** each row has an automated test or a recorded manual check on Linux and a physical Android phone. The V2 pull request includes this table with evidence for each ID.

### Long-Running Jobs (owner requirement, 2026-12-28)

Owner report: locking 10 files on the installed Android v1.0.0 took so long that they could not tell whether the app was running or had crashed. This applies to create, edit, import, export and save copies.

- **Estimate before starting.** The protection step shows the estimated time, and it updates when files or protection level change. Base it on throughput measured on this device plus the measured password-derivation time. With no measurement yet, say so; never show an invented number.
- **Step 3 is progress.** Show time left, current file, files done, bytes done, and the real stage: preparing the password, locking, checking and saving. Final assembly and the disk write need progress too; `main` reports none for them today.
- **Runs in the background.** The Rust side owns the job, so closing a screen never cancels it. Progress is readable again when the UI returns.
  - Android: `dataSync` foreground service with an ongoing progress notification. Needs `FOREGROUND_SERVICE`, `FOREGROUND_SERVICE_DATA_SYNC` and `POST_NOTIFICATIONS`. If notifications are denied, the job still runs and the app says progress is only visible inside it. On Android 15+ the limit is 6 hours in 24; handle `onTimeout` by stopping cleanly.
  - Desktop: the window can close while the job continues. macOS menu bar, Windows taskbar progress, Linux notification. Tray support varies on Linux, so do not depend on it.
- **Stop is safe.** It removes partial output and leaves the original files unchanged.
- **Finish and failure are both announced.** Failure names what went wrong and what to do next.
- **Reject bad input first.** The 8-character minimum is checked in the UI before any file is read. The UI currently accepts 4 while the backend requires 8.
- **Auto-lock must not kill a running job.** Decide how long key material stays in memory while a job runs.

Acceptance: a 1 GB, 10-file job on a physical Android phone completes with the screen off and the app in the background; time left stays plausible throughout; Stop leaves no partial container; a denied notification permission is handled.

Android sources: developer.android.com `/develop/background-work/services/fgs/service-types`, `/develop/background-work/services/fgs/timeout`, `/develop/ui/views/notifications/notification-permission`.

Interactive reference: `../prototypes/directions/index.html`. Native is the approved direction (Section 5). Its timing is simulated. The earlier `app-v2` and `app-v2-yard` prototypes are not the approved look.

---

## 7. Implementation Milestones (Small, Ordered, Independently Shippable)

Every milestone MUST follow TDD: **write failing test first → verify it fails for the right reason → implement minimal fix → verify full Rust + TS suites green**.

### Milestone 0 — Safety Net, CI & Golden Compatibility Fixtures
- **Goal:** Establish CI and lock down format v1 + format v2 backward compatibility before refactoring a single line of production code.
- **Files touched:**
  - `.github/workflows/ci.yml` (new: Linux + macOS + Windows `cargo test`, `cargo clippy -- -D warnings`, `tsc --noEmit`, `vitest run`)
  - `src-tauri/tests/fixtures/` (new: checked-in synthetic format v1 `.enc`, format v2 whole-file `.enc`, format v2 wrong-offset `.enc`, format v2 chunked `.enc`, and `.ctnr` files generated by `4ea6238` with known test password `"correct-horse-battery-staple"`)
  - `src-tauri/tests/compat_fixtures.rs` (new)
  - `src-tauri/Cargo.toml` & `package.json` (remove dead deps `secrecy`, `anyhow`, `react-dropzone`, `tauri-plugin-shell`; sync version to `2.0.0-alpha.1` or per Owner Decision #1)
  - `src-tauri/src/lib.rs` & `src-tauri/capabilities/default.json` (remove unused `tauri-plugin-shell` plugin & permission)
- **Tests to write first:** Golden fixture tests decoding every v1/v2 `.enc` and `.ctnr` fixture and asserting exact plaintext bytes.
- **Acceptance checks:** CI passes on Linux, Windows, macOS; `cargo clippy --all-targets -- -D warnings` clean; all existing + new golden tests green.
- **Risks:** Ensuring Windows/macOS Tauri system deps install cleanly in GitHub Actions runners (use `tauri-apps/tauri-action` conventions).

### Milestone 1 — Critical Security & Correctness Fixes (P0 Hardening)
- **Goal:** Eliminate all confirmed P0/P1 security & data-integrity vulnerabilities in the existing backend before structural refactoring.
- **Files touched:**
  - `src-tauri/src/commands.rs`, `src-tauri/src/vault.rs`, `src-tauri/src/session.rs`, `src-tauri/src/export.rs`, `src-tauri/src/crypto.rs`, `src-tauri/src/storage.rs`
  - `src-tauri/Cargo.toml` (add `subtle = "2"` for constant-time comparison)
  - `src-tauri/tauri.conf.json` (strict offline CSP, remove Google Fonts origins)
- **Changes:**
  1. Sanitize `fname` in `download_files` / `resolve_collision_path` (strip dir components, reject `..`, control chars, Windows reserved names, verify canonical parent).
  2. Fix `download_files` to return explicit per-file errors when container is locked or `file_id` is missing (never silent `Ok(vec![])`).
  3. Replace `as usize`/`as u32` casts on file/wire/DB sizes with `try_into()` + `checked_add()` (`file_encrypted_len`, `decrypt_file`, `get_file_data_v2`, `save_edits_v2`, `export::deserialize`, `storage.rs`).
  4. Drop `blob_file` before `atomic_write_blob` in `save_edits_v2` (fixes Windows rename failure) + add `sync_all()` + unique temp filename.
  5. Make `export_container` atomic (write to `<dest>.tmp` via `create_new`, `sync_all`, rename; clean up `.tmp` on any error; check destination via `create_new` / no TOCTOU).
  6. Fix `CachedFile` to wrap `Zeroizing<Vec<u8>>` (no LLVM-elidable `fill(0)`), fix `cache_get` (`peek`→`get`), fix LRU entry cap accounting + >50 MB single-file handling, evict removed files from cache on `save_edits_v2`.
  7. Constant-time key verification via `subtle::ConstantTimeEq`; wrap `save_edits_v2` password & extracted keys in `Zeroizing`; validate KDF bounds & `format_version` in `import_container`; stop logging raw `src_path`/`dest_path` in `audit_log`; fix `create_container` `total_size` to use actual `cumulative_bytes`.
- **Tests to write first:**
  - Path traversal tests (`../escape`, `/etc/passwd`, `a\b`, `CON.txt`, `foo/../../bar`) -> all land safely inside `dest_dir` or return error.
  - `download_files` on locked container and unknown `file_id` -> returns `DownloadResult` with non-empty `error` for every requested ID.
  - Overflow tests on `file_encrypted_len` (`u64::MAX`, multi-chunk sum overflow) -> returns `Err(IntegrityFailure)` without panic/wrap.
  - Failed `export_container` (missing blob) -> leaves zero files at `dest_path`.
  - LRU cache test proving access updates recency (`get` vs `peek`) and removed files are purged after edit.
  - Malicious `.ctnr` with `memory_kb: 4_000_000` or `format_version: 99` -> rejected on import.
- **Acceptance checks:** All new security tests + M0 golden tests green on Linux + Windows CI.
- **Risks:** Changing `download_files` behavior requires updating frontend `DownloadView` (done in M5, or keep compatible response shape — `DownloadResult` struct already has `error: Option<String>` so no breaking IPC change!).

### Milestone 2 — Extract `cryptainer-core` & Constant-RAM Streaming Engine
- **Goal:** Decouple all business/crypto/storage logic from Tauri `AppHandle`, eliminate 2×-RAM buffering, move all blocking work off Tokio async workers, and add real direct integration tests for every backend path.
- **Files touched:**
  - `src-tauri/src/core/{mod.rs, crypto.rs, format.rs, session.rs, export.rs, download.rs, storage.rs, progress.rs}` (new clean core module boundary)
  - `src-tauri/src/commands.rs` (slimmed to thin Tauri adapter using `spawn_blocking` + `tauri::ipc::Channel<ProgressEvent>`)
  - `src-tauri/tests/core_integration.rs` (new: direct end-to-end tests of `create`, `unlock`, `stream_verify_header`, `v1_to_v2_migrate`, `save_edits`, `export`, `import`, `download`, `delete`)
- **Changes:**
  1. Disk-backed streaming writer for `create_container` and `save_edits_v2` (`.payload.tmp` → `compute_v2_layout_from_lengths` → streaming SHA-256 `.enc.tmp` → `sync_all` → rename). Peak RAM < 10 MB even for multi-GB containers.
  2. Transactional v1→v2 migration reusing the derived v2 key (1 KDF pass for v1 decrypt + 1 for v2 key, not 3) with rollback safety.
  3. Return updated `Vec<VaultFileMeta>` alongside `ContainerMeta` from `save_edits` (eliminates double `unlockContainer` in frontend!).
  4. Replace `.lock().unwrap()` mutex poisoning panics with `.unwrap_or_else(|e| e.into_inner())` or clean error mapping.
  5. Add `CancellationToken` (`Arc<AtomicBool>`) for cancelable encrypt/export/download operations.
- **Tests to write first:** Direct core integration tests for streaming create/edit (verifying temp files are cleaned up on success and failure), streaming unlock (`stream_verify_header` tampered header + tampered body), streaming export/import roundtrip, transactional v1→v2 migration, and cancellation mid-encrypt.
- **Acceptance checks:** 100% of core paths directly tested; memory benchmark on a 100 MB synthetic test file confirms peak RSS delta < 20 MB; golden v1/v2 fixtures still pass.
- **Risks:** Ensuring `.payload.tmp` is created on the **same filesystem** as `blobs_dir` so `rename` is atomic (never use `/tmp` which may be a different mount / `tmpfs`).

### Milestone 3 — Binary IPC (`tauri::ipc::Response`) & `vault://` Range-Streaming Protocol
- **Goal:** Eliminate JSON `number[]` serialization bloat and enable instant, zero-disk-plaintext video/audio/PDF streaming.
- **Files touched:**
  - `src-tauri/src/protocol.rs` (new: `vault://` custom async URI scheme handler with per-session random token + HTTP `206 Partial Content` range parser + `vault::decrypt_file_range`)
  - `src-tauri/src/core/format.rs` (add `decrypt_file_range(file, fm, key, start, end)` decrypting only intersecting 2 MB chunks)
  - `src-tauri/src/commands.rs` (`get_file_data` returns `tauri::ipc::Response` raw bytes; add `get_session_token`)
  - `src-tauri/src/lib.rs` (register `vault` protocol)
- **Tests to write first:** Unit tests for `decrypt_file_range` (range inside 1 chunk, range spanning 2 chunks, range at EOF, whole-file fallback, invalid range → 416) and protocol auth token validation (wrong/missing token → 403).
- **Acceptance checks:** Range-request tests pass; 50 MB video preview uses < 15 MB RAM and seeks smoothly without full-file decryption.
- **Risks:** WebKitGTK (Linux) and Android WebView have subtle custom-protocol URL differences (`vault://localhost/...` vs `http://vault.localhost/...` on Windows/Android — verify Tauri v2 `convertFileSrc`/protocol host mapping across Linux/Win/macOS/Android in CI & manual smoke tests!).

### Milestone 4 — Platform Hardening: Screen Shield, Auto-Lock & Android SAF
- **Goal:** Make Cryptainer genuinely trustworthy on desktop and Android (and Play-Store compliant).
- **Files touched:**
  - `src-tauri/src/lib.rs`, `src-tauri/capabilities/default.json`, `src-tauri/tauri.conf.json`
  - `src-tauri/gen/android/app/src/main/AndroidManifest.xml` (remove `MANAGE_EXTERNAL_STORAGE`/`READ/WRITE_EXTERNAL_STORAGE`/`requestLegacyExternalStorage`, set `android:allowBackup="false"`)
  - `src-tauri/gen/android/app/src/main/java/.../MainActivity.kt` (set `WindowManager.LayoutParams.FLAG_SECURE` toggleable via plugin/command)
  - `src-tauri/src/android_io.rs` (or `tauri-plugin-fs` `FilePath` reader abstraction so `content://` URIs stream cleanly into `core::encrypt_file_chunked` and `core::import_container`)
  - `src-tauri/src/commands.rs` (add `lock_all_containers`, `set_screen_shield`)
- **Tests to write first:** Unit tests for `lock_all_containers` wiping all sessions; Android URI parser/dispatch tests; capability manifest validation test.
- **Acceptance checks:** Desktop window blanks out in OS screen capture when Screen Shield is enabled; Android APK builds with `targetSdk 36` without `MANAGE_EXTERNAL_STORAGE`, opens SAF `content://` files for create & import, and locks sessions on background/idle.
- **Risks:** Android WebView `INTERNET` permission nuance in Tauri v2 (document clearly whether Tauri v2 Android requires `INTERNET` for `http://tauri.localhost` loopback or if `asset` custom handler allows removing it — verify on real Android emulator/device!).

### Milestone 4b — Long-Running Jobs
- **Goal:** Meet the Long-Running Jobs requirement in Section 6 before the new screens depend on it.
- **Scope:** Rust-owned job registry with status, progress, time left and stop; Android foreground service and notification; desktop background surfaces.
- **Tests to write first:** a job survives its screen closing; stop removes partial output and leaves originals unchanged; progress covers the final save; a failure is reported.
- **Acceptance checks:** those in the Long-Running Jobs section.

### Milestone 5 — Native Design System & Accessible UI Primitives
- **Goal:** Build the clean, WCAG AA+, zero-network frontend foundation.
- **Files touched:**
  - `src/styles/{base.css, platforms.css}` with light and dark tokens per platform (replaces `prism.css` and `cipher.css`, reworks `terminal.css`, removes Google Fonts `@import`)
  - `src/components/UI/{Dialog.tsx, ConfirmDialog.tsx, Button.tsx, Input.tsx, Badge.tsx, ProgressOverlay.tsx, PasswordStrength.tsx, Toast.tsx, ErrorBoundary.tsx, CommandPalette.tsx}`
  - `src/store/{settingsStore.ts, vaultStore.ts, sessionStore.ts, auditStore.ts}`
  - `src/utils/{pathinfo.ts, format.ts}` (expand `MIME` map to 45+ extensions including Rust, TS, JS, Python, Go, SQL, YAML, TOML, Shell, HTML, CSS, OGG, FLAC, MKV, etc.)
  - Remove `src/components/Splash/`. Move the Terminal theme onto the shared layout (P25); do not drop it.
- **Tests to write first:**
  - `Dialog` focus trap, `role="dialog"`, `aria-modal`, Escape close, focus restoration tests.
  - `settingsStore` reactivity test (updating timeout updates `useAutoLock` immediately without reload; `defaultPreset` propagates to CreateWizard).
  - `pathinfo.test.ts` covering all 45+ extensions.
  - `ProgressBar.test.tsx` clamping >100% edge cases and zero emoji icons.
  - `PasswordStrength.test.tsx` verifying entropy scoring (Diceware passphrase scores Strong; `"Password1!"` scores Weak).
- **Acceptance checks:** `vitest run` + `tsc --noEmit` green; Lighthouse / axe-core accessibility audit reports 0 contrast or ARIA errors in both Light and Dark themes; network tab shows **0 external requests**.

### Milestone 6 — Vault Home, Create Wizard, Unlock & Settings/Activity Rebuild
- **Goal:** Wire the rebuilt Vault Home, First-Run screen, Create Wizard (with Tags + preserved Back state + 8-char validation + native drag-drop), Settings, and Activity Log (reachable on desktop & mobile).
- **Files touched:**
  - `src/App.tsx`, `src/components/Vault/*`, `src/components/Create/*`, `src/components/Settings/*`, `src/components/Activity/*`
  - `src/hooks/{useAutoLock.ts, usePickFiles.ts, useDragDropFiles.ts, useShortcuts.ts}`
- **Tests to write first:**
  - First-Run empty vault renders onboarding & triggers create/import.
  - CreateWizard: adding tags, clicking Back preserves name/tags/files, password < 8 chars blocked inline with clear error, default KDF preset comes from `settingsStore`.
  - Mobile layout (< 768px): Activity Log reachable from bottom bar; card actions visible without hover.
  - `useAutoLock`: does NOT recreate `setInterval` on every mouse move; calls `lock_all_containers` on timeout AND updates immediately when Settings changes.
- **Acceptance checks:** All unit/component tests green; manual smoke test on desktop + mobile viewport widths.

### Milestone 7 — Container Workspace, Split Preview, Edit & Download/Export Rebuild
- **Goal:** Replace the nested `ContainerModal` with a clean Container Workspace featuring split-pane preview, `vault://` media streaming, zero-double-unlock Edit mode, and honest per-file Download results.
- **Files touched:**
  - `src/components/Workspace/{ContainerWorkspace.tsx, UnlockPane.tsx, FileBrowser.tsx, PreviewPane.tsx, EditPane.tsx, DownloadSheet.tsx}`
  - `src/components/Preview/{ImagePreview.tsx, MediaPreview.tsx, PdfPreview.tsx, CodePreview.tsx, HexPreview.tsx}`
- **Tests to write first:**
  - `UnlockPane`: no password strength meter rendered; differentiates wrong password vs tamper error.
  - `EditPane`: saving edits updates file list & metadata directly WITHOUT calling `unlockContainer` a second time.
  - `DownloadSheet`: empty result or per-file errors render explicit warning/error state (never green `"0 files written"`!).
  - `CodePreview`: uses light Prism theme in Light mode and dark Prism theme in Dark mode; `.rs`/`.ts`/`.py` render highlighted code, not Hex dump.
- **Acceptance checks:** Full end-to-end desktop + Android verification of Create → Unlock → Preview (image, video, audio, PDF, Rust code, binary) → Edit → Download → Export `.ctnr` → Delete → Import `.ctnr` → Unlock.

### Milestone 8 — Docs Sync, Multi-Platform Release Automation & QA Sign-Off
- **Goal:** Bring all docs into 100% alignment with code and automate signed release artifacts.
- **Files touched:**
  - `docs/{ARCHITECTURE.md, API.md, CRYPTO.md, IDEA.md, SETUP.md, CHANGELOG.md}`, `README.md`, `design-system/cryptainer/MASTER.md`
  - `.github/workflows/release.yml` (tag-triggered matrix build: Linux `.AppImage`/`.deb`, Windows `.msi`/`.exe`, macOS `.dmg` universal, Android `.apk`/`.aab`, plus SHA-256 checksums manifest)
  - Close/supersede open PR #32 once Windows schema & build are generated cleanly in CI.
- **Acceptance checks:** Every claim in `README.md` and `docs/*.md` verified against code; dry-run release workflow produces Linux, Windows, macOS, and Android artifacts + checksums.

---

## 8. Proposed Dependency Changes (Not Added Yet)

### Add (Rust `src-tauri/Cargo.toml`)
- **`subtle = "2"`** — Constant-time byte slice comparison (`ConstantTimeEq`) for key verification in `save_edits` (already in transitive dependency tree via `aes-gcm`!).
- **`tauri-plugin-android-fs`** (or Tauri official `tauri-plugin-fs` SAF APIs — verify exact Tauri 2.x version support during M4) — Read/write Android `content://` URIs without `MANAGE_EXTERNAL_STORAGE`.

### Add (Frontend `package.json`)
- **`lucide-react`** — Crisp, tree-shaken 1.75px stroke SVG icons (replaces 600+ lines of hand-inlined SVGs and `ProgressBar` emojis).
- **`@zxcvbn-ts/core` + `@zxcvbn-ts/language-common` + `@zxcvbn-ts/language-en`** (optional, ~180 KB gzipped) — Honest offline password entropy scoring (replaces naive regex strength bar).

### Remove (Dead / Unused Dependencies)
- **Rust:** `secrecy`, `anyhow`, `tauri-plugin-shell` (zero call sites in repo; removing `tauri-plugin-shell` also shrinks attack surface).
- **Frontend:** `react-dropzone` (zero call sites; desktop drag-and-drop should use Tauri native `onDragDropEvent` which supplies real paths).
- **DevDeps upgrade (M0/M5):** Upgrade `vite` (5→6/7) and `vitest` (2→3/4) to clear the 16 `npm audit` dev-dependency advisories (3 critical, 7 high).

---

## 9. Decisions Needed From the Owner

| # | Decision | Options | Recommendation |
|---|---|---|---|
| **1** | **App version numbering & release tag** (`Cargo.toml` & `package.json` say `0.1.0`, GitHub release tag says `v.1.0.0`) | **A)** Unify `Cargo.toml`, `package.json`, `tauri.conf.json`, Android `versionName`, and About screen to **`2.0.0`** (with `v2.0.0` tag) · **B)** Keep `1.x` minor bumps | **Option A (`2.0.0` / `v2.0.0`)** — matches the major rewrite/UX leap and fixes the current `0.1.0` vs `v.1.0.0` split. |
| **2** | **Terminal theme** | Keep, or retire | **RESOLVED by the parity requirement, 2026-12-28: keep it** (P25) as a third theme over the Native layout. Drop the fake "online" and "connected" labels. Retiring it needs the owner's explicit approval. |
| **3** | **Offline typography strategy** (current Google Fonts `@import` violates offline promise) | **A)** Bundle subsetted WOFF2 (`Plus Jakarta Sans` + `JetBrains Mono`, ~120 KB total) inside `src/assets/fonts/` · **B)** Pure OS system font stack (`0 KB`) | **RESOLVED 2026-12-28: Option B**, system fonts. Follows from the owner choosing Native. |
| **4** | **Default Argon2id Standard preset for NEW containers** | **A)** Upgrade Standard default to **64 MiB, t=3, p=1** (RFC 9106 memory-constrained recommendation, ~1.2–1.5s) · **B)** Keep **64 MiB, t=2, p=1** (~0.8–1.0s) | **Option A (64 MiB, t=3, p=1)** — aligns directly with RFC 9106; existing containers continue reading their stored `kdf_params` unchanged. |
| **5** | **Screen Shield (`set_content_protected` / `FLAG_SECURE`) default** | **A)** ON by default (toggleable in Settings for users who need to screenshare) · **B)** OFF by default (opt-in) | **Option A (ON by default)** — directly delivers Cryptainer's AI-era protection against Recall/screen-scrapers out of the box. |
| **6** | **Format v1 auto-migration safety backup** | **A)** Transactional replace (`.enc.tmp` + DB txn + rename) with no backup file left behind · **B)** Keep a `.enc.v1.bak` copy until user confirms deletion | **Option A** — atomic temp+fsync+rename with SQLite transaction guarantees no corruption without leaving uncleaned duplicate blobs. |
| **7** | **iOS & macOS signing/distribution scope for App V2.0** | **A)** Ship signed Linux + Windows + Android + unsigned/ad-hoc macOS in V2.0; add Apple notarization & iOS App Store in V2.1 once Apple Developer account is wired · **B)** Block V2.0 on Apple Developer signing & iOS | **Option A** — don't stall Linux/Windows/Android V2.0 on App Store review/certificates; CI still compiles macOS on every PR. |

# Cryptainer — Full Codebase, Security, UX & Platform Audit

> **Base commit audited:** `4ea6238` (`origin/main`, includes PR #43 performance epic and PR #44 landing deploy compose).  
> **Naming convention:** "app V1" / "app V2" = application versions; "format v1" / "format v2" = on-disk container formats.  
> **Scope:** Full Rust/Tauri 2 backend (`src-tauri/`), React 18/TypeScript frontend (`src/`), Android scaffolding (`src-tauri/gen/android/`), tests, docs, and release posture. `astro-landing/` inspected for brand consistency only.

---

## 1. Baseline Verification Results (Commit `4ea6238`)

| Check | Command | Exit | Summary |
|---|---|---|---|
| **Rust tests** | `cd src-tauri && cargo test` | `0` | **41 passed, 0 failed** (30 unit tests in `src/lib.rs`, 11 integration tests in `tests/v2_integration.rs`, 0 doc-tests). 1 manifest warning: unused dependency `secrecy` (`src-tauri/Cargo.toml:19`). |
| **Rust clippy** | `cd src-tauri && cargo clippy --all-targets -- -D warnings` | `101` | **FAILED** — 18 `clippy::explicit_auto_deref` (`&*key`) errors in `src-tauri/tests/v2_integration.rs`, plus 1 unused dependency warning (`secrecy`). |
| **Frontend tests** | `npx vitest run` | `0` | **6 files, 30 tests passed, 0 failed** (`Button`, `ProgressBar`, `ProgressOverlay`, `Step1Files`, `pathinfo`, `usePickFiles`). |
| **TypeScript check** | `npx tsc --noEmit` | `0` | **0 errors.** |
| **npm audit (prod)** | `npm audit --omit=dev` | `0` | 0 production vulnerabilities. Full `npm ci` audit reports **16 dev-dependency vulnerabilities** (1 low, 5 moderate, 7 high, 3 critical — Vite 5 / Vitest 2 / esbuild 0.21). |

---

## 2. Current Architecture & Data Flows

### Backend (`src-tauri/src/`)
- **Entry & Wiring (`lib.rs`, 65 lines):** Initializes `tauri-plugin-dialog`, `tauri-plugin-fs`, `tauri-plugin-shell`, SQLite pool (`storage::init_db`), `SessionStore` (format v1), `SessionStoreV2` (format v2), and registers **13 IPC commands** (`create_container`, `unlock_container`, `get_file_data`, `release_file_data`, `save_edits`, `list_containers`, `delete_container`, `lock_container`, `export_container`, `import_container`, `download_files`, `get_download_dir`, `list_audit_events`).
- **God-file IPC layer (`commands.rs`, 1,379 lines):** Mixes Tauri `AppHandle` progress emission, SQLite calls, sync file I/O, crypto orchestration, format v1→v2 migration, `.ctnr` streaming import/export, and audit logging.
- **Crypto (`crypto.rs`, 337 lines):** `aes-gcm 0.10` (AES-256-GCM, 12-byte `OsRng` nonce, 16-byte tag), `argon2 0.5` (Argon2id `V0x13`, 16-byte `OsRng` salt), `sha2 0.10`, `zeroize 1.7`, and `stream_verify_header`.
- **Format & Helpers (`vault.rs`, 420 lines):** Format v2 layout (`salt(16) || meta_len(u32 LE) || meta_nonce(12) || enc_meta || file_1_ct || ...`), `compute_v2_layout` (iterative offset convergence), `encrypt_file_chunked` (2 MiB chunks), `decrypt_file` (handles both `chunks: None` and `chunks: Some`), `file_encrypted_len`.
- **Sessions (`session.rs`, 354 lines):** `SessionStore` (legacy v1) and `SessionStoreV2` (holds `Zeroizing<[u8; 32]>` key, salt, `ContainerMetadataV2`, and `LruCache<String, CachedFile>` bounded at 50 MiB default).
- **Storage (`storage.rs`, 291 lines):** SQLite via `sqlx 0.7` with 3 migrations (`containers` table, `format_version` column, `audit_log` table).
- **Portable Export (`export.rs`, 186 lines):** `.ctnr` binary format: `"CNTR" || 0x00 || 0x01 || header_len(u32 LE) || JSON header || encrypted blob`.

### Frontend (`src/`)
- **State:** 3 Zustand stores (`vaultStore.ts`, `themeStore.ts`, `auditStore.ts`). Settings live directly in `localStorage['cryptainer_settings']` (unsubscribed from Zustand).
- **Navigation & Views (`App.tsx`, 605 lines):** Desktop sidebar / mobile bottom bar; 3 themes (`prism`, `cipher`, `terminal`), where `terminal` swaps out the entire dashboard for `TerminalShell.tsx`. Modals: `CreateWizard`, `ContainerModal` (Lock → Open → Edit / Download / Preview), `Settings`, `ActivityLogPanel`, `ConfirmModal`, `ProgressOverlay`, and a 1.8s `Splash`.

---

## 3. Findings by Domain

### A. Security & Cryptography

#### [SEC-01] Critical — Path Traversal in `download_files` Allows Arbitrary File Write Outside Destination Folder (**Reproduced**)
- **Location:** `src-tauri/src/commands.rs:1246-1276`, `commands.rs:1316-1317`
- **Evidence:** `download_files` passes `fname` (from container metadata—attacker-controlled in any shared `.ctnr` file!) straight into `resolve_collision_path(&dest, fname)`, which executes `let candidate = dest_dir.join(name);` with zero sanitization. In Rust, `Path::join` resolves `../` components and **completely replaces `dest_dir`** when `name` is an absolute path (e.g. `/home/user/.bashrc` or `C:\...`).
- **Reproduction:** Standalone Rust repro compiled and executed outside the repo (`/scratch/repro_leads.rs`, using verbatim `resolve_collision_path`):
  ```text
  REPRO_REL: dest="/tmp/.../downloads", resolved="/tmp/.../downloads/../escaped.txt",
             canonical_written="/tmp/.../escaped.txt", escaped_dest=true
  REPRO_ABS: dest="/tmp/.../downloads", resolved="/tmp/.../abs_escaped.txt",
             escaped_dest=true
  ```
- **Impact:** Opening and downloading a file from a shared `.ctnr` container can silently write arbitrary files anywhere the user has write permissions (e.g. shell rc files, SSH `authorized_keys`, Windows Startup folder).

#### [SEC-02] High — Outbound Google Fonts Request Violates "100% Offline, Zero Telemetry" Promise (**Read**)
- **Location:** `src/styles/global.css:6`, `src-tauri/tauri.conf.json:24`
- **Evidence:** `src/styles/global.css:6` loads external fonts over HTTPS on every launch:
  ```css
  @import url('https://fonts.googleapis.com/css2?family=Plus+Jakarta+Sans:wght@400;500;600;700;800&family=JetBrains+Mono:wght@400;500;600;700&family=Chakra+Petch:wght@500;600;700&display=swap');
  ```
  And `src-tauri/tauri.conf.json:24` sets `font-src 'self' https://fonts.googleapis.com https://fonts.gstatic.com`. (Ironically, `style-src 'self' 'unsafe-inline'` does not permit `fonts.googleapis.com`, causing a CSP violation on launch in Tauri WebView while leaking IP/User-Agent in browser/dev mode.)

#### [SEC-03] High — Android Auto-Backup Enabled, No `FLAG_SECURE`, and Play-Store-Banned `MANAGE_EXTERNAL_STORAGE` (**Read**)
- **Location:** `src-tauri/gen/android/app/src/main/AndroidManifest.xml:2-18`
- **Evidence:**
  1. `android:allowBackup` is omitted (defaults to `true` on Android, allowing Google Auto Backup to upload `cryptainer.db`, `.enc` blobs, and plaintext `audit_log` to Google Drive).
  2. No `FLAG_SECURE` on `MainActivity` (and no desktop `set_content_protected(true)`), leaving unlocked vault previews exposed in Android recent-apps screenshots and Windows Copilot+ Recall / desktop screen-scrapers.
  3. Requests `MANAGE_EXTERNAL_STORAGE` (blocked by Google Play policy for non-file-manager apps) alongside deprecated `READ_EXTERNAL_STORAGE`/`WRITE_EXTERNAL_STORAGE`/`requestLegacyExternalStorage="true"` under `targetSdk = 36`.

#### [SEC-04] High — Unbounded KDF Parameters & Unvalidated `format_version` in Imported `.ctnr` Files Enable DoS/OOM (**Read**)
- **Location:** `src-tauri/src/commands.rs:1169-1219`, `commands.rs:256`, `crypto.rs:58-77`
- **Evidence:** `import_container` parses `header.kdf_params` and `header.format_version` from untrusted `.ctnr` JSON without checking bounds. A crafted `.ctnr` with `memory_kb: 4_000_000` (4 GiB) or `iterations: 100_000` triggers an immediate OOM/hang on unlock; `format_version: 99` bypasses the `== 2` check at `commands.rs:256` and runs the legacy v1 decrypt path. It also never validates `header.name`/`hint`/`tags` length or duplicate container names.

#### [SEC-05] Medium — Weak Memory Zeroization, Non-Constant-Time Key Check, and Unzeroized Key/Plaintext Copies (**Read**)
- **Location:** `src-tauri/src/session.rs:82-86`, `commands.rs:607`, `commands.rs:695`, `commands.rs:730`, `commands.rs:752`, `commands.rs:898`
- **Evidence:**
  1. `CachedFile::drop` (`session.rs:83-85`) uses `self.data.fill(0); self.data.clear();` instead of `zeroize::Zeroize` (`Zeroizing<Vec<u8>>`). LLVM dead-store elimination can legally optimize away `Vec::fill(0)` immediately before deallocation.
  2. `save_edits_v1` (`commands.rs:695`) and `save_edits_v2` (`commands.rs:752`) compare derived verification keys with standard slice `!=` instead of constant-time `subtle::ConstantTimeEq`.
  3. `get_file_data_v2` (`commands.rs:607`) copies `session.key` into a plain stack `[u8; 32]` that is never zeroized. `save_edits_v2` (`commands.rs:730`) never wraps `password: String` in `Zeroizing`.
  4. `save_edits_v2` (`commands.rs:897-900`) updates `session.metadata` without evicting removed files from `session.cache`, leaving deleted plaintext bytes resident in RAM.

#### [SEC-06] Medium — Format v2 Cryptographic Gaps: No AAD Binding, Plaintext Audit Paths, Below-RFC-9106 Default Iterations (**Read**)
- **Location:** `src-tauri/src/crypto.rs:27-30`, `crypto.rs:144-174`, `commands.rs:1132`, `commands.rs:1239`, `commands.rs:1352`
- **Evidence:**
  1. `encrypt_section`/`decrypt_section` pass no Associated Data (AAD); ciphertext sections are not cryptographically bound to container ID, file ID, chunk index, or header KDF params (documented as a format v2 constraint; address in format v3).
  2. Default Standard Argon2id (`64 MiB, t=2, p=1`) is slightly below [RFC 9106 §4](https://datatracker.ietf.org/doc/html/rfc9106)'s second recommended profile (`64 MiB, t=3, p=4` / `p=1`).
  3. `record_audit` persists raw host paths (`dest_path`, `src_path`, `dest_dir`) in plaintext SQLite `audit_log.details`.
  4. `tauri-plugin-shell` is registered (`lib.rs:28`) and granted `"shell:default"` (`capabilities/default.json:22`) despite zero call sites in the app—unnecessary attack surface.

---

### B. Correctness & Data Integrity

#### [COR-01] High — `download_files` Silently Returns Empty Success on Locked Container or Unknown File IDs; UI Shows Green Success Banner (**Read + Confirmed End-to-End**)
- **Location:** `src-tauri/src/commands.rs:1292-1356`, `src/components/Container/ContainerModal/DownloadView.tsx:96-97, 222-241`
- **Evidence:** `download_files` pre-fetches metadata via `store.get(&container_id).map(|s| file_ids.iter().filter_map(...).collect()).unwrap_or_default()`. If the session is locked or any `file_id` is missing, it is silently dropped from `file_metas`. The loop executes 0 times, `commands.rs:1335` (`"No v2 session — container may be locked"`) is dead code, it emits `"Download complete"`, logs an audit row claiming `file_ids.len()` files were downloaded, and returns `Ok(vec![])`. On the frontend, `DownloadView.tsx:222-241` evaluates `failCount === 0` and renders a **green checkmark success banner**: `"0 files written to /path"`.

#### [COR-02] High — Unchecked `as usize` / `as u32` Casts and Integer Overflows on File/Wire/DB Sizes (**Reproduced**)
- **Location:** `src-tauri/src/vault.rs:90, 114-116`, `commands.rs:195, 219, 300, 384, 437, 472, 620-623, 716, 761, 802-803, 873, 893`, `export.rs:133-137`, `storage.rs:72-73, 134-135, 162-163`
- **Evidence:**
  - `vault::file_encrypted_len` (`vault.rs:114-116`) does `c.size as usize + 16` and `.sum()` with unchecked arithmetic (unlike `decrypt_file` right above it which uses `checked_add`). Repro confirmed: `u64::MAX as usize + 16` **panics in debug builds** (`attempt to add with overflow`) and **silently wraps to `15` in release builds**.
  - `vault::decrypt_file` (`vault.rs:90`) executes `Vec::with_capacity(fm.size as usize)` before checking `fm.size <= section.len()` (OOM panic on corrupt metadata).
  - `commands.rs:623` allocates `vec![0u8; enc_len]` without bounds-checking `actual_offset + enc_len` against the blob's file length.
  - `commands.rs:761` casts `m.len() as usize` (truncates blobs >4 GiB on 32-bit Android ARMv7/x86) and converts metadata errors to `0`.
  - `commands.rs:195, 437, 873` cast `enc_meta_len as u32` without `u32::try_from`.

#### [COR-03] High — `save_edits_v2` Fails on Windows Because Source `.enc` Handle Remains Open During `rename` (**Read**)
- **Location:** `src-tauri/src/commands.rs:758, 890`
- **Evidence:** `let mut blob_file = std::fs::File::open(&meta.blob_path)?;` at line 758 stays in scope until the end of `save_edits_v2`, while line 890 calls `atomic_write_blob(&meta.blob_path, &new_blob)?` (`std::fs::rename` over `meta.blob_path`). On Windows, renaming over an open file handle fails with `ERROR_SHARING_VIOLATION`. (Compare `import_container` at line 1201, which explicitly calls `drop(blob_file)` with a Windows comment.)

#### [COR-04] High — Failed `export_container` Leaves a Partial `.ctnr` File on Disk & Blocks Retries (**Reproduced**)
- **Location:** `src-tauri/src/commands.rs:1104-1122`, `src-tauri/src/export.rs:78-107`
- **Evidence:** `export_container` calls `File::create(&dest_path)?` and `export::write_ctnr(&mut out_file, ...)`. If opening or copying the `.enc` blob fails mid-stream, `dest_path` is left on disk with a truncated header (`REPRO_PARTIAL_EXPORT: file_exists=true, bytes_left_on_disk=12`). Retrying then fails with `"Destination file already exists"` (`commands.rs:1106`). Also exhibits a TOCTOU race between `metadata()` and `File::create()`.

#### [COR-05] Medium — `SessionV2` LRU Cache Is Actually FIFO (`peek` vs `get`) & Leaks Accounting Above 1,024 Entries or >50 MB Files (**Read**)
- **Location:** `src-tauri/src/session.rs:106, 121-151`
- **Evidence:**
  1. `cache_get` (`session.rs:148-151`) calls `cache.peek(file_id)` instead of `cache.get(file_id)`—so reading a cached file never promotes it, turning LRU into FIFO.
  2. `cache_put` (`session.rs:133-143`) evicts until `new_total <= max_cache_bytes`, then inserts even if `data_len > max_cache_bytes` (e.g., a 200 MB file blows past the 50 MB cap). And if >1,024 small files are inserted, `LruCache::new(1024)` silently evicts an entry without decrementing `current_cache_bytes`.
  3. `SessionStore`/`SessionStoreV2` call `.lock().unwrap()` everywhere—any panic while holding a lock poisons the store and crashes all subsequent commands.

#### [COR-06] Medium — `create_container` Stores Frontend-Supplied `total_size` (0 When `stat` Fails) & Empty Per-File `sha256` (**Read**)
- **Location:** `src-tauri/src/commands.rs:133, 220`, `src-tauri/src/vault.rs:236`, `src/hooks/usePickFiles.ts:18-24`
- **Evidence:**
  1. `usePickFiles` calls `@tauri-apps/plugin-fs` `stat(path)`, which is only permitted for `app`/`document`/`download` directories in `capabilities/default.json`. Files picked from Desktop, Pictures, external drives, or Android `content://` URIs fail `stat()` silently (`size: 0`), and `create_container` persists that frontend `total_size` (`0`) into SQLite instead of `cumulative_bytes`!
  2. `vault::encrypt_file_chunked` (`vault.rs:236`) and `convert_v1_to_v2` (`commands.rs:416`) write `sha256: String::new()` while doc comments and `docs/CRYPTO.md` still claim SHA-256 is computed and verified per file.
  3. Non-transactional format v1→v2 migration (`commands.rs:288-302`): if SQLite update fails after `atomic_write_blob`, the blob on disk is format v2 while DB says `format_version = 1`—rendering the container un-unlockable.

---

### C. Performance & Memory

#### [PERF-01] High — 2× Full-Container RAM Buffering During Create & Edit (**Read**)
- **Location:** `src-tauri/src/commands.rs:135-204`, `commands.rs:778-890`
- **Evidence:** Despite PR #43's streaming improvements on unlock/import/export, `create_container` and `save_edits_v2` still hold **every encrypted file in `Vec<Vec<u8>>` AND allocate a second full-container `Vec<u8>` (`blob`/`new_blob`)** before writing to disk. Creating or editing a 1 GB container consumes **>2 GB RAM** (guaranteed OOM on Android).

#### [PERF-02] High — Blocking Tokio Async Workers on Argon2id (1–8s) and Sync File I/O (**Read**)
- **Location:** `src-tauri/src/commands.rs` (all `pub async fn` commands)
- **Evidence:** `derive_key` (64–256 MiB Argon2id), `encrypt_file_chunked`, `stream_verify_header`, `std::fs::read/write`, and `std::io::copy` all run synchronously inside `async fn` Tauri commands without `tokio::task::spawn_blocking`, starving the Tokio runtime.

#### [PERF-03] High — Preview Transfers File Bytes Over JSON `number[]` (~10× RAM Expansion) (**Read**)
- **Location:** `src-tauri/src/commands.rs:556`, `src/store/vaultStore.ts:116-119`, `src/components/Preview/*.tsx`
- **Evidence:** `get_file_data` returns `Vec<u8>`, which Tauri serializes to a JSON array of decimal integers (`[0,255,...]`). A 50 MB video expands to ~200 MB JSON + ~400 MB JS `number[]` + 50 MB `Uint8Array` + 50 MB `.buffer.slice()` copy + 50 MB `Blob` (~750 MB RAM!) before a single frame plays. Tauri v2's `tauri::ipc::Response` (raw bytes) and custom `vault://` range protocol are unused.

#### [PERF-04] Medium — Redundant Argon2id Runs (2× After Edit, 3× on v1→v2 Migration) (**Read**)
- **Location:** `src/components/Container/ContainerModal/index.tsx:83-85`, `src-tauri/src/commands.rs:285-302`
- **Evidence:** `ContainerModal.handleSaveEdits` calls `saveContainerEdits(...)` (1 Argon2id verify) and immediately calls `unlockContainer(container.id, password)` again (2nd Argon2id + full streaming SHA-256 disk re-read!). Similarly, v1→v2 migration in `unlock_container` calls `crypto::decrypt` (1st Argon2id), `convert_v1_to_v2` (2nd Argon2id), and `build_v2_session` (3rd Argon2id).

---

### D. Frontend, UX & Accessibility

#### [UX-01] High — Tags Cannot Be Added When Creating Containers; Wizard Back Wipes Form; Password Length Mismatch (**Read**)
- **Location:** `src/components/Container/CreateWizard/Step2Config.tsx:29-42`, `CreateWizard/index.tsx:28-48, 76`
- **Evidence:**
  1. `Step2Config` has no tags input field at all; `CreateWizard` never passes `tags` to `createContainer`, even though `App.tsx` renders a tag filter bar and `README.md` documents adding tags during creation.
  2. `Step2Config.tsx:29` validates `password.length < 4`, whereas Rust (`commands.rs:64`) enforces 8 characters—and `CreateWizard/index.tsx:44` only `console.error`s the backend rejection (error appears only in the obscured global toast behind the modal).
  3. Clicking Back from Step 2 unmounts/remounts `Step1Files` with empty state, losing the container name and picked files.

#### [UX-02] High — Code Syntax Highlighting Broken for Nearly All Languages Due to 15-Extension MIME Map (**Read**)
- **Location:** `src/utils/pathinfo.ts:6-12`, `src/components/Preview/PreviewRouter.tsx:95-100`, `TextPreview.tsx:13-47`
- **Evidence:** `pathinfo.ts` only maps 15 extensions (`png, jpg, jpeg, gif, webp, svg, pdf, txt, md, json, mp4, webm, mov, mp3, wav`). `.rs`, `.ts`, `.tsx`, `.js`, `.py`, `.go`, `.yaml`, `.toml`, `.sh`, `.html`, `.css`, `.ogg` all map to `application/octet-stream` and fall through to `HexPreview`, making `TextPreview`'s 33-language Prism table dead for newly added code files. Additionally, `TextPreview.tsx:80` hardcodes `themes.vsDark` even in light mode.

#### [UX-03] High — Settings Are Disconnected From App Behavior; `useAutoLock` Thrashing (**Read**)
- **Location:** `src/components/Settings/Settings.tsx:44-48`, `Step2Config.tsx:21`, `src/hooks/useAutoLock.ts:19-68`, `App.tsx:107`
- **Evidence:**
  1. `Step2Config.tsx:21` hardcodes `useState(1)` and never reads `cryptainer_settings.defaultPreset`.
  2. `useAutoLock.ts:19` reads `cryptainer_settings.autoLockTimeout` only once on mount—changing it in Settings has zero effect until restart.
  3. `useAutoLock.ts:57-68` depends on `lastActivity` and an unstable inline `onLock` arrow from `App.tsx:107`, tearing down and recreating `setInterval` on every mouse/key/scroll event and every `App` render.

#### [UX-04] High — Contrast Failures (WCAG AA), Missing Modal ARIA/Focus Trap, Emoji Icons, Blocking Splash (**Read**)
- **Location:** `src/styles/themes/prism.css:35-38`, `cipher.css:32`, `terminal.css:30`, `src/components/UI/Modal.tsx:53-62`, `ProgressBar.tsx:28-38`, `Splash.tsx:14`, `ActivityLogPanel.tsx:86-98`
- **Evidence:**
  1. **Contrast failures:** `prism.css` primary button `#10b981` with `#ffffff` text = **2.54:1** (fails WCAG AA 4.5:1 & large-text 3:1); `--text-muted` `#94a3b8` on `#ffffff` = **2.56:1**. `cipher.css` `--text-muted` `#71717a` on `#18181b` = **3.79:1**. `terminal.css` `--text-muted` `#2a7a55` on `#060d0c` = **3.88:1**.
  2. **Modal a11y (`Modal.tsx:53-62`):** Missing `role="dialog"`, `aria-modal="true"`, `aria-labelledby`, focus trap, focus restoration, and `aria-label` on the `×` close button.
  3. **Scroll-lock leak (`ActivityLogPanel.tsx:86-98`):** Captures stale `bodyOverflow = false` in cleanup closure and bypasses `Modal.tsx`'s `openModalCount`, risking stuck `overflow: hidden`.
  4. **Brand/UX friction:** Mandatory 1.8s `Splash.tsx` on every launch; raw emojis in `ProgressBar.tsx:28-38` (violating `MASTER.md:154`); `TerminalShell.tsx:59, 98` displays `"connected"` / `"online"` on an offline app; `LockView.tsx:96-107` shows a password strength bar on the *unlock* screen; no React `ErrorBoundary`; `ContainerModal` never refreshes `container` prop after edit; `useTauriProgress` async `listen()` races with `invoke()`.

---

### E. Mobile (Android / iOS)

#### [MOB-01] Critical — Android SAF `content://` URIs Break File Creation & Import (**Read**)
- **Location:** `src/hooks/usePickFiles.ts:13-25`, `src-tauri/src/vault.rs:212`, `src-tauri/src/commands.rs:1148`
- **Evidence:** On Android, `@tauri-apps/plugin-dialog` `open()` returns SAF `content://` URIs. Passing a `content://` URI to `std::fs::File::open(Path::new(&f.path))` in `vault::encrypt_file_chunked` or `import_container` fails on Android (not a POSIX path).

#### [MOB-02] Medium — Mobile UX Gaps: Unreachable Activity Log, Hidden Tablet Card Actions, Breakpoint Mismatch (**Read**)
- **Location:** `src/App.tsx:547-567`, `src/App.css:730, 991-1064`, `src/hooks/useMediaQuery.ts:30-33`
- **Evidence:**
  1. Mobile bottom bar (`App.tsx:547-567`) omits Activity Log completely (no way to open it on screens `< 1024px`).
  2. `.bento-card-actions` has `opacity: 0` unless hovered or `max-width: 639px`—making Export/Delete buttons invisible on touch tablets (`640px–1023px`) because there is no `@media (hover: none)` rule.
  3. Breakpoint mismatch: `useMediaQuery.ts` uses `< 600px` / `< 1024px` while `App.css` uses `639px` / `1023px`.

---

### F. Tests, CI & Release Engineering

#### [TEST-01] High — Zero Direct Tests for Streaming Unlock, Import, Export, Download, or Commands (**Read**)
- **Location:** `src-tauri/tests/v2_integration.rs`
- **Evidence:** All 11 integration tests in `v2_integration.rs` simulate blob assembly/reading via inline helper logic—none invoke `crypto::stream_verify_header`, `export::write_ctnr`, `unlock_container`, `import_container`, `export_container`, or `download_files`. That is how `[SEC-01]`, `[COR-01]`, and `[COR-04]` shipped to `main`.

#### [REL-01] High — No CI, Failing Clippy, Version Drift, Missing Desktop/iOS Builds (**Read**)
- **Location:** repo root (no `.github/`), `package.json:3`, `src-tauri/Cargo.toml:3`, `src-tauri/tauri.conf.json:4`, `src/components/Settings/Settings.tsx:120`
- **Evidence:**
  1. No `.github/workflows/` exists—neither `cargo test`, `clippy`, `vitest`, nor `tsc` runs on PRs (confirmed: `cargo clippy --all-targets -- -D warnings` currently fails with 18 errors).
  2. Version mismatch: release tag is `v.1.0.0`, while `package.json`, `Cargo.toml`, `tauri.conf.json`, and `Settings.tsx` hardcode `0.1.0`, and Android `build.gradle.kts` defaults to `1.0`.
  3. Only Linux (AppImage/`.deb`) and Android (APK) releases exist; Windows, macOS, and iOS have no CI/release builds (open PR #32 adds only `gen/schemas/windows-schema.json`).

---

## 4. Documentation vs. Code Mismatches

| Document | Claim in Docs | Reality in Code (`4ea6238`) |
|---|---|---|
| `README.md`, `docs/ARCHITECTURE.md`, `docs/API.md` | "10 IPC commands" | `lib.rs` registers **13** (`download_files`, `get_download_dir`, `list_audit_events` undocumented). |
| `docs/API.md:27-35` | `FileInput` carries `data: number[]` | `commands.rs:36-41` & `src/types/vault.ts:33` use `{ path, name, mime, size }`. |
| `docs/CRYPTO.md:107-170`, `vault.rs:201` | Per-file SHA-256 computed on encrypt and verified on decrypt | `vault.rs:236` writes `sha256: ""` and `commands.rs:628` removed SHA-256 verification. |
| `README.md:130` | Edit re-encrypts every file with fresh nonces | `commands.rs:809-833` copies retained files verbatim with existing nonces (PR #37). |
| `README.md:45, 114` | Add tags during creation; 20+ code languages highlighted | `Step2Config.tsx` has no tags field; `pathinfo.ts` only maps 15 extensions (code falls back to Hex). |
| `design-system/cryptainer/MASTER.md` | 2 themes: violet PRISM (`#7C5CFF`, Outfit/Inter) + Matrix CIPHER (`#00FF41`, `#000`) | 3 themes exist: emerald `prism`, zinc-emerald `cipher`, and undocumented CRT `terminal` (`TerminalShell.tsx`). |
| `docs/ARCHITECTURE.md:44, 71` | `DropZone.tsx` used; dark theme `#4de0c0` default | `DropZone.tsx` deleted; `prism` light theme is default (`index.html:14`). |
| `README.md` / `docs/IDEA.md` | "100% offline, no network requests" | `global.css:6` imports Google Fonts over HTTPS; `tauri.conf.json:24` whitelists `fonts.googleapis.com`/`fonts.gstatic.com`. |
| `package.json`, `Cargo.toml`, `Settings.tsx` vs GitHub Release | App is `0.1.0` vs release tag `v.1.0.0` | Version strings out of sync across manifests, UI, and tags. |

---

## 5. What Is Good and Should Be Kept

1. **Core stack choice (Tauri 2 + Rust + React 18/TS + SQLite):** Small binaries, memory-safe crypto, single cross-platform core across desktop and mobile.
2. **Cryptographic primitives:** Standard, vetted RustCrypto crates (`aes-gcm 0.10`, `argon2 0.5`, `sha2 0.10`, `rand::OsRng`, `zeroize 1.7`) with zero homegrown crypto.
3. **Format v2 per-file chunked layout + read-side offset recovery:** Sound design—lazy metadata-only unlock, 2 MiB chunking, verbatim-copy retained edits (PR #37), and proven backward-compatible recovery for legacy wrong-offset blobs (`v2_recovers_wrong_offset_blob`).
4. **Streaming header verification (`crypto::stream_verify_header`) and streaming `.ctnr` I/O (`export::write_ctnr` / `import_container`):** Good foundation—just needs atomic temp+rename cleanup and direct integration tests.
5. **Separation of SQLite metadata and flat `.enc` blobs:** Keeps SQLite fast and avoids bloating DB pages with multi-GB binary blobs.
6. **Clean brand direction on `astro-landing`:** The deep sea-obsidian + emerald/mint visual identity is far more distinctive and cohesive than the app's conflicting 3-theme setup and should anchor App V2's dark theme.

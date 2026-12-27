# Cryptainer App V2 — Product Positioning, Competitive Analysis & UX Direction

> **Scope:** Product strategy, target audience, competitive benchmark, offline-compatible AI posture, scope cuts, and UX direction for **Cryptainer app V2**.  
> **Naming convention:** "app V1" / "app V2" / "app V3" refer to application generations; "format v1" / "format v2" / "format v3" refer to on-disk container formats.

---

## 1. Who Needs Cryptainer & Why It Matters More Now

### The Shift in the AI-Heavy Threat Landscape
In 2025–2026, personal computing crossed a boundary: operating systems, cloud suites, and productivity tools now assume **continuous ambient indexing** of unencrypted local files and screens.

1. **OS-level AI capture & indexing:** Features such as Microsoft Copilot+ Recall (periodic screen snapshots + local OCR), Apple Intelligence on-device/cloud indexing, and third-party "life-recorder" tools (Rewind/Screenpipe) continuously ingest files, thumbnails, and visible windows ([Microsoft Recall privacy analysis](https://www.cybersecurityasia.net/news/microsoft-recall-privacy-concerns); [AI desktop memory & Recall threat overview](https://sparcle.app/)). Even when OS vendors encrypt their own index locally, sensitive files sitting in `~/Documents`, `~/Downloads`, or cloud-synced folders are indexed, cached as thumbnails, or silently uploaded to cloud backups.
2. **Cloud-sync & AI training creep:** Users routinely store tax returns, passports, medical PDFs, source-code secrets, legal drafts, and private photos in folders backed by iCloud, OneDrive, or Google Drive—or share them over chat/email—where policy changes, account compromises, or automated scanning expose plaintext.
3. **Full-disk encryption is no longer enough:** FileVault, BitLocker, and LUKS protect a *powered-off* laptop from physical theft. The moment you log in, every process on the machine—cloud sync daemons, Spotlight/Windows Search, AI desktop agents, browser upload pickers, and infostealers—sees every file in plaintext.
4. **The open-source portable container gap just widened:** **Picocrypt**—the closest modern, simple, single-file offline encryptor—was **officially archived by its author in August/September 2025** ([github.com/HACKERALERT/Picocrypt](https://github.com/HACKERALERT/Picocrypt)). Users who want a modern, actively maintained, audited-grade portable container with an approachable UI have no clear default.

### Primary Target Personas

| Persona | Core Job-to-be-Done | Why Current Tools Fail Them |
|---|---|---|
| **1. Privacy-conscious knowledge workers & developers** | Seal tax/ID docs, `.env`/recovery keys, client NDAs, or private notes into named, searchable local vaults that OS indexers, cloud sync, and desktop AI agents cannot read. | VeraCrypt feels like 2005 disk admin (requires admin/FUSE mounts, fixed volume sizes); `age`/GPG are CLI-only with no in-app preview; Cryptomator mounts plaintext virtual drives that OS/AI indexers can still crawl while mounted. |
| **2. Cross-device individuals (desktop + phone)** | Carry a single portable `.ctnr` file across Linux, macOS, Windows, Android, and iOS—unlocking and inspecting documents/media without extracting plaintext to disk or paying $30 for mobile. | Cryptomator charges **€29.99 / $29.99** for mobile ([cryptomator.org](https://cryptomator.org/)); VeraCrypt has no official modern mobile experience; `gocryptfs` is Linux-centric. |
| **3. Safe offline file handoff (journalists, lawyers, families, freelancers)** | Package a bundle of files into one password-protected `.ctnr` archive to send over untrusted channels (email, USB, cloud link) and let the recipient inspect it inside a clean viewer without leaving decrypted copies in `~/Downloads`. | Password-protected ZIPs leak filenames and use weak/legacy crypto by default; Picocrypt is archived and forces full decrypt-to-disk before viewing; Hat.sh is browser-only and limited by browser memory. |

---

## 2. Competitive Landscape (2025–2026)

Every closest alternative optimizes for a different point in the design space.

| Tool | Primary Model | Crypto Stack | In-App Zero-Disk Preview? | Portable Single File? | Cross-Platform & Mobile | Pricing / License | Key Limitation for Cryptainer's Niche |
|---|---|---|---|---|---|---|---|
| **Cryptomator** ([cryptomator.org](https://cryptomator.org/)) | Cloud-synced encrypted directory mounted as a virtual drive | AES-256-GCM / SIV + scrypt | No (mounts OS drive; apps read via FUSE/WinFsp/WebDAV) | No (directory tree of encrypted files) | Win/Mac/Linux + iOS/Android | Free desktop (GPLv3); **€29.99 / $29.99** mobile | Designed for cloud sync; mounted virtual drive exposes plaintext to OS indexers/AI agents; paid mobile apps. |
| **VeraCrypt** ([veracrypt.fr](https://www.veracrypt.fr/)) | Monolithic virtual disk image / partition encryption | AES / Serpent / Twofish (XTS) + PBKDF2/Argon2 | No (mounts OS block device) | Yes (fixed-size disk image) | Win/Mac/Linux (no official iOS/Android) | Free / Open Source (Apache 2.0 + TrueCrypt) | Requires kernel/FUSE drivers, pre-allocated fixed size, intimidating 2000s UI, no official mobile, awful UX for quick file bundles. |
| **Picocrypt** ([github.com/HACKERALERT/Picocrypt](https://github.com/HACKERALERT/Picocrypt)) | Standalone file/folder wrapper (`.pcrypt`) | XChaCha20-Poly1305 + Argon2id + Reed-Solomon | No (must decrypt to disk to view) | Yes (`.pcrypt`) | Win/Mac/Linux (community forks e.g. Picocrypt NG) | Free / Open Source (GPLv3) — **Original repo archived Aug/Sep 2025** | Archived upstream; no vault library/management, no in-app preview, no selective per-file decryption. |
| **CryFS** ([cryfs.org](https://cryfs.org/)) | Chunked encrypted overlay FS for cloud storage | AES-256-GCM / XChaCha20 + scrypt | No (FUSE mount) | No (chunk directory) | Linux/macOS/Windows (no official mobile) | Free / Open Source (LGPLv3) | CLI/FUSE oriented; no native GUI vault or mobile app; higher storage overhead for padding. |
| **gocryptfs** ([nuetzlich.net/gocryptfs](https://nuetzlich.net/gocryptfs/)) | Fast POSIX overlay filesystem | AES-256-GCM + scrypt | No (FUSE mount) | No (directory tree) | Linux primary (macOS/Win experimental; Android via 3rd-party DroidFS) | Free / Open Source (MIT) | Power-user CLI/FUSE tool; leaks file sizes and directory structure; not portable as a single archive. |
| **age / rage** ([age-encryption.org](https://age-encryption.org/)) | Modern GPG replacement for single-file encryption | ChaCha20-Poly1305 + scrypt / X25519 | No (CLI stream encrypt/decrypt) | Yes (`.age`) | All desktop OSes (CLI) | Free / Open Source (BSD-3) | CLI-only; encrypts single streams (requires manual `tar` for multi-file bundles); no vault UI or previews. |
| **Hat.sh** ([hat.sh](https://hat.sh/)) | Browser-based client-side file encryptor | XChaCha20-Poly1305 (libsodium WASM) + Argon2id | No (encrypt/decrypt download only) | Yes (single `.enc`) | Any browser | Free / Open Source (GPLv3) | Ephemeral web app; no local vault library, no multi-file browsing, depends on browser/hosting trust. |

### Evidence-Backed Gaps Cryptainer Can Own
No active, open-source tool currently combines all five of these properties:
1. **Zero-decrypt-to-disk inspection:** Open a container, browse files, preview images, PDFs, code, text, audio, and stream video *entirely in memory*—never leaving plaintext copies in `~/Downloads`, OS thumbnail caches, or Spotlight/Recall indexes.
2. **True single-file portability (`.ctnr`) + local vault library:** Manage containers locally like a calm native app, AND export any container as one self-contained `.ctnr` file that opens byte-for-byte on Linux, macOS, Windows, Android, and iOS—with **zero FUSE/kernel drivers** and **zero cloud accounts**.
3. **Selective per-file lazy decryption & fast incremental edits:** Unlike Picocrypt/age/tar archives, format v2 opens a 2 GB container in ~1 second (decrypting metadata only) and decrypts only the file you click, while edits copy retained ciphertexts verbatim.
4. **AI-era screen & capture shielding built in:** Native window content protection (`set_content_protected(true)` -> Windows `WDA_EXCLUDEFROMCAPTURE` / macOS `NSWindowSharingNone` + Android `FLAG_SECURE` + `allowBackup="false"`), shielding unlocked vaults from OS AI screen-recorders, screenshot scrapers, and cloud phone backups ([Tauri v2 Window API](https://v2.tauri.app/reference/javascript/api/namespacewindow/)).
5. **Free, open-source, genuinely offline mobile + desktop parity with craft-level UI:** Filling the gap left by Picocrypt's archival and Cryptomator's $30 mobile paywall with a calm, trustworthy, keyboard-first interface that feels like a precision vault instrument rather than a 2005 utility or a neon movie-hacker prop.

---

## 3. Offline-First AI Posture (Zero Telemetry, Zero Network)

Cryptainer's core promise is **100% offline, zero telemetry, zero network requests**. Any AI feature that phones home, requires an API key, silently downloads weights, or runs background telemetry destroys the product's trust.

### What Fits the Promise (And When)
| Idea | Fits 100% Offline? | Decision | Rationale |
|---|---|---|---|
| **AI-era defense (Screen Shield + Zero-Disk Preview + Zero-Index Vault)** | **Yes — 100% offline, zero model required** | **App V2 MUST-HAVE** | Directly answers *why Cryptainer matters now*: keep your crown-jewel files invisible to OS AI scrapers (Recall, Spotlight, cloud sync, desktop agents) and block screen capture when a vault is unlocked. |
| **"AI-Safe Redact / Scrub" metadata strip on import** (strip EXIF/GPS from photos, PDF author/producer metadata before sealing) | **Yes — deterministic local Rust, zero AI model** | **App V2 NICE-TO-HAVE / V2.1** | High real-world privacy value without multi-GB model weights. |
| **Offline-only Encrypted Full-Text & Semantic Search (local OCR / embeddings via opt-in local model)** | **Yes — ONLY if opt-in, user-supplied/local model, index stored encrypted inside container** | **Defer to App V3** | Bundling LLM/embedding weights bloats a 15 MB Tauri app to 500 MB–4 GB and tanks Android RAM. Needs format v3 encrypted search index first. Never bundle in V2. |
| **Cloud AI assistant / "Chat with your vault" via API** | **NO — violates core promise** | **PERMANENTLY REJECTED** | Sending decrypted vault contents to any remote endpoint contradicts Cryptainer's entire reason to exist. |
| **Background local daemon scanning user's disk to "suggest files to encrypt"** | **Risky — looks like spyware** | **PERMANENTLY REJECTED** | A privacy vault must never crawl directories the user didn't explicitly choose. |

**Bottom line on AI:** In **App V2**, Cryptainer's AI-era value proposition is **defensive sanctuary** ("your offline vault that OS AI, cloud sync, and screen-scrapers cannot see"), NOT stuffing an LLM chatbot into a file encryptor. Optional local-only semantic search/OCR inside unlocked containers belongs in **App V3** as an opt-in plugin once format v3 exists.

---

## 4. UX Direction & Brand Identity

### Diagnosing Current UX Problems (From the Audit)
1. **Identity crisis across three themes:** The app ships `PRISM` (light emerald glass), `CIPHER` (zinc dark emerald), and `TERMINAL` (a full-screen CRT green-on-black `TerminalShell` that displays `"connected"` and `"online"` with pulsing status dots—directly contradicting "100% offline"!). Meanwhile `design-system/cryptainer/MASTER.md` describes a completely different violet PRISM + Matrix CIPHER split, and `astro-landing` uses deep sea-abyss `#00100a` + `#00ff41` / `#38ffd0`.
2. **Trust-breaking friction:** A mandatory **1.8-second blocking splash screen** on every launch; broken contrast ratios (2.54:1 emerald primary buttons in light mode); emoji icons inside `ProgressBar`; silent `"0 files written"` green success banners on failed downloads; password strength bars shown on the *unlock* screen; and an external Google Fonts network import inside a "100% offline" app.
3. **Broken core workflows:** Users cannot add tags when creating a container (even though the vault has a tag filter bar), clicking "Back" in CreateWizard erases their files and name, changing Settings does not update Auto-Lock or default KDF preset, code files fall back to Hex dump because `guessMime` only knows 15 extensions, and Activity Log is unreachable on mobile.

### App V2 Design Direction: "Precision Vault Instrument"
Cryptainer should feel like **a physical Swiss/aerospace safe paired with Linear-grade clarity**—calm, tactile, zero gimmicks, unmistakably engineered for trust.

- **Retire the 3-theme split → Ship 2 cohesive, WCAG AA+ themes** aligned with `astro-landing`'s brand DNA:
  - **Vault Light ("Alabaster"):** Warm archival stone surface (`#F6F4EF`), crisp solid white cards (`#FFFFFF`), deep slate ink (`#0F172A`), accessible forest-emerald accent (`#047857`, contrast ≥ 5.4:1 with white text), crisp 1px structural borders, zero muddy low-contrast glass.
  - **Vault Dark ("Abyss"):** Deep sea-obsidian surface (`#070D0B` — harmonized with `astro-landing`'s `#00100a`/`#06140e` abyss identity without gimmicky CRT scanlines!), elevated slate-pine cards (`#0E1714`), crisp mist ink (`#ECF5F0`), luminous mint-emerald accent (`#10D48E` on dark surfaces, dark ink `#04140E` on solid accent buttons -> contrast ≥ 9.5:1), amber (`#F59E0B`) for warnings/locks, coral-crimson (`#F43F5E`) for destructive actions.
  - **For power/terminal lovers (replacing `TerminalShell`):** A fast, keyboard-first **Command Palette (`⌘K` / `Ctrl+K`)** and optional **Compact Table / Monospace Density toggle** inside the unified shell—delivering genuine CLI speed (`open`, `new`, `import`, `lock all`, `export`, `settings`) without maintaining two diverging UI trees or displaying fake `"online"` chrome.
- **Typography (100% local, zero network requests):** Self-hosted/bundled WOFF2 (or system UI stack fallback when offline/prototype): clean geometric sans for UI + monospace (`tabular-nums`) strictly for cryptographic metadata (sizes, SHA-256 fingerprints, KDF parameters, hex offsets, timestamps).
- **Information Architecture:**
  - **Desktop (≥ 1024px):** Persistent left rail (Vault, Activity Log, Settings, Lock All button + offline/shield status badge) + spacious main workspace with inline search, tag filter pills, sort, and view toggle (Cards / Table). Clicking a container opens a **full workspace view or clean drawer/sheet** (not a cramped nested modal inside a modal!) with dedicated panes for Unlock → File Browser + Split Preview → Edit → Export/Download.
  - **Mobile (< 768px):** Top compact bar with search + bottom 4-tab bar (`Vault`, `+ New`, `Activity`, `Settings`) — every feature reachable with one thumb, 44×44px minimum touch targets, safe-area inset aware, bottom-sheet modals.
- **Signature Trust Signals (Honest, Not Theatrical):**
  - Permanent **"Offline · No Network"** and **"Screen Shield Active"** indicator in the status bar (reflecting actual CSP + `set_content_protected` state).
  - Real, smooth, **byte-accurate progress** with throughput & cancel support.
  - Clear **Integrity Verified** badge (GCM auth + blob SHA-256) and **Locked / Unlocked session indicator** with visible countdown / one-click **Lock All** (`Ctrl+Shift+L`).
  - Zero artificial splash screen—instant launch into the vault (or a calm First-Run Welcome screen when 0 containers exist).

---

## 5. Ruthless Scope Cut: Must-Have vs Nice-to-Have vs Cut/V3

### App V2 — MUST-HAVE (Ship-blocking)
1. **Security & correctness baseline:** Fix path traversal in `download_files`, fix silent empty download results, fix unchecked integer casts & overflows, fix Windows `save_edits_v2` open-handle rename bug, fix partial `.ctnr` cleanup on failed export, fix `CachedFile` real `Zeroizing<Vec<u8>>` + LRU `get()` bug, constant-time key verification, validate `.ctnr` KDF bounds on import, remove external Google Fonts & lock CSP to `'self'`.
2. **True streaming I/O & binary IPC:** Stream container create/edit directly to temp file (constant ~8 MB RAM instead of 2× container size); move all crypto/KDF/I/O onto `spawn_blocking`; replace JSON `number[]` file transfer with `tauri::ipc::Response` + custom `vault://` protocol with HTTP `Range` support for smooth video/audio streaming; stop double-unlocking after edit.
3. **100% backward compatibility:** Read format v1 (with safe transactional v1→v2 migration) and format v2 (both whole-file and chunked, including legacy wrong-offset recovery) in local vault and `.ctnr` files.
4. **AI-era local defense:** Desktop `set_content_protected(true)` (opt-out toggle in Settings for screensharing), Android `FLAG_SECURE` + `android:allowBackup="false"`, auto-lock on idle AND OS sleep/minimize/background, reactive Settings store.
5. **Android SAF & cross-platform parity:** Proper Android `content://` URI reading via `tauri-plugin-fs` / Android ContentResolver (remove `MANAGE_EXTERNAL_STORAGE`), remove dead deps (`secrecy`, `anyhow`, `react-dropzone`, `tauri-plugin-shell`), add GitHub Actions CI + release pipelines for Linux, Windows, macOS, and Android.
6. **Clean App V2 UI/UX:** Unified 2-theme system (Light "Alabaster" + Dark "Abyss", WCAG AA+ contrast), instant launch (no fake splash), First-Run onboarding, working Tags in Create + Edit, preserved wizard state on Back, expanded MIME/code detection (40+ extensions), accessible modals (focus trap, `role="dialog"`, Escape, keyboard nav), Command Palette (`⌘K`), Activity Log accessible on mobile, error boundary, honest `zxcvbn`-grade password strength meter (on Create only, never Unlock).

### App V2.1 — NICE-TO-HAVE (Post-V2 fast follow, not blocking V2.0)
- Container rename, tag editing, and password change (re-wrap/re-encrypt) without recreating the container.
- Drag-and-drop file addition on desktop (using Tauri native `onDragDropEvent` which provides real filesystem paths—NOT browser `react-dropzone`!).
- Optional EXIF/metadata scrubber when importing images/PDFs.
- Biometric / OS keychain quick-unlock (explicitly opt-in, off by default so pure password-only threat model remains default).
- In-container folder hierarchy (stored in `FileMetadata.name` as normalized virtual paths, backward-compatible if sanitized properly on extract).

### CUT / Deferred to App V3 (Explicitly OUT of App V2)
- **Format v3** (AEAD-chained STREAM chunks with domain-separated AAD, encrypted SQLite metadata index via SQLCipher, keyfile + FIDO2/YubiKey `hmac-secret` support, deniable/decoy containers).
- **Optional 100%-offline local AI** (user-installed local OCR / semantic search over unlocked container contents, storing index encrypted inside format v3).
- **Cloud sync / P2P sync** (users can already put exported `.ctnr` files in Syncthing/Drive; building sync infrastructure undermines simplicity).
- **Multi-user / shared team server / accounts** (permanently out of scope).
- **Third "CRT Terminal" theme (`TerminalShell`)** (cut permanently in favor of the unified shell + Command Palette + compact table view).
- **iOS App Store release** (scaffolding & build verification in V2 if Apple signing certs exist; full App Store submission gated on owner Apple Developer account decision).

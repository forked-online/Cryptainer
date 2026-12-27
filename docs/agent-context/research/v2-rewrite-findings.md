# Findings behind the V2 rewrite plan

2026-12-28, at `4ea6238`. Sources: my own reading and tests, plus seven read-only research agents. **Checked** means I confirmed it by running something or reading the code. **Reported** means an agent found it with a source and I did not re-check it. Unless noted, line numbers are in `src-tauri/src/commands.rs`.

## Experiments
| ID | Result |
|---|---|
| E1 | A container written in one pass with space-padded metadata opens with today's `stream_verify_header`, `decrypt_section` and `decrypt_file`. Five files, including empty and multi-chunk. **Checked** |
| E2 | AES-GCM on the laptop: 1,460 MB/s with hardware, 109 MB/s in software. SHA-256: 1,718 MB/s. **Checked** |
| E3 | The v1.0.0 APK's arm64 library contains no `aese`, `aesmc` or 128-bit `pmull`, and no `sha256h`. Building with `aes_armv8` and `polyval_armv8` adds the AES ones. Phone speed not measured. **Checked** |
| E4 | Key derivation on the laptop: Fast 10 ms, Standard 75, High 218, Paranoid 587. **Checked** |

## Data loss and lock-out
| ID | Finding | Status |
|---|---|---|
| D1 | Edit: new file in place (938), database update fails (942), session keeps old metadata. A retry reads retained files at the wrong offsets, unauthenticated, and commits the damage if files had been removed | Checked by reading |
| D2 | Two overlapping saves: same corruption, and both use one temporary path (960) | Checked by reading |
| D3 | Edit copies retained data without authenticating it, then gives it a fresh SHA-256 | Checked by reading |
| D4 | Crash between file rename and database update, in edit or v1 migration (329 to 336): container never opens again | Checked by reading |
| D5 | Import in v1.0.0: `header.id` goes into the file path unchecked. It can write outside `blobs/` or overwrite an existing container | Checked by reading |
| D6 | Import on `main`: an uppercase UUID passes the duplicate check and truncates the existing file on case-insensitive disks (Windows, default macOS) | Checked by reading |
| D7 | Import: any database error counts as "not a duplicate" (1110); the later cleanup can delete a live container | Checked by reading |
| D8 | Save copies: a stored file name can write outside the chosen folder; missing IDs are dropped and shown as success | Checked; reproduced by the earlier audit |
| D9 | No fsync anywhere. Failed exports leave a partial file that blocks a retry | Checked by reading |

## Android
- `main` passes picker addresses to `std::fs::File::open`. Create, import and export fail. Reported from plugin sources; I confirmed the `File::open` side.
- Tauri 2.10.3 exits the process when the activity is destroyed. 2.13 adds `ActivityRequested`. Reported; I confirmed the release note.
- Default save folder is the app-private external folder. No folder picker on mobile. Reported.
- The release APK is signed `CN=Cryptainer`, SHA-256 starting `2d236227`. No matching keystore found under the home folder. Reported.

## Corrections to earlier statements
- "A short password fails with no message" is wrong. `vaultStore` sets an error and `App.tsx` shows it above the dialog. The fault is that it comes after the whole file transfer.
- "The app contacts Google Fonts" is probably wrong. `style-src 'self' 'unsafe-inline'` should block the import. Not confirmed by running.
- `SessionStoreV2` does have `lock_all`; one agent doubted it.

## Platform limits
- Linux: no safe streaming of large decrypted video (WebKitGTK reads the whole body; loopback playback may buffer to `/var/tmp`). Reported.
- Windows: a hidden window has no taskbar button. GNOME has no tray without an extension. macOS screenshot hiding is unreliable. Reported.
- WebView2, WKWebView and Android can stream ranges; Android needs wry 0.57.1 or later, which Tauri 2.13 includes. Reported.
- `pdfjs-dist` must be 6.2.108 or later (CVE-2026-16633). Reported.

## Measured while building (2026-12-28, laptop, debug build with optimised crypto)
| What | Result |
|---|---|
| 20 files x 600 MB in one container | Lock 69 s including the full check, peak memory 72 MB |
| Unlock that 12 GB container | 0.10 s, 1 MB read |
| Play two of the videos with seeking (core only) | Peak 29 MB, slowest 64 KB step 6.3 ms |
| 60 kills at random moments during edits | Every time the container opened, old or new version complete, leftovers swept |

**S4, Linux video (WebKitGTK 2.54.3, GStreamer 1.28.9).** `media:` scheme: fails, error 4. `http://127.0.0.1` with ranges and `preload="metadata"`: plays and seeks a 230 MB file, web process at 130 to 143 MB, no file created in `/var/tmp` or `/tmp` (inotify with a positive control, and `/proc/*/fd` sampling). `preload="auto"` was not tested and must not be used. Other WebKitGTK versions, such as one bundled in an AppImage, are untested.

**Codecs.** This laptop has no `gst-plugins-good` or `gst-libav`, so no WebKitGTK app on it can play MP4. The tests used the signed Arch packages unpacked in `/tmp`. The app must say so clearly, and packages must depend on them.

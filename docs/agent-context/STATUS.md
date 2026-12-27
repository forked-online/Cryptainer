# Status

## Now
V2 is built on `feature/v2-core`: new core crate, app layer, interface, Android side, docs, CI.

## Next
1. Get CI green on Windows and macOS. Neither has ever been compiled or run.
2. Owner tries it on a real phone (debug APK) and on Linux.
3. Owner decides about the Android signing key: [BLOCKERS.md](BLOCKERS.md).
4. Release 2.0.0. `v1.0.1` is a separate branch, see the ledger.

## Open questions
- Android key: find it, or ship under a new app ID?

## Ledger
### 2026-12-28
**Ran for real, Linux** (debug build, virtual screen; codecs supplied by hand):
- 14 files, 2.2 GB: locked in 6 s, unlocked in 0.15 s, two videos ready in 0.30 and 0.15 s, app at most 97 MB and page 152 MB.
- Edit, stop, save copies (byte-identical), export, import, duplicate import refused, check, automatic lock, activity.
- Closing the window mid-job hides it; starting the app again shows it; when done it notifies and exits by itself.
- Killed mid-export: the next start says so.
- A vault made by the **real v1.0.0 program** opened, read back byte for byte, was edited and exported. The reverse fails as expected: 1.0.0 can't read files written by 2.0.

**Ran for real, Android 15 emulator** (web view 124):
- Real system pickers. 6 files, 922 MB, locked while the app was swiped away after 5%; notification kept counting; copies byte-identical.
- Unlock 0.2 s, video ready 0.1 s, app about 118 MB (PSS). Screen off locks. Force-stop mid-edit leaves the old version and says so.
- Release build (code shrinking on, no internet permission) picks, locks, unlocks and previews.

**Found and fixed while running it:** notification frozen after swiping the app away (Tauri plugin calls need a window; jobs now use `Background.kt` over JNI) · Back closed the app from the second screen · crash on leaving the Android app · keyboard covered the form · password box not focused on step 2, so typing was lost · a killed export blocked later exports to the same name.

**v1.0.1** (`fix/v1.0.1`, from the released tag, not from `main`): import can no longer write outside the vault, copies stay in their folder, no remote fonts, 8-character check up front. 37 tests pass. The packaged app was not run. The owner tags and releases it; Linux can go now, Android needs the key.

**Core tests:** 20 files of 600 MB (12 GB): peak 72 MB while locking, 29 MB while playing. 60 kills during edits: always a container that opens.

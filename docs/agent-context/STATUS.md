# Status

## Now
[2.0.1](https://github.com/forked-online/Cryptainer/releases/tag/v2.0.1) is public for Linux and Android, built from `c53feac` (PR #49). It only renames the Android app.

## Next
1. The owner backs up the Android key.
2. Someone runs the app on Windows and macOS. Until then there are no downloads for them.
3. An outside review of the encryption.

## Open questions
None.

## Ledger
### 2026-12-31
- **2.0.1 published.** The signed APK was installed over the published 2.0.0 on the Android 15 emulator: same certificate, named "Cryptainer", the 2.0.0 container still listed.
- The owner tested 2.0.0 and reported that everything works. The device wasn't recorded.
- The emulator itself crashes with `-gpu swiftshader_indirect` when the app opens. `-gpu host` works.
- **2.0.0 published.** All downloads fetched without signing in and match `SHA256SUMS`. The published AppImage and the program inside the `.deb` were started on a virtual screen; the APK is the file that ran on the Android 15 emulator. Not tried: installing the `.deb`, playing video in the AppImage, Android 7 to 14, a real phone.
- The first `v2.0.0` tag (`a95d561`) and its draft were replaced before publishing, for the false "couldn't start" message.
- Owner tried the test app on a real phone and reported it fast. No timings or phone model were recorded.
- CI passed on Linux, Windows, macOS and Android before the merge.
- **Moving off Android 1.0.0, tested with the released APK on an Android 15 emulator:** Export fails with "No such file or directory" and leaves a 0-byte file. Download works, byte-identical, into the app's private folder, which goes away with the app. The folder can't be changed. Hence [the guide](../MOVING-FROM-1.0-ANDROID.md).
- **Release review by GPT-6.3 Astra, all findings confirmed.** Fixed with failing tests first: Check could call a container intact after its file list went bad on disk; an old file damaged after it was viewed could be re-saved as good; an unlock under way survived automatic locking; failed imports and copies were announced as done; job results kept showing file names after locking; containers with over 10,000 files from 1.0.0 didn't open.
- **Found on the emulator, in both builds:** after leaving with Back and opening the app again, Back closed the app from every screen and screenshot protection was off. Tauri's plugins keep the first window. Each window now handles both itself.
- **Found on the emulator:** PDFs stayed blank in web view 124: pdf.js 6.5 needs newer browser functions. It now uses its `legacy` build.
- **Found on the emulator:** dragging a video's seek bar switched apps, then, once clear of Android's home gesture, swiped to the next file. Web views before 136 don't tell the page about the navigation bar, so `MainActivity` now does. The timeline keeps sideways drags with `touch-action`.
- **Found by running the Linux package from the draft release:** "Cryptainer couldn't start" replaced the launch animation, then the app opened. Tauri's notification plugin has a refused request at every start on a computer, and the message took any failed promise for a failed start. Now only errors count.
- **Release build on the emulator:** photo, PDF and video previews; three saved copies byte-identical (232 MB); export; Back and screenshot protection after reopening; the launch animation filmed without a jump or flash.
- The Android key for 1.0.0 was never found. A new one was made; the owner holds it and must back it up.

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

**v1.0.1** (`fix/v1.0.1`, from the released tag, not from `main`): import can no longer write outside the vault, copies stay in their folder, no remote fonts, 8-character check up front. 37 tests pass. The packaged app was not run. Never released: 2.0.0 has the same fixes.

**Core tests:** 20 files of 600 MB (12 GB): peak 72 MB while locking, 29 MB while playing. 60 kills during edits: always a container that opens.

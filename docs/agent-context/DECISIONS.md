# Decisions

Newest first.

- 2026-12-31: The Android app is called "Cryptainer", as the owner asked. 2.0.0 was "Cryptainer 2" to keep it apart from the old app; now the icon (white or dark grey) and the moving guide do that. The app ID is unchanged.
- 2026-12-31: Swiping between files is the browser's own scroll snapping (`Pager.tsx`), not touch code, so players and wide code keep their gestures. Only the nearest files exist, and only pictures up to 12 MB load ahead.
- 2026-12-31: The launch animation runs from `public/splash.js`, outside the bundle. SMIL waits for the load event, so for the whole app. Each part that swims is an HTML layer, not an SVG group, so it moves smoothly while the app loads. If the first frame of `src/assets/splash.html` changes, `ic_splash.png` must be rendered again.
- 2026-12-31: The Android window changes colour only after the page has drawn (`postVisualStateCallback`), and the system splash is removed without its fade. Otherwise the launch flashes pale.
- 2026-12-31: The app icon keeps the original whale, on graphite. The owner turned down a redrawn whale. Source: `src-tauri/icons/source/`.
- 2026-12-31: Android's Back button and screenshot protection live in `MainActivity.kt`. Tauri's `back-button` event and plugins stay tied to the first window of the process.
- 2026-12-31: The Android release is a new app, `online.forked.cryptainer`, with a new key. The key that signed 1.0.0 is lost, so Android can't update that app. Debug builds keep `com.cryptainer.app`, which `tauri android dev` expects.
- 2026-12-31: The Android key stays on the owner's machine. GitHub builds only the Linux packages.
- 2026-12-31: Releases are Linux and Android. Windows and macOS wait until someone has run them.
- 2026-12-28: Android jobs talk to the system through `Background.kt` and JNI, not Tauri plugin calls, which need a window.
- 2026-12-28: Release builds for Android have no internet permission.
- 2026-12-28: Linux plays video through a local server on `127.0.0.1` with random addresses. WebKitGTK can't play from a custom scheme.
- 2026-12-28: Automatic locking runs in Rust, so it works while the page is asleep.
- 2026-12-28: A damaged container still opens, names what is damaged and lets the rest be saved.
- 2026-12-28: No tray on Linux: the library aborts the app when the desktop has none.
- 2026-12-28: Standard stays the default protection level. No password-strength library.
- 2026-12-28: PR #32 stays unmerged: it only adds a generated file.
- 2026-12-28: React stays at 18.
- 2026-12-28: Owner: Native design on every platform, full feature parity with 1.0.0.

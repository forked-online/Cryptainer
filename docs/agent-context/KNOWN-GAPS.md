# Known gaps

## Never run
- **Windows and macOS by hand.** CI compiles them and runs the tests. Tray icon, drag and drop, dialogs and playback are untested there.
- **On a real phone:** measured speed, ten minutes of screen off, battery savers that kill apps, files picked from Drive. The owner used the app on one and reported no problems.
- 32-bit Android phones: there is no build for them.
- Moving files off Android 1.0.0 over a real USB cable. The folder and its contents were checked with adb.
- Video playback on WebKitGTK versions other than 2.54, and the packaged AppImage, deb and rpm.
- A screen reader. Keyboard-only use and contrast are tested.

## Behaviour to know about
- Linux needs GStreamer "good" and "libav" for MP4. The deb asks for both. The rpm asks only for "good", because Fedora ships no libav build for H.264; the app explains when it can't play.
- Containers made or edited by 2.0 don't open in 1.0.0.
- Free space is not checked before a job. A full disk stops it with a clear message and leaves nothing behind.
- A killed export or copy leaves a `.part` file in the folder the user picked. On Android it can leave an incomplete file under the final name, because not every file provider can rename. The next start mentions both.
- Android can't confirm that a cloud provider, such as Drive, finished uploading a saved file.
- Locking wipes the key once nothing uses it. A job saving copies keeps it until it ends. Data already handed to the web view is freed, not wiped.
- No highlighting for Java, C#, Ruby, PHP, Scala, R, shell and Sass: shown as plain text with line numbers.
- Web addresses on the About page are text to copy, not links: the app opens nothing online.
- The launch animation crashes the Android emulator itself under `-gpu swiftshader_indirect` (twice, same address in qemu). It runs with `-gpu host`. Not seen on real graphics hardware.
- Android 7 to 11 and three-button navigation were not tried with the launch animation.
- An older copy of a container put back by someone else opens normally.

## Shortcuts in code (`ponytail:`)
- `crates/cryptainer-core/src/format.rs`, `read_v1`: a format 1 container is unpacked in memory while it is rewritten. Fine for the small ones that exist. If a large one turns up, stream the JSON instead.

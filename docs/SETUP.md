# Development

Needs Node.js 22.13 or newer and stable Rust.

```bash
# Arch
sudo pacman -S --needed base-devel webkit2gtk-4.1 librsvg libayatana-appindicator gst-plugins-good gst-libav
# Debian, Ubuntu
sudo apt install build-essential libwebkit2gtk-4.1-dev librsvg2-dev libayatana-appindicator3-dev \
  gstreamer1.0-plugins-good gstreamer1.0-libav
```

The GStreamer packages are what plays MP4 video on Linux. Without them the app says so instead of playing.
macOS needs the Xcode command line tools; Windows needs the MSVC build tools and WebView2.

```bash
npm install
npm run tauri dev      # the app
npm run dev            # only the interface, with sample data: http://localhost:1420/?os=android
npm run tauri build    # packages, in target/release/bundle
```

`?os=` takes `linux`, `windows`, `macos` or `android`.

## Android

Needs JDK 21, the Android SDK and an NDK, with `ANDROID_HOME` and `NDK_HOME` set. The project in
`src-tauri/gen/android` is part of the source: **don't run `tauri android init`**, it would replace our Kotlin code.

```bash
npm run tauri android dev
npm run tauri android build -- --apk
```

`.cargo/config.toml` turns on the phone's AES instructions. Without it, encryption falls back to a slower software version.

## Checks

```bash
npm run build && npm test
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

- `cargo test -p cryptainer-core --test memory` measures peak memory. `VIDEO_MB=600` makes the files bigger.
- `cargo test -p cryptainer-core --test crash` kills a process in the middle of edits, again and again.
- After changing data sent to the page: `UPDATE_CONTRACT=1 cargo test -p cryptainer contract`, then `npx tsc --noEmit`.

## Release

The version lives in `package.json` and in `Cargo.toml` under `[workspace.package]`. Tauri reads the first. A test
checks that they match, that the download links do too, and that [CHANGELOG.md](../CHANGELOG.md) has an entry.

1. Set the version in both and in the download links of `README.md` and `astro-landing/src/pages/index.astro`. Run `npm install --package-lock-only` and `cargo check`, date the changelog entry, and merge that.
2. Tag the merged commit and push the tag: `git tag v2.0.0 && git push origin v2.0.0`. A workflow builds the Linux
   packages on GitHub and puts them in a **draft** release.
3. Build and sign the Android app on the machine that holds the key:
   ```bash
   npm run tauri android build -- --apk --target aarch64 x86_64
   ```
   It needs `src-tauri/gen/android/keystore.properties` with `storeFile`, `storePassword`, `keyAlias` and `keyPassword`.
   Git ignores that file. Check the result with `apksigner verify --print-certs`.
4. Add it to the draft as `Cryptainer-android.apk`, and its checksum to `SHA256SUMS`. The names must stay the same: the
   README and website link to them.
5. Try the files from the draft, then publish it.

**Back up the Android key and its password.** Without them nobody can ever update the installed app. That already
happened once: 1.0.0's key was lost, so 2.0.0 had to become a new app.

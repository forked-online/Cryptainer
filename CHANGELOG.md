# Changelog

All notable changes to Cryptainer are documented here.

## 2.0.1 (2026-12-31)

**Android:** the app is now called Cryptainer, not "Cryptainer 2". It updates 2.0.0 and keeps your containers.
If you still have the 1.0 app, tell them apart by the icon: the old one is white, the new one dark grey.

Nothing else changed.

## 2.0.0 (2026-12-31)

Rebuilt from the ground up. Containers from every earlier version still open.

**Android:** this is a new app beside the old one, not an update. [Move your files](docs/MOVING-FROM-1.0-ANDROID.md)
before you remove the old app.

**Before you update:** 1.0.0 can't open containers made or edited by 2.0. Update every device you move
`.ctnr` files between. The old list is saved as `cryptainer.before-v2.db` in the data folder.

### New
- An estimate of how long locking will take, before you start.
- Progress with time left. It keeps running when you close the window or swipe the app away, and tells you when it's done.
- Stop any job. Nothing is left half-written.
- Swipe to the next or previous file while looking at one, or jump to any file from the drawer. On a computer, use the arrow keys.
- Large videos and audio play and skip without filling memory. A file locked by 1.0 is read through once first.
- Check a container for damage.
- Search inside your list, activity history, and tags you can change later.
- A graphite background for the app icon, and a short launch animation: the whale swims, takes a crate and locks it. Tap or press a key to skip it.
- On Android, nothing you tap sits under the system's own bars, so moving along a video can't switch apps.
- Looks at home on Linux, Windows, macOS and Android. Works with only a keyboard.

### Safer
- A new version of a container is read back and checked before it replaces the old one.
- An imported file can no longer write outside the app's folder or overwrite another container. **1.0.0 has this hole.**
- Automatic locking keeps working when the page is asleep, and on Android also when the screen turns off.
- Saved copies never replace an existing file, and their names are made safe.
- The app loads nothing from the internet. Fonts used to come from Google.

## 1.0.0 (2026-06-27)

First public release, for Linux and Android. The app inside calls itself 0.1.0.

- Containers with AES-256-GCM and Argon2id, at four protection levels.
- Previews for images, video, audio, PDF, text and code, and a byte view.
- Export and import as `.ctnr`, tags, search, automatic locking.
- Every file is sealed on its own, so a container opens without decrypting all of it. Containers from before 1.0.0 are converted when first unlocked.

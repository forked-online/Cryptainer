# Moving from 1.0 on Android

Cryptainer 2 installs as a **new app next to the old one**. It can't update the old app or see its containers, because the
key that signed 1.0 was lost. Your files have to be moved once, by hand.

**Don't uninstall the old app until you've opened your files somewhere else.** Uninstalling deletes its containers and
everything it downloaded.

**Don't rely on Export in the old app.** On Android it fails and leaves an empty 0-byte `.ctnr` file.

## Steps

You need a computer and a USB cable.

1. In the **old** app, open a container, tap **Download**, then **Download All**. The copies are **not encrypted**.
2. Connect the phone to the computer and choose **File transfer** on the phone.
3. On the computer, open `Android/data/com.cryptainer.app/files/Download` in the phone's storage and copy everything to the computer.
4. Open a few of the copies, and compare the number of files with the old app.
5. Copy them back to a normal folder on the phone, such as `Download`.
6. In **Cryptainer 2**, make a new container from them. Open it and check your files.
7. Repeat for each container. Then uninstall the old app and delete the unencrypted copies from the phone and the computer.

If your computer doesn't show that folder, stop and [open an issue](https://github.com/forked-online/Cryptainer/issues/new).
Nothing is lost while the old app stays installed.

Tested with 1.0.0 on Android 15 in an emulator: Export fails as described, and the downloaded copy matches the original
exactly. Step 3 was done with developer tools, not a USB cable.

On Linux none of this is needed: 2.0 opens your existing containers.

# Moving from 1.0 on Android

Cryptainer 2.0 and later install as a **new app next to the old one**. The new app can't update the old one or see its
containers, because the key that signed 1.0 was lost. Your files have to be moved once, by hand.

**Both apps are called Cryptainer. Tell them apart by the icon:** the old app's whale is on white, the new app's is on dark
grey. (Version 2.0.0 was called "Cryptainer 2".)

**Don't uninstall the old app until you've opened your files somewhere else.** Uninstalling deletes its containers and
everything it downloaded.

**Don't rely on Export in the old app.** On Android it fails and leaves an empty 0-byte `.ctnr` file.

## Steps

You need a computer with enough free space and a USB cable. Do **one container at a time**, so files from two containers
never mix.

1. On the computer, make a new empty folder for this container.
2. Connect the phone and choose **File transfer** on it. On the computer, open
   `Android/data/com.cryptainer.app/files/Download` in the phone's storage. If anything is in there from before, move it
   to another folder on the computer first, so this folder is empty.
3. In the **old** app, open the container, tap **Download**, then **Download All**. Wait for the result. It must say that
   **every** file was written. If any file failed, free up space and start this step again with an empty folder.
   These copies are **not encrypted**.
4. Copy everything from the phone's folder into the container's folder on the computer.
5. Compare with the file list in the old app: **every name, and every size**. Counting isn't enough.
6. In a normal place on the phone, such as `Documents`, make a new empty folder and copy the files into it.
7. In the **new** app, make a new container from that folder. Open it, compare the names and sizes again, look at your
   files, and run **Check container**.
8. **Export** the new container and keep the `.ctnr` file somewhere other than this phone.

Only when **every** container has been through all eight steps: uninstall the old app (**white** icon), then delete the unencrypted copies
from the phone and the computer.

If your computer doesn't show that folder, stop and [open an issue](https://github.com/forked-online/Cryptainer/issues/new).
Nothing is lost while the old app stays installed.

Tested with 1.0.0 on Android 15 in an emulator: Export fails as described, and the downloaded copy matches the original
exactly. Copying from the phone was done with developer tools, not a USB cable.

On Linux none of this is needed: 2.0 opens your existing containers.

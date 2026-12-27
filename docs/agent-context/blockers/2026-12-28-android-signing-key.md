# Android signing key is missing

**Stops:** publishing any Android update that installs over v1.0.0.

The released APK is signed by `CN=Cryptainer` (SHA-256 starts `2d236227`, ends `d189`). The keystore was not
found on the laptop, on `agent-hub`, or among the GitHub secrets.

**Clears it, either:**
1. The owner finds the keystore (old machine, backup, password manager). Restore it and `keystore.properties`, never commit it.
2. The owner accepts a new app ID. It installs beside the old app, and files have to be moved by hand *before* the old
   app is removed. The plan's section 8 has the route to test first.

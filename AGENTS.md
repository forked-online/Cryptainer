# Cryptainer: rules for coding agents

Offline app that locks files in encrypted containers. Rust core, Tauri 2, React 18. Linux, Windows, macOS, Android.

## Start here
- [docs/agent-context/STATUS.md](docs/agent-context/STATUS.md): what's going on now. Read first.
- [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md): where things live. [docs/CRYPTO.md](docs/CRYPTO.md): format and encryption. Read it before touching `crypto.rs` or `format.rs`.
- [docs/agent-context/KNOWN-GAPS.md](docs/agent-context/KNOWN-GAPS.md): what's untested or cut short.

## Never
- Break reading of any released container or `.ctnr` file. `crates/cryptainer-core/tests/old_containers.rs` guards this.
- Edit a released file in `crates/cryptainer-core/migrations/`. Add a new one.
- Write decrypted data to disk, except where the user asked for a copy. Log passwords, keys or file names.
- Add network access, telemetry, remote fonts or scripts to the app, or `INTERNET` to the main Android manifest.
- Change `identifier` in `tauri.conf.json`: it decides where desktop vaults live. Or the release `applicationId`: Android would treat it as a different app.
- Run `tauri android init`. It overwrites our Kotlin code.
- Commit a keystore, `keystore.properties` or any secret.
- Trust a size, ID or name from a container file. Bound it before allocating; use `try_into`, not `as`.
- Replace a container in place. Write a new file, check it, then switch, as `vault.rs` does.

## How to work
- Branch and open a pull request; don't push to `main`. Conventional Commits.
- Bug fix: failing test first. Don't weaken a test to make it pass.
- Ask before adding a dependency.
- Keep encryption and storage in `crates/cryptainer-core`, with no Tauri in it. Commands in `src-tauri` stay thin.
- A job outlives the Android window: anything it needs goes through `Background.kt`, not a Tauri plugin call.
- A deliberate shortcut gets a `ponytail:` comment and a line in `KNOWN-GAPS.md`.
- Update `docs/agent-context/` when the state or a decision changes, not for every edit.

## Before saying it's done
```bash
npm run build && npm test
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
```
- Changed what Rust sends the page? `UPDATE_CONTRACT=1 cargo test -p cryptainer contract`, then `npx tsc --noEmit`.
- Changed something visible? Run the app and use it. `npm run dev` with `?os=android` shows only the interface.
- Name what you didn't test.

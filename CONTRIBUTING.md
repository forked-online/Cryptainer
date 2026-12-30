# Contributing

Bug reports, ideas, testing on devices we don't have, and code are all welcome.

**Found a security weakness?** Don't open an issue. Follow [SECURITY.md](SECURITY.md).

## Report a bug

[Open an issue](https://github.com/forked-online/Cryptainer/issues/new) with your system, the app version, what you did, and what happened.
Never attach a container together with its password, or a real private file.

## Change the code

1. Set up with [docs/SETUP.md](docs/SETUP.md). [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) shows where things live.
2. For anything large, open an issue first so nobody does the work twice.
3. Branch from `main`: `feature/…`, `fix/…` or `chore/…`.
4. Fixing a bug? Start with a test that fails because of it.
5. Run the checks in [docs/SETUP.md](docs/SETUP.md#checks). CI runs them on Linux, Windows and macOS, and builds for Android.
6. Open a pull request that says what changes for the user and how you tested it.

Commit messages follow [Conventional Commits](https://www.conventionalcommits.org/), such as `fix: keep the hint after an edit`.

## Things that must stay true

- Every container ever released still opens.
- Unencrypted file contents are written to disk only when the user asks for a copy.
- The app makes no internet connections.
- A crash at any moment leaves a container that opens.

Rules for coding agents, useful to people too, are in [AGENTS.md](AGENTS.md).

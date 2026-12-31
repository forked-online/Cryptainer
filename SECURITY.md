# Security

## Report a weakness

Please report it privately: [open a private report](https://github.com/forked-online/Cryptainer/security/advisories/new).
Don't open a public issue. Say which version you used, the steps, and what an attacker could do.
Never send a real container or password.

This is a small volunteer project, so there's no bounty and no promised reply time.

## Supported versions

| Version | Fixes |
|---|---|
| 2.x | Yes |
| 1.0.0 and older | No. Please update |

**1.0.0 has a known hole:** importing a `.ctnr` file made by an attacker can write outside the app's folder or replace
one of your containers. Don't import files from other people in 1.0.0. It's fixed in 2.0.0.

## What it's meant to protect

[docs/CRYPTO.md](docs/CRYPTO.md) lists what is encrypted, what isn't, and the attacks it doesn't stop.
There has been no outside audit.

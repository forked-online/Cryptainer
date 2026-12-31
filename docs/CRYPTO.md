# Encryption

| | |
|---|---|
| Encryption | AES-256-GCM, 12-byte random nonce and 16-byte tag for every sealed piece |
| Key | Argon2id (version 0x13) of the password and a random 16-byte salt per container |
| Randomness | The operating system |
| Wiping | The key and the core's decrypted buffers are cleared when dropped. Copies handed to the page or a player are not |

There is one key per container and no recovery. Nothing on disk or in the export can open it without the password.

| Protection level | Memory | Passes | Lanes |
|---|---|---|---|
| Fast | 16 MB | 1 | 1 |
| Standard (default) | 64 MB | 2 | 1 |
| High | 128 MB | 3 | 1 |
| Paranoid | 256 MB | 4 | 2 |

## The encrypted file

```
salt 16 | metadata length 4, little-endian | nonce 12 | sealed metadata | file sections
```

The metadata is JSON: for each file its ID, name, type, size, and the position, size and nonce of its chunks.
It is padded with spaces, because it is written last into room reserved for it.

A file is a run of chunks of 2 MiB, each sealed on its own. Any part can be read, and is authenticated,
without reading the rest.

Older forms are still read:

| Written by | Form | What happens |
|---|---|---|
| 1.0.0 | Each file is one section | The whole section's tag is checked the first time the file is read, then any part can be decrypted. An edit rewrites it in chunks. |
| Before 1.0.0 | One sealed JSON with every file inside (`salt 16, nonce 12, data`) | Rewritten in the current form on the first unlock. |

**1.0.0 can't read files in chunks.** It lists a container made or edited by 2.0 but fails to open what is inside.

## `.ctnr`

```
"CNTR" | 0x00 | version 0x01 | header length 4, little-endian | JSON header | the encrypted file
```

The header is readable without a password: container ID, name, hint, tags, file count, total size, dates, key
settings and the SHA-256 of the encrypted file. An import checks that hash, treats every header value as
untrusted, limits the key settings to sane values, and never replaces an existing container.

## What this does and doesn't protect

Protected: file contents, file names, types and sizes, and any change to them.

Readable by anyone with the device or the `.ctnr`: container name, hint, tags, file count, total size, dates.
The activity list also names containers.

Not protected against:

- malware or another person at an unlocked device;
- someone who can replace files putting back an **older copy** of a container, which opens normally;
- memory being written to swap: nothing is pinned in RAM;
- copies of a file held by the web view, or on their way to it. These are freed, not wiped;
- a job that is still saving copies when a container locks: it keeps the key until it ends;
- weak passwords. Argon2id makes guessing slow, not impossible.

Deleting a container, or your originals, doesn't erase them from an SSD or phone for certain.

No outside audit has been done.

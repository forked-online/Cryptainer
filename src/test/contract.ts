// Written by `cargo test -p cryptainer contract` with UPDATE_CONTRACT=1. Do not edit.
import type { About, AuditEvent, Chosen, Job, JobSpec, Opened } from '../types';

export const about = {
  "interrupted": [
    {
      "kind": "create",
      "name": "Trip"
    }
  ],
  "mediaBase": "http://127.0.0.1:1/",
  "platform": "linux",
  "problem": null,
  "version": "2.0.0"
} satisfies About;

export const chosen = {
  "files": [
    {
      "name": "a.mp4",
      "path": "/a.mp4",
      "size": null
    }
  ],
  "refused": [
    "folder"
  ]
} satisfies Chosen;

export const event = {
  "action": "create",
  "container_id": "text",
  "container_name": "text",
  "details": null,
  "id": "id",
  "ts": "2026-01-01T00:00:00Z"
} satisfies AuditEvent;

export const opened = {
  "complete": true,
  "container": {
    "algo": "aes-256-gcm",
    "blob_sha256": "hash",
    "created_at": "2026-01-01T00:00:00Z",
    "file_count": 1,
    "format_version": 2,
    "hint": "text",
    "id": "id",
    "kdf_params": {
      "iterations": 2,
      "kdf": "argon2id",
      "memory_kb": 65536,
      "parallelism": 1
    },
    "modified_at": "2026-01-01T00:00:00Z",
    "name": "Trip",
    "tags": null,
    "total_size": 2
  },
  "files": [
    {
      "id": "id",
      "mime": "video/mp4",
      "name": "a.mp4",
      "size": 2,
      "token": "token"
    }
  ]
} satisfies Opened;

export const specs = [
  {
    "files": [
      {
        "name": "a.mp4",
        "path": "/a.mp4",
        "size": null
      }
    ],
    "hint": null,
    "kdf": {
      "iterations": 2,
      "kdf": "argon2id",
      "memory_kb": 65536,
      "parallelism": 1
    },
    "kind": "create",
    "name": "Trip",
    "password": "secret words",
    "tags": "a,b"
  },
  {
    "add": [
      {
        "name": "a.mp4",
        "path": "/a.mp4",
        "size": null
      }
    ],
    "id": "id",
    "kind": "edit",
    "password": "secret words",
    "remove": [
      "id"
    ]
  },
  {
    "id": "id",
    "kind": "export",
    "to": "/trip.ctnr"
  },
  {
    "files": [
      {
        "name": "a.mp4",
        "path": "/a.mp4",
        "size": null
      }
    ],
    "kind": "import"
  },
  {
    "files": [
      "id"
    ],
    "folder": "/out",
    "id": "id",
    "kind": "copies"
  },
  {
    "id": "id",
    "kind": "check"
  }
] satisfies JobSpec[];

export const created = {
  "containerId": null,
  "done": 1,
  "elapsed": 1.5,
  "error": {
    "code": "busy",
    "message": "This container is busy. Try again when the current job finishes."
  },
  "fileName": "a.mp4",
  "files": 1,
  "filesDone": 0,
  "id": 1,
  "kind": "create",
  "name": "Trip",
  "remaining": 2.5,
  "result": {
    "container": {
      "algo": "aes-256-gcm",
      "blob_sha256": "hash",
      "created_at": "2026-01-01T00:00:00Z",
      "file_count": 1,
      "format_version": 2,
      "hint": "text",
      "id": "id",
      "kdf_params": {
        "iterations": 2,
        "kdf": "argon2id",
        "memory_kb": 65536,
        "parallelism": 1
      },
      "modified_at": "2026-01-01T00:00:00Z",
      "name": "Trip",
      "tags": null,
      "total_size": 2
    }
  },
  "stage": "working",
  "state": "running",
  "total": 2
} satisfies Job;

export const edited = {
  "containerId": null,
  "done": 1,
  "elapsed": 1.5,
  "error": {
    "code": "busy",
    "message": "This container is busy. Try again when the current job finishes."
  },
  "fileName": "a.mp4",
  "files": 1,
  "filesDone": 0,
  "id": 1,
  "kind": "create",
  "name": "Trip",
  "remaining": 2.5,
  "result": {
    "complete": true,
    "container": {
      "algo": "aes-256-gcm",
      "blob_sha256": "hash",
      "created_at": "2026-01-01T00:00:00Z",
      "file_count": 1,
      "format_version": 2,
      "hint": "text",
      "id": "id",
      "kdf_params": {
        "iterations": 2,
        "kdf": "argon2id",
        "memory_kb": 65536,
        "parallelism": 1
      },
      "modified_at": "2026-01-01T00:00:00Z",
      "name": "Trip",
      "tags": null,
      "total_size": 2
    },
    "files": [
      {
        "id": "id",
        "mime": "video/mp4",
        "name": "a.mp4",
        "size": 2,
        "token": "token"
      }
    ]
  },
  "stage": "working",
  "state": "running",
  "total": 2
} satisfies Job;

export const copied = {
  "containerId": null,
  "done": 1,
  "elapsed": 1.5,
  "error": {
    "code": "busy",
    "message": "This container is busy. Try again when the current job finishes."
  },
  "fileName": "a.mp4",
  "files": 1,
  "filesDone": 0,
  "id": 1,
  "kind": "create",
  "name": "Trip",
  "remaining": 2.5,
  "result": {
    "copies": [
      {
        "bytes": 2,
        "error": null,
        "file_id": "id",
        "name": "a.mp4",
        "written_path": "text"
      }
    ],
    "folder": "/out"
  },
  "stage": "working",
  "state": "running",
  "total": 2
} satisfies Job;

export const checked = {
  "containerId": null,
  "done": 1,
  "elapsed": 1.5,
  "error": {
    "code": "busy",
    "message": "This container is busy. Try again when the current job finishes."
  },
  "fileName": "a.mp4",
  "files": 1,
  "filesDone": 0,
  "id": 1,
  "kind": "create",
  "name": "Trip",
  "remaining": 2.5,
  "result": {
    "damaged": [
      "a.mp4"
    ],
    "repaired": false
  },
  "stage": "working",
  "state": "running",
  "total": 2
} satisfies Job;

//! The page's TypeScript types mirror these structs by hand. This writes one
//! sample of each to `src/test/contract.ts`, where the TypeScript compiler
//! compares them with `src/types.ts`.

use super::*;
use crate::files::Picked;
use crate::jobs::State as JobState;
use cryptainer_core::ctl::{Snapshot, Stage};
use cryptainer_core::vault::CheckReport;
use cryptainer_core::CopyResult;
use serde_json::{json, Value};

const FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../src/test/contract.ts");

fn status(result: Value) -> Status {
    Status {
        id: 1,
        kind: "create",
        name: "Trip".into(),
        container_id: None,
        state: JobState::Running,
        progress: Snapshot {
            stage: Stage::Working,
            done: 1,
            total: 2,
            files_done: 0,
            files: 1,
            file_name: "a.mp4".into(),
        },
        elapsed: 1.5,
        remaining: Some(2.5),
        result: Some(result),
        error: Some(json!(Error::Busy)),
    }
}

#[test]
fn typescript_types_match_what_is_sent() {
    let text = || Some("text".to_owned());
    let kdf = KdfParams {
        kdf: "argon2id".into(),
        memory_kb: Some(65536),
        iterations: 2,
        parallelism: Some(1),
    };
    let container = ContainerMeta {
        id: "id".into(),
        name: "Trip".into(),
        algo: "aes-256-gcm".into(),
        kdf_params: kdf.clone(),
        hint: text(),
        tags: None,
        file_count: 1,
        total_size: 2,
        blob_path: "never sent".into(),
        blob_sha256: "hash".into(),
        created_at: "2026-01-01T00:00:00Z".into(),
        modified_at: "2026-01-01T00:00:00Z".into(),
        format_version: 2,
    };
    let saved = Saved {
        container: container.clone(),
        files: vec![FileEntry {
            id: "id".into(),
            name: "a.mp4".into(),
            mime: "video/mp4".into(),
            size: 2,
            token: "token".into(),
        }],
        complete: true,
    };
    let picked = Picked {
        path: "/a.mp4".into(),
        name: "a.mp4".into(),
        size: None,
    };
    let copy = CopyResult {
        file_id: "id".into(),
        name: "a.mp4".into(),
        written_path: text(),
        bytes: 2,
        error: None,
    };
    let check = CheckReport {
        damaged: vec!["a.mp4".into()],
        repaired: false,
    };
    let event = AuditEvent {
        id: "id".into(),
        ts: "2026-01-01T00:00:00Z".into(),
        action: "create".into(),
        container_id: text(),
        container_name: text(),
        details: None,
    };
    let about = About {
        platform: "linux",
        version: "2.0.0".into(),
        media_base: "http://127.0.0.1:1/".into(),
        problem: None,
        interrupted: vec![Interrupted {
            kind: "create".into(),
            name: "Trip".into(),
        }],
    };
    let specs = json!([
        { "kind": "create", "name": "Trip", "password": "secret words", "kdf": kdf, "hint": null, "tags": "a,b", "files": [picked] },
        { "kind": "edit", "id": "id", "password": "secret words", "remove": ["id"], "add": [picked] },
        { "kind": "export", "id": "id", "to": "/trip.ctnr" },
        { "kind": "import", "files": [picked] },
        { "kind": "copies", "id": "id", "files": ["id"], "folder": "/out" },
        { "kind": "check", "id": "id" },
    ]);
    // The other direction: what the page sends is something Rust accepts.
    serde_json::from_value::<Vec<Spec>>(specs.clone()).unwrap();

    let samples = [
        ("about", "About", json!(about)),
        (
            "chosen",
            "Chosen",
            json!(Chosen {
                files: vec![picked],
                refused: vec!["folder".into()]
            }),
        ),
        ("event", "AuditEvent", json!(event)),
        ("opened", "Opened", json!(saved)),
        ("specs", "JobSpec[]", specs),
        ("created", "Job", json!(status(json!({ "container": container })))),
        ("edited", "Job", json!(status(json!(saved)))),
        (
            "copied",
            "Job",
            json!(status(json!({ "copies": [copy], "folder": "/out" }))),
        ),
        ("checked", "Job", json!(status(json!(check)))),
    ];
    let mut out = String::from(
        "// Written by `cargo test -p cryptainer contract` with UPDATE_CONTRACT=1. Do not edit.\n\
         import type { About, AuditEvent, Chosen, Job, JobSpec, Opened } from '../types';\n",
    );
    for (name, kind, value) in samples {
        out += &format!("\nexport const {name} = {value:#} satisfies {kind};\n");
    }
    if std::env::var_os("UPDATE_CONTRACT").is_some() {
        std::fs::write(FILE, &out).unwrap();
    }
    let current = std::fs::read_to_string(FILE).unwrap().replace("\r\n", "\n");
    assert!(
        current == out,
        "the data sent to the page changed: run with UPDATE_CONTRACT=1, then `npx tsc --noEmit`"
    );
}

//! Containers made by the code before version 2 must open with every byte intact.
mod common;
use common::*;
use cryptainer_core::*;
use std::path::{Path, PathBuf};

const SIZES: [(&str, usize); 4] = [
    ("notes.txt", 1000),
    ("empty.bin", 0),
    ("clip.mp4", 70_000),
    ("last.jpg", 333),
];

fn body(i: usize, n: usize) -> Vec<u8> {
    (0..n).map(|x| ((x * 31 + i * 7 + x / 251) % 256) as u8).collect()
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

/// A vault folder exactly as an old version left it: old tables, old file name.
async fn old_vault(dir: &Path, blob: &str, label: i64, id: &str) {
    let blobs = dir.join("blobs");
    std::fs::create_dir_all(&blobs).unwrap();
    let path = blobs.join(format!("{id}.enc"));
    std::fs::copy(fixture(blob), &path).unwrap();
    let options = sqlx::sqlite::SqliteConnectOptions::new()
        .filename(dir.join("cryptainer.db"))
        .create_if_missing(true);
    let db = sqlx::SqlitePool::connect_with(options).await.unwrap();
    let mut old = sqlx::migrate!("./migrations");
    old.migrations = old.iter().filter(|m| m.version < 4).cloned().collect::<Vec<_>>().into();
    old.run(&db).await.unwrap();
    sqlx::query("INSERT INTO containers VALUES (?, 'Old', 'AES-GCM-256', 'argon2id', ?, NULL, NULL, 4, 71333, ?, 'stale', '2026-06-01T00:00:00Z', '2026-06-01T00:00:00Z', ?)")
        .bind(id)
        .bind(serde_json::to_string(&kdf()).unwrap())
        .bind(path.to_str().unwrap())
        .bind(label)
        .execute(&db)
        .await
        .unwrap();
    db.close().await;
}

async fn assert_contents(v: &Vault, id: &str) {
    let files = v.files(id).unwrap();
    assert_eq!(files.len(), 4);
    for (i, (name, n)) in SIZES.into_iter().enumerate() {
        assert_eq!((files[i].name.as_str(), files[i].size), (name, n as u64));
        let want = body(i, n);
        assert_eq!(*v.read(id, &files[i].id, 0, 1 << 20).await.unwrap(), want, "{name}");
        for (at, len) in [(0, 1), (n / 2, 100), (n.saturating_sub(5), 50), (n, 10), (n + 99, 10)] {
            let part = v.read(id, &files[i].id, at as u64, len).await.unwrap();
            assert_eq!(*part, want[at.min(n)..(at + len).min(n)]);
        }
    }
}

#[tokio::test]
async fn every_old_layout_opens_edits_and_exports() {
    let id = "44444444-4444-4444-8444-444444444444";
    for (blob, label) in [
        ("f1-v1.enc", 1),
        ("f2-whole-wrong-offsets.enc", 2),
        ("f3-whole.enc", 2),
        ("f3-whole.enc", 1), // interrupted migration: new data, old label
        ("f4-chunked-sha.enc", 2),
        ("f5-chunked.enc", 2),
        ("f6-whole-nosha.enc", 2),
        ("f7-mixed.enc", 2),
    ] {
        let dir = tempfile::tempdir().unwrap();
        old_vault(dir.path(), blob, label, id).await;
        let v = Vault::open(dir.path()).await.unwrap();
        assert!(dir.path().join("cryptainer.before-v2.db").exists());
        assert_eq!(
            blobs(dir.path()),
            [format!("{id}.enc")],
            "opening the app must not touch old files"
        );

        let wrong = v.unlock(id, pw("not the password"), ctl()).await.unwrap_err();
        assert_eq!(wrong.code(), "wrong_password", "{blob}");
        let opened = v
            .unlock(id, pw(PW), ctl())
            .await
            .unwrap_or_else(|e| panic!("{blob}: {e}"));
        assert!(opened.complete);
        assert_eq!(
            (opened.container.format_version, opened.container.total_size),
            (2, 71_333)
        );
        assert_contents(&v, id).await;

        // The list held a wrong checksum, as after an interrupted save. Check repairs it.
        let report = v.check(id, ctl()).await.unwrap();
        assert!(report.damaged.is_empty());
        v.export(id, std::fs::File::create(dir.path().join("out.ctnr")).unwrap(), ctl())
            .await
            .unwrap();

        // Edit, then reopen from scratch.
        v.edit(id, pw(PW), vec![], vec![source("new.mp4", 9, 5_000_000)], ctl())
            .await
            .unwrap();
        v.edit(id, pw(PW), vec![v.files(id).unwrap()[4].id.clone()], vec![], ctl())
            .await
            .unwrap();
        drop(v);
        let v = Vault::open(dir.path()).await.unwrap();
        v.unlock(id, pw(PW), ctl()).await.unwrap();
        assert_contents(&v, id).await;
        assert_eq!(blobs(dir.path()).len(), 1);
    }
}

#[tokio::test]
async fn old_exports_import() {
    for (file, id) in [
        ("f9-no-format-version.ctnr", "11111111-1111-4111-8111-111111111111"),
        ("f10-v2-labelled-v1.ctnr", "22222222-2222-4222-8222-222222222222"),
        ("f11-v2.ctnr", "33333333-3333-4333-8333-333333333333"),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let v = Vault::open(dir.path()).await.unwrap();
        let open = || Box::new(std::fs::File::open(fixture(file)).unwrap());
        let m = v.import(open(), None, ctl()).await.unwrap();
        assert_eq!(
            (m.id.as_str(), m.name.as_str(), m.hint.as_deref(), m.tags.as_deref()),
            (id, "Fixture", Some("the xkcd one"), Some("old, test"))
        );
        v.unlock(id, pw(PW), ctl()).await.unwrap();
        assert_contents(&v, id).await;
        let again = v.import(open(), None, ctl()).await.unwrap_err();
        assert!(again.to_string().contains("already"), "{again}");
        assert_contents(&v, id).await;
        assert_eq!(blobs(dir.path()).len(), 1);
    }
}

#[tokio::test]
async fn an_old_file_damaged_after_it_was_viewed_is_not_saved_as_good() {
    let id = "44444444-4444-4444-8444-444444444444";
    let dir = tempfile::tempdir().unwrap();
    old_vault(dir.path(), "f3-whole.enc", 2, id).await;
    let v = Vault::open(dir.path()).await.unwrap();
    v.unlock(id, pw(PW), ctl()).await.unwrap();
    assert_contents(&v, id).await; // viewing it proves it was fine then
    let path = dir.path().join("blobs").join(format!("{id}.enc"));
    let mut bytes = std::fs::read(&path).unwrap();
    let at = bytes.len() - 5000; // inside clip.mp4
    bytes[at] ^= 1;
    std::fs::write(&path, bytes).unwrap();

    let e = v
        .edit(id, pw(PW), vec![], vec![source("new", 9, 10)], ctl())
        .await
        .unwrap_err();
    assert_eq!(e.code(), "damaged");
    assert!(path.exists(), "the old version must stay");
    let clip = v.files(id).unwrap()[2].id.clone();
    let out = tempfile::tempdir().unwrap();
    let copies = v.save_copies(id, vec![clip], out.path().into(), ctl()).await.unwrap();
    assert!(copies[0].error.is_some(), "a changed copy must not be called good");
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 0);
}

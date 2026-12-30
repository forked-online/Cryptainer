mod common;
use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
use common::*;
use cryptainer_core::*;
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

const MB: u64 = 1 << 20;

async fn vault() -> (Vault, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    (Vault::open(dir.path()).await.unwrap(), dir)
}

async fn assert_file(v: &Vault, id: &str, index: usize, seed: u64, len: usize) {
    let f = v.files(id).unwrap()[index].clone();
    assert_eq!(f.size, len as u64);
    assert!(
        *v.read(id, &f.id, 0, len + 1).await.unwrap() == bytes(seed, len),
        "contents of {}",
        f.name
    );
}

#[tokio::test]
async fn create_unlock_read_edit_lock() {
    let (v, dir) = vault().await;
    let lens = [0, 1, 2 * MB - 1, 2 * MB, 2 * MB + 1, 17 * MB + 5];
    let files = lens
        .iter()
        .enumerate()
        .map(|(i, n)| source(&format!("{i}.mp4"), i as u64, *n))
        .collect();
    let c = ctl();
    let m = v
        .create(
            CreateRequest {
                tags: Some(" a, b ".into()),
                ..request(" Goa ", files)
            },
            c.clone(),
        )
        .await
        .unwrap();
    assert_eq!(
        (m.name.as_str(), m.tags.as_deref(), m.file_count),
        ("Goa", Some("a, b"), 6)
    );
    let s = c.snapshot();
    assert_eq!(
        (s.done, s.total),
        (2 * lens.iter().sum::<u64>(), s.total),
        "progress ends at exactly 100%"
    );
    assert_eq!(s.done, s.total);

    assert_eq!(v.files(&m.id).unwrap_err().code(), "locked");
    let opened = v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
    for (i, n) in lens.iter().enumerate() {
        assert_file(&v, &m.id, i, i as u64, *n as usize).await;
    }
    // Ranges across chunk edges
    let big = &opened.files[5];
    let whole = bytes(5, big.size as usize);
    for (at, len) in [
        (0, 10),
        (2 * MB - 3, 6),
        (2 * MB, 1),
        (3 * MB, 5 * MB as usize),
        (17 * MB, 999),
    ] {
        let part = v.read(&m.id, &big.id, at, len).await.unwrap();
        let end = (at as usize + len).min(whole.len());
        assert!(*part == whole[at as usize..end]);
    }

    let wrong = v
        .edit(&m.id, pw("wrong password"), vec![], vec![source("x", 1, 1)], ctl())
        .await
        .unwrap_err();
    assert_eq!(wrong.code(), "wrong_password");
    let token = opened.files[5].token.clone();
    let edited = v
        .edit(
            &m.id,
            pw(PW),
            vec![opened.files[2].id.clone()],
            vec![source("new", 77, 3 * MB)],
            ctl(),
        )
        .await
        .unwrap();
    assert_eq!(edited.files.len(), 6);
    assert_file(&v, &m.id, 4, 5, lens[5] as usize).await;
    assert_file(&v, &m.id, 5, 77, 3 * MB as usize).await;
    assert_eq!(blobs(dir.path()).len(), 1, "the replaced file is gone");

    let media = v.media(&token).unwrap();
    assert!(*media.read(2 * MB - 1, 2).unwrap() == whole[2 * MB as usize - 1..2 * MB as usize + 1]);
    v.lock(&m.id).await;
    assert_eq!(media.read(0, 1).unwrap_err().code(), "locked");
    assert!(v.media(&token).is_err());
    assert!(v.read(&m.id, &big.id, 0, 1).await.is_err());

    let actions: Vec<_> = v.events(200).await.unwrap().into_iter().map(|e| e.action).collect();
    assert_eq!(actions, ["lock", "edit", "unlock", "create"]);
    v.delete(&m.id).await.unwrap();
    assert!(blobs(dir.path()).is_empty() && v.list().await.unwrap().is_empty());
}

/// Reads the way the previous version does: trusting offsets, using only the library.
#[tokio::test]
async fn previous_version_can_read_new_containers() {
    let (v, dir) = vault().await;
    let m = v
        .create(
            request("a", vec![source("one", 1, 5 * MB), source("two", 2, 10)]),
            ctl(),
        )
        .await
        .unwrap();
    let blob = std::fs::read(dir.path().join("blobs").join(&blobs(dir.path())[0])).unwrap();
    use sha2::Digest;
    assert_eq!(hex::encode(sha2::Sha256::digest(&blob)), m.blob_sha256);
    let mut key = [0; 32];
    let p = argon2::Params::new(8192, 1, 1, Some(32)).unwrap();
    argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, p)
        .hash_password_into(PW.as_bytes(), &blob[..16], &mut key)
        .unwrap();
    let gcm = Aes256Gcm::new(&key.into());
    let len = u32::from_le_bytes(blob[16..20].try_into().unwrap()) as usize;
    let json = gcm
        .decrypt(Nonce::from_slice(&blob[20..32]), &blob[32..32 + len])
        .unwrap();
    let meta: serde_json::Value = serde_json::from_slice(&json).unwrap();
    assert_eq!(meta["version"], 2);
    let mut nonces = std::collections::HashSet::new();
    for (i, f) in meta["files"].as_array().unwrap().iter().enumerate() {
        let start = f["offset"].as_u64().unwrap() as usize;
        let mut plain = vec![];
        for c in f["chunks"].as_array().unwrap() {
            let at = start + c["offset"].as_u64().unwrap() as usize;
            let nonce: [u8; 12] = serde_json::from_value(c["nonce"].clone()).unwrap();
            assert!(nonces.insert(nonce), "a nonce was used twice");
            plain.extend(
                gcm.decrypt(
                    Nonce::from_slice(&nonce),
                    &blob[at..at + c["size"].as_u64().unwrap() as usize + 16],
                )
                .unwrap(),
            );
        }
        assert!(plain == bytes(i as u64 + 1, f["size"].as_u64().unwrap() as usize));
    }
}

/// Fails or changes size part-way, like an unplugged drive.
struct Breaks(Pattern, u64);
impl Read for Breaks {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.0.at >= self.1 {
            return Err(std::io::Error::other("unplugged"));
        }
        self.0.read(buf)
    }
}

/// Asks the job to stop once enough has been read.
struct Stops(Pattern, u64, Arc<Ctl>);
impl Read for Stops {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        if self.0.at >= self.1 {
            self.2.stop();
        }
        self.0.read(buf)
    }
}

#[tokio::test]
async fn a_failed_save_changes_nothing_and_leaves_nothing() {
    let (v, dir) = vault().await;
    let m = v
        .create(request("a", vec![source("keep", 1, 5 * MB)]), ctl())
        .await
        .unwrap();
    v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
    let before = blobs(dir.path());
    let db = sqlx::SqlitePool::connect(&format!("sqlite://{}", dir.path().join("cryptainer.db").display()))
        .await
        .unwrap();
    let len = 21 * MB;
    let p = || Pattern { seed: 3, at: 0, len };
    for step in 0..7 {
        let c = ctl();
        let (mut size, mut expected) = (Some(len), "io");
        let data: Box<dyn Read + Send> = match step {
            0 => Box::new(Breaks(p(), 0)),
            1 => Box::new(Breaks(p(), 15 * MB)),
            2 => {
                expected = "stopped";
                Box::new(Stops(p(), 9 * MB, c.clone()))
            }
            3 => {
                expected = "stopped";
                Box::new(Stops(p(), len, c.clone()))
            }
            4 => {
                expected = "invalid";
                size = Some(len - 1);
                Box::new(p())
            } // grew
            5 => {
                expected = "invalid";
                size = Some(len + 1);
                Box::new(p())
            } // shrank
            _ => {
                expected = "database";
                sqlx::query("CREATE TRIGGER t BEFORE UPDATE ON containers BEGIN SELECT RAISE(ABORT, 'disk'); END")
                    .execute(&db)
                    .await
                    .unwrap();
                Box::new(p())
            }
        };
        let bad = Source {
            name: "bad".into(),
            mime: String::new(),
            size,
            data,
        };
        let e = v
            .edit(&m.id, pw(PW), vec![], vec![source("ok", 2, 3 * MB), bad], c)
            .await
            .unwrap_err();
        assert_eq!(e.code(), expected, "step {step}: {e}");
        assert_eq!(blobs(dir.path()), before, "step {step}");
        assert_eq!(v.files(&m.id).unwrap().len(), 1);
        assert_file(&v, &m.id, 0, 1, 5 * MB as usize).await;
    }
    // D1: the retry after a failed list update must not corrupt kept files.
    sqlx::query("DROP TRIGGER t").execute(&db).await.unwrap();
    v.edit(&m.id, pw(PW), vec![], vec![source("ok", 2, 3 * MB)], ctl())
        .await
        .unwrap();
    v.lock(&m.id).await;
    v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
    assert_file(&v, &m.id, 0, 1, 5 * MB as usize).await;
    assert_file(&v, &m.id, 1, 2, 3 * MB as usize).await;
}

/// Holds a job open until the sender is dropped.
struct Waits(std::sync::mpsc::Receiver<()>, Pattern);
impl Read for Waits {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let _ = self.0.recv();
        self.1.read(buf)
    }
}

fn waiting(seed: u64, len: u64) -> (std::sync::mpsc::Sender<()>, Source) {
    let (go, wait) = std::sync::mpsc::channel();
    (
        go,
        Source {
            data: Box::new(Waits(wait, Pattern { seed, at: 0, len })),
            ..source("new", seed, len)
        },
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn overlapping_changes_are_refused_and_reads_continue() {
    let (v, _dir) = vault().await;
    let v = Arc::new(v);
    let m = v
        .create(request("a", vec![source("keep", 1, 40 * MB)]), ctl())
        .await
        .unwrap();
    v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
    let c = ctl();
    let (go, new) = waiting(2, 5 * MB);
    let job = tokio::spawn({
        let (v, id, c) = (v.clone(), m.id.clone(), c.clone());
        async move { v.edit(&id, pw(PW), vec![], vec![new], c).await }
    });
    while c.snapshot().done == 0 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        v.edit(&m.id, pw(PW), vec![], vec![source("x", 3, 1)], ctl())
            .await
            .unwrap_err()
            .code(),
        "busy"
    );
    assert_eq!(v.delete(&m.id).await.unwrap_err().code(), "busy");
    assert_file(&v, &m.id, 0, 1, 40 * MB as usize).await;
    // Auto-lock and unlock again while it saves: the job must finish, and the
    // session opened on the old version must not be able to undo it.
    v.lock(&m.id).await;
    v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
    drop(go);
    job.await.unwrap().unwrap();
    assert_eq!(v.files(&m.id).unwrap().len(), 2);
    v.edit(&m.id, pw(PW), vec![], vec![source("x", 3, 1)], ctl())
        .await
        .unwrap();
    assert_file(&v, &m.id, 1, 2, 5 * MB as usize).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn an_unlock_that_outlasts_a_save_shows_the_new_version() {
    let (v, _dir) = vault().await;
    let v = Arc::new(v);
    // A slow password step, so the unlock starts before the save ends and finishes after.
    let slow = KdfParams {
        memory_kb: Some(262_144),
        iterations: 8,
        ..kdf()
    };
    let m = v
        .create(
            CreateRequest {
                kdf: slow,
                ..request("a", vec![source("old", 1, MB)])
            },
            ctl(),
        )
        .await
        .unwrap();
    v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
    let c = ctl();
    let (go, new) = waiting(2, 5 * MB);
    let job = tokio::spawn({
        let (v, id, c) = (v.clone(), m.id.clone(), c.clone());
        async move { v.edit(&id, pw(PW), vec![], vec![new], c).await }
    });
    while c.snapshot().done == 0 {
        tokio::task::yield_now().await;
    }
    let (opened, saved) = tokio::join!(v.unlock(&m.id, pw(PW), ctl()), async {
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        drop(go);
        let r = job.await.unwrap();
        (r, std::time::Instant::now())
    });
    let ended = std::time::Instant::now();
    saved.0.unwrap();
    assert!(
        ended > saved.1 + std::time::Duration::from_millis(50),
        "the save must end first"
    );
    assert_eq!(opened.unwrap().files.len(), 2);
    assert_file(&v, &m.id, 1, 2, 5 * MB as usize).await;
}

fn flip(path: &Path, at: u64) {
    let mut b = std::fs::read(path).unwrap();
    b[at as usize] ^= 1;
    std::fs::write(path, b).unwrap();
}

#[tokio::test]
async fn damage_is_named_contained_and_never_copied() {
    let (v, dir) = vault().await;
    let m = v
        .create(
            request("a", vec![source("good", 1, 3 * MB), source("bad", 2, 3 * MB)]),
            ctl(),
        )
        .await
        .unwrap();
    let path = dir.path().join("blobs").join(&blobs(dir.path())[0]);
    let len = path.metadata().unwrap().len();
    flip(&path, len - 100);
    v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
    let files = v.files(&m.id).unwrap();
    assert_eq!(v.check(&m.id, ctl()).await.unwrap().damaged, ["bad"]);
    assert_file(&v, &m.id, 0, 1, 3 * MB as usize).await;
    assert_eq!(
        v.read(&m.id, &files[1].id, 2 * MB + 1, 10).await.unwrap_err().code(),
        "damaged"
    );
    // D3: an edit must not re-publish damaged data as good.
    assert_eq!(
        v.edit(&m.id, pw(PW), vec![], vec![source("n", 3, 1)], ctl())
            .await
            .unwrap_err()
            .code(),
        "damaged"
    );
    assert!(v.export(&m.id, tempfile::tempfile().unwrap(), ctl()).await.is_err());
    let out = tempfile::tempdir().unwrap();
    let r = v
        .save_copies(
            &m.id,
            files.iter().map(|f| f.id.clone()).collect(),
            out.path().into(),
            ctl(),
        )
        .await
        .unwrap();
    assert!(r[0].error.is_none() && r[1].error.is_some());
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 1, "no partial copy");
    // Removing the damaged file rescues the container.
    v.edit(&m.id, pw(PW), vec![files[1].id.clone()], vec![], ctl())
        .await
        .unwrap();
    assert!(v.check(&m.id, ctl()).await.unwrap().damaged.is_empty());

    // Cut short: says so, and what is left can still be read.
    let path = dir.path().join("blobs").join(&blobs(dir.path())[0]);
    let f = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    f.set_len(path.metadata().unwrap().len() - 50).unwrap();
    v.lock(&m.id).await;
    let opened = v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
    assert!(!opened.complete);
    assert!(v.read(&m.id, &opened.files[0].id, 0, 100).await.is_ok());
    assert_eq!(v.check(&m.id, ctl()).await.unwrap().damaged, ["good"]);
}

#[tokio::test]
async fn hostile_imports_are_refused_or_contained() {
    let (v, dir) = vault().await;
    let m = v
        .create(request("mine", vec![source("f", 1, 100)]), ctl())
        .await
        .unwrap();
    let out = dir.path().join("x.ctnr");
    v.export(&m.id, std::fs::File::create(&out).unwrap(), ctl())
        .await
        .unwrap();
    let good = std::fs::read(&out).unwrap();
    let len = u32::from_le_bytes(good[6..10].try_into().unwrap()) as usize;
    let header: serde_json::Value = serde_json::from_slice(&good[10..10 + len]).unwrap();
    let make = |edit: &dyn Fn(&mut serde_json::Value)| {
        let mut h = header.clone();
        edit(&mut h);
        let h = serde_json::to_vec(&h).unwrap();
        let mut f = good[..6].to_vec();
        f.extend((h.len() as u32).to_le_bytes());
        f.extend(h);
        f.extend(&good[10 + len..]);
        f
    };
    let upper = m.id.to_uppercase();
    let mut huge = good.clone();
    huge[6..10].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut cut = good.clone();
    cut.truncate(good.len() - 1);
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("same id", good.clone()),
        ("same id in capitals", make(&|h| h["id"] = upper.clone().into())),
        ("path as id", make(&|h| h["id"] = "../../evil".into())),
        ("empty id", make(&|h| h["id"] = "".into())),
        (
            "gigantic key memory",
            make(&|h| {
                h["id"] = "55555555-5555-4555-8555-555555555555".into();
                h["kdf_params"]["memory_kb"] = 4_000_000_000u32.into()
            }),
        ),
        (
            "newer format",
            make(&|h| {
                h["id"] = "55555555-5555-4555-8555-555555555555".into();
                h["format_version"] = 3.into()
            }),
        ),
        (
            "wrong checksum",
            make(&|h| {
                h["id"] = "55555555-5555-4555-8555-555555555555".into();
                h["blob_sha256"] = "00".into()
            }),
        ),
        ("header length", huge),
        ("cut short", cut),
        ("empty", vec![]),
        ("not ours", b"PK\x03\x04 something else".to_vec()),
    ];
    let before = blobs(dir.path());
    for (what, data) in cases {
        let r = v.import(Box::new(std::io::Cursor::new(data)), None, ctl()).await;
        assert!(r.is_err(), "{what} was accepted");
        assert_eq!(blobs(dir.path()), before, "{what}");
    }
    let odd = make(&|h| {
        h["id"] = "55555555-5555-4555-8555-555555555555".into();
        h["name"] = "a\u{202E}b\n".into()
    });
    assert_eq!(
        v.import(Box::new(std::io::Cursor::new(odd)), None, ctl())
            .await
            .unwrap()
            .name,
        "ab"
    );
    v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
    assert_file(&v, &m.id, 0, 1, 100).await;
}

#[tokio::test]
async fn saved_copies_stay_in_the_folder_and_replace_nothing() {
    let (v, _dir) = vault().await;
    let names = ["../../escape.txt", "a.txt", "a.txt", "CON"];
    let files = names
        .iter()
        .enumerate()
        .map(|(i, n)| source(n, i as u64, 3 * MB + i as u64))
        .collect();
    let m = v.create(request("a", files), ctl()).await.unwrap();
    let opened = v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
    let out = tempfile::tempdir().unwrap();
    std::fs::write(out.path().join("a.txt"), "mine").unwrap();
    let mut ids: Vec<_> = opened.files.iter().map(|f| f.id.clone()).collect();
    ids.push("missing".into());
    let r = v.save_copies(&m.id, ids, out.path().into(), ctl()).await.unwrap();
    assert!(r[..4].iter().all(|r| r.error.is_none()) && r[4].error.is_some());
    let mut found: Vec<_> = std::fs::read_dir(out.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    found.sort();
    assert_eq!(found, ["_CON", "a (1).txt", "a (2).txt", "a.txt", "escape.txt"]);
    assert_eq!(std::fs::read(out.path().join("a.txt")).unwrap(), b"mine");
    assert!(std::fs::read(out.path().join("a (2).txt")).unwrap() == bytes(2, 3 * MB as usize + 2));
    let c = ctl();
    c.stop();
    assert_eq!(
        v.save_copies(&m.id, vec![opened.files[0].id.clone()], out.path().into(), c)
            .await
            .unwrap_err()
            .code(),
        "stopped"
    );
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 5);
}

#[tokio::test]
async fn bad_input_is_refused_before_slow_work() {
    let (v, dir) = vault().await;
    v.create(request("taken", vec![source("f", 1, 1)]), ctl())
        .await
        .unwrap();
    let one = || vec![source("f", 1, 1)];
    for r in [
        request("", one()),
        request("taken", one()),
        request(&"x".repeat(257), one()),
        request("none", vec![]),
        CreateRequest {
            password: pw("short"),
            ..request("p", one())
        },
        CreateRequest {
            hint: Some("h".repeat(257)),
            ..request("h", one())
        },
        CreateRequest {
            kdf: KdfParams {
                memory_kb: Some(u32::MAX),
                ..kdf()
            },
            ..request("k", one())
        },
    ] {
        assert_eq!(v.create(r, ctl()).await.unwrap_err().code(), "invalid");
    }
    assert_eq!(blobs(dir.path()).len(), 1);
}

#[tokio::test]
async fn only_one_app_and_only_our_leftovers_are_swept() {
    let (v, dir) = vault().await;
    assert_eq!(Vault::open(dir.path()).await.err().unwrap().code(), "already_open");
    let m = v.create(request("a", vec![source("f", 1, 100)]), ctl()).await.unwrap();
    let job = v.job_started("create", "Goa").await.unwrap();
    v.job_ended(&job).await.unwrap();
    v.job_started("edit", "Work").await.unwrap();
    let used = blobs(dir.path())[0].clone();
    let b = dir.path().join("blobs");
    let id = "66666666-6666-4666-8666-666666666666";
    let ours = format!("{id}.{}.enc", "a".repeat(32));
    let theirs = [format!("{id}.enc"), "notes.txt".into(), format!("{id}.backup.enc")];
    for f in theirs.iter().chain([&ours]) {
        std::fs::write(b.join(f), "x").unwrap();
    }
    drop(v);
    let v = Vault::open(dir.path()).await.unwrap();
    let left = blobs(dir.path());
    assert!(!left.contains(&ours) && left.contains(&used) && theirs.iter().all(|t| left.contains(t)));
    let i = v.take_interrupted().await.unwrap();
    assert_eq!((i.len(), i[0].name.as_str()), (1, "Work"));
    assert!(v.take_interrupted().await.unwrap().is_empty());
    v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
}

#[tokio::test]
async fn unknown_sizes_and_estimates() {
    let (v, dir) = vault().await;
    let s = Source {
        size: None,
        ..source("f", 4, 9 * MB)
    };
    let m = v.create(request("a", vec![s]), ctl()).await.unwrap();
    v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
    assert_file(&v, &m.id, 0, 4, 9 * MB as usize).await;
    let (small, large) = (
        v.estimate(MB, kdf()).await.unwrap(),
        v.estimate(1000 * MB, kdf()).await.unwrap(),
    );
    assert!(0.0 < small && small < large && large < 600.0, "{small} {large}");
    assert_eq!(blobs(dir.path()).len(), 1);
}

#[tokio::test]
async fn check_notices_a_file_list_damaged_after_unlocking() {
    // Salt, metadata length, nonce, and the sealed list itself.
    for at in [3, 17, 25, 60] {
        let (v, dir) = vault().await;
        let m = v
            .create(request("a", vec![source("f", 1, 3 * MB)]), ctl())
            .await
            .unwrap();
        v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
        flip(&dir.path().join("blobs").join(&blobs(dir.path())[0]), at);
        let e = v.check(&m.id, ctl()).await.expect_err("it can't be opened again");
        assert!(e.to_string().contains("Save copies"), "byte {at}: {e}");
        assert_eq!(
            v.list().await.unwrap()[0].blob_sha256,
            m.blob_sha256,
            "the good checksum must stay"
        );
        assert!(v.export(&m.id, tempfile::tempfile().unwrap(), ctl()).await.is_err());
        // It's still open, so everything can be rescued.
        assert_file(&v, &m.id, 0, 1, 3 * MB as usize).await;
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn locking_everything_also_stops_an_unlock_that_is_under_way() {
    let (v, _dir) = vault().await;
    let v = Arc::new(v);
    let slow = KdfParams {
        memory_kb: Some(262_144),
        iterations: 4,
        ..kdf()
    };
    let m = v
        .create(
            CreateRequest {
                kdf: slow,
                ..request("a", vec![source("f", 1, 10)])
            },
            ctl(),
        )
        .await
        .unwrap();
    let job = tokio::spawn({
        let (v, id) = (v.clone(), m.id.clone());
        async move { v.unlock(&id, pw(PW), ctl()).await }
    });
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    assert!(!job.is_finished(), "the lock must arrive first");
    v.lock_all().await;
    assert_eq!(job.await.unwrap().unwrap_err().code(), "locked");
    assert_eq!(v.files(&m.id).unwrap_err().code(), "locked");
    v.unlock(&m.id, pw(PW), ctl()).await.unwrap();
}

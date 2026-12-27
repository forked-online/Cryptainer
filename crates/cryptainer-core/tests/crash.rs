//! Kill the app at many moments during an edit. The container must always open
//! as either the old or the new version, and leftovers must be cleaned up.
mod common;
use common::*;
use cryptainer_core::Vault;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const OLD: usize = 5 << 20;
const NEW: usize = 24 << 20;

#[tokio::test]
#[ignore = "run by killed_at_any_moment"]
async fn child() {
    let Some(dir) = std::env::var_os("CRASH_DIR").map(PathBuf::from) else {
        return;
    };
    let v = Vault::open(&dir).await.unwrap();
    let id = v.list().await.unwrap()[0].id.clone();
    v.unlock(&id, pw(PW), ctl()).await.unwrap();
    std::fs::write(dir.join("ready"), "").unwrap();
    loop {
        let files = v.files(&id).unwrap();
        let remove = files.iter().skip(1).map(|f| f.id.clone()).collect();
        v.edit(&id, pw(PW), remove, vec![source("new", 2, NEW as u64)], ctl())
            .await
            .unwrap();
    }
}

/// How long one edit takes here, so the kills cover it on any machine.
async fn one_edit() -> Duration {
    let dir = tempfile::tempdir().unwrap();
    let v = Vault::open(dir.path()).await.unwrap();
    let old = vec![source("old", 1, OLD as u64)];
    let id = v.create(request("a", old), ctl()).await.unwrap().id;
    v.unlock(&id, pw(PW), ctl()).await.unwrap();
    let start = Instant::now();
    v.edit(&id, pw(PW), vec![], vec![source("new", 2, NEW as u64)], ctl())
        .await
        .unwrap();
    start.elapsed()
}

#[tokio::test]
async fn killed_at_any_moment() {
    let edit = one_edit().await;
    let dir = tempfile::tempdir().unwrap();
    let v = Vault::open(dir.path()).await.unwrap();
    let id = v
        .create(request("a", vec![source("old", 1, OLD as u64)]), ctl())
        .await
        .unwrap()
        .id;
    drop(v);
    let (mut edited, mut leftovers) = (0, 0);
    for round in 0..60u64 {
        let ready = dir.path().join("ready");
        let _ = std::fs::remove_file(&ready);
        let mut child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "child", "--ignored"])
            .env("CRASH_DIR", dir.path())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        while !ready.exists() {
            assert!(child.try_wait().unwrap().is_none(), "the child failed");
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(edit.mul_f64(round as f64 / 30.0));
        child.kill().unwrap();
        child.wait().unwrap();

        leftovers += usize::from(blobs(dir.path()).len() > 1);
        let v = Vault::open(dir.path()).await.unwrap();
        assert_eq!(blobs(dir.path()).len(), 1, "round {round}: leftovers remain");
        assert!(v.unlock(&id, pw(PW), ctl()).await.unwrap().complete);
        let files = v.files(&id).unwrap();
        assert!(
            *v.read(&id, &files[0].id, 0, OLD).await.unwrap() == bytes(1, OLD),
            "round {round}"
        );
        if let Some(f) = files.get(1) {
            edited += 1;
            assert!(
                *v.read(&id, &f.id, 0, NEW).await.unwrap() == bytes(2, NEW),
                "round {round}"
            );
        }
        let report = v.check(&id, ctl()).await.unwrap();
        assert!(
            report.damaged.is_empty() && !report.repaired,
            "round {round}: the list and file disagree"
        );
    }
    println!("one edit takes {edit:?}; {edited} of 60 ended on the new version; {leftovers} left a file to clean up");
    assert!(edited > 0 && leftovers > 0, "the kills didn't land where they matter");
}

//! Twenty long videos in one container, with memory measured. Alone in this
//! file because the measurement covers the whole process.
#![cfg(target_os = "linux")]
mod common;
use common::*;
use cryptainer_core::*;
use std::time::Instant;

fn status(key: &str) -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap();
    s.lines()
        .find_map(|l| l.strip_prefix(key))
        .unwrap()
        .trim_start_matches(':')
        .trim_end_matches("kB")
        .trim()
        .parse::<u64>()
        .unwrap()
        / 1024
}

fn bytes_read() -> u64 {
    let s = std::fs::read_to_string("/proc/self/io").unwrap();
    s.lines()
        .find_map(|l| l.strip_prefix("rchar: "))
        .unwrap()
        .parse::<u64>()
        .unwrap()
        >> 20
}

/// Peak memory in MiB since the last call.
fn peak() -> u64 {
    let peak = status("VmHWM");
    std::fs::write("/proc/self/clear_refs", "5").unwrap();
    peak
}

#[tokio::test(flavor = "multi_thread")]
async fn twenty_videos_stay_within_a_small_memory_budget() {
    let mb: u64 = std::env::var("VIDEO_MB").ok().map_or(150, |v| v.parse().unwrap());
    let size = mb << 20;
    // On disk, not in /tmp, which is often memory.
    let dir = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let v = Vault::open(dir.path()).await.unwrap();
    let files = (0..20).map(|i| source(&format!("video {i}.mp4"), i, size)).collect();
    let r = CreateRequest {
        kdf: KdfParams {
            memory_kb: Some(65536),
            iterations: 2,
            ..kdf()
        },
        ..request("videos", files)
    };
    let base = peak();

    let t = Instant::now();
    let m = v.create(r, ctl()).await.unwrap();
    let (create, create_mb) = (t.elapsed(), peak());

    let (t, before) = (Instant::now(), bytes_read());
    let files = v.unlock(&m.id, pw(PW), ctl()).await.unwrap().files;
    let (unlock, unlock_mb, unlock_read) = (t.elapsed(), peak(), bytes_read() - before);

    // Play two videos the way a player does: small steps, with jumps.
    let before = bytes_read();
    let mut slowest = 0.0f64;
    let mut served = 0;
    for video in [3u64, 17] {
        let media = v.media(&files[video as usize].token).unwrap();
        for start in [0, size - (4 << 20), size / 2] {
            for step in 0..64 {
                let at = start + step * (64 << 10);
                let t = Instant::now();
                let got = media.read(at, 64 << 10).unwrap();
                slowest = slowest.max(t.elapsed().as_secs_f64());
                let mut want = vec![0; got.len()];
                pattern(video, at, &mut want);
                assert!(*got == want);
                served += got.len() >> 10;
            }
        }
    }
    let (play_mb, play_read) = (peak(), bytes_read() - before);
    println!("20 videos of {mb} MB (start {base} MB of memory)");
    println!("lock   {:>7.2} s   peak {create_mb} MB", create.as_secs_f64());
    println!(
        "unlock {:>7.2} s   peak {unlock_mb} MB, read {unlock_read} MB from disk",
        unlock.as_secs_f64()
    );
    println!(
        "play 2 videos: served {} MB, read {play_read} MB, slowest step {:.1} ms, peak {play_mb} MB",
        served >> 10,
        slowest * 1e3
    );

    assert!(create_mb < 110, "locking used {create_mb} MB");
    assert!(unlock_mb < 110, "unlocking used {unlock_mb} MB"); // 64 MB is the password step
    assert!(play_mb < 60, "playing used {play_mb} MB");
    assert!(unlock_read < 5 && play_read < 60, "read far more than needed");
}

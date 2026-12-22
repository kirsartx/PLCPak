mod common;

use std::ffi::OsString;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use common::*;
use plcpak_core::cancel::CancelToken;
use plcpak_core::events::ProgressMeter;
use plcpak_core::sevenzip::{RunError, run, test_integrity};

fn args(list: &[&str], out: &Path, src: &Path) -> Vec<OsString> {
    let mut v: Vec<OsString> = list.iter().map(OsString::from).collect();
    v.push(out.into());
    v.push(src.into());
    v
}

#[test]
fn bug4_progress_is_reported_while_compressing() {
    let Some(exe) = repo_seven_zip() else {
        eprintln!("跳过：没有 dev/7-Zip-Zstandard/7z.exe");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    write(&src.join("a.bin"), &random_bytes(48 * 1024 * 1024, 1));
    let out = dir.path().join("a.7z");
    let sink = RecordingSink::new();
    let mut meter = ProgressMeter::new(48 * 1024 * 1024);
    let result = run(
        &exe,
        &args(
            &[
                "a",
                "-t7z",
                "-m0=zstd",
                "-mx=19",
                "-mmt=1",
                "-bsp1",
                "-bb0",
                "-sccUTF-8",
            ],
            &out,
            &src,
        ),
        &sink,
        Some(&mut meter),
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(result.exit_code, 0, "{}", result.output);
    let percents = sink.percents.lock().unwrap().clone();
    let distinct: std::collections::BTreeSet<u8> = percents.iter().copied().collect();
    assert!(distinct.len() >= 2, "progress values: {percents:?}");
    assert!(test_integrity(&exe, &out, &CancelToken::new()).unwrap());
}

#[test]
fn bug3_cancel_kills_running_7z() {
    let Some(exe) = repo_seven_zip() else {
        eprintln!("跳过：没有 dev/7-Zip-Zstandard/7z.exe");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    write(&src.join("a.bin"), &random_bytes(256 * 1024 * 1024, 2));
    let out = dir.path().join("a.7z");
    let cancel = CancelToken::new();
    let trigger = cancel.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(500));
        trigger.cancel();
    });
    let started = Instant::now();
    let result = run(
        &exe,
        &args(
            &["a", "-t7z", "-m0=zstd", "-mx=22", "-mmt=1", "-bsp1", "-bb0"],
            &out,
            &src,
        ),
        &plcpak_core::events::NullSink,
        None,
        &cancel,
    );
    assert!(matches!(result, Err(RunError::Cancelled)));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn missing_executable_is_spawn_error() {
    let result = run(
        Path::new("C:\\definitely\\not\\here\\7z.exe"),
        &[],
        &plcpak_core::events::NullSink,
        None,
        &CancelToken::new(),
    );
    assert!(matches!(result, Err(RunError::Spawn(_))));
}

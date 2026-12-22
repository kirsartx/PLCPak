mod common;

use common::*;
use plcpak_core::cancel::CancelToken;
use plcpak_core::compress::compress_7z;
use plcpak_core::config::{CompressConfig, Preset};

#[test]
fn compress_7z_produces_single_verified_archive() {
    let Some(exe) = repo_seven_zip() else {
        eprintln!("跳过：没有 dev/7-Zip-Zstandard/7z.exe");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("游戏 A");
    write(
        &src.join("data").join("a.bin"),
        &random_bytes(256 * 1024, 3),
    );
    write(&src.join("readme.txt"), "说明".repeat(1000).as_bytes());
    let out = dir.path().join("游戏 A.7z");
    let config = CompressConfig {
        use_recycle_bin: false,
        ..CompressConfig::default()
    };
    let size = plcpak_core::fsutil::dir_size(&src);
    let outcome = compress_7z(
        &exe,
        &src,
        &out,
        size,
        &config,
        Preset::Fastest,
        &RecordingSink::new(),
        &CancelToken::new(),
    )
    .unwrap();
    assert!(outcome.ok);
    assert_eq!(outcome.files, vec![out.clone()]);
}

#[test]
fn bug7_single_volume_is_renamed_without_size_threshold() {
    let Some(exe) = repo_seven_zip() else {
        eprintln!("跳过：没有 dev/7-Zip-Zstandard/7z.exe");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("zeros");
    write(&src.join("z.bin"), &vec![0u8; 3 * 1024 * 1024]);
    let out = dir.path().join("zeros.7z");
    let config = CompressConfig {
        volume_size_mb: 1,
        use_recycle_bin: false,
        ..CompressConfig::default()
    };
    let size = plcpak_core::fsutil::dir_size(&src);
    let sink = RecordingSink::new();
    let outcome = compress_7z(
        &exe,
        &src,
        &out,
        size,
        &config,
        Preset::Fastest,
        &sink,
        &CancelToken::new(),
    )
    .unwrap();
    assert!(outcome.ok, "{:?}", sink.logs.lock().unwrap());
    assert_eq!(outcome.files, vec![out.clone()]);
    assert!(out.is_file());
    assert!(!dir.path().join("zeros.7z.001").exists());
}

#[test]
fn real_split_keeps_numbered_volumes() {
    let Some(exe) = repo_seven_zip() else {
        eprintln!("跳过：没有 dev/7-Zip-Zstandard/7z.exe");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("rand");
    write(&src.join("r.bin"), &random_bytes(3 * 1024 * 1024, 4));
    let out = dir.path().join("rand.7z");
    let config = CompressConfig {
        volume_size_mb: 1,
        use_recycle_bin: false,
        ..CompressConfig::default()
    };
    let size = plcpak_core::fsutil::dir_size(&src);
    let outcome = compress_7z(
        &exe,
        &src,
        &out,
        size,
        &config,
        Preset::Fastest,
        &RecordingSink::new(),
        &CancelToken::new(),
    )
    .unwrap();
    assert!(outcome.ok);
    assert!(outcome.files.len() >= 3);
    assert!(dir.path().join("rand.7z.001").is_file());
}

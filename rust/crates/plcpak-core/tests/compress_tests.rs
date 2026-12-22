mod common;

use std::io::Read;
use std::thread;
use std::time::Duration;

use common::*;
use plcpak_core::cancel::CancelToken;
use plcpak_core::cancel::Cancelled;
use plcpak_core::compress::compress_7z;
use plcpak_core::compress::compress_tar_zst;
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

#[test]
fn tar_zst_round_trips_with_folder_root() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("游戏 B");
    let payload = random_bytes(300_000, 5);
    write(&src.join("sub").join("data.bin"), &payload);
    write(&src.join("说明.txt"), "你好".as_bytes());
    let out = dir.path().join("游戏 B.tar.zst");
    let config = CompressConfig::default();
    let size = plcpak_core::fsutil::dir_size(&src);
    let outcome = compress_tar_zst(
        &src,
        &out,
        size,
        &config,
        Preset::Fastest,
        16.0,
        &RecordingSink::new(),
        &CancelToken::new(),
    )
    .unwrap();
    assert!(outcome.ok);
    assert!(!dir.path().join("游戏 B.tar.zst.partial").exists());

    let decoder = zstd::stream::read::Decoder::new(std::fs::File::open(&out).unwrap()).unwrap();
    let mut archive = tar::Archive::new(decoder);
    let mut found = std::collections::HashMap::new();
    for entry in archive.entries().unwrap() {
        let mut entry = entry.unwrap();
        let path = entry.path().unwrap().to_string_lossy().replace('\\', "/");
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        found.insert(path, bytes);
    }
    assert_eq!(found.get("游戏 B/sub/data.bin"), Some(&payload));
    assert_eq!(
        found.get("游戏 B/说明.txt").map(|b| b.as_slice()),
        Some("你好".as_bytes())
    );
}

#[test]
fn tar_zst_cancel_removes_partial_output() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("big");
    for i in 0..8 {
        write(
            &src.join(format!("f{i}.bin")),
            &random_bytes(32 * 1024 * 1024, 10 + i),
        );
    }
    let out = dir.path().join("big.tar.zst");
    let cancel = CancelToken::new();
    let trigger = cancel.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        trigger.cancel();
    });
    let size = plcpak_core::fsutil::dir_size(&src);
    let config = CompressConfig {
        compress_threads: 1,
        ..CompressConfig::default()
    };
    let result = compress_tar_zst(
        &src,
        &out,
        size,
        &config,
        Preset::Smallest,
        64.0,
        &RecordingSink::new(),
        &cancel,
    );
    assert_eq!(result.unwrap_err(), Cancelled);
    assert!(!out.exists());
    assert!(!dir.path().join("big.tar.zst.partial").exists());
}

#[test]
fn tar_zst_cancel_before_start_does_not_publish() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("tiny");
    write(&src.join("a.txt"), b"hello");
    let out = dir.path().join("tiny.tar.zst");
    let cancel = CancelToken::new();
    cancel.cancel();
    let size = plcpak_core::fsutil::dir_size(&src);
    let config = CompressConfig::default();
    let result = compress_tar_zst(
        &src,
        &out,
        size,
        &config,
        Preset::Fastest,
        16.0,
        &RecordingSink::new(),
        &cancel,
    );
    assert_eq!(result.unwrap_err(), Cancelled);
    assert!(!out.exists());
    assert!(!dir.path().join("tiny.tar.zst.partial").exists());
}

#[test]
fn tar_zst_overwrites_existing_output() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("replace");
    write(&src.join("a.txt"), b"hello");
    let out = dir.path().join("replace.tar.zst");
    let config = CompressConfig::default();
    let size = plcpak_core::fsutil::dir_size(&src);
    let first = compress_tar_zst(
        &src,
        &out,
        size,
        &config,
        Preset::Fastest,
        16.0,
        &RecordingSink::new(),
        &CancelToken::new(),
    )
    .unwrap();
    assert!(first.ok);
    assert!(out.is_file());

    let second = compress_tar_zst(
        &src,
        &out,
        size,
        &config,
        Preset::Fastest,
        16.0,
        &RecordingSink::new(),
        &CancelToken::new(),
    )
    .unwrap();
    assert!(second.ok);
    assert!(out.is_file());
    assert!(!dir.path().join("replace.tar.zst.partial").exists());
    assert!(!dir.path().join("replace.tar.zst.bak").exists());

    let mut magic = [0u8; 4];
    std::fs::File::open(&out)
        .unwrap()
        .read_exact(&mut magic)
        .unwrap();
    assert_eq!(magic, [0x28, 0xB5, 0x2F, 0xFD]);
}

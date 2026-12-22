mod common;

use common::*;
use plcpak_core::cancel::CancelToken;
use plcpak_core::compress::Format;
use plcpak_core::config::Preset;
use plcpak_core::paths::AppPaths;
use plcpak_core::pipeline::{Engine, Options};

fn engine(fx: &Fixture) -> Engine {
    Engine::open(AppPaths::with_data_root(fx.dir.path(), &fx.data))
}

fn opts() -> Options {
    Options {
        preview: false,
        clean: true,
        compress: false,
        force: false,
        format: Format::TarZst,
        preset: Preset::Fastest,
        include_name_only: false,
        selected_rels: None,
    }
}

fn never(_: &str) -> bool {
    false
}

#[test]
fn preview_lists_but_does_not_delete() {
    let fx = Fixture::new();
    write(&fx.game.join("广告.txt"), AD_TXT);
    let mut e = engine(&fx);
    let sink = RecordingSink::new();
    let (code, results) = e.run(
        std::slice::from_ref(&fx.game),
        &Options {
            preview: true,
            ..opts()
        },
        &mut never,
        &sink,
        &CancelToken::new(),
    );
    assert_eq!(code, 0);
    assert_eq!(results[0].matched, 1);
    assert_eq!(results[0].matched_files, vec!["广告.txt".to_string()]);
    assert!(fx.game.join("广告.txt").exists());
    assert!(
        sink.logs
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("[将删] 广告.txt"))
    );
}

#[test]
fn clean_below_threshold_deletes_hash_matches_only() {
    let fx = Fixture::new();
    write(&fx.game.join("广告.txt"), AD_TXT);
    write(&fx.game.join("1.png"), b"GAME-PNG-REAL");
    let mut e = engine(&fx);
    let (code, results) = e.run(
        std::slice::from_ref(&fx.game),
        &opts(),
        &mut never,
        &RecordingSink::new(),
        &CancelToken::new(),
    );
    assert_eq!(code, 0);
    assert_eq!(results[0].removed, 1);
    assert!(!fx.game.join("广告.txt").exists());
    assert!(fx.game.join("1.png").exists());
    let log = e.store.as_ref().unwrap().recent_cleanups(1).unwrap();
    assert_eq!(log[0].count, 1);
}

#[test]
fn above_threshold_needs_confirmation_and_skips_compress_when_refused() {
    let fx = Fixture::new();
    write(&fx.game.join("广告.txt"), AD_TXT);
    let mut e = engine(&fx);
    e.config.ad_confirm_threshold = 1;
    let mut asked = Vec::new();
    let mut refuse = |msg: &str| {
        asked.push(msg.to_string());
        false
    };
    let o = Options {
        compress: true,
        ..opts()
    };
    let (_, results) = e.run(
        std::slice::from_ref(&fx.game),
        &o,
        &mut refuse,
        &RecordingSink::new(),
        &CancelToken::new(),
    );
    assert_eq!(asked, vec!["匹配 1 项，输入 Y 确认删除".to_string()]);
    assert_eq!(results[0].removed, 0);
    assert!(!results[0].compressed);
    assert!(fx.game.join("广告.txt").exists());

    let (_, results) = e.run(
        std::slice::from_ref(&fx.game),
        &Options { force: true, ..o },
        &mut never,
        &RecordingSink::new(),
        &CancelToken::new(),
    );
    assert_eq!(results[0].removed, 1);
    assert!(results[0].compress_ok);
}

#[test]
fn missing_path_reports_error_and_exit_1() {
    let fx = Fixture::new();
    let mut e = engine(&fx);
    let missing = fx.dir.path().join("nope");
    let (code, results) = e.run(
        &[missing],
        &opts(),
        &mut never,
        &RecordingSink::new(),
        &CancelToken::new(),
    );
    assert_eq!(code, 1);
    assert!(!results[0].exists);
    assert_eq!(results[0].error.as_deref(), Some("路径不存在"));
}

#[test]
fn tar_zst_compress_works_without_7z() {
    let fx = Fixture::new();
    write(&fx.game.join("main.dat"), &random_bytes(100_000, 9));
    let mut e = engine(&fx);
    e.seven_zip = None;
    let o = Options {
        clean: false,
        compress: true,
        ..opts()
    };
    let (code, results) = e.run(
        std::slice::from_ref(&fx.game),
        &o,
        &mut never,
        &RecordingSink::new(),
        &CancelToken::new(),
    );
    assert_eq!(code, 0);
    assert!(results[0].compress_ok);
    let out = fx.dir.path().join("game.tar.zst");
    assert_eq!(
        results[0].compress_output.as_deref(),
        Some(out.to_string_lossy().as_ref())
    );
    assert!(out.is_file());
}

#[test]
fn selected_rels_delete_only_checked_items() {
    let fx = Fixture::new();
    write(&fx.game.join("广告.txt"), AD_TXT);
    write(&fx.game.join("留下.txt"), AD_TXT);
    let mut e = engine(&fx);
    let o = Options {
        force: true,
        selected_rels: Some(vec!["广告.txt".into()]),
        ..opts()
    };
    let (code, results) = e.run(
        std::slice::from_ref(&fx.game),
        &o,
        &mut never,
        &RecordingSink::new(),
        &CancelToken::new(),
    );
    assert_eq!(code, 0);
    assert_eq!(results[0].removed, 1);
    assert!(!fx.game.join("广告.txt").exists());
    assert!(fx.game.join("留下.txt").exists());
}

#[test]
fn seven_zip_format_without_7z_fails_fast() {
    let fx = Fixture::new();
    let mut e = engine(&fx);
    e.seven_zip = None;
    let o = Options {
        compress: true,
        format: Format::SevenZ,
        ..opts()
    };
    let sink = RecordingSink::new();
    let (code, results) = e.run(
        std::slice::from_ref(&fx.game),
        &o,
        &mut never,
        &sink,
        &CancelToken::new(),
    );
    assert_eq!(code, 1);
    assert!(results.is_empty());
    assert!(
        sink.logs
            .lock()
            .unwrap()
            .iter()
            .any(|l| l == "[错误] 找不到 7z.exe")
    );
}

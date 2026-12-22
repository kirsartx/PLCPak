mod common;

use std::fs;
use std::time::Instant;

use common::*;
use plcpak_core::cancel::{CancelToken, Cancelled};
use plcpak_core::scan::{MatchKind, scan, scan_with_deadline};
use plcpak_core::store::Store;

fn rels(report: &plcpak_core::scan::ScanReport, kind: MatchKind) -> Vec<String> {
    let mut v: Vec<String> = report
        .items
        .iter()
        .filter(|i| i.kind == kind)
        .map(|i| i.rel.clone())
        .collect();
    v.sort();
    v
}

#[test]
fn bug1_same_name_different_content_png_is_kept() {
    let fx = Fixture::new();
    write(&fx.game.join("img").join("1.png"), b"GAME-PNG-REAL");
    write(&fx.game.join("ui").join("1.png"), b"PNG-AE");
    write(&fx.game.join("ads").join("1.png"), AD_PNG);
    let report = scan(
        &fx.game,
        Some(&fx.samples()),
        &fx.config(),
        None,
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(
        rels(&report, MatchKind::Hash),
        vec!["ads/1.png".to_string()]
    );
    assert!(rels(&report, MatchKind::NameOnly).is_empty());
    assert_eq!(report.scanned, 3);
}

#[test]
fn oversize_candidate_is_name_only() {
    let fx = Fixture::new();
    let big = random_bytes(1_200_000, 7);
    write(&fx.data.join("AD-Samples").join("big.bin"), &big);
    let mut other = random_bytes(1_200_000, 8);
    other[0] ^= 0xFF;
    write(&fx.game.join("big.bin"), &other);
    let mut config = fx.config();
    config.hash_max_file_mb = 1;
    let report = scan(
        &fx.game,
        Some(&fx.samples()),
        &config,
        None,
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(
        rels(&report, MatchKind::NameOnly),
        vec!["big.bin".to_string()]
    );
}

#[test]
fn bug2_generic_folder_names_are_never_matched() {
    let fx = Fixture::new();
    write(&fx.game.join("pc").join("Game.exe"), b"binary");
    write(&fx.game.join("安卓").join("game.apk"), b"apk");
    let report = scan(
        &fx.game,
        Some(&fx.samples()),
        &fx.config(),
        None,
        &CancelToken::new(),
    )
    .unwrap();
    assert!(report.items.is_empty(), "{:?}", report.items);
}

#[test]
fn bug2_folder_of_ad_samples_is_hash_match_and_absorbs_files() {
    let fx = Fixture::new();
    write(
        &fx.game.join("老王论坛下载").join("说明.txt"),
        AD_FOLDER_TXT,
    );
    let report = scan(
        &fx.game,
        Some(&fx.samples()),
        &fx.config(),
        None,
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(report.items.len(), 1);
    assert!(report.items[0].is_dir);
    assert_eq!(report.items[0].kind, MatchKind::Hash);
    assert_eq!(report.items[0].rel, "老王论坛下载");
}

#[test]
fn bug2_folder_with_mostly_game_files_is_name_only() {
    let fx = Fixture::new();
    let folder = fx.game.join("老王论坛下载");
    write(&folder.join("说明.txt"), AD_FOLDER_TXT);
    write(&folder.join("a.dat"), b"game a");
    write(&folder.join("b.dat"), b"game b");
    write(&folder.join("c.dat"), b"game c");
    let report = scan(
        &fx.game,
        Some(&fx.samples()),
        &fx.config(),
        None,
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(
        rels(&report, MatchKind::NameOnly),
        vec!["老王论坛下载".to_string()]
    );
    assert_eq!(
        rels(&report, MatchKind::Hash),
        vec!["老王论坛下载/说明.txt".to_string()]
    );
}

#[test]
fn whitelist_skips_matches() {
    let fx = Fixture::new();
    write(&fx.game.join("keep").join("广告.txt"), AD_TXT);
    write(&fx.game.join("drop").join("广告.txt"), AD_TXT);
    let mut config = fx.config();
    config.whitelist = vec!["KEEP\\*".to_string()];
    let report = scan(
        &fx.game,
        Some(&fx.samples()),
        &config,
        None,
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(
        rels(&report, MatchKind::Hash),
        vec!["drop/广告.txt".to_string()]
    );
}

#[test]
fn bug5_cache_sees_new_ad_in_deep_subfolder() {
    let fx = Fixture::new();
    write(&fx.game.join("deep").join("a").join("readme.md"), b"game");
    let mut store = Store::open_in_memory().unwrap();
    let samples = fx.samples();
    let config = fx.config();
    let first = scan(
        &fx.game,
        Some(&samples),
        &config,
        Some(&mut store),
        &CancelToken::new(),
    )
    .unwrap();
    assert!(first.items.is_empty());
    write(&fx.game.join("deep").join("a").join("广告.txt"), AD_TXT);
    let second = scan(
        &fx.game,
        Some(&samples),
        &config,
        Some(&mut store),
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(
        rels(&second, MatchKind::Hash),
        vec!["deep/a/广告.txt".to_string()]
    );
}

#[test]
fn cached_hash_is_reused_and_invalidated_on_change() {
    let fx = Fixture::new();
    let file = fx.game.join("广告.txt");
    write(&file, AD_TXT);
    let mut store = Store::open_in_memory().unwrap();
    let samples = fx.samples();
    let config = fx.config();
    scan(
        &fx.game,
        Some(&samples),
        &config,
        Some(&mut store),
        &CancelToken::new(),
    )
    .unwrap();
    let meta = fs::metadata(&file).unwrap();
    let key = (
        plcpak_core::fsutil::cache_key(&file),
        meta.len(),
        plcpak_core::fsutil::mtime_ns(&meta),
    );
    assert_eq!(store.cached_hashes(&[key]).len(), 1);
    // NTFS 的修改时间按系统时钟刻度更新，同一刻度内重写会得到相同 mtime。
    std::thread::sleep(std::time::Duration::from_millis(50));
    write(&file, b"AD-2");
    let report = scan(
        &fx.game,
        Some(&samples),
        &config,
        Some(&mut store),
        &CancelToken::new(),
    )
    .unwrap();
    assert!(report.items.is_empty());
}

#[test]
fn bug6_deadline_marks_report_incomplete() {
    let fx = Fixture::new();
    for i in 0..3000 {
        write(
            &fx.game
                .join(format!("d{}", i % 30))
                .join(format!("f{i}.dat")),
            b"x",
        );
    }
    let report = scan_with_deadline(
        &fx.game,
        Some(&fx.samples()),
        &fx.config(),
        None,
        &CancelToken::new(),
        Some(Instant::now()),
    )
    .unwrap();
    assert!(report.incomplete);
}

#[test]
fn cancelled_token_stops_scan() {
    let fx = Fixture::new();
    write(&fx.game.join("a.txt"), b"x");
    let cancel = CancelToken::new();
    cancel.cancel();
    let result = scan(&fx.game, Some(&fx.samples()), &fx.config(), None, &cancel);
    assert_eq!(result.unwrap_err(), Cancelled);
}

#[test]
fn no_samples_means_no_items_but_counts_files() {
    let fx = Fixture::new();
    write(&fx.game.join("a.txt"), b"x");
    let report = scan(&fx.game, None, &fx.config(), None, &CancelToken::new()).unwrap();
    assert_eq!(report.scanned, 1);
    assert!(report.items.is_empty());
}

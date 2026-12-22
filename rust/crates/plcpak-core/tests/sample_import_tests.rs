mod common;

use common::*;
use plcpak_core::cancel::CancelToken;
use plcpak_core::paths::AppPaths;
use plcpak_core::pipeline::Engine;
use plcpak_core::samples::{AdSamples, import_paths};
use plcpak_core::scan::{MatchKind, scan};

fn engine(fx: &Fixture) -> Engine {
    Engine::open(AppPaths::with_data_root(fx.dir.path(), &fx.data))
}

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
fn unknown_ad_is_invisible_until_imported_then_hash_matched() {
    let fx = Fixture::new();
    let ad = fx.game.join("新广告.url");
    write(&ad, b"http://new-ad.example");
    let before = scan(
        &fx.game,
        Some(&fx.samples()),
        &fx.config(),
        None,
        &CancelToken::new(),
    )
    .unwrap();
    assert!(before.items.is_empty());

    let mut engine = engine(&fx);
    let stats = engine.import_samples(std::slice::from_ref(&ad)).unwrap();
    assert_eq!(stats.added, 1);
    assert!(
        engine
            .samples
            .as_ref()
            .unwrap()
            .names
            .contains_key("新广告.url")
    );

    let after = engine.preview(&fx.game, &CancelToken::new()).unwrap();
    assert_eq!(
        rels(&after, MatchKind::Hash),
        vec!["新广告.url".to_string()]
    );
}

#[test]
fn same_name_new_content_is_matched_after_import_without_losing_old_sample() {
    let fx = Fixture::new();
    write(&fx.game.join("广告.txt"), b"AD-NEW-VARIANT");
    write(&fx.game.join("old").join("广告.txt"), AD_TXT);
    let before = scan(
        &fx.game,
        Some(&fx.samples()),
        &fx.config(),
        None,
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(
        rels(&before, MatchKind::Hash),
        vec!["old/广告.txt".to_string()]
    );

    let mut engine = engine(&fx);
    engine.import_samples(&[fx.game.join("广告.txt")]).unwrap();
    assert_eq!(
        std::fs::read(fx.data.join("AD-Samples").join("广告.txt")).unwrap(),
        AD_TXT
    );
    let after = engine.preview(&fx.game, &CancelToken::new()).unwrap();
    assert_eq!(
        rels(&after, MatchKind::Hash),
        vec!["old/广告.txt".to_string(), "广告.txt".to_string()]
    );
}

#[test]
fn imported_folder_is_detected_on_next_scan() {
    let fx = Fixture::new();
    let folder = fx.game.join("新广告目录");
    write(&folder.join("说明.txt"), b"NEW-FOLDER-AD");
    write(&folder.join("链接.url"), b"http://folder-ad.example");
    let mut engine = engine(&fx);
    engine
        .import_samples(std::slice::from_ref(&folder))
        .unwrap();
    let report = engine.preview(&fx.game, &CancelToken::new()).unwrap();
    assert_eq!(report.items.len(), 1);
    assert!(report.items[0].is_dir);
    assert_eq!(report.items[0].kind, MatchKind::Hash);
    assert_eq!(report.items[0].rel, "新广告目录");
}

#[test]
fn import_does_not_delete_the_original_game_file() {
    let fx = Fixture::new();
    let ad = fx.game.join("新广告.url");
    write(&ad, b"http://keep-original");
    let mut engine = engine(&fx);
    engine.import_samples(std::slice::from_ref(&ad)).unwrap();
    assert!(ad.exists());
    assert_eq!(std::fs::read(&ad).unwrap(), b"http://keep-original");
}

#[test]
fn same_content_different_name_is_not_auto_matched_until_name_is_known() {
    let fx = Fixture::new();
    write(&fx.game.join("renamed-ad.txt"), AD_TXT);
    let before = scan(
        &fx.game,
        Some(&fx.samples()),
        &fx.config(),
        None,
        &CancelToken::new(),
    )
    .unwrap();
    assert!(before.items.is_empty());

    import_paths(
        &fx.data.join("AD-Samples"),
        &[fx.game.join("renamed-ad.txt")],
    )
    .unwrap();
    let samples = AdSamples::load(&fx.data.join("AD-Samples"), None).unwrap();
    let after = scan(
        &fx.game,
        Some(&samples),
        &fx.config(),
        None,
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(
        rels(&after, MatchKind::Hash),
        vec!["renamed-ad.txt".to_string()]
    );
}

#[test]
fn sync_manifest_picks_up_manually_copied_sample() {
    let fx = Fixture::new();
    write(
        &fx.data.join("AD-Samples").join("手拷广告.txt"),
        b"MANUAL-AD",
    );
    write(&fx.game.join("手拷广告.txt"), b"MANUAL-AD");
    let mut engine = engine(&fx);
    let before = engine.preview(&fx.game, &CancelToken::new()).unwrap();
    assert_eq!(
        rels(&before, MatchKind::Hash),
        vec!["手拷广告.txt".to_string()]
    );

    let stats = engine.sync_manifest().unwrap();
    assert!(stats.added >= 1);
    let text =
        std::fs::read_to_string(fx.data.join("AD-Samples").join("ad-manifest.json")).unwrap();
    assert!(text.contains("手拷广告.txt"));
}

#[test]
fn engine_without_samples_dir_can_create_library_on_import() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let game = dir.path().join("game");
    write(&game.join("新广告.txt"), b"FIRST-AD");
    let mut engine = Engine::open(AppPaths::with_data_root(dir.path(), &data));
    assert!(engine.samples.is_none());
    engine.import_samples(&[game.join("新广告.txt")]).unwrap();
    assert!(engine.samples.is_some());
    let report = engine.preview(&game, &CancelToken::new()).unwrap();
    assert_eq!(
        rels(&report, MatchKind::Hash),
        vec!["新广告.txt".to_string()]
    );
}

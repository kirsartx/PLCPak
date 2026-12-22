mod common;

use std::fs;

use common::*;
use plcpak_core::cancel::CancelToken;
use plcpak_core::cleanup::remove;
use plcpak_core::scan::scan;

#[test]
fn removes_selected_items_and_only_parents_it_emptied() {
    let fx = Fixture::new();
    write(&fx.game.join("ads").join("广告.txt"), AD_TXT);
    write(
        &fx.game.join("老王论坛下载").join("说明.txt"),
        AD_FOLDER_TXT,
    );
    write(&fx.game.join("main.exe"), b"game");
    fs::create_dir_all(fx.game.join("save")).unwrap();
    let report = scan(
        &fx.game,
        Some(&fx.samples()),
        &fx.config(),
        None,
        &CancelToken::new(),
    )
    .unwrap();
    let selected = report.selected(false);
    let outcome = remove(&fx.game, &selected, false);

    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert_eq!(outcome.removed.len(), 2);
    assert!(
        outcome
            .removed
            .contains(&"ads/广告.txt (deleted)".to_string())
    );
    assert!(
        outcome
            .removed
            .contains(&"[文件夹] 老王论坛下载 (deleted)".to_string())
    );
    assert!(
        !fx.game.join("ads").exists(),
        "emptied parent should be removed"
    );
    assert!(!fx.game.join("老王论坛下载").exists());
    assert!(
        fx.game.join("save").is_dir(),
        "pre-existing empty dir must stay"
    );
    assert!(fx.game.join("main.exe").is_file());
    assert!(fx.game.is_dir(), "target itself must stay");
}

#[test]
fn name_only_items_are_kept_unless_selected() {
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

    let outcome = remove(&fx.game, &report.selected(false), false);
    assert_eq!(
        outcome.removed,
        vec!["老王论坛下载/说明.txt (deleted)".to_string()]
    );
    assert!(folder.join("a.dat").is_file());

    let report = scan(
        &fx.game,
        Some(&fx.samples()),
        &fx.config(),
        None,
        &CancelToken::new(),
    )
    .unwrap();
    let outcome = remove(&fx.game, &report.selected(true), false);
    assert_eq!(
        outcome.removed,
        vec!["[文件夹] 老王论坛下载 (deleted)".to_string()]
    );
    assert!(!folder.exists());
}

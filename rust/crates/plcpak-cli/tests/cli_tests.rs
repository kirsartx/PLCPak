use std::fs;
use std::path::Path;

use assert_cmd::Command;
use predicates::str::contains;

fn data_dir(root: &Path) -> std::path::PathBuf {
    let data = root.join("data");
    let samples = data.join("AD-Samples");
    fs::create_dir_all(&samples).unwrap();
    fs::write(samples.join("广告.txt"), b"AD-1").unwrap();
    fs::write(
        data.join("compress-config.json"),
        r#"{ "UseRecycleBin": false, "AdConfirmThreshold": 20 }"#,
    )
    .unwrap();
    data
}

fn cli(data: &Path) -> Command {
    let mut cmd = Command::cargo_bin("plcpak-cli").unwrap();
    cmd.env("PLCPAK_DATA_DIR", data);
    cmd
}

#[test]
fn version_prints_display_name() {
    let dir = tempfile::tempdir().unwrap();
    cli(&data_dir(dir.path()))
        .arg("--version")
        .assert()
        .success()
        .stdout(contains("PLCPak CLI v2.0.0-alpha.1"));
}

#[test]
fn job_commands_exit_2() {
    let dir = tempfile::tempdir().unwrap();
    cli(&data_dir(dir.path()))
        .arg("-JobList")
        .assert()
        .code(2)
        .stderr(contains("请使用 PLCPak WinUI"));
}

#[test]
fn no_args_prints_usage() {
    let dir = tempfile::tempdir().unwrap();
    cli(&data_dir(dir.path()))
        .assert()
        .success()
        .stdout(contains("用法"));
}

#[test]
fn bad_format_is_error() {
    let dir = tempfile::tempdir().unwrap();
    let game = dir.path().join("game");
    fs::create_dir_all(&game).unwrap();
    cli(&data_dir(dir.path()))
        .args(["-Format", "zip"])
        .arg(&game)
        .assert()
        .code(1)
        .stderr(contains("-Format 只能是 7z、tar.zst 或 both"));
}

#[test]
fn preview_json_reports_matches_for_path_with_spaces() {
    let dir = tempfile::tempdir().unwrap();
    let data = data_dir(dir.path());
    let game = dir.path().join("my game");
    fs::create_dir_all(game.join("sub")).unwrap();
    fs::write(game.join("sub").join("广告.txt"), b"AD-1").unwrap();
    let output = cli(&data)
        .args(["-Preview", "-Json", "-Path"])
        .arg(&game)
        .output()
        .unwrap();
    assert!(output.status.success());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["version"], "2.0.0-alpha.1");
    assert_eq!(report["exitCode"], 0);
    assert_eq!(report["paths"][0]["matched"], 1);
    assert_eq!(report["paths"][0]["matchedFiles"][0], "sub/广告.txt");
    assert!(game.join("sub").join("广告.txt").exists());
}

#[test]
fn clean_tar_zst_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let data = data_dir(dir.path());
    let game = dir.path().join("game");
    fs::create_dir_all(&game).unwrap();
    fs::write(game.join("广告.txt"), b"AD-1").unwrap();
    fs::write(game.join("main.dat"), vec![7u8; 4096]).unwrap();
    cli(&data)
        .args(["-Format", "tar.zst", "-Preset", "fastest"])
        .arg(&game)
        .assert()
        .success()
        .stdout(contains("完成 =>"));
    assert!(!game.join("广告.txt").exists());
    assert!(dir.path().join("game.tar.zst").is_file());
}

#[test]
fn set_then_show_config() {
    let dir = tempfile::tempdir().unwrap();
    let data = data_dir(dir.path());
    cli(&data)
        .args(["-SetConfig", "-VolumeSizeMB", "1000", "-Preset", "smallest"])
        .assert()
        .success()
        .stdout(contains("已保存压缩配置"));
    let output = cli(&data).args(["-ShowConfig", "-Json"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["config"]["VolumeSizeMB"], 1000);
    assert_eq!(report["config"]["Preset"], "Smallest");
    cli(&data)
        .args(["-SetConfig", "-VolumeSizeMB", "0"])
        .assert()
        .code(1)
        .stderr(contains("分卷大小 需要 1 到 100000 的整数"));
}

#[test]
fn add_sample_then_preview_finds_new_ad() {
    let dir = tempfile::tempdir().unwrap();
    let data = data_dir(dir.path());
    let game = dir.path().join("game");
    fs::create_dir_all(&game).unwrap();
    fs::write(game.join("新广告.url"), b"http://cli-ad.example").unwrap();
    cli(&data)
        .args(["-Preview", "-Json", "-Path"])
        .arg(&game)
        .assert()
        .success()
        .stdout(contains("\"matched\": 0"));
    let added = cli(&data)
        .args(["-AddSample", "-Json"])
        .arg(game.join("新广告.url"))
        .output()
        .unwrap();
    assert!(added.status.success());
    let report: serde_json::Value = serde_json::from_slice(&added.stdout).unwrap();
    assert_eq!(report["import"]["added"], 1);
    assert!(data.join("AD-Samples").join("新广告.url").is_file());
    assert!(game.join("新广告.url").exists());
    let preview = cli(&data)
        .args(["-Preview", "-Json", "-Path"])
        .arg(&game)
        .output()
        .unwrap();
    assert!(preview.status.success());
    let report: serde_json::Value = serde_json::from_slice(&preview.stdout).unwrap();
    assert_eq!(report["paths"][0]["matched"], 1);
    assert_eq!(report["paths"][0]["matchedFiles"][0], "新广告.url");
}

#[test]
fn add_sample_without_path_is_error() {
    let dir = tempfile::tempdir().unwrap();
    cli(&data_dir(dir.path()))
        .arg("-AddSample")
        .assert()
        .code(1)
        .stderr(contains("-AddSample 需要至少一个文件或文件夹路径"));
}

#[test]
fn list_and_sync_samples() {
    let dir = tempfile::tempdir().unwrap();
    let data = data_dir(dir.path());
    fs::write(data.join("AD-Samples").join("手拷.txt"), b"MANUAL").unwrap();
    cli(&data)
        .arg("-SyncManifest")
        .assert()
        .success()
        .stdout(contains("已同步样本清单"));
    let output = cli(&data).args(["-ListSamples", "-Json"]).output().unwrap();
    assert!(output.status.success());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(report["samples"]["files"].as_u64().unwrap() >= 2);
}

#[test]
fn missing_path_exit_1() {
    let dir = tempfile::tempdir().unwrap();
    // 用 tar.zst，避免结果取决于本机是否装了系统版 7-Zip。
    cli(&data_dir(dir.path()))
        .args(["-Format", "tar.zst"])
        .arg(dir.path().join("nope"))
        .assert()
        .code(1)
        .stderr(contains("[错误] 不存在"));
}

#![allow(dead_code)]

use std::fs;
use std::path::{Path, PathBuf};

use plcpak_core::config::CompressConfig;

pub fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

pub fn random_bytes(len: usize, seed: u64) -> Vec<u8> {
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        out.extend_from_slice(&state.to_le_bytes());
    }
    out.truncate(len);
    out
}

pub const AD_TXT: &[u8] = b"AD-1";
pub const AD_PNG: &[u8] = b"PNG-AD";
pub const AD_FOLDER_TXT: &[u8] = b"AD-FOLDER";

/// 数据根 `data/`（含 AD-Samples 与 compress-config.json）加一个空的游戏目录 `game/`。
pub struct Fixture {
    pub dir: tempfile::TempDir,
    pub data: PathBuf,
    pub game: PathBuf,
}

impl Fixture {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let samples = data.join("AD-Samples");
        write(&samples.join("广告.txt"), AD_TXT);
        write(&samples.join("1.png"), AD_PNG);
        write(
            &samples.join("老王论坛下载").join("说明.txt"),
            AD_FOLDER_TXT,
        );
        write(
            &samples.join("ad-manifest.json"),
            "{\"folders\":[\"pc\",\"安卓\"],\"files\":[]}".as_bytes(),
        );
        let game = dir.path().join("game");
        fs::create_dir_all(&game).unwrap();
        let config = CompressConfig {
            use_recycle_bin: false,
            ..CompressConfig::default()
        };
        plcpak_core::config::save(&data.join("compress-config.json"), &config).unwrap();
        Self { dir, data, game }
    }

    pub fn samples(&self) -> plcpak_core::samples::AdSamples {
        plcpak_core::samples::AdSamples::load(&self.data.join("AD-Samples"), None).unwrap()
    }

    pub fn config(&self) -> CompressConfig {
        plcpak_core::config::load(&self.data.join("compress-config.json"))
    }
}

/// 仓库自带的 7-Zip ZS（dev/7-Zip-Zstandard/7z.exe），找不到时返回 None。
pub fn repo_seven_zip() -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("..")
        .join("dev")
        .join("7-Zip-Zstandard")
        .join("7z.exe");
    path.is_file().then_some(path)
}

pub struct RecordingSink {
    pub logs: std::sync::Mutex<Vec<String>>,
    pub percents: std::sync::Mutex<Vec<u8>>,
}

impl RecordingSink {
    pub fn new() -> Self {
        Self {
            logs: Default::default(),
            percents: Default::default(),
        }
    }
}

impl plcpak_core::events::Sink for RecordingSink {
    fn log(&self, line: &str) {
        self.logs.lock().unwrap().push(line.to_string());
    }
    fn progress(&self, progress: plcpak_core::events::Progress) {
        self.percents.lock().unwrap().push(progress.percent);
    }
}

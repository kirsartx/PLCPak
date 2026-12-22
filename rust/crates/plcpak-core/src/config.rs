use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Preset {
    Fastest,
    #[default]
    Balanced,
    Smallest,
}

impl Preset {
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_lowercase().as_str() {
            "fastest" | "fast" | "极速" => Some(Self::Fastest),
            "balanced" | "均衡" => Some(Self::Balanced),
            "smallest" | "small" | "最小体积" | "最小" => Some(Self::Smallest),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fastest => "极速",
            Self::Balanced => "均衡",
            Self::Smallest => "最小体积",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Fastest => Self::Balanced,
            Self::Balanced => Self::Smallest,
            Self::Smallest => Self::Fastest,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
pub struct CompressConfig {
    #[serde(rename = "VolumeSizeMB")]
    pub volume_size_mb: i32,
    pub ad_scan_timeout_sec: i32,
    pub ad_confirm_threshold: i32,
    pub use_recycle_bin: bool,
    pub preview_before_clean: bool,
    pub parallel_hash_workers: i32,
    pub use_scan_cache: bool,
    #[serde(rename = "HashMaxFileMB")]
    pub hash_max_file_mb: i32,
    pub compress_threads: i32,
    pub temp_dir: String,
    pub skip_store_compress: bool,
    pub manifest_stale_days: i32,
    pub whitelist: Vec<String>,
    pub recent_projects: Vec<String>,
    pub hash_skip_extensions: Vec<String>,
    pub ad_like_extensions: Vec<String>,
    pub preset: Preset,
}

pub fn default_hash_skip_extensions() -> Vec<String> {
    [
        ".png", ".jpg", ".jpeg", ".gif", ".bmp", ".webp", ".apk", ".dll", ".exe", ".mp4", ".avi",
        ".mkv", ".mp3", ".wav", ".zip", ".7z", ".rar", ".zst", ".tar", ".iso", ".unity3d",
        ".assets", ".bundle",
    ]
    .map(String::from)
    .to_vec()
}

pub fn default_ad_like_extensions() -> Vec<String> {
    [
        ".txt", ".url", ".bat", ".cmd", ".lnk", ".ini", ".html", ".htm", ".pdf", ".doc", ".docx",
        ".zip", ".apk",
    ]
    .map(String::from)
    .to_vec()
}

impl Default for CompressConfig {
    fn default() -> Self {
        Self {
            volume_size_mb: 1900,
            ad_scan_timeout_sec: 300,
            ad_confirm_threshold: 20,
            use_recycle_bin: true,
            preview_before_clean: true,
            parallel_hash_workers: 4,
            use_scan_cache: true,
            hash_max_file_mb: 50,
            compress_threads: 0,
            temp_dir: String::new(),
            skip_store_compress: true,
            manifest_stale_days: 7,
            whitelist: Vec::new(),
            recent_projects: Vec::new(),
            hash_skip_extensions: default_hash_skip_extensions(),
            ad_like_extensions: default_ad_like_extensions(),
            preset: Preset::Balanced,
        }
    }
}

pub fn load(path: &Path) -> CompressConfig {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| parse(&text))
        .unwrap_or_default()
}

pub fn parse(text: &str) -> Option<CompressConfig> {
    let mut value: serde_json::Value =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if let Some(object) = value.as_object_mut() {
        object.retain(|_, v| !v.is_null());
    }
    let mut config: CompressConfig = serde_json::from_value(value).ok()?;
    if config.hash_skip_extensions.is_empty() {
        config.hash_skip_extensions = default_hash_skip_extensions();
    }
    if config.ad_like_extensions.is_empty() {
        config.ad_like_extensions = default_ad_like_extensions();
    }
    Some(config)
}

pub fn save(path: &Path, config: &CompressConfig) -> io::Result<()> {
    let json = serde_json::to_string_pretty(config).map_err(io::Error::other)?;
    crate::fsutil::write_atomic(path, json.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_legacy_file_with_bom_and_missing_fields() {
        let text = "\u{feff}{\n  \"VolumeSizeMB\": 1000,\n  \"UseRecycleBin\": false,\n  \"HashMaxFileMB\": 8\n}";
        let config = parse(text).unwrap();
        assert_eq!(config.volume_size_mb, 1000);
        assert!(!config.use_recycle_bin);
        assert_eq!(config.hash_max_file_mb, 8);
        assert_eq!(config.ad_confirm_threshold, 20);
        assert_eq!(config.preset, Preset::Balanced);
    }

    #[test]
    fn empty_extension_lists_fall_back_to_defaults() {
        let config = parse(r#"{"HashSkipExtensions": [], "AdLikeExtensions": []}"#).unwrap();
        assert_eq!(config.hash_skip_extensions, default_hash_skip_extensions());
        assert_eq!(config.ad_like_extensions, default_ad_like_extensions());
    }

    #[test]
    fn null_values_keep_defaults_instead_of_failing() {
        let config = parse(r#"{"TempDir": null, "VolumeSizeMB": 700}"#).unwrap();
        assert_eq!(config.temp_dir, "");
        assert_eq!(config.volume_size_mb, 700);
    }

    #[test]
    fn invalid_json_loads_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("compress-config.json");
        fs::write(&path, "{ not json").unwrap();
        assert_eq!(load(&path), CompressConfig::default());
    }

    #[test]
    fn save_then_load_round_trips_with_pascal_case_keys() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("sub").join("compress-config.json");
        let config = CompressConfig {
            preset: Preset::Fastest,
            volume_size_mb: 512,
            ..Default::default()
        };
        save(&path, &config).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("\"VolumeSizeMB\": 512"));
        assert!(text.contains("\"Preset\": \"Fastest\""));
        assert_eq!(load(&path), config);
    }

    #[test]
    fn preset_parse_accepts_english_and_chinese() {
        assert_eq!(Preset::parse("FASTEST"), Some(Preset::Fastest));
        assert_eq!(Preset::parse("均衡"), Some(Preset::Balanced));
        assert_eq!(Preset::parse("smallest"), Some(Preset::Smallest));
        assert_eq!(Preset::parse("ultra"), None);
        assert_eq!(Preset::Smallest.next(), Preset::Fastest);
    }
}

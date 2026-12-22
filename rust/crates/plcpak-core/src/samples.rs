use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde::Deserialize;

use crate::fsutil::{cache_key, mtime_ns, sha256_file};
use crate::store::Store;

pub const FOLDER_NAME_DENYLIST: &[&str] = &[
    "pc",
    "安卓",
    "android",
    "ad-samples",
    "ad-simple",
    "data",
    "www",
    "img",
    "images",
    "common",
    "bin",
    "lib",
    "assets",
    "resources",
];

const SKIP_NAMES: &[&str] = &[
    "readme.txt",
    "示例说明.txt",
    "ad-manifest.json",
    ".keep",
    ".ds_store",
];
const SKIP_EXTENSIONS: &[&str] = &["ps1", "bat", "cmd", "vbs"];

#[derive(Debug, Default, Clone, PartialEq)]
pub struct NameInfo {
    pub sizes: HashSet<u64>,
    pub any_size: bool,
}

impl NameInfo {
    pub fn size_matches(&self, size: u64) -> bool {
        self.any_size || self.sizes.contains(&size)
    }
}

#[derive(Debug, Default, Clone)]
pub struct AdSamples {
    pub names: HashMap<String, NameInfo>,
    pub hashes: HashSet<String>,
    pub folder_names: HashSet<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Manifest {
    #[serde(alias = "Folders")]
    folders: Vec<String>,
    #[serde(alias = "Files")]
    files: Vec<ManifestFile>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct ManifestFile {
    #[serde(alias = "Name")]
    name: String,
    #[serde(alias = "Sha256")]
    sha256: String,
    #[serde(alias = "Size")]
    size: Option<u64>,
}

pub fn is_denied_folder(name_lower: &str) -> bool {
    FOLDER_NAME_DENYLIST.contains(&name_lower)
}

fn should_skip(name_lower: &str) -> bool {
    SKIP_NAMES.contains(&name_lower)
        || Path::new(name_lower)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| SKIP_EXTENSIONS.contains(&e))
}

impl AdSamples {
    pub fn load(root: &Path, store: Option<&mut Store>) -> Option<AdSamples> {
        if !root.is_dir() {
            return None;
        }
        let mut samples = AdSamples::default();
        let mut files: Vec<(PathBuf, u64, i64)> = Vec::new();

        for entry in walkdir::WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if should_skip(&name) {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            samples
                .names
                .entry(name)
                .or_default()
                .sizes
                .insert(meta.len());
            if let Some(parent) = entry.path().parent().filter(|p| *p != root)
                && let Some(parent_name) = parent.file_name()
            {
                let parent_name = parent_name.to_string_lossy().to_lowercase();
                if !is_denied_folder(&parent_name) {
                    samples.folder_names.insert(parent_name);
                }
            }
            files.push((entry.path().to_path_buf(), meta.len(), mtime_ns(&meta)));
        }

        let keys: Vec<(String, u64, i64)> = files
            .iter()
            .map(|(p, size, mtime)| (cache_key(p), *size, *mtime))
            .collect();
        let cached = store
            .as_deref()
            .map(|s| s.cached_hashes(&keys))
            .unwrap_or_default();
        let computed: Vec<Option<String>> = files
            .par_iter()
            .enumerate()
            .map(|(i, (path, _, _))| {
                cached
                    .get(&keys[i].0)
                    .cloned()
                    .or_else(|| sha256_file(path).ok())
            })
            .collect();
        let mut rows = Vec::new();
        for (i, hash) in computed.into_iter().enumerate() {
            let Some(hash) = hash else { continue };
            if !cached.contains_key(&keys[i].0) {
                rows.push((keys[i].0.clone(), keys[i].1, keys[i].2, hash.clone()));
            }
            samples.hashes.insert(hash);
        }
        if let Some(store) = store {
            let _ = store.put_hashes(&rows);
        }

        if let Ok(text) = fs::read_to_string(root.join("ad-manifest.json"))
            && let Ok(manifest) =
                serde_json::from_str::<Manifest>(text.trim_start_matches('\u{feff}'))
        {
            for folder in manifest.folders {
                let folder = folder.trim().to_lowercase();
                if !folder.is_empty() && !is_denied_folder(&folder) {
                    samples.folder_names.insert(folder);
                }
            }
            for file in manifest.files {
                let name = file.name.trim().to_lowercase();
                if name.is_empty() {
                    continue;
                }
                let info = samples.names.entry(name).or_default();
                match file.size {
                    Some(size) if size > 0 => {
                        info.sizes.insert(size);
                    }
                    _ => info.any_size = true,
                }
                let sha = file.sha256.trim().to_lowercase();
                if !sha.is_empty() {
                    samples.hashes.insert(sha);
                }
            }
        }

        if samples.names.is_empty() && samples.folder_names.is_empty() {
            None
        } else {
            Some(samples)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, bytes: &[u8]) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }

    #[test]
    fn local_samples_record_name_size_hash_and_direct_parent() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("AD-Samples");
        write(&root.join("广告.txt"), b"AD-1");
        write(&root.join("老王论坛下载").join("说明.txt"), b"AD-FOLDER");
        write(&root.join("PC").join("x.url"), b"AD-URL");
        write(&root.join("README.txt"), b"skip me");
        write(&root.join("tool.bat"), b"skip me too");
        let samples = AdSamples::load(&root, None).unwrap();
        assert!(samples.names["广告.txt"].sizes.contains(&4));
        assert!(samples.names.contains_key("说明.txt"));
        assert!(!samples.names.contains_key("readme.txt"));
        assert!(!samples.names.contains_key("tool.bat"));
        assert!(samples.folder_names.contains("老王论坛下载"));
        assert!(!samples.folder_names.contains("pc"));
        assert!(!samples.folder_names.contains("ad-samples"));
        assert_eq!(samples.hashes.len(), 3);
    }

    #[test]
    fn manifest_with_bom_adds_names_sizes_and_filtered_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("AD-Samples");
        let manifest = "\u{feff}{\"folders\":[\"pc\",\"安卓\",\"ad-samples\",\"上老王论坛当老王\"],\
            \"files\":[{\"name\":\"1.png\",\"sha256\":\"ABC\",\"size\":12},\
            {\"name\":\"config.ini\",\"sha256\":\"def\"}]}";
        write(&root.join("ad-manifest.json"), manifest.as_bytes());
        let samples = AdSamples::load(&root, None).unwrap();
        assert_eq!(
            samples.folder_names,
            HashSet::from(["上老王论坛当老王".to_string()])
        );
        assert!(samples.names["1.png"].size_matches(12));
        assert!(!samples.names["1.png"].size_matches(13));
        assert!(samples.names["config.ini"].size_matches(999));
        assert!(samples.hashes.contains("abc"));
        assert!(samples.hashes.contains("def"));
    }

    #[test]
    fn empty_or_missing_root_returns_none() {
        let dir = tempfile::tempdir().unwrap();
        assert!(AdSamples::load(&dir.path().join("nope"), None).is_none());
        let root = dir.path().join("AD-Samples");
        write(&root.join("README.txt"), b"only docs");
        assert!(AdSamples::load(&root, None).is_none());
    }

    #[test]
    fn sample_hashes_are_written_to_store() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("AD-Samples");
        let file = root.join("广告.txt");
        write(&file, b"AD-1");
        let mut store = Store::open_in_memory().unwrap();
        AdSamples::load(&root, Some(&mut store)).unwrap();
        let meta = fs::metadata(&file).unwrap();
        let key = (cache_key(&file), meta.len(), mtime_ns(&meta));
        assert_eq!(store.cached_hashes(&[key]).len(), 1);
    }
}

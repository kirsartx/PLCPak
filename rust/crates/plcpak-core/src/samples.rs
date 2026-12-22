use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde::{Deserialize, Serialize};

use crate::fsutil::{cache_key, mtime_ns, sha256_file, write_atomic};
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

#[derive(Debug, Default, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportStats {
    pub copied: usize,
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SampleCounts {
    pub files: usize,
    pub folders: usize,
    pub root: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct StoredManifest {
    version: i32,
    description: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    generated_from: Option<String>,
    file_count: usize,
    #[serde(alias = "Folders")]
    folders: Vec<String>,
    #[serde(alias = "Files")]
    files: Vec<StoredManifestFile>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_updated: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct StoredManifestFile {
    #[serde(alias = "Name")]
    name: String,
    #[serde(alias = "Sha256")]
    sha256: String,
    #[serde(alias = "Size")]
    size: u64,
    #[serde(alias = "SamplePath")]
    sample_path: String,
}

pub fn ensure_root(root: &Path) -> io::Result<()> {
    fs::create_dir_all(root)
}

pub fn sample_counts(root: &Path) -> SampleCounts {
    let mut files = 0usize;
    let mut folders = HashSet::new();
    if root.is_dir() {
        for entry in walkdir::WalkDir::new(root)
            .follow_links(false)
            .into_iter()
            .filter_map(Result::ok)
        {
            if entry.file_type().is_file() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if !should_skip(&name) {
                    files += 1;
                }
            } else if entry.file_type().is_dir() && entry.path() != root {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if !name.is_empty() && !is_denied_folder(&name) {
                    folders.insert(name);
                }
            }
        }
        if let Ok(manifest) = read_manifest(root) {
            for folder in manifest.folders {
                let folder = folder.trim().to_lowercase();
                if !folder.is_empty() && !is_denied_folder(&folder) {
                    folders.insert(folder);
                }
            }
            files = files.max(manifest.files.len());
        }
    }
    SampleCounts {
        files,
        folders: folders.len(),
        root: root.display().to_string(),
    }
}

pub fn import_paths(root: &Path, paths: &[PathBuf]) -> io::Result<ImportStats> {
    ensure_root(root)?;
    let mut stats = ImportStats::default();
    let mut imported: Vec<(PathBuf, String)> = Vec::new();
    for input in paths {
        if !input.exists() {
            stats
                .errors
                .push(format!("路径不存在: {}", input.display()));
            continue;
        }
        if is_same_or_inside(input, root) {
            collect_existing(root, input, &mut imported);
            continue;
        }
        if input.is_dir() {
            import_dir(root, input, &mut imported, &mut stats)?;
        } else if input.is_file() {
            import_file(root, input, &mut imported, &mut stats)?;
        } else {
            stats.errors.push(format!("无法导入: {}", input.display()));
        }
    }
    register_imported(root, &imported, &mut stats)?;
    Ok(stats)
}

pub fn sync_from_folder(root: &Path) -> io::Result<ImportStats> {
    ensure_root(root)?;
    let mut stats = ImportStats::default();
    let mut imported: Vec<(PathBuf, String)> = Vec::new();
    collect_existing(root, root, &mut imported);
    register_imported(root, &imported, &mut stats)?;
    Ok(stats)
}

fn import_file(
    root: &Path,
    src: &Path,
    imported: &mut Vec<(PathBuf, String)>,
    stats: &mut ImportStats,
) -> io::Result<()> {
    let Some(name) = src.file_name() else {
        stats.errors.push(format!("无法导入: {}", src.display()));
        return Ok(());
    };
    let original = name.to_string_lossy().into_owned();
    if should_skip(&original.to_lowercase()) {
        stats.skipped += 1;
        return Ok(());
    }
    let dest = dest_for_copy(root, src, name)?;
    copy_into_library(src, &dest, stats)?;
    imported.push((dest, original));
    Ok(())
}

fn import_dir(
    root: &Path,
    src: &Path,
    imported: &mut Vec<(PathBuf, String)>,
    stats: &mut ImportStats,
) -> io::Result<()> {
    let Some(folder_name) = src.file_name() else {
        stats.errors.push(format!("无法导入: {}", src.display()));
        return Ok(());
    };
    let dest_dir = root.join(folder_name);
    fs::create_dir_all(&dest_dir)?;
    for entry in walkdir::WalkDir::new(src)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        let original = entry.file_name().to_string_lossy().into_owned();
        if should_skip(&original.to_lowercase()) {
            stats.skipped += 1;
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(src) else {
            continue;
        };
        if rel
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
        {
            stats
                .errors
                .push(format!("拒绝越界路径: {}", entry.path().display()));
            continue;
        }
        let preferred = dest_dir.join(rel);
        let dest = dest_for_copy(
            preferred.parent().unwrap_or(&dest_dir),
            entry.path(),
            entry.file_name(),
        )?;
        copy_into_library(entry.path(), &dest, stats)?;
        imported.push((dest, original));
    }
    Ok(())
}

fn collect_existing(root: &Path, input: &Path, imported: &mut Vec<(PathBuf, String)>) {
    if input.is_file() {
        let name = input
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        if !should_skip(&name.to_lowercase()) {
            imported.push((input.to_path_buf(), name));
        }
        return;
    }
    if !input.is_dir() {
        return;
    }
    for entry in walkdir::WalkDir::new(input)
        .follow_links(false)
        .into_iter()
        .filter_map(Result::ok)
    {
        if !entry.file_type().is_file() {
            continue;
        }
        if !is_same_or_inside(entry.path(), root) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if should_skip(&name.to_lowercase()) {
            continue;
        }
        imported.push((entry.path().to_path_buf(), name));
    }
}

fn dest_for_copy(dir: &Path, src: &Path, name: &std::ffi::OsStr) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let preferred = dir.join(name);
    if !preferred.exists() || paths_equal(src, &preferred) {
        return Ok(preferred);
    }
    if preferred.is_file()
        && let (Ok(src_hash), Ok(dest_hash)) = (sha256_file(src), sha256_file(&preferred))
        && src_hash == dest_hash
    {
        return Ok(preferred);
    }
    let stem = Path::new(name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| "sample".into());
    let ext = Path::new(name)
        .extension()
        .map(|s| format!(".{}", s.to_string_lossy()))
        .unwrap_or_default();
    for i in 2..10_000 {
        let candidate = dir.join(format!("{stem} ({i}){ext}"));
        if !candidate.exists() {
            return Ok(candidate);
        }
        if candidate.is_file()
            && let (Ok(src_hash), Ok(dest_hash)) = (sha256_file(src), sha256_file(&candidate))
            && src_hash == dest_hash
        {
            return Ok(candidate);
        }
    }
    Err(io::Error::other(format!(
        "无法为样本分配文件名: {}",
        src.display()
    )))
}

fn copy_into_library(src: &Path, dest: &Path, stats: &mut ImportStats) -> io::Result<()> {
    if paths_equal(src, dest) {
        return Ok(());
    }
    if dest.is_dir() {
        stats
            .errors
            .push(format!("目标已是文件夹，无法覆盖: {}", dest.display()));
        return Ok(());
    }
    if dest.is_file()
        && let (Ok(src_hash), Ok(dest_hash)) = (sha256_file(src), sha256_file(dest))
        && src_hash == dest_hash
    {
        return Ok(());
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(src, dest)?;
    stats.copied += 1;
    Ok(())
}

fn register_imported(
    root: &Path,
    imported: &[(PathBuf, String)],
    stats: &mut ImportStats,
) -> io::Result<()> {
    let mut manifest = read_manifest(root)?;
    if manifest.version <= 0 {
        manifest.version = 1;
    }
    if manifest.description.trim().is_empty() {
        manifest.description = "广告样本哈希清单".into();
    }
    if manifest
        .generated_from
        .as_deref()
        .unwrap_or("")
        .trim()
        .is_empty()
    {
        manifest.generated_from = Some("手动更新".into());
    }

    let mut folders: HashSet<String> = manifest
        .folders
        .iter()
        .map(|f| f.trim().to_lowercase())
        .filter(|f| !f.is_empty())
        .collect();
    let mut index: HashMap<String, usize> = HashMap::new();
    for (i, file) in manifest.files.iter().enumerate() {
        index.insert(manifest_key(&file.name, &file.sha256), i);
    }

    for (path, original_name) in imported {
        if !path.is_file() {
            continue;
        }
        let name = original_name.clone();
        if should_skip(&name.to_lowercase()) {
            continue;
        }
        let Ok(meta) = fs::metadata(path) else {
            stats.errors.push(format!("无法读取: {}", path.display()));
            continue;
        };
        let Ok(sha) = sha256_file(path) else {
            stats
                .errors
                .push(format!("无法计算哈希: {}", path.display()));
            continue;
        };
        add_parent_folders(root, path, &mut folders);
        let sample_path = sample_path_of(root, path);
        let key = manifest_key(&name, &sha);
        if let Some(&idx) = index.get(&key) {
            let old = &mut manifest.files[idx];
            if old.sample_path != sample_path || old.size != meta.len() {
                old.sample_path = sample_path;
                old.size = meta.len();
                stats.updated += 1;
            } else {
                stats.skipped += 1;
            }
            continue;
        }
        index.insert(key, manifest.files.len());
        manifest.files.push(StoredManifestFile {
            name,
            sha256: sha,
            size: meta.len(),
            sample_path,
        });
        stats.added += 1;
    }

    let mut folder_list: Vec<String> = folders.into_iter().collect();
    folder_list.sort_by_key(|a| a.to_lowercase());
    manifest.folders = folder_list;
    manifest.files.sort_by(|a, b| {
        b.size
            .cmp(&a.size)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    manifest.file_count = manifest.files.len();
    manifest.last_updated = Some(chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string());
    write_manifest(root, &manifest)
}

fn add_parent_folders(root: &Path, file: &Path, folders: &mut HashSet<String>) {
    let mut current = file.parent();
    while let Some(dir) = current {
        if let Some(name) = dir.file_name() {
            let name = name.to_string_lossy().to_lowercase();
            if !name.is_empty() && !is_denied_folder(&name) {
                folders.insert(name);
            }
        }
        if paths_equal(dir, root) {
            break;
        }
        current = dir.parent();
        if current.is_some_and(|p| !is_same_or_inside(p, root) && !paths_equal(p, root)) {
            break;
        }
    }
}

fn sample_path_of(root: &Path, file: &Path) -> String {
    let Ok(rel) = file.strip_prefix(root) else {
        return String::new();
    };
    rel.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_default()
}

fn manifest_key(name: &str, sha256: &str) -> String {
    format!(
        "{}|{}",
        name.trim().to_lowercase(),
        sha256.trim().to_lowercase()
    )
}

fn read_manifest(root: &Path) -> io::Result<StoredManifest> {
    let path = root.join("ad-manifest.json");
    if !path.is_file() {
        return Ok(StoredManifest {
            version: 1,
            description: "广告样本哈希清单".into(),
            generated_from: Some("手动更新".into()),
            ..StoredManifest::default()
        });
    }
    let text = fs::read_to_string(&path)?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| {
        io::Error::new(
            ErrorKind::InvalidData,
            format!("无法解析广告清单 {}: {e}", path.display()),
        )
    })
}

fn write_manifest(root: &Path, manifest: &StoredManifest) -> io::Result<()> {
    ensure_root(root)?;
    let json = serde_json::to_vec_pretty(manifest).map_err(io::Error::other)?;
    let mut bytes = Vec::with_capacity(json.len() + 3);
    bytes.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    bytes.extend_from_slice(&json);
    write_atomic(&root.join("ad-manifest.json"), &bytes)
}

fn paths_equal(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => a == b,
    }
}

fn is_same_or_inside(path: &Path, root: &Path) -> bool {
    if paths_equal(path, root) {
        return true;
    }
    let Ok(path) = path.canonicalize() else {
        return false;
    };
    let Ok(root) = root.canonicalize() else {
        return false;
    };
    path.starts_with(&root)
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

    #[test]
    fn import_file_copies_and_updates_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("AD-Samples");
        let src = dir.path().join("game").join("新广告.url");
        write(&src, b"http://ad.example");
        let stats = import_paths(&root, std::slice::from_ref(&src)).unwrap();
        assert_eq!(stats.copied, 1);
        assert_eq!(stats.added, 1);
        assert!(root.join("新广告.url").is_file());
        assert_eq!(
            fs::read(root.join("新广告.url")).unwrap(),
            b"http://ad.example"
        );
        let samples = AdSamples::load(&root, None).unwrap();
        assert!(samples.names.contains_key("新广告.url"));
        let manifest = fs::read(root.join("ad-manifest.json")).unwrap();
        assert_eq!(&manifest[..3], &[0xEF, 0xBB, 0xBF]);
        let text = String::from_utf8(manifest[3..].to_vec()).unwrap();
        assert!(text.contains("\"name\": \"新广告.url\""));
        assert!(text.contains("\"sha256\":"));
    }

    #[test]
    fn import_folder_keeps_tree_and_records_folder_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("AD-Samples");
        let src = dir.path().join("老王论坛下载");
        write(&src.join("说明.txt"), b"AD-FOLDER");
        write(&src.join("sub").join("more.txt"), b"AD-MORE");
        write(&src.join("README.txt"), b"skip");
        let stats = import_paths(&root, std::slice::from_ref(&src)).unwrap();
        assert_eq!(stats.copied, 2);
        assert_eq!(stats.added, 2);
        assert!(root.join("老王论坛下载").join("说明.txt").is_file());
        assert!(
            root.join("老王论坛下载")
                .join("sub")
                .join("more.txt")
                .is_file()
        );
        assert!(!root.join("老王论坛下载").join("README.txt").exists());
        let samples = AdSamples::load(&root, None).unwrap();
        assert!(samples.folder_names.contains("老王论坛下载"));
        assert!(samples.folder_names.contains("sub"));
    }

    #[test]
    fn same_name_different_content_keeps_original_sample() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("AD-Samples");
        write(&root.join("广告.txt"), b"AD-1");
        let src = dir.path().join("广告.txt");
        write(&src, b"AD-NEW-VARIANT");
        let stats = import_paths(&root, std::slice::from_ref(&src)).unwrap();
        assert_eq!(stats.copied, 1);
        assert_eq!(stats.added, 1);
        assert_eq!(fs::read(root.join("广告.txt")).unwrap(), b"AD-1");
        assert_eq!(
            fs::read(root.join("广告 (2).txt")).unwrap(),
            b"AD-NEW-VARIANT"
        );
        let samples = AdSamples::load(&root, None).unwrap();
        assert!(samples.names["广告.txt"].sizes.contains(&4));
        assert!(
            samples.names["广告.txt"]
                .sizes
                .contains(&(b"AD-NEW-VARIANT".len() as u64))
        );
        assert_eq!(samples.hashes.len(), 2);
    }

    #[test]
    fn duplicate_import_is_skipped() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("AD-Samples");
        let src = dir.path().join("广告.txt");
        write(&src, b"AD-1");
        import_paths(&root, std::slice::from_ref(&src)).unwrap();
        let stats = import_paths(&root, std::slice::from_ref(&src)).unwrap();
        assert_eq!(stats.copied, 0);
        assert_eq!(stats.added, 0);
        assert_eq!(stats.skipped, 1);
        let samples = AdSamples::load(&root, None).unwrap();
        assert_eq!(samples.hashes.len(), 1);
    }

    #[test]
    fn skipped_script_and_missing_path_are_reported() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("AD-Samples");
        let script = dir.path().join("tool.bat");
        write(&script, b"echo hi");
        let stats = import_paths(&root, &[script, dir.path().join("missing.txt")]).unwrap();
        assert_eq!(stats.copied, 0);
        assert_eq!(stats.added, 0);
        assert_eq!(stats.skipped, 1);
        assert_eq!(stats.errors.len(), 1);
        assert!(AdSamples::load(&root, None).is_none());
    }

    #[test]
    fn denied_folder_name_is_not_added_to_manifest() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("AD-Samples");
        let src = dir.path().join("pc");
        write(&src.join("广告.txt"), b"AD-1");
        import_paths(&root, std::slice::from_ref(&src)).unwrap();
        let samples = AdSamples::load(&root, None).unwrap();
        assert!(samples.names.contains_key("广告.txt"));
        assert!(!samples.folder_names.contains("pc"));
        let text = fs::read_to_string(root.join("ad-manifest.json")).unwrap();
        let json: serde_json::Value =
            serde_json::from_str(text.trim_start_matches('\u{feff}')).unwrap();
        let folders = json["folders"].as_array().unwrap();
        assert!(!folders.iter().any(|f| f.as_str() == Some("pc")));
    }

    #[test]
    fn importing_from_inside_library_registers_without_copy() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("AD-Samples");
        write(&root.join("广告.txt"), b"AD-1");
        let stats = import_paths(&root, &[root.join("广告.txt")]).unwrap();
        assert_eq!(stats.copied, 0);
        assert_eq!(stats.added, 1);
        let again = sync_from_folder(&root).unwrap();
        assert_eq!(again.added, 0);
        assert_eq!(again.skipped, 1);
    }

    #[test]
    fn corrupt_manifest_is_not_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("AD-Samples");
        write(&root.join("ad-manifest.json"), b"{ not json");
        let src = dir.path().join("广告.txt");
        write(&src, b"AD-1");
        let err = import_paths(&root, std::slice::from_ref(&src)).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidData);
        assert_eq!(
            fs::read_to_string(root.join("ad-manifest.json")).unwrap(),
            "{ not json"
        );
    }

    #[test]
    fn sample_counts_include_files_and_filtered_folders() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("AD-Samples");
        write(&root.join("广告.txt"), b"AD-1");
        write(&root.join("老王论坛下载").join("说明.txt"), b"AD-FOLDER");
        write(&root.join("pc").join("x.url"), b"AD-URL");
        write(&root.join("README.txt"), b"docs");
        let counts = sample_counts(&root);
        assert_eq!(counts.files, 3);
        assert_eq!(counts.folders, 1);
    }
}

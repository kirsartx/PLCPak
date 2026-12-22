use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use rayon::prelude::*;
use serde::Serialize;

use crate::cancel::{CancelToken, Cancelled};
use crate::config::CompressConfig;
use crate::fsutil::{cache_key, mtime_ns, sha256_file};
use crate::samples::AdSamples;
use crate::store::Store;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MatchKind {
    Hash,
    NameOnly,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanItem {
    pub rel: String,
    #[serde(skip)]
    pub path: PathBuf,
    pub is_dir: bool,
    pub kind: MatchKind,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanReport {
    pub scanned: usize,
    pub items: Vec<ScanItem>,
    pub errors: Vec<String>,
    pub incomplete: bool,
}

impl ScanReport {
    pub fn count(&self, kind: MatchKind) -> usize {
        self.items.iter().filter(|i| i.kind == kind).count()
    }

    pub fn selected(&self, include_name_only: bool) -> Vec<&ScanItem> {
        self.items
            .iter()
            .filter(|i| i.kind == MatchKind::Hash || include_name_only)
            .collect()
    }
}

pub fn scan(
    target: &Path,
    samples: Option<&AdSamples>,
    config: &CompressConfig,
    store: Option<&mut Store>,
    cancel: &CancelToken,
) -> Result<ScanReport, Cancelled> {
    let deadline = (config.ad_scan_timeout_sec > 0)
        .then(|| Instant::now() + Duration::from_secs(config.ad_scan_timeout_sec as u64));
    scan_with_deadline(target, samples, config, store, cancel, deadline)
}

struct FileEntry {
    path: PathBuf,
    rel: String,
    rel_lower: String,
    name_lower: String,
}

struct DirEntry {
    path: PathBuf,
    rel: String,
    rel_lower: String,
    name_lower: String,
}

struct Candidate<'a> {
    entry: &'a FileEntry,
    size: u64,
    mtime_ns: i64,
}

pub fn scan_with_deadline(
    target: &Path,
    samples: Option<&AdSamples>,
    config: &CompressConfig,
    store: Option<&mut Store>,
    cancel: &CancelToken,
    deadline: Option<Instant>,
) -> Result<ScanReport, Cancelled> {
    let mut report = ScanReport::default();
    let (files, dirs) = walk(target, cancel, deadline, &mut report)?;
    report.scanned = files.len();
    let Some(samples) = samples else {
        return Ok(report);
    };

    let whitelist: Vec<String> = config
        .whitelist
        .iter()
        .map(|w| w.trim().replace('\\', "/").to_lowercase())
        .filter(|w| !w.is_empty())
        .collect();
    let max_bytes = if config.hash_max_file_mb > 0 {
        config.hash_max_file_mb as u64 * 1024 * 1024
    } else {
        u64::MAX
    };

    let mut items = Vec::new();
    let mut to_hash: Vec<Candidate> = Vec::new();
    for file in &files {
        if cancel.is_cancelled() {
            return Err(Cancelled);
        }
        let Some(info) = samples.names.get(&file.name_lower) else {
            continue;
        };
        if is_whitelisted(&file.rel_lower, &whitelist) {
            continue;
        }
        let meta = match std::fs::metadata(&file.path) {
            Ok(meta) => meta,
            Err(e) => {
                report
                    .errors
                    .push(format!("无法读取: {} - {e}", file.path.display()));
                continue;
            }
        };
        let size = meta.len();
        if !info.size_matches(size) {
            continue;
        }
        if size > max_bytes {
            items.push(ScanItem {
                rel: file.rel.clone(),
                path: file.path.clone(),
                is_dir: false,
                kind: MatchKind::NameOnly,
            });
            continue;
        }
        to_hash.push(Candidate {
            entry: file,
            size,
            mtime_ns: mtime_ns(&meta),
        });
    }

    let use_cache = config.use_scan_cache && store.is_some();
    let keys: Vec<(String, u64, i64)> = to_hash
        .iter()
        .map(|c| (cache_key(&c.entry.path), c.size, c.mtime_ns))
        .collect();
    let cached: HashMap<String, String> = match (&store, use_cache) {
        (Some(s), true) => s.cached_hashes(&keys),
        _ => HashMap::new(),
    };
    let workers = config.parallel_hash_workers.clamp(1, 64) as usize;
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(workers)
        .build()
        .map_err(|_| Cancelled)?;
    let hashed: Vec<Option<String>> = pool.install(|| {
        to_hash
            .par_iter()
            .enumerate()
            .map(|(i, c)| {
                if cancel.is_cancelled() {
                    return None;
                }
                cached
                    .get(&keys[i].0)
                    .cloned()
                    .or_else(|| sha256_file(&c.entry.path).ok())
            })
            .collect()
    });
    if cancel.is_cancelled() {
        return Err(Cancelled);
    }

    let mut new_rows = Vec::new();
    for (i, hash) in hashed.into_iter().enumerate() {
        let candidate = &to_hash[i];
        let Some(hash) = hash else {
            report
                .errors
                .push(format!("无法读取: {}", candidate.entry.path.display()));
            continue;
        };
        if use_cache && !cached.contains_key(&keys[i].0) {
            new_rows.push((
                keys[i].0.clone(),
                candidate.size,
                candidate.mtime_ns,
                hash.clone(),
            ));
        }
        if samples.hashes.contains(&hash) {
            items.push(ScanItem {
                rel: candidate.entry.rel.clone(),
                path: candidate.entry.path.clone(),
                is_dir: false,
                kind: MatchKind::Hash,
            });
        }
    }
    if let (Some(store), true) = (store, use_cache)
        && let Err(e) = store.put_hashes(&new_rows)
    {
        report.errors.push(format!("写入扫描缓存失败: {e}"));
    }

    let hash_files: HashSet<&str> = items
        .iter()
        .filter(|i| i.kind == MatchKind::Hash)
        .map(|i| i.rel.as_str())
        .collect();
    let mut folder_dirs: Vec<&DirEntry> = dirs
        .iter()
        .filter(|d| samples.folder_names.contains(&d.name_lower))
        .filter(|d| !is_whitelisted(&d.rel_lower, &whitelist))
        .collect();
    folder_dirs.sort_by_key(|d| d.rel.len());
    let mut folders: Vec<ScanItem> = Vec::new();
    for dir in folder_dirs {
        if folders
            .iter()
            .any(|f| f.kind == MatchKind::Hash && is_under(&dir.rel, &f.rel))
        {
            continue;
        }
        let mut total = 0usize;
        let mut hits = 0usize;
        for file in &files {
            if is_under(&file.rel, &dir.rel) {
                total += 1;
                if hash_files.contains(file.rel.as_str()) {
                    hits += 1;
                }
            }
        }
        let kind = if total > 0 && hits * 2 >= total {
            MatchKind::Hash
        } else {
            MatchKind::NameOnly
        };
        folders.push(ScanItem {
            rel: dir.rel.clone(),
            path: dir.path.clone(),
            is_dir: true,
            kind,
        });
    }
    items.retain(|item| {
        !folders
            .iter()
            .any(|f| f.kind == MatchKind::Hash && is_under(&item.rel, &f.rel))
    });
    folders.extend(items);
    folders.sort_by(|a, b| a.rel.cmp(&b.rel));
    report.items = folders;
    Ok(report)
}

fn walk(
    target: &Path,
    cancel: &CancelToken,
    deadline: Option<Instant>,
    report: &mut ScanReport,
) -> Result<(Vec<FileEntry>, Vec<DirEntry>), Cancelled> {
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    if !target.is_dir() {
        return Ok((files, dirs));
    }
    let walker = jwalk::WalkDir::new(target)
        .follow_links(false)
        .skip_hidden(false)
        .sort(false);
    for (n, entry) in walker.into_iter().enumerate() {
        if n % 512 == 0 {
            if cancel.is_cancelled() {
                return Err(Cancelled);
            }
            if deadline.is_some_and(|d| Instant::now() >= d) {
                report.incomplete = true;
                break;
            }
        }
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                report.errors.push(format!("扫描失败: {e}"));
                continue;
            }
        };
        if entry.depth == 0 {
            continue;
        }
        let file_type = entry.file_type();
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        let Ok(rel) = path.strip_prefix(target) else {
            continue;
        };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let rel_lower = rel.to_lowercase();
        let name_lower = entry.file_name().to_string_lossy().to_lowercase();
        if file_type.is_dir() {
            dirs.push(DirEntry {
                path,
                rel,
                rel_lower,
                name_lower,
            });
        } else if file_type.is_file() {
            files.push(FileEntry {
                path,
                rel,
                rel_lower,
                name_lower,
            });
        }
    }
    Ok((files, dirs))
}

fn is_under(child: &str, parent: &str) -> bool {
    child.len() > parent.len()
        && child.starts_with(parent)
        && child.as_bytes()[parent.len()] == b'/'
}

pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

pub fn is_whitelisted(rel_lower: &str, patterns: &[String]) -> bool {
    patterns.iter().any(|p| {
        p == rel_lower || ((p.contains('*') || p.contains('?')) && wildcard_match(p, rel_lower))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcard_basics() {
        assert!(wildcard_match("sub/*", "sub/a/b.txt"));
        assert!(wildcard_match("*.txt", "a/b.txt"));
        assert!(wildcard_match("a?c", "abc"));
        assert!(!wildcard_match("a?c", "abbc"));
        assert!(!wildcard_match("sub/*", "other/a"));
    }

    #[test]
    fn whitelist_exact_or_wildcard() {
        let patterns = vec!["keep/readme.txt".to_string(), "extra/*".to_string()];
        assert!(is_whitelisted("keep/readme.txt", &patterns));
        assert!(!is_whitelisted("keep/readme.txt.bak", &patterns));
        assert!(is_whitelisted("extra/x/y.txt", &patterns));
    }
}

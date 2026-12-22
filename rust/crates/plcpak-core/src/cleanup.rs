use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::scan::ScanItem;

#[derive(Debug, Default, Clone)]
pub struct CleanupOutcome {
    pub removed: Vec<String>,
    pub errors: Vec<String>,
}

pub fn remove(target: &Path, items: &[&ScanItem], use_recycle_bin: bool) -> CleanupOutcome {
    let mut outcome = CleanupOutcome::default();
    let mut ordered: Vec<&ScanItem> = items.to_vec();
    ordered.sort_by_key(|i| i.is_dir);
    let mut parents: Vec<PathBuf> = Vec::new();
    for item in ordered {
        if !item.path.exists() {
            continue;
        }
        match remove_path(&item.path, item.is_dir, use_recycle_bin) {
            Ok(mode) => {
                let prefix = if item.is_dir { "[文件夹] " } else { "" };
                outcome
                    .removed
                    .push(format!("{prefix}{} ({mode})", item.rel));
                if let Some(parent) = item.path.parent() {
                    parents.push(parent.to_path_buf());
                }
            }
            Err(e) => outcome
                .errors
                .push(format!("无法删除: {} - {e}", item.path.display())),
        }
    }
    remove_emptied_parents(target, parents);
    outcome
}

pub fn remove_path(path: &Path, is_dir: bool, use_recycle_bin: bool) -> io::Result<&'static str> {
    if use_recycle_bin && trash::delete(path).is_ok() {
        return Ok("recycled");
    }
    if is_dir {
        fs::remove_dir_all(path)?;
    } else {
        fs::remove_file(path)?;
    }
    Ok("deleted")
}

fn remove_emptied_parents(target: &Path, mut parents: Vec<PathBuf>) {
    parents.sort_by_key(|p| std::cmp::Reverse(p.components().count()));
    parents.dedup();
    for start in parents {
        let mut current = start;
        while current.starts_with(target) && current != target {
            if fs::remove_dir(&current).is_err() {
                break;
            }
            let Some(parent) = current.parent() else {
                break;
            };
            current = parent.to_path_buf();
        }
    }
}

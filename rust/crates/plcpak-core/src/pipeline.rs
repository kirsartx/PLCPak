use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::cancel::{CancelToken, Cancelled};
use crate::cleanup;
use crate::compress::{self, Format};
use crate::config::{self, CompressConfig, Preset};
use crate::events::Sink;
use crate::fsutil;
use crate::paths::AppPaths;
use crate::samples::{self, AdSamples, ImportStats, SampleCounts};
use crate::scan::{self, MatchKind, ScanItem, ScanReport};
use crate::sevenzip;
use crate::store::Store;

#[derive(Debug, Clone)]
pub struct Options {
    pub preview: bool,
    pub clean: bool,
    pub compress: bool,
    pub force: bool,
    pub format: Format,
    pub preset: Preset,
    pub include_name_only: bool,
    /// `Some` 时只删除这些相对路径；`None` 时按 `include_name_only` 的原规则。
    pub selected_rels: Option<Vec<String>>,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PathResult {
    pub path: String,
    pub exists: bool,
    pub scanned: usize,
    pub matched: usize,
    pub removed: usize,
    pub matched_files: Vec<String>,
    pub name_only_files: Vec<String>,
    pub incomplete: bool,
    pub compressed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compress_output: Option<String>,
    pub compress_ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

pub struct Engine {
    pub paths: AppPaths,
    pub config: CompressConfig,
    pub store: Option<Store>,
    pub samples: Option<AdSamples>,
    pub seven_zip: Option<PathBuf>,
}

pub fn item_label(item: &ScanItem) -> String {
    if item.is_dir {
        format!("[文件夹] {}", item.rel)
    } else {
        item.rel.clone()
    }
}

impl Engine {
    pub fn open(paths: AppPaths) -> Self {
        let config = config::load(&paths.config_path());
        let mut store = Store::open(&paths.db_path()).ok();
        let samples = AdSamples::load(&paths.ad_samples_dir(), store.as_mut());
        let seven_zip = sevenzip::find(&paths);
        Self {
            paths,
            config,
            store,
            samples,
            seven_zip,
        }
    }

    pub fn reload_config(&mut self) {
        self.config = config::load(&self.paths.config_path());
    }

    pub fn save_config(&self) -> io::Result<()> {
        config::save(&self.paths.config_path(), &self.config)
    }

    pub fn preview(&mut self, path: &Path, cancel: &CancelToken) -> Result<ScanReport, Cancelled> {
        scan::scan(
            path,
            self.samples.as_ref(),
            &self.config,
            self.store.as_mut(),
            cancel,
        )
    }

    pub fn reload_samples(&mut self) {
        self.samples = AdSamples::load(&self.paths.ad_samples_dir(), self.store.as_mut());
    }

    pub fn sample_counts(&self) -> SampleCounts {
        samples::sample_counts(&self.paths.ad_samples_dir())
    }

    pub fn import_samples(&mut self, paths: &[PathBuf]) -> io::Result<ImportStats> {
        let root = self.paths.ad_samples_dir();
        samples::ensure_root(&root)?;
        let stats = samples::import_paths(&root, paths)?;
        self.reload_samples();
        Ok(stats)
    }

    pub fn sync_manifest(&mut self) -> io::Result<ImportStats> {
        let root = self.paths.ad_samples_dir();
        samples::ensure_root(&root)?;
        let stats = samples::sync_from_folder(&root)?;
        self.reload_samples();
        Ok(stats)
    }

    pub fn run(
        &mut self,
        inputs: &[PathBuf],
        opts: &Options,
        confirm: &mut dyn FnMut(&str) -> bool,
        sink: &dyn Sink,
        cancel: &CancelToken,
    ) -> (i32, Vec<PathResult>) {
        let mut results = Vec::new();
        if opts.compress && opts.format.wants_7z() && self.seven_zip.is_none() {
            sink.log("[错误] 找不到 7z.exe");
            sink.log("已搜索:");
            for path in self.paths.seven_zip_search_paths() {
                sink.log(&format!("  {}", path.display()));
            }
            return (1, results);
        }
        let memory_gb = fsutil::total_memory_gb();
        let mut exit = 0;

        for input in inputs {
            let label = input.display().to_string();
            let mut result = PathResult {
                path: label.clone(),
                ..PathResult::default()
            };
            if cancel.is_cancelled() {
                sink.log("[错误] 已取消");
                return (1, results);
            }
            if !input.exists() {
                result.error = Some("路径不存在".into());
                sink.log(&format!("[错误] 不存在: {label}"));
                results.push(result);
                exit = 1;
                continue;
            }
            result.exists = true;

            let mut report = None;
            if opts.preview || opts.clean {
                match self.preview(input, cancel) {
                    Ok(rep) => {
                        result.scanned = rep.scanned;
                        result.matched = rep.count(MatchKind::Hash);
                        result.matched_files = rep
                            .items
                            .iter()
                            .filter(|i| i.kind == MatchKind::Hash)
                            .map(item_label)
                            .collect();
                        result.name_only_files = rep
                            .items
                            .iter()
                            .filter(|i| i.kind == MatchKind::NameOnly)
                            .map(item_label)
                            .collect();
                        result.incomplete = rep.incomplete;
                        for error in &rep.errors {
                            sink.log(&format!("[警告] {error}"));
                        }
                        if rep.incomplete {
                            sink.log("[警告] 扫描超时，结果不完整");
                        }
                        report = Some(rep);
                    }
                    Err(Cancelled) => {
                        sink.log("[错误] 已取消");
                        results.push(result);
                        return (1, results);
                    }
                }
            }

            if let (true, Some(rep)) = (opts.preview, report.as_ref()) {
                sink.log(&format!(
                    "[{label}] 扫描={} 匹配={} 仅名字={}",
                    rep.scanned,
                    result.matched,
                    result.name_only_files.len()
                ));
                for file in &result.matched_files {
                    sink.log(&format!("  [将删] {file}"));
                }
                for file in &result.name_only_files {
                    sink.log(&format!("  [仅名字，默认保留] {file}"));
                }
            }

            if let (true, false, Some(rep)) = (opts.clean, opts.preview, report.as_ref()) {
                let selected: Vec<&ScanItem> = match &opts.selected_rels {
                    Some(rels) => rep
                        .items
                        .iter()
                        .filter(|item| rels.iter().any(|rel| rel == &item.rel))
                        .collect(),
                    None => rep.selected(opts.include_name_only),
                };
                let threshold = self.config.ad_confirm_threshold.max(0) as usize;
                if !selected.is_empty() && selected.len() >= threshold && !opts.force {
                    let message = format!("匹配 {} 项，输入 Y 确认删除", selected.len());
                    if !confirm(&message) {
                        sink.log(&format!("[{label}] 已跳过删除"));
                        results.push(result);
                        continue;
                    }
                }
                let outcome = cleanup::remove(input, &selected, self.config.use_recycle_bin);
                for error in &outcome.errors {
                    sink.log(&format!("[错误] {error}"));
                }
                result.removed = outcome.removed.len();
                if let (Some(store), false) = (self.store.as_ref(), outcome.removed.is_empty()) {
                    let _ = store.log_cleanup(&label, &outcome.removed);
                }
                sink.log(&format!("[{label}] 已删={}", result.removed));
            }

            if opts.compress && input.is_dir() {
                let (Some(name), Some(parent)) = (input.file_name(), input.parent()) else {
                    result.error = Some("无法确定输出目录".into());
                    results.push(result);
                    exit = 1;
                    continue;
                };
                let name = name.to_string_lossy().into_owned();
                let size = fsutil::dir_size(input);
                let mut outputs = Vec::new();
                let mut all_ok = true;
                if opts.format.wants_7z() {
                    let out = parent.join(format!("{name}.7z"));
                    let exe = self.seven_zip.clone().unwrap_or_default();
                    match compress::compress_7z(
                        &exe,
                        input,
                        &out,
                        size,
                        &self.config,
                        opts.preset,
                        sink,
                        cancel,
                    ) {
                        Ok(o) => {
                            all_ok &= o.ok;
                            sink.log(&format!(
                                "[{label}] 7z => {} {}",
                                out.display(),
                                if o.ok { "[OK]" } else { "[失败]" }
                            ));
                            outputs.push(out.display().to_string());
                        }
                        Err(Cancelled) => {
                            sink.log("[错误] 已取消");
                            results.push(result);
                            return (1, results);
                        }
                    }
                }
                if opts.format.wants_tar() {
                    let out = parent.join(format!("{name}.tar.zst"));
                    match compress::compress_tar_zst(
                        input,
                        &out,
                        size,
                        &self.config,
                        opts.preset,
                        memory_gb,
                        sink,
                        cancel,
                    ) {
                        Ok(o) => {
                            all_ok &= o.ok;
                            sink.log(&format!(
                                "[{label}] tar.zst => {} {}",
                                out.display(),
                                if o.ok { "[OK]" } else { "[失败]" }
                            ));
                            outputs.push(out.display().to_string());
                        }
                        Err(Cancelled) => {
                            sink.log("[错误] 已取消");
                            results.push(result);
                            return (1, results);
                        }
                    }
                }
                result.compressed = !outputs.is_empty();
                result.compress_ok = result.compressed && all_ok;
                result.compress_output = (!outputs.is_empty()).then(|| outputs.join("; "));
                if !result.compress_ok {
                    exit = 1;
                }
            }
            results.push(result);
        }
        (exit, results)
    }
}

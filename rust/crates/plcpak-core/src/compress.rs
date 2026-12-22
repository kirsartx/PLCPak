use std::ffi::OsString;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::cancel::{CancelToken, Cancelled};
use crate::config::{CompressConfig, Preset};
use crate::events::{ProgressMeter, Sink, format_hms};
use crate::fsutil::{available_cores, file_name, format_size};
use crate::sevenzip::{self, RunError};

const GB: f64 = 1024.0 * 1024.0 * 1024.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    SevenZ,
    TarZst,
    Both,
}

impl Format {
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "7z" => Some(Self::SevenZ),
            "tar.zst" => Some(Self::TarZst),
            "both" => Some(Self::Both),
            _ => None,
        }
    }
    pub fn wants_7z(self) -> bool {
        matches!(self, Self::SevenZ | Self::Both)
    }
    pub fn wants_tar(self) -> bool {
        matches!(self, Self::TarZst | Self::Both)
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::SevenZ => "7z",
            Self::TarZst => "tar.zst",
            Self::Both => "7z + tar.zst",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::SevenZ => Self::TarZst,
            Self::TarZst => Self::Both,
            Self::Both => Self::SevenZ,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SevenZipPlan {
    pub level: u32,
    pub threads: u32,
    pub dict: Option<&'static str>,
    pub split: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CompressOutcome {
    pub ok: bool,
    pub files: Vec<PathBuf>,
}

pub fn plan_7z(
    preset: Preset,
    folder_size: u64,
    config: &CompressConfig,
    cores: u32,
) -> SevenZipPlan {
    let gb = folder_size as f64 / GB;
    let (level, threads, dict) = match preset {
        Preset::Fastest => (3, cores, None),
        Preset::Balanced => (7, cores, None),
        Preset::Smallest if gb > 20.0 => (5, 2, Some("1g")),
        Preset::Smallest if gb > 10.0 => (7, 3, Some("1536m")),
        Preset::Smallest => (11, 4, Some("2g")),
    };
    let threads = if config.compress_threads > 0 {
        config.compress_threads as u32
    } else {
        threads.max(1)
    };
    let volume = config.volume_size_mb.max(1) as u64 * 1024 * 1024;
    SevenZipPlan {
        level,
        threads,
        dict,
        split: folder_size > volume,
    }
}

pub fn build_7z_args(
    plan: &SevenZipPlan,
    config: &CompressConfig,
    output: &Path,
    source: &Path,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["a".into(), "-t7z".into(), "-m0=zstd".into()];
    args.push(format!("-mx={}", plan.level).into());
    args.push(format!("-mmt={}", plan.threads).into());
    if let Some(dict) = plan.dict {
        args.push(format!("-md={dict}").into());
    }
    if plan.split {
        args.push(format!("-v{}m", config.volume_size_mb.max(1)).into());
    }
    if config.skip_store_compress {
        args.push("-ms=on".into());
    }
    for switch in ["-bsp1", "-bb0", "-sccUTF-8", "-y"] {
        args.push(switch.into());
    }
    args.push(output.into());
    args.push(source.into());
    args
}

pub fn warn_disk_space(output: &Path, needed: u64, sink: &dyn Sink) {
    let Some(dir) = output.parent() else { return };
    let disks = sysinfo::Disks::new_with_refreshed_list();
    let best = disks
        .list()
        .iter()
        .filter(|d| dir.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len());
    match best {
        Some(disk) => {
            let free = disk.available_space();
            sink.log(&format!(
                "磁盘可用空间: {}, 预计需要: {}",
                format_size(free),
                format_size(needed)
            ));
            if (free as f64) < needed as f64 * 0.6 {
                sink.log("警告: 磁盘空间可能不足!");
            }
        }
        None => sink.log("警告: 无法检查磁盘空间"),
    }
}

fn list_artifacts(output: &Path) -> Vec<PathBuf> {
    let Some(dir) = output.parent() else {
        return Vec::new();
    };
    let base = file_name(output).to_lowercase();
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .filter(|p| {
                    let name = file_name(p).to_lowercase();
                    name == base
                        || name.strip_prefix(&format!("{base}.")).is_some_and(|rest| {
                            !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit())
                        })
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

fn delete_artifacts(output: &Path) {
    for file in list_artifacts(output) {
        let _ = fs::remove_file(file);
    }
}

fn exit_code_hint(code: i32) -> &'static str {
    match code {
        1 => "错误原因: 警告（非致命错误）",
        2 => {
            "错误原因: 致命错误。常见原因：输出与源路径冲突、磁盘空间不足、没有写入权限、源文件被占用"
        }
        7 => "错误原因: 命令行错误",
        8 => "错误原因: 内存不足",
        255 => "错误原因: 用户中断",
        _ => "错误原因: 未知错误",
    }
}

#[allow(clippy::too_many_arguments)]
pub fn compress_7z(
    exe: &Path,
    source: &Path,
    output: &Path,
    folder_size: u64,
    config: &CompressConfig,
    preset: Preset,
    sink: &dyn Sink,
    cancel: &CancelToken,
) -> Result<CompressOutcome, Cancelled> {
    sink.log("");
    sink.log("开始使用 7z-zstd 压缩...");
    sink.log(&format!("源文件夹: {}", source.display()));
    sink.log(&format!("输出文件: {}", output.display()));
    let plan = plan_7z(preset, folder_size, config, available_cores());
    let split = if plan.split {
        format!("，分卷 {}MB", config.volume_size_mb)
    } else {
        String::new()
    };
    sink.log(&format!(
        "预设: {}，级别={} 线程={}{split}",
        preset.label(),
        plan.level,
        plan.threads
    ));
    warn_disk_space(output, folder_size, sink);
    delete_artifacts(output);

    let args = build_7z_args(&plan, config, output, source);
    let mut meter = ProgressMeter::new(folder_size);
    let started = Instant::now();
    let result = match sevenzip::run(exe, &args, sink, Some(&mut meter), cancel) {
        Ok(result) => result,
        Err(RunError::Cancelled) => {
            delete_artifacts(output);
            return Err(Cancelled);
        }
        Err(RunError::Spawn(e)) => {
            sink.log(&format!("[X] 无法启动 7z: {e}"));
            return Ok(CompressOutcome::default());
        }
    };
    sink.log(&format!(
        "压缩耗时: {}",
        format_hms(started.elapsed().as_secs())
    ));
    if result.exit_code != 0 {
        sink.log(&format!(
            "[X] 7z-zstd 压缩失败! 退出代码: {}",
            result.exit_code
        ));
        sink.log(exit_code_hint(result.exit_code));
        return Ok(CompressOutcome {
            ok: false,
            files: list_artifacts(output),
        });
    }

    let mut files = list_artifacts(output);
    if files.len() == 1
        && file_name(&files[0]).to_lowercase().ends_with(".001")
        && fs::rename(&files[0], output).is_ok()
    {
        sink.log(&format!("只有一卷，已重命名为 {}", file_name(output)));
        files = vec![output.to_path_buf()];
    }
    sink.log("生成的文件:");
    for file in &files {
        let len = fs::metadata(file).map(|m| m.len()).unwrap_or(0);
        sink.log(&format!("  - {} ({})", file_name(file), format_size(len)));
    }
    let main = if output.is_file() {
        output.to_path_buf()
    } else {
        files
            .first()
            .cloned()
            .unwrap_or_else(|| output.to_path_buf())
    };
    let ok = sevenzip::test_integrity(exe, &main, cancel)?;
    sink.log(&format!("归档校验: {}", if ok { "[OK]" } else { "[失败]" }));
    Ok(CompressOutcome { ok, files })
}

fn legacy_zstd(memory_gb: f64, size_gb: f64) -> (i32, u32) {
    if memory_gb >= 64.0 {
        if size_gb > 20.0 {
            (5, 2)
        } else if size_gb > 10.0 {
            (7, 3)
        } else if size_gb > 4.0 {
            (11, 6)
        } else {
            (11, 8)
        }
    } else if memory_gb >= 32.0 {
        if size_gb > 20.0 {
            (4, 2)
        } else if size_gb > 10.0 {
            (6, 3)
        } else if size_gb > 4.0 {
            (10, 6)
        } else {
            (10, 8)
        }
    } else if memory_gb >= 16.0 {
        if size_gb > 20.0 {
            (3, 1)
        } else if size_gb > 10.0 {
            (5, 2)
        } else if size_gb > 4.0 {
            (8, 4)
        } else if size_gb > 2.0 {
            (9, 6)
        } else {
            (9, 8)
        }
    } else if size_gb > 20.0 {
        (1, 1)
    } else if size_gb > 10.0 {
        (3, 1)
    } else if size_gb > 4.0 {
        (5, 2)
    } else if size_gb > 2.0 {
        (6, 2)
    } else {
        (7, 4)
    }
}

pub fn zstd_plan(
    preset: Preset,
    folder_size: u64,
    total_memory_gb: f64,
    config: &CompressConfig,
    cores: u32,
) -> (i32, u32) {
    let (level, threads) = match preset {
        Preset::Fastest => (3, cores),
        Preset::Balanced => (9, cores),
        Preset::Smallest => legacy_zstd(total_memory_gb, folder_size as f64 / GB),
    };
    let threads = if config.compress_threads > 0 {
        config.compress_threads as u32
    } else {
        threads.max(1)
    };
    (level, threads)
}

struct CountingWriter<'a, W: Write> {
    inner: W,
    written: u64,
    total: u64,
    next_report: u64,
    meter: ProgressMeter,
    sink: &'a dyn Sink,
    cancel: &'a CancelToken,
}

impl<W: Write> Write for CountingWriter<'_, W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(io::Error::other("已取消"));
        }
        let n = self.inner.write(buf)?;
        self.written += n as u64;
        if self.written >= self.next_report {
            self.next_report = self.written + 8 * 1024 * 1024;
            let percent = (self.written.saturating_mul(100) / self.total.max(1)).min(99) as u8;
            if let Some(progress) = self.meter.update(percent) {
                self.sink.progress(progress);
            }
        }
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn write_tar_zst(
    source: &Path,
    dest: &Path,
    level: i32,
    threads: u32,
    total: u64,
    sink: &dyn Sink,
    cancel: &CancelToken,
) -> io::Result<()> {
    let name = source
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "源路径没有文件夹名"))?;
    let file = fs::File::create(dest)?;
    let mut encoder =
        zstd::stream::write::Encoder::new(BufWriter::with_capacity(8 << 20, file), level)?;
    if threads > 1 {
        encoder.multithread(threads)?;
    }
    encoder.include_checksum(true)?;
    let counting = CountingWriter {
        inner: encoder,
        written: 0,
        total,
        next_report: 0,
        meter: ProgressMeter::new(total),
        sink,
        cancel,
    };
    let mut builder = tar::Builder::new(counting);
    builder.follow_symlinks(false);
    builder.append_dir_all(name, source)?;
    if cancel.is_cancelled() {
        return Err(io::Error::other("已取消"));
    }
    let counting = builder.into_inner()?;
    let mut buffered = counting.inner.finish()?;
    buffered.flush()?;
    let file = buffered.into_inner().map_err(|e| e.into_error())?;
    file.sync_all()?;
    if let Some(progress) = ProgressMeter::new(total).update(100) {
        sink.progress(progress);
    }
    Ok(())
}

fn replace_output(partial: &Path, output: &Path) -> io::Result<()> {
    if !output.exists() {
        return fs::rename(partial, output);
    }
    let backup = output.with_file_name(format!("{}.bak", file_name(output)));
    fs::rename(output, &backup)?;
    match fs::rename(partial, output) {
        Ok(()) => {
            let _ = fs::remove_file(&backup);
            Ok(())
        }
        Err(err) => {
            let _ = fs::rename(&backup, output);
            Err(err)
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn compress_tar_zst(
    source: &Path,
    output: &Path,
    folder_size: u64,
    config: &CompressConfig,
    preset: Preset,
    total_memory_gb: f64,
    sink: &dyn Sink,
    cancel: &CancelToken,
) -> Result<CompressOutcome, Cancelled> {
    sink.log("");
    sink.log("开始使用 tar.zst 压缩...");
    sink.log(&format!("源文件夹: {}", source.display()));
    sink.log(&format!("输出文件: {}", output.display()));
    let (level, threads) = zstd_plan(
        preset,
        folder_size,
        total_memory_gb,
        config,
        available_cores(),
    );
    sink.log(&format!(
        "预设: {}，级别={level} 线程={threads}",
        preset.label()
    ));
    warn_disk_space(output, folder_size, sink);

    let partial = output.with_file_name(format!("{}.partial", file_name(output)));
    let started = Instant::now();
    match write_tar_zst(source, &partial, level, threads, folder_size, sink, cancel) {
        Ok(()) => {
            if cancel.is_cancelled() {
                let _ = fs::remove_file(&partial);
                return Err(Cancelled);
            }
            if let Err(e) = replace_output(&partial, output) {
                sink.log(&format!("[X] 无法写入输出文件: {e}"));
                return Ok(CompressOutcome::default());
            }
            let len = fs::metadata(output).map(|m| m.len()).unwrap_or(0);
            sink.log(&format!(
                "压缩耗时: {}",
                format_hms(started.elapsed().as_secs())
            ));
            sink.log("[OK] tar.zst 压缩完成!");
            sink.log(&format!("  - {} ({})", file_name(output), format_size(len)));
            Ok(CompressOutcome {
                ok: true,
                files: vec![output.to_path_buf()],
            })
        }
        Err(e) => {
            let _ = fs::remove_file(&partial);
            if cancel.is_cancelled() {
                return Err(Cancelled);
            }
            sink.log(&format!("[X] tar.zst 压缩出错: {e}"));
            Ok(CompressOutcome::default())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;

    #[test]
    fn smallest_matches_legacy_tiers() {
        let c = CompressConfig::default();
        let small = plan_7z(Preset::Smallest, 500 * MB, &c, 16);
        assert_eq!(
            small,
            SevenZipPlan {
                level: 11,
                threads: 4,
                dict: Some("2g"),
                split: false
            }
        );
        let big = plan_7z(Preset::Smallest, 15 * 1024 * MB, &c, 16);
        assert_eq!((big.level, big.threads, big.dict), (7, 3, Some("1536m")));
        let huge = plan_7z(Preset::Smallest, 25 * 1024 * MB, &c, 16);
        assert_eq!((huge.level, huge.threads, huge.dict), (5, 2, Some("1g")));
        assert!(huge.split);
    }

    #[test]
    fn fast_presets_use_all_cores_and_config_override_wins() {
        let c = CompressConfig::default();
        assert_eq!(
            plan_7z(Preset::Fastest, MB, &c, 12),
            SevenZipPlan {
                level: 3,
                threads: 12,
                dict: None,
                split: false
            }
        );
        assert_eq!(plan_7z(Preset::Balanced, MB, &c, 12).level, 7);
        let pinned = CompressConfig {
            compress_threads: 2,
            ..CompressConfig::default()
        };
        assert_eq!(plan_7z(Preset::Fastest, MB, &pinned, 12).threads, 2);
    }

    #[test]
    fn args_include_progress_switches_and_paths_last() {
        let c = CompressConfig::default();
        let plan = plan_7z(Preset::Smallest, 2000 * MB, &c, 8);
        let args = build_7z_args(&plan, &c, Path::new("D:\\out\\g.7z"), Path::new("D:\\g"));
        let args: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            vec![
                "a",
                "-t7z",
                "-m0=zstd",
                "-mx=11",
                "-mmt=4",
                "-md=2g",
                "-v1900m",
                "-ms=on",
                "-bsp1",
                "-bb0",
                "-sccUTF-8",
                "-y",
                "D:\\out\\g.7z",
                "D:\\g"
            ]
        );
    }

    #[test]
    fn format_parse() {
        assert_eq!(Format::parse("7Z"), Some(Format::SevenZ));
        assert_eq!(Format::parse("tar.zst"), Some(Format::TarZst));
        assert_eq!(Format::parse("both"), Some(Format::Both));
        assert_eq!(Format::parse("zip"), None);
    }

    #[test]
    fn zstd_plan_fast_presets_and_legacy_table() {
        let c = CompressConfig::default();
        assert_eq!(zstd_plan(Preset::Fastest, 1024 * MB, 32.0, &c, 16), (3, 16));
        assert_eq!(
            zstd_plan(Preset::Balanced, 1024 * MB, 32.0, &c, 16),
            (9, 16)
        );
        assert_eq!(
            zstd_plan(Preset::Smallest, 1024 * MB, 64.0, &c, 16),
            (11, 8)
        );
        assert_eq!(
            zstd_plan(Preset::Smallest, 5 * 1024 * MB, 32.0, &c, 16),
            (10, 6)
        );
        assert_eq!(
            zstd_plan(Preset::Smallest, 3 * 1024 * MB, 16.0, &c, 16),
            (9, 6)
        );
        assert_eq!(
            zstd_plan(Preset::Smallest, 25 * 1024 * MB, 8.0, &c, 16),
            (1, 1)
        );
        let pinned = CompressConfig {
            compress_threads: 3,
            ..CompressConfig::default()
        };
        assert_eq!(zstd_plan(Preset::Fastest, MB, 32.0, &pinned, 16), (3, 3));
    }
}

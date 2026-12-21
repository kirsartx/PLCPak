# PLCPak Rust 里程碑 1：内核 + CLI + TUI 快速处理 实施计划

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** 在 `rust/` 下建成 Rust 工作区，交付可用的 `plcpak-cli` 与 `plcpak-tui` 快速处理（去广告 + 7z/tar.zst 压缩），修复设计文档中的 bug 1–7 和 9，并给出与 v1.0.75 的实测速度对比。

**Architecture:** `plcpak-core` 是无界面的库，负责路径、配置、SQLite 缓存、样本、扫描、清理、7z 调用、tar.zst 流式压缩与流水线编排；`plcpak-cli` 是库 + 可执行文件，参数与 v1.0.75 `PLCPak.Cli` 兼容；`plcpak-tui` 用 ratatui 做交互界面，带参数时直接调 `plcpak-cli` 的库函数。进度和日志经 `Sink` trait 上报，取消用 `CancelToken`。

**Tech Stack:** Rust 1.100（edition 2024）、rusqlite（bundled）、jwalk、walkdir、rayon、sha2、trash、tar、zstd（zstdmt）、sysinfo、chrono、ratatui 0.29、assert_cmd、criterion。

设计文档：[`docs/superpowers/specs/2026-12-22-rust-rewrite-design.md`](../specs/2026-12-22-rust-rewrite-design.md)。本计划只覆盖其中「里程碑 1」；里程碑 2–5 各自另写计划。

## Global Constraints

- 只发 Windows x64。工具链：`rust/rust-toolchain.toml` 固定 `1.100.1`，edition `2024`。
- 工作区版本号 `2.0.0-alpha.1`。CLI 显示名 `PLCPak CLI v2.0.0-alpha.1`，TUI 显示名 `PLCPak TUI v2.0.0-alpha.1`，都从 `CARGO_PKG_VERSION` 生成，不手写第二个版本号。
- 不改 `winui/` 下任何文件；WinUI 版照常维护。
- `compress-config.json` 字段名保持 PascalCase，与 v1.0.75 互通；新增字段只有 `Preset`（`"Fastest"` / `"Balanced"` / `"Smallest"`，默认 `"Balanced"`）。
- 数据库：`<data>/plcpak.db`。
- 默认只删除「哈希匹配」项；「仅名字匹配」项列出但默认保留，CLI 需 `-IncludeNameOnly` 才删。
- 7z 进程参数必须包含 `-bsp1 -bb0 -sccUTF-8`。
- tar.zst 不经过 `7z.exe`、不写临时 tar。
- 测试和基准不得往系统回收站里放东西：测试配置一律 `UseRecycleBin = false`。
- 用户可见文本用中文；代码注释只写代码表达不了的约束。
- 每个任务结束时 `cargo fmt --all`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace` 全过再提交。Clippy 若报 `collapsible_if`，按提示改成 edition 2024 的 `if let ... && ...` 链；其它 Clippy 提示照改，不加 `allow`（计划里已写明的 `too_many_arguments` 除外）。
- 计划里写的依赖版本若与 Rust 1.100.1 不兼容，用 `cargo update -p <crate>` 换到同一主版本的最新补丁；需要换主版本时先停下来，在任务说明里写明原因。
- 只 `git add` 本任务列出的文件。工作区里有与本计划无关的未提交改动（`winui/` 下），不要提交它们。

## 文件结构

```
rust/
├── Cargo.toml                         工作区与共享依赖
├── rust-toolchain.toml
├── README.md                          构建、运行、基准命令
├── bench/
│   └── run-bench.ps1                  与 v1.0.75 对比的基准脚本
└── crates/
    ├── plcpak-core/
    │   ├── Cargo.toml
    │   ├── benches/scan.rs            criterion 扫描基准
    │   ├── src/
    │   │   ├── lib.rs
    │   │   ├── version.rs             显示名
    │   │   ├── cancel.rs              CancelToken / Cancelled
    │   │   ├── events.rs              Sink / Progress / ProgressMeter
    │   │   ├── fsutil.rs              原子写、SHA-256、mtime、目录大小、内存/核数、尺寸格式化
    │   │   ├── config.rs              CompressConfig / Preset，读写 compress-config.json
    │   │   ├── paths.rs               AppPaths：数据根、7z 搜索路径
    │   │   ├── store.rs               SQLite：文件哈希缓存、清理日志
    │   │   ├── samples.rs             广告样本与清单
    │   │   ├── scan.rs                扫描与分类
    │   │   ├── cleanup.rs             删除与空目录回收
    │   │   ├── sevenzip.rs            7z 进程：进度、取消、校验
    │   │   ├── compress.rs            7z / tar.zst 压缩与预设
    │   │   └── pipeline.rs            Engine：每个路径的预览/清理/压缩
    │   └── tests/
    │       ├── common/mod.rs          测试夹具
    │       ├── scan_tests.rs
    │       ├── cleanup_tests.rs
    │       ├── sevenzip_tests.rs
    │       ├── compress_tests.rs
    │       └── pipeline_tests.rs
    ├── plcpak-cli/
    │   ├── Cargo.toml
    │   ├── 快速处理.bat
    │   ├── src/{lib.rs,main.rs,args.rs,sink.rs}
    │   └── tests/cli_tests.rs
    ├── plcpak-tui/
    │   ├── Cargo.toml
    │   ├── assets/banner.hex          从 C# PixelBannerData 提取的像素表
    │   └── src/{main.rs,app.rs,banner.rs,input.rs}
    └── plcpak-benchgen/
        ├── Cargo.toml
        └── src/main.rs                生成 S1/S2 基准数据
```

---

### Task 1: 工作区骨架、版本、取消、进度事件、CI

**Files:**
- Create: `rust/Cargo.toml`, `rust/rust-toolchain.toml`, `rust/crates/plcpak-core/Cargo.toml`, `rust/crates/plcpak-core/src/lib.rs`, `rust/crates/plcpak-core/src/version.rs`, `rust/crates/plcpak-core/src/cancel.rs`, `rust/crates/plcpak-core/src/events.rs`
- Modify: `.gitignore`, `.github/workflows/ci.yml`

**Interfaces:**
- Produces:
  - `plcpak_core::version::{VERSION: &str, cli_display_name() -> String, tui_display_name() -> String}`
  - `plcpak_core::cancel::{CancelToken (Clone + Send + Sync, new(), cancel(), is_cancelled()), Cancelled (Error)}`
  - `plcpak_core::events::{Sink trait (log(&self,&str), progress(&self, Progress)), NullSink, Progress { percent: u8, bytes_per_sec: Option<f64>, eta_secs: Option<u64> }, Progress::summary(&self) -> String, ProgressMeter::new(total_bytes: u64), ProgressMeter::update(&mut self, percent: u8) -> Option<Progress>, format_hms(secs: u64) -> String}`

- [ ] **Step 1: 写工作区与 crate 清单**

`rust/Cargo.toml`：

```toml
[workspace]
resolver = "3"
members = ["crates/plcpak-core"]

[workspace.package]
version = "2.0.0-alpha.1"
edition = "2024"

[workspace.dependencies]
anyhow = "1"
thiserror = "2"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
rusqlite = { version = "0.32", features = ["bundled"] }
jwalk = "0.8"
walkdir = "2"
rayon = "1"
sha2 = "0.10"
hex = "0.4"
trash = "5"
tar = "0.4"
zstd = { version = "0.13", features = ["zstdmt"] }
sysinfo = "0.33"
chrono = { version = "0.4", default-features = false, features = ["clock"] }
ctrlc = "3"
ratatui = "0.29"
tempfile = "3"
assert_cmd = "2"
predicates = "3"
criterion = "0.5"

[profile.release]
lto = "thin"
codegen-units = 1
```

`rust/rust-toolchain.toml`：

```toml
[toolchain]
channel = "1.100.1"
components = ["rustfmt", "clippy"]
targets = ["x86_64-pc-windows-msvc"]
```

`rust/crates/plcpak-core/Cargo.toml`：

```toml
[package]
name = "plcpak-core"
version.workspace = true
edition.workspace = true

[dependencies]
thiserror.workspace = true
serde.workspace = true
serde_json.workspace = true
rusqlite.workspace = true
jwalk.workspace = true
walkdir.workspace = true
rayon.workspace = true
sha2.workspace = true
hex.workspace = true
trash.workspace = true
tar.workspace = true
zstd.workspace = true
sysinfo.workspace = true
chrono.workspace = true

[dev-dependencies]
tempfile.workspace = true
criterion.workspace = true
```

- [ ] **Step 2: 写失败的测试**

`rust/crates/plcpak-core/src/lib.rs`：

```rust
pub mod cancel;
pub mod events;
pub mod version;
```

`rust/crates/plcpak-core/src/version.rs`：

```rust
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub fn cli_display_name() -> String {
    todo!()
}

pub fn tui_display_name() -> String {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names_use_package_version() {
        assert_eq!(cli_display_name(), "PLCPak CLI v2.0.0-alpha.1");
        assert_eq!(tui_display_name(), "PLCPak TUI v2.0.0-alpha.1");
    }
}
```

`rust/crates/plcpak-core/src/cancel.rs`：

```rust
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("已取消")]
pub struct Cancelled;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clones_share_state() {
        let a = CancelToken::new();
        let b = a.clone();
        assert!(!b.is_cancelled());
        a.cancel();
        assert!(b.is_cancelled());
    }
}
```

`rust/crates/plcpak-core/src/events.rs`：

```rust
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    pub percent: u8,
    pub bytes_per_sec: Option<f64>,
    pub eta_secs: Option<u64>,
}

pub trait Sink: Send + Sync {
    fn log(&self, line: &str);
    fn progress(&self, progress: Progress);
}

pub struct NullSink;

impl Sink for NullSink {
    fn log(&self, _line: &str) {}
    fn progress(&self, _progress: Progress) {}
}

impl Progress {
    pub fn summary(&self) -> String {
        todo!()
    }
}

pub fn format_hms(secs: u64) -> String {
    todo!()
}

pub struct ProgressMeter {
    total: u64,
    start: Instant,
    last: Option<u8>,
}

impl ProgressMeter {
    pub fn new(total_bytes: u64) -> Self {
        Self { total: total_bytes, start: Instant::now(), last: None }
    }

    pub fn update(&mut self, percent: u8) -> Option<Progress> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meter_reports_each_new_percent_once() {
        let mut meter = ProgressMeter::new(1000);
        assert_eq!(meter.update(0).map(|p| p.percent), Some(0));
        assert!(meter.update(0).is_none());
        assert_eq!(meter.update(50).map(|p| p.percent), Some(50));
        assert_eq!(meter.update(150).map(|p| p.percent), Some(100));
    }

    #[test]
    fn summary_includes_rate_and_eta_when_known() {
        let p = Progress { percent: 45, bytes_per_sec: Some(10.0 * 1_048_576.0), eta_secs: Some(80) };
        assert_eq!(p.summary(), "45%  10.0 MB/s  剩余 00:01:20");
        let bare = Progress { percent: 3, bytes_per_sec: None, eta_secs: None };
        assert_eq!(bare.summary(), "3%");
    }

    #[test]
    fn hms_formats_hours() {
        assert_eq!(format_hms(3_725), "01:02:05");
    }
}
```

- [ ] **Step 3: 运行测试确认失败**

Run: `cd rust; cargo test -p plcpak-core`
Expected: FAIL，panic 信息含 `not yet implemented`。

- [ ] **Step 4: 实现**

`version.rs` 中两个函数：

```rust
pub fn cli_display_name() -> String {
    format!("PLCPak CLI v{VERSION}")
}

pub fn tui_display_name() -> String {
    format!("PLCPak TUI v{VERSION}")
}
```

`events.rs` 中三处 `todo!()`：

```rust
impl Progress {
    pub fn summary(&self) -> String {
        let mut text = format!("{}%", self.percent);
        if let Some(rate) = self.bytes_per_sec {
            text.push_str(&format!("  {:.1} MB/s", rate / 1_048_576.0));
        }
        if let Some(eta) = self.eta_secs {
            text.push_str(&format!("  剩余 {}", format_hms(eta)));
        }
        text
    }
}

pub fn format_hms(secs: u64) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60)
}

impl ProgressMeter {
    pub fn update(&mut self, percent: u8) -> Option<Progress> {
        let percent = percent.min(100);
        if self.last == Some(percent) {
            return None;
        }
        self.last = Some(percent);
        let elapsed = self.start.elapsed().as_secs_f64();
        let done = self.total as f64 * f64::from(percent) / 100.0;
        let bytes_per_sec = (elapsed > 0.5 && done > 0.0).then(|| done / elapsed);
        let eta_secs = bytes_per_sec
            .filter(|_| percent > 0 && percent < 100)
            .map(|rate| ((self.total as f64 - done) / rate) as u64);
        Some(Progress { percent, bytes_per_sec, eta_secs })
    }
}
```

- [ ] **Step 5: 运行测试确认通过**

Run: `cd rust; cargo test -p plcpak-core`
Expected: PASS，5 个测试。

- [ ] **Step 6: 忽略构建输出、接入 CI**

在 `.gitignore` 的 `# Build outputs` 段末尾加一行：

```
rust/target/
```

在 `.github/workflows/ci.yml` 的 `jobs:` 下、`build-test:` 之后追加：

```yaml
  rust:
    runs-on: windows-latest
    defaults:
      run:
        working-directory: rust

    steps:
      - uses: actions/checkout@v4

      - name: Install toolchain
        run: rustup toolchain install

      - uses: Swatinem/rust-cache@v2
        with:
          workspaces: rust

      - name: Format
        run: cargo fmt --all -- --check

      - name: Clippy
        run: cargo clippy --workspace --all-targets -- -D warnings

      - name: Test
        run: cargo test --workspace

      - name: Build benches
        run: cargo bench --workspace --no-run
```

- [ ] **Step 7: 格式化、Clippy、提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cd ..
git add .gitignore .github/workflows/ci.yml rust/Cargo.toml rust/rust-toolchain.toml rust/crates/plcpak-core/Cargo.toml rust/crates/plcpak-core/src/lib.rs rust/crates/plcpak-core/src/version.rs rust/crates/plcpak-core/src/cancel.rs rust/crates/plcpak-core/src/events.rs
git commit -m "feat(rust): 工作区骨架、取消令牌与进度事件"
```

`Cargo.lock` 在第一次 `cargo test` 时生成，也一并提交：`git add rust/Cargo.lock` 后 `git commit --amend --no-edit`。

---

### Task 2: 文件工具与压缩配置

**Files:**
- Create: `rust/crates/plcpak-core/src/fsutil.rs`, `rust/crates/plcpak-core/src/config.rs`
- Modify: `rust/crates/plcpak-core/src/lib.rs`

**Interfaces:**
- Consumes: 无。
- Produces:
  - `fsutil::write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()>`
  - `fsutil::sha256_file(path: &Path) -> io::Result<String>`（小写十六进制）
  - `fsutil::mtime_ns(meta: &fs::Metadata) -> i64`
  - `fsutil::cache_key(path: &Path) -> String`（小写完整路径）
  - `fsutil::dir_size(path: &Path) -> u64`
  - `fsutil::total_memory_gb() -> f64`、`fsutil::available_cores() -> u32`
  - `fsutil::format_size(bytes: u64) -> String`、`fsutil::file_name(path: &Path) -> String`
  - `config::Preset { Fastest, Balanced, Smallest }`，`Preset::parse(&str) -> Option<Preset>`，`Preset::label(self) -> &'static str`，`Preset::next(self) -> Preset`
  - `config::CompressConfig`（字段见下），`config::load(path) -> CompressConfig`，`config::parse(text) -> Option<CompressConfig>`，`config::save(path, &CompressConfig) -> io::Result<()>`

- [ ] **Step 1: 写失败的测试**

在 `lib.rs` 加：

```rust
pub mod config;
pub mod fsutil;
```

`rust/crates/plcpak-core/src/fsutil.rs`：

```rust
use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::UNIX_EPOCH;

use sha2::{Digest, Sha256};

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    todo!()
}

pub fn sha256_file(path: &Path) -> io::Result<String> {
    todo!()
}

pub fn mtime_ns(meta: &fs::Metadata) -> i64 {
    todo!()
}

pub fn cache_key(path: &Path) -> String {
    todo!()
}

pub fn dir_size(path: &Path) -> u64 {
    todo!()
}

pub fn total_memory_gb() -> f64 {
    todo!()
}

pub fn available_cores() -> u32 {
    todo!()
}

pub fn format_size(bytes: u64) -> String {
    todo!()
}

pub fn file_name(path: &Path) -> String {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_atomic_replaces_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("a.json");
        write_atomic(&path, b"one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        let leftovers = fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(leftovers, 1);
    }

    #[test]
    fn sha256_matches_known_value() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("abc.txt");
        fs::write(&path, b"abc").unwrap();
        assert_eq!(
            sha256_file(&path).unwrap(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn dir_size_sums_nested_files() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("a/b")).unwrap();
        fs::write(dir.path().join("x"), vec![0u8; 10]).unwrap();
        fs::write(dir.path().join("a/b/y"), vec![0u8; 32]).unwrap();
        assert_eq!(dir_size(dir.path()), 42);
    }

    #[test]
    fn format_size_matches_legacy_style() {
        assert_eq!(format_size(512), "512B");
        assert_eq!(format_size(2048), "2.00KB");
        assert_eq!(format_size(5 * 1024 * 1024), "5.00MB");
        assert_eq!(format_size(3 * 1024 * 1024 * 1024), "3.00GB");
    }

    #[test]
    fn cache_key_is_case_insensitive() {
        assert_eq!(cache_key(Path::new("C:\\A\\B.TXT")), cache_key(Path::new("c:\\a\\b.txt")));
    }

    #[test]
    fn machine_info_is_positive() {
        assert!(total_memory_gb() > 0.0);
        assert!(available_cores() >= 1);
    }
}
```

`rust/crates/plcpak-core/src/config.rs`：

```rust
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
        todo!()
    }

    pub fn label(self) -> &'static str {
        todo!()
    }

    pub fn next(self) -> Self {
        todo!()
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
    todo!()
}

pub fn parse(text: &str) -> Option<CompressConfig> {
    todo!()
}

pub fn save(path: &Path, config: &CompressConfig) -> io::Result<()> {
    todo!()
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
        let config = CompressConfig { preset: Preset::Fastest, volume_size_mb: 512, ..Default::default() };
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
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cd rust; cargo test -p plcpak-core --lib fsutil config`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 3: 实现 `fsutil.rs`**

替换各 `todo!()`：

```rust
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    fs::create_dir_all(dir)?;
    let tmp = dir.join(format!(".{}.{}.tmp", file_name(path), std::process::id()));
    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}

pub fn mtime_ns(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos() as i64)
        .unwrap_or(0)
}

pub fn cache_key(path: &Path) -> String {
    path.to_string_lossy().replace('/', "\\").to_lowercase()
}

pub fn dir_size(path: &Path) -> u64 {
    jwalk::WalkDir::new(path)
        .follow_links(false)
        .skip_hidden(false)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len())
        .sum()
}

pub fn total_memory_gb() -> f64 {
    let mut system = sysinfo::System::new();
    system.refresh_memory();
    let gb = system.total_memory() as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb > 0.0 { gb } else { 16.0 }
}

pub fn available_cores() -> u32 {
    std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(4)
}

pub fn format_size(bytes: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    if bytes > GB {
        format!("{:.2}GB", bytes as f64 / GB as f64)
    } else if bytes > MB {
        format!("{:.2}MB", bytes as f64 / MB as f64)
    } else if bytes > KB {
        format!("{:.2}KB", bytes as f64 / KB as f64)
    } else {
        format!("{bytes}B")
    }
}

pub fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
```

`fsutil.rs` 用到 `jwalk` 和 `sysinfo`，已在 Task 1 的依赖里。

- [ ] **Step 4: 实现 `config.rs`**

```rust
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

pub fn load(path: &Path) -> CompressConfig {
    fs::read_to_string(path).ok().and_then(|text| parse(&text)).unwrap_or_default()
}

pub fn parse(text: &str) -> Option<CompressConfig> {
    let mut value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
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
```

- [ ] **Step 5: 运行测试确认通过**

Run: `cd rust; cargo test -p plcpak-core`
Expected: PASS。

- [ ] **Step 6: 提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cd ..
git add rust/crates/plcpak-core/src/lib.rs rust/crates/plcpak-core/src/fsutil.rs rust/crates/plcpak-core/src/config.rs rust/Cargo.lock
git commit -m "feat(rust): 文件工具与 compress-config.json 读写"
```

---

### Task 3: AppPaths（数据根与 7z 搜索路径）

规则照搬 v1.0.75 `winui/src/PLCPak.Core/AppPaths.cs`：所在目录叫 `app` 时上一级是包根；数据根按固定候选顺序找；CLI/TUI 还会向上最多 16 层找 `dev/` 或 `data/`，此时「强布局」（有 `compress-config.json`、`7-Zip-Zstandard/7z.exe` 或非空 `AD-Samples`）优先于「弱布局」。新增环境变量 `PLCPAK_DATA_DIR` 直接指定数据根，供测试和基准使用。

**Files:**
- Create: `rust/crates/plcpak-core/src/paths.rs`
- Modify: `rust/crates/plcpak-core/src/lib.rs`

**Interfaces:**
- Produces: `paths::AppPaths { app_root, package_root, data_root, logs_root, scripts_root: PathBuf }`，方法：
  - `AppPaths::new(app_root: &Path, probe_ancestors: bool) -> AppPaths`
  - `AppPaths::with_data_root(app_root: &Path, data_root: &Path) -> AppPaths`
  - `AppPaths::for_tool_executable() -> AppPaths`（读 `PLCPAK_DATA_DIR`）
  - `config_path()`、`db_path()`、`seven_zip_path()`、`ad_samples_dir()` → `PathBuf`
  - `seven_zip_search_paths() -> Vec<PathBuf>`

- [ ] **Step 1: 写失败的测试**

`lib.rs` 加 `pub mod paths;`。

`rust/crates/plcpak-core/src/paths.rs`：

```rust
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppPaths {
    pub app_root: PathBuf,
    pub package_root: PathBuf,
    pub data_root: PathBuf,
    pub logs_root: PathBuf,
    pub scripts_root: PathBuf,
    considered: Vec<PathBuf>,
}

impl AppPaths {
    pub fn new(app_root: &Path, probe_ancestors: bool) -> Self {
        todo!()
    }

    pub fn with_data_root(app_root: &Path, data_root: &Path) -> Self {
        todo!()
    }

    pub fn for_tool_executable() -> Self {
        todo!()
    }

    pub fn config_path(&self) -> PathBuf {
        self.data_root.join("compress-config.json")
    }

    pub fn db_path(&self) -> PathBuf {
        self.data_root.join("plcpak.db")
    }

    pub fn seven_zip_path(&self) -> PathBuf {
        self.data_root.join("7-Zip-Zstandard").join("7z.exe")
    }

    pub fn ad_samples_dir(&self) -> PathBuf {
        todo!()
    }

    pub fn seven_zip_search_paths(&self) -> Vec<PathBuf> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"{}").unwrap();
    }

    #[test]
    fn published_layout_uses_sibling_data() {
        let root = tempfile::tempdir().unwrap();
        let app = root.path().join("PLCPak.Cli").join("app");
        fs::create_dir_all(&app).unwrap();
        touch(&root.path().join("data").join("compress-config.json"));
        let paths = AppPaths::new(&app, true);
        assert_eq!(paths.package_root, root.path().join("PLCPak.Cli"));
        assert_eq!(paths.data_root, root.path().join("data"));
    }

    #[test]
    fn build_output_finds_repo_dev_over_empty_samples_dir() {
        let root = tempfile::tempdir().unwrap();
        let release = root.path().join("repo").join("rust").join("target").join("release");
        fs::create_dir_all(release.join("data").join("AD-Samples")).unwrap();
        touch(&root.path().join("repo").join("dev").join("compress-config.json"));
        let paths = AppPaths::new(&release, true);
        assert_eq!(paths.data_root, root.path().join("repo").join("dev"));
    }

    #[test]
    fn without_probe_weak_layout_wins() {
        let root = tempfile::tempdir().unwrap();
        let release = root.path().join("repo").join("rust").join("target").join("release");
        fs::create_dir_all(release.join("data").join("AD-Samples")).unwrap();
        touch(&root.path().join("repo").join("dev").join("compress-config.json"));
        let paths = AppPaths::new(&release, false);
        assert_eq!(paths.data_root, release.join("data"));
    }

    #[test]
    fn no_layout_creates_package_data() {
        let root = tempfile::tempdir().unwrap();
        let app = root.path().join("bare");
        fs::create_dir_all(&app).unwrap();
        let paths = AppPaths::new(&app, false);
        assert_eq!(paths.data_root, app.join("data"));
        assert!(paths.data_root.is_dir());
    }

    #[test]
    fn explicit_data_root_is_used_and_searched_first() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("mydata");
        let paths = AppPaths::with_data_root(root.path(), &data);
        assert_eq!(paths.data_root, data);
        let search = paths.seven_zip_search_paths();
        assert_eq!(search[0], data.join("7-Zip-Zstandard").join("7z.exe"));
        let lowered: Vec<String> = search.iter().map(|p| p.to_string_lossy().to_lowercase()).collect();
        let mut unique = lowered.clone();
        unique.dedup();
        assert_eq!(lowered.len(), unique.len());
        assert!(lowered.iter().any(|p| p.ends_with("program files\\7-zip\\7z.exe")));
    }

    #[test]
    fn ad_samples_dir_prefers_new_name_then_legacy() {
        let root = tempfile::tempdir().unwrap();
        let data = root.path().join("data");
        fs::create_dir_all(data.join("AD-simple")).unwrap();
        let paths = AppPaths::with_data_root(root.path(), &data);
        assert_eq!(paths.ad_samples_dir(), data.join("AD-simple"));
        fs::create_dir_all(data.join("AD-Samples")).unwrap();
        assert_eq!(paths.ad_samples_dir(), data.join("AD-Samples"));
    }
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cd rust; cargo test -p plcpak-core --lib paths`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 3: 实现**

替换 `impl AppPaths` 里的 `todo!()`，并在文件末尾（`tests` 模块之前）加私有函数：

```rust
impl AppPaths {
    pub fn new(app_root: &Path, probe_ancestors: bool) -> Self {
        let app_root = full(app_root);
        let package_root = resolve_package_root(&app_root);
        let mut considered = Vec::new();
        let data_root = resolve_data_root(&app_root, &package_root, probe_ancestors, &mut considered);
        Self {
            logs_root: resolve_directory(&package_root, "logs"),
            scripts_root: resolve_directory(&package_root, "scripts"),
            app_root,
            package_root,
            data_root,
            considered,
        }
    }

    pub fn with_data_root(app_root: &Path, data_root: &Path) -> Self {
        let app_root = full(app_root);
        let package_root = resolve_package_root(&app_root);
        let data_root = full(data_root);
        let _ = fs::create_dir_all(&data_root);
        Self {
            logs_root: resolve_directory(&package_root, "logs"),
            scripts_root: resolve_directory(&package_root, "scripts"),
            considered: vec![data_root.clone()],
            app_root,
            package_root,
            data_root,
        }
    }

    pub fn for_tool_executable() -> Self {
        let exe_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| PathBuf::from("."));
        match std::env::var_os("PLCPAK_DATA_DIR") {
            Some(dir) if !dir.is_empty() => Self::with_data_root(&exe_dir, Path::new(&dir)),
            _ => Self::new(&exe_dir, true),
        }
    }

    pub fn ad_samples_dir(&self) -> PathBuf {
        let current = self.data_root.join("AD-Samples");
        if current.is_dir() {
            return current;
        }
        let legacy = self.data_root.join("AD-simple");
        if legacy.is_dir() { legacy } else { current }
    }

    pub fn seven_zip_search_paths(&self) -> Vec<PathBuf> {
        let mut list = Vec::new();
        push_unique(&mut list, self.seven_zip_path());
        for root in &self.considered {
            push_unique(&mut list, root.join("7-Zip-Zstandard").join("7z.exe"));
        }
        push_unique(&mut list, PathBuf::from(r"C:\Program Files\7-Zip\7z.exe"));
        push_unique(&mut list, PathBuf::from(r"C:\Program Files (x86)\7-Zip\7z.exe"));
        if let Some(pf) = std::env::var_os("ProgramFiles") {
            push_unique(&mut list, PathBuf::from(pf).join("7-Zip").join("7z.exe"));
        }
        list
    }
}

fn full(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
}

fn push_unique(list: &mut Vec<PathBuf>, path: PathBuf) {
    let path = full(&path);
    if !list.iter().any(|p| same(p, &path)) {
        list.push(path);
    }
}

fn resolve_package_root(app_root: &Path) -> PathBuf {
    let is_app = app_root
        .file_name()
        .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case("app"));
    if is_app { full(&app_root.join("..")) } else { app_root.to_path_buf() }
}

fn resolve_directory(package_root: &Path, name: &str) -> PathBuf {
    for candidate in [package_root.join(name), package_root.join("..").join(name)] {
        let candidate = full(&candidate);
        if candidate.is_dir() {
            return candidate;
        }
    }
    full(&package_root.join(name))
}

fn data_root_candidates(app_root: &Path, package_root: &Path, probe_ancestors: bool) -> Vec<PathBuf> {
    let mut list = vec![
        package_root.join("..").join("data"),
        package_root.join("data"),
        package_root.join("..").join("PLCPak.WinUI").join("data"),
        app_root.join("..").join("..").join("data"),
        app_root.join("..").join("..").join("PLCPak.WinUI").join("data"),
        app_root.join("data"),
        app_root.join("..").join("data"),
        app_root.to_path_buf(),
    ];
    if probe_ancestors {
        let mut current = Some(app_root.to_path_buf());
        for _ in 0..16 {
            let Some(dir) = current else { break };
            // 到盘符根就停，不把 F:\dev 当成数据根。
            let Some(parent) = dir.parent().map(Path::to_path_buf) else { break };
            list.push(dir.join("dev"));
            list.push(dir.join("data"));
            current = Some(parent);
        }
    }
    list
}

fn has_layout(path: &Path) -> bool {
    path.is_dir()
        && (path.join("compress-config.json").is_file()
            || path.join("AD-Samples").is_dir()
            || path.join("7-Zip-Zstandard").is_dir())
}

fn has_strong_layout(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }
    if path.join("compress-config.json").is_file()
        || path.join("7-Zip-Zstandard").join("7z.exe").is_file()
    {
        return true;
    }
    fs::read_dir(path.join("AD-Samples"))
        .map(|mut entries| entries.any(|e| e.is_ok_and(|e| e.path().is_file())))
        .unwrap_or(false)
}

fn resolve_data_root(
    app_root: &Path,
    package_root: &Path,
    probe_ancestors: bool,
    considered: &mut Vec<PathBuf>,
) -> PathBuf {
    let mut weak = None;
    for candidate in data_root_candidates(app_root, package_root, probe_ancestors) {
        let candidate = full(&candidate);
        if !considered.iter().any(|p| same(p, &candidate)) {
            considered.push(candidate.clone());
        }
        if !probe_ancestors {
            if has_layout(&candidate) {
                return candidate;
            }
            continue;
        }
        // 构建输出里常有一个空的 AD-Samples，只是占位，不能挡住仓库里的 dev/。
        if has_strong_layout(&candidate) {
            return candidate;
        }
        if weak.is_none() && has_layout(&candidate) {
            weak = Some(candidate);
        }
    }
    if let Some(weak) = weak {
        return weak;
    }
    let preferred = full(&package_root.join("data"));
    let _ = fs::create_dir_all(&preferred);
    if !considered.iter().any(|p| same(p, &preferred)) {
        considered.push(preferred.clone());
    }
    preferred
}
```

- [ ] **Step 4: 运行测试确认通过**

Run: `cd rust; cargo test -p plcpak-core --lib paths`
Expected: PASS，6 个测试。

- [ ] **Step 5: 提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cd ..
git add rust/crates/plcpak-core/src/lib.rs rust/crates/plcpak-core/src/paths.rs
git commit -m "feat(rust): AppPaths 数据根与 7z 搜索路径"
```

---

### Task 4: SQLite 存储（文件哈希缓存、清理日志）

**Files:**
- Create: `rust/crates/plcpak-core/src/store.rs`
- Modify: `rust/crates/plcpak-core/src/lib.rs`

**Interfaces:**
- Produces:
  - `store::Store`（`Send`），`Store::open(path: &Path) -> rusqlite::Result<Store>`，`Store::open_in_memory() -> rusqlite::Result<Store>`
  - `Store::cached_hashes(&self, keys: &[(String, u64, i64)]) -> HashMap<String, String>`：键是 `fsutil::cache_key`，只返回大小和 mtime 都一致的条目
  - `Store::put_hashes(&mut self, rows: &[(String, u64, i64, String)]) -> rusqlite::Result<()>`
  - `Store::log_cleanup(&self, target: &str, removed: &[String]) -> rusqlite::Result<()>`
  - `Store::recent_cleanups(&self, limit: usize) -> rusqlite::Result<Vec<CleanupLogEntry>>`
  - `store::CleanupLogEntry { time: String, target: String, removed: Vec<String>, count: usize }`

- [ ] **Step 1: 写失败的测试**

`lib.rs` 加 `pub mod store;`。

`rust/crates/plcpak-core/src/store.rs`：

```rust
use std::collections::HashMap;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS file_hash (
    path TEXT PRIMARY KEY,
    size INTEGER NOT NULL,
    mtime_ns INTEGER NOT NULL,
    sha256 TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS cleanup_log (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    time TEXT NOT NULL,
    target TEXT NOT NULL,
    removed_json TEXT NOT NULL,
    count INTEGER NOT NULL
);
PRAGMA user_version = 1;
";

#[derive(Debug, Clone, PartialEq)]
pub struct CleanupLogEntry {
    pub time: String,
    pub target: String,
    pub removed: Vec<String>,
    pub count: usize,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        todo!()
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        todo!()
    }

    pub fn cached_hashes(&self, keys: &[(String, u64, i64)]) -> HashMap<String, String> {
        todo!()
    }

    pub fn put_hashes(&mut self, rows: &[(String, u64, i64, String)]) -> rusqlite::Result<()> {
        todo!()
    }

    pub fn log_cleanup(&self, target: &str, removed: &[String]) -> rusqlite::Result<()> {
        todo!()
    }

    pub fn recent_cleanups(&self, limit: usize) -> rusqlite::Result<Vec<CleanupLogEntry>> {
        todo!()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hash_cache_requires_same_size_and_mtime() {
        let mut store = Store::open_in_memory().unwrap();
        store.put_hashes(&[("c:\\a.txt".into(), 10, 100, "aa".into())]).unwrap();
        let hit = store.cached_hashes(&[("c:\\a.txt".into(), 10, 100)]);
        assert_eq!(hit.get("c:\\a.txt").map(String::as_str), Some("aa"));
        assert!(store.cached_hashes(&[("c:\\a.txt".into(), 11, 100)]).is_empty());
        assert!(store.cached_hashes(&[("c:\\a.txt".into(), 10, 101)]).is_empty());
        assert!(store.cached_hashes(&[("c:\\b.txt".into(), 10, 100)]).is_empty());
    }

    #[test]
    fn put_hashes_overwrites_existing_row() {
        let mut store = Store::open_in_memory().unwrap();
        store.put_hashes(&[("k".into(), 1, 1, "old".into())]).unwrap();
        store.put_hashes(&[("k".into(), 2, 2, "new".into())]).unwrap();
        let hit = store.cached_hashes(&[("k".into(), 2, 2)]);
        assert_eq!(hit.get("k").map(String::as_str), Some("new"));
    }

    #[test]
    fn cleanup_log_returns_newest_first() {
        let store = Store::open_in_memory().unwrap();
        store.log_cleanup("D:\\a", &["x.txt".into()]).unwrap();
        store.log_cleanup("D:\\b", &["y.txt".into(), "z.txt".into()]).unwrap();
        let entries = store.recent_cleanups(10).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].target, "D:\\b");
        assert_eq!(entries[0].count, 2);
        assert_eq!(entries[0].removed, vec!["y.txt".to_string(), "z.txt".to_string()]);
        assert_eq!(entries[0].time.len(), "2026-12-22 10:00:00".len());
    }

    #[test]
    fn open_creates_file_and_parent_dir() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data").join("plcpak.db");
        let mut store = Store::open(&path).unwrap();
        store.put_hashes(&[("k".into(), 1, 1, "h".into())]).unwrap();
        drop(store);
        let store = Store::open(&path).unwrap();
        assert_eq!(store.cached_hashes(&[("k".into(), 1, 1)]).len(), 1);
    }
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cd rust; cargo test -p plcpak-core --lib store`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 3: 实现**

```rust
impl Store {
    pub fn open(path: &Path) -> rusqlite::Result<Self> {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let conn = Connection::open(path)?;
        conn.query_row("PRAGMA journal_mode=WAL", [], |_| Ok(()))?;
        conn.execute_batch("PRAGMA synchronous=NORMAL;")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn open_in_memory() -> rusqlite::Result<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self { conn })
    }

    pub fn cached_hashes(&self, keys: &[(String, u64, i64)]) -> HashMap<String, String> {
        let mut found = HashMap::new();
        let Ok(mut stmt) =
            self.conn.prepare_cached("SELECT size, mtime_ns, sha256 FROM file_hash WHERE path = ?1")
        else {
            return found;
        };
        for (path, size, mtime) in keys {
            let row = stmt
                .query_row(params![path], |r| {
                    Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?))
                })
                .optional();
            if let Ok(Some((s, m, hash))) = row {
                if s as u64 == *size && m == *mtime {
                    found.insert(path.clone(), hash);
                }
            }
        }
        found
    }

    pub fn put_hashes(&mut self, rows: &[(String, u64, i64, String)]) -> rusqlite::Result<()> {
        if rows.is_empty() {
            return Ok(());
        }
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare_cached(
                "INSERT INTO file_hash (path, size, mtime_ns, sha256) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(path) DO UPDATE SET size = excluded.size,
                     mtime_ns = excluded.mtime_ns, sha256 = excluded.sha256",
            )?;
            for (path, size, mtime, hash) in rows {
                stmt.execute(params![path, *size as i64, mtime, hash])?;
            }
        }
        tx.commit()
    }

    pub fn log_cleanup(&self, target: &str, removed: &[String]) -> rusqlite::Result<()> {
        let time = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        let json = serde_json::to_string(removed).unwrap_or_else(|_| "[]".into());
        self.conn.execute(
            "INSERT INTO cleanup_log (time, target, removed_json, count) VALUES (?1, ?2, ?3, ?4)",
            params![time, target, json, removed.len() as i64],
        )?;
        Ok(())
    }

    pub fn recent_cleanups(&self, limit: usize) -> rusqlite::Result<Vec<CleanupLogEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT time, target, removed_json, count FROM cleanup_log ORDER BY id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit as i64], |r| {
            let json: String = r.get(2)?;
            Ok(CleanupLogEntry {
                time: r.get(0)?,
                target: r.get(1)?,
                removed: serde_json::from_str(&json).unwrap_or_default(),
                count: r.get::<_, i64>(3)? as usize,
            })
        })?;
        rows.collect()
    }
}
```

- [ ] **Step 4: 运行测试确认通过**

Run: `cd rust; cargo test -p plcpak-core --lib store`
Expected: PASS，4 个测试。

- [ ] **Step 5: 提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cd ..
git add rust/crates/plcpak-core/src/lib.rs rust/crates/plcpak-core/src/store.rs
git commit -m "feat(rust): SQLite 文件哈希缓存与清理日志"
```

---

### Task 5: 广告样本与清单（bug 2 的样本侧）

规则：
- 样本根目录下的文件按名字（小写）记录大小和 SHA-256；跳过 `README.txt`、`示例说明.txt`、`ad-manifest.json`、`.keep`、`.DS_Store` 和扩展名 `.ps1/.bat/.cmd/.vbs`。
- 本地样本文件的**直接上级目录**名（不是样本根本身）计入广告目录名；**不再**把样本根下所有子目录名都算进去。
- 清单 `ad-manifest.json`（camelCase，可能带 BOM）里的 `folders` 计入目录名，`files` 计入名字、大小（`size` 缺失或为 0 时记为「大小未知」）和哈希。
- 目录名黑名单（不区分大小写）：`pc`、`安卓`、`android`、`ad-samples`、`ad-simple`、`data`、`www`、`img`、`images`、`common`、`bin`、`lib`、`assets`、`resources`。
- 名字和目录名都为空时返回 `None`。
- 样本文件哈希走 `Store` 缓存。

**Files:**
- Create: `rust/crates/plcpak-core/src/samples.rs`
- Modify: `rust/crates/plcpak-core/src/lib.rs`

**Interfaces:**
- Consumes: `fsutil::{sha256_file, mtime_ns, cache_key}`，`store::Store`
- Produces:
  - `samples::AdSamples { names: HashMap<String, NameInfo>, hashes: HashSet<String>, folder_names: HashSet<String> }`
  - `samples::NameInfo { sizes: HashSet<u64>, any_size: bool }`，`NameInfo::size_matches(&self, size: u64) -> bool`
  - `AdSamples::load(root: &Path, store: Option<&mut Store>) -> Option<AdSamples>`
  - `samples::FOLDER_NAME_DENYLIST: &[&str]`，`samples::is_denied_folder(name_lower: &str) -> bool`

- [ ] **Step 1: 写失败的测试**

`lib.rs` 加 `pub mod samples;`。

`rust/crates/plcpak-core/src/samples.rs`：

```rust
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use rayon::prelude::*;
use serde::Deserialize;

use crate::fsutil::{cache_key, mtime_ns, sha256_file};
use crate::store::Store;

pub const FOLDER_NAME_DENYLIST: &[&str] = &[
    "pc", "安卓", "android", "ad-samples", "ad-simple", "data", "www", "img", "images", "common",
    "bin", "lib", "assets", "resources",
];

const SKIP_NAMES: &[&str] = &["readme.txt", "示例说明.txt", "ad-manifest.json", ".keep", ".ds_store"];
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
    todo!()
}

impl AdSamples {
    pub fn load(root: &Path, store: Option<&mut Store>) -> Option<AdSamples> {
        todo!()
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
        assert_eq!(samples.folder_names, HashSet::from(["上老王论坛当老王".to_string()]));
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
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cd rust; cargo test -p plcpak-core --lib samples`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 3: 实现**

```rust
fn should_skip(name_lower: &str) -> bool {
    SKIP_NAMES.contains(&name_lower)
        || Path::new(name_lower)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| SKIP_EXTENSIONS.contains(&e))
}

impl AdSamples {
    pub fn load(root: &Path, mut store: Option<&mut Store>) -> Option<AdSamples> {
        if !root.is_dir() {
            return None;
        }
        let mut samples = AdSamples::default();
        let mut files: Vec<(PathBuf, u64, i64)> = Vec::new();

        for entry in walkdir::WalkDir::new(root).follow_links(false).into_iter().filter_map(Result::ok) {
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if should_skip(&name) {
                continue;
            }
            let Ok(meta) = entry.metadata() else { continue };
            samples.names.entry(name).or_default().sizes.insert(meta.len());
            if let Some(parent) = entry.path().parent().filter(|p| *p != root) {
                if let Some(parent_name) = parent.file_name() {
                    let parent_name = parent_name.to_string_lossy().to_lowercase();
                    if !is_denied_folder(&parent_name) {
                        samples.folder_names.insert(parent_name);
                    }
                }
            }
            files.push((entry.path().to_path_buf(), meta.len(), mtime_ns(&meta)));
        }

        let keys: Vec<(String, u64, i64)> =
            files.iter().map(|(p, size, mtime)| (cache_key(p), *size, *mtime)).collect();
        let cached = store.as_deref().map(|s| s.cached_hashes(&keys)).unwrap_or_default();
        let computed: Vec<Option<String>> = files
            .par_iter()
            .enumerate()
            .map(|(i, (path, _, _))| cached.get(&keys[i].0).cloned().or_else(|| sha256_file(path).ok()))
            .collect();
        let mut rows = Vec::new();
        for (i, hash) in computed.into_iter().enumerate() {
            let Some(hash) = hash else { continue };
            if !cached.contains_key(&keys[i].0) {
                rows.push((keys[i].0.clone(), keys[i].1, keys[i].2, hash.clone()));
            }
            samples.hashes.insert(hash);
        }
        if let Some(store) = store.as_deref_mut() {
            let _ = store.put_hashes(&rows);
        }

        if let Ok(text) = fs::read_to_string(root.join("ad-manifest.json")) {
            if let Ok(manifest) = serde_json::from_str::<Manifest>(text.trim_start_matches('\u{feff}')) {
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
        }

        if samples.names.is_empty() && samples.folder_names.is_empty() { None } else { Some(samples) }
    }
}
```

- [ ] **Step 4: 运行测试确认通过**

Run: `cd rust; cargo test -p plcpak-core --lib samples`
Expected: PASS，4 个测试。

- [ ] **Step 5: 用真实清单冒烟**

Run（仓库根目录）：

```powershell
cd rust; cargo test -p plcpak-core --lib samples; cd ..
Get-Content dev\AD-Samples\ad-manifest.json -Raw | Select-String '"pc"'
```

Expected：第二条命令能找到 `"pc"`，说明真实清单里确有通用名，黑名单是必要的。

- [ ] **Step 6: 提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cd ..
git add rust/crates/plcpak-core/src/lib.rs rust/crates/plcpak-core/src/samples.rs
git commit -m "feat(rust): 广告样本与清单加载，通用目录名不再算广告"
```

---

### Task 6: 扫描（bug 1、2、5、6）

分类规则：
1. 名字（小写）不在样本名里：不是广告。
2. 名字命中但大小不在已知大小里（且不是「大小未知」）：不是广告，不读内容。
3. 大小超过 `HashMaxFileMB`（`<= 0` 表示不限）：「仅名字匹配」。
4. 否则算 SHA-256（先查缓存），在样本哈希里：「哈希匹配」；不在：不是广告。
5. `HashSkipExtensions` 不再影响判定（字段保留只为兼容旧配置）。
6. 目录：名字在广告目录名里且未被白名单排除时，统计目录内（递归）文件数 `total` 与哈希匹配数 `hits`；`total > 0 && hits * 2 >= total` 判为「哈希匹配」目录，整目录删除并从列表里去掉其中的文件项；否则判为「仅名字匹配」目录，其中的哈希匹配文件仍单独列出。已被「哈希匹配」目录包含的子目录不再单独判断。
7. 白名单：模式统一成小写、`/` 分隔；不含 `*`/`?` 时整串相等才算，含通配符时 `*` 匹配任意串（可跨 `/`）、`?` 匹配一个字符。
8. `AdScanTimeoutSec > 0` 时到期停止遍历，`incomplete = true`，已遍历部分照常分类。
9. 跳过符号链接和目录联接，不进入。
10. `UseScanCache` 为真且传入 `Store` 时，目标文件哈希读写缓存。

**Files:**
- Create: `rust/crates/plcpak-core/src/scan.rs`, `rust/crates/plcpak-core/tests/common/mod.rs`, `rust/crates/plcpak-core/tests/scan_tests.rs`
- Modify: `rust/crates/plcpak-core/src/lib.rs`

**Interfaces:**
- Consumes: `AdSamples`、`NameInfo::size_matches`、`CompressConfig`、`Store::{cached_hashes, put_hashes}`、`fsutil::{sha256_file, mtime_ns, cache_key}`、`CancelToken`、`Cancelled`
- Produces:
  - `scan::MatchKind { Hash, NameOnly }`
  - `scan::ScanItem { rel: String, path: PathBuf, is_dir: bool, kind: MatchKind }`
  - `scan::ScanReport { scanned: usize, items: Vec<ScanItem>, errors: Vec<String>, incomplete: bool }`，`count(&self, MatchKind) -> usize`，`selected(&self, include_name_only: bool) -> Vec<&ScanItem>`
  - `scan::scan(target: &Path, samples: Option<&AdSamples>, config: &CompressConfig, store: Option<&mut Store>, cancel: &CancelToken) -> Result<ScanReport, Cancelled>`
  - `scan::scan_with_deadline(...同上..., deadline: Option<Instant>) -> Result<ScanReport, Cancelled>`
  - `scan::wildcard_match(pattern: &str, text: &str) -> bool`，`scan::is_whitelisted(rel_lower: &str, patterns: &[String]) -> bool`
  - 测试夹具 `tests/common/mod.rs`：`write(path, bytes)`、`random_bytes(len, seed) -> Vec<u8>`、`Fixture`（见下）

- [ ] **Step 1: 写测试夹具**

`rust/crates/plcpak-core/tests/common/mod.rs`：

```rust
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
        write(&samples.join("老王论坛下载").join("说明.txt"), AD_FOLDER_TXT);
        write(
            &samples.join("ad-manifest.json"),
            "{\"folders\":[\"pc\",\"安卓\"],\"files\":[]}".as_bytes(),
        );
        let game = dir.path().join("game");
        fs::create_dir_all(&game).unwrap();
        let config = CompressConfig { use_recycle_bin: false, ..CompressConfig::default() };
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
```

- [ ] **Step 2: 写失败的测试**

`lib.rs` 加 `pub mod scan;`。

`rust/crates/plcpak-core/src/scan.rs`（先放签名）：

```rust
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

pub fn scan_with_deadline(
    target: &Path,
    samples: Option<&AdSamples>,
    config: &CompressConfig,
    store: Option<&mut Store>,
    cancel: &CancelToken,
    deadline: Option<Instant>,
) -> Result<ScanReport, Cancelled> {
    todo!()
}

pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    todo!()
}

pub fn is_whitelisted(rel_lower: &str, patterns: &[String]) -> bool {
    todo!()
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
```

`rust/crates/plcpak-core/tests/scan_tests.rs`：

```rust
mod common;

use std::fs;
use std::time::Instant;

use common::*;
use plcpak_core::cancel::{CancelToken, Cancelled};
use plcpak_core::scan::{MatchKind, scan, scan_with_deadline};
use plcpak_core::store::Store;

fn rels(report: &plcpak_core::scan::ScanReport, kind: MatchKind) -> Vec<String> {
    let mut v: Vec<String> =
        report.items.iter().filter(|i| i.kind == kind).map(|i| i.rel.clone()).collect();
    v.sort();
    v
}

#[test]
fn bug1_same_name_different_content_png_is_kept() {
    let fx = Fixture::new();
    write(&fx.game.join("img").join("1.png"), b"GAME-PNG-REAL");
    write(&fx.game.join("ui").join("1.png"), b"PNG-AE");
    write(&fx.game.join("ads").join("1.png"), AD_PNG);
    let report = scan(&fx.game, Some(&fx.samples()), &fx.config(), None, &CancelToken::new()).unwrap();
    assert_eq!(rels(&report, MatchKind::Hash), vec!["ads/1.png".to_string()]);
    assert!(rels(&report, MatchKind::NameOnly).is_empty());
    assert_eq!(report.scanned, 3);
}

#[test]
fn oversize_candidate_is_name_only() {
    let fx = Fixture::new();
    let big = random_bytes(1_200_000, 7);
    write(&fx.data.join("AD-Samples").join("big.bin"), &big);
    let mut other = random_bytes(1_200_000, 8);
    other[0] ^= 0xFF;
    write(&fx.game.join("big.bin"), &other);
    let mut config = fx.config();
    config.hash_max_file_mb = 1;
    let report = scan(&fx.game, Some(&fx.samples()), &config, None, &CancelToken::new()).unwrap();
    assert_eq!(rels(&report, MatchKind::NameOnly), vec!["big.bin".to_string()]);
}

#[test]
fn bug2_generic_folder_names_are_never_matched() {
    let fx = Fixture::new();
    write(&fx.game.join("pc").join("Game.exe"), b"binary");
    write(&fx.game.join("安卓").join("game.apk"), b"apk");
    let report = scan(&fx.game, Some(&fx.samples()), &fx.config(), None, &CancelToken::new()).unwrap();
    assert!(report.items.is_empty(), "{:?}", report.items);
}

#[test]
fn bug2_folder_of_ad_samples_is_hash_match_and_absorbs_files() {
    let fx = Fixture::new();
    write(&fx.game.join("老王论坛下载").join("说明.txt"), AD_FOLDER_TXT);
    let report = scan(&fx.game, Some(&fx.samples()), &fx.config(), None, &CancelToken::new()).unwrap();
    assert_eq!(report.items.len(), 1);
    assert!(report.items[0].is_dir);
    assert_eq!(report.items[0].kind, MatchKind::Hash);
    assert_eq!(report.items[0].rel, "老王论坛下载");
}

#[test]
fn bug2_folder_with_mostly_game_files_is_name_only() {
    let fx = Fixture::new();
    let folder = fx.game.join("老王论坛下载");
    write(&folder.join("说明.txt"), AD_FOLDER_TXT);
    write(&folder.join("a.dat"), b"game a");
    write(&folder.join("b.dat"), b"game b");
    write(&folder.join("c.dat"), b"game c");
    let report = scan(&fx.game, Some(&fx.samples()), &fx.config(), None, &CancelToken::new()).unwrap();
    assert_eq!(rels(&report, MatchKind::NameOnly), vec!["老王论坛下载".to_string()]);
    assert_eq!(rels(&report, MatchKind::Hash), vec!["老王论坛下载/说明.txt".to_string()]);
}

#[test]
fn whitelist_skips_matches() {
    let fx = Fixture::new();
    write(&fx.game.join("keep").join("广告.txt"), AD_TXT);
    write(&fx.game.join("drop").join("广告.txt"), AD_TXT);
    let mut config = fx.config();
    config.whitelist = vec!["KEEP\\*".to_string()];
    let report = scan(&fx.game, Some(&fx.samples()), &config, None, &CancelToken::new()).unwrap();
    assert_eq!(rels(&report, MatchKind::Hash), vec!["drop/广告.txt".to_string()]);
}

#[test]
fn bug5_cache_sees_new_ad_in_deep_subfolder() {
    let fx = Fixture::new();
    write(&fx.game.join("deep").join("a").join("readme.md"), b"game");
    let mut store = Store::open_in_memory().unwrap();
    let samples = fx.samples();
    let config = fx.config();
    let first = scan(&fx.game, Some(&samples), &config, Some(&mut store), &CancelToken::new()).unwrap();
    assert!(first.items.is_empty());
    write(&fx.game.join("deep").join("a").join("广告.txt"), AD_TXT);
    let second = scan(&fx.game, Some(&samples), &config, Some(&mut store), &CancelToken::new()).unwrap();
    assert_eq!(rels(&second, MatchKind::Hash), vec!["deep/a/广告.txt".to_string()]);
}

#[test]
fn cached_hash_is_reused_and_invalidated_on_change() {
    let fx = Fixture::new();
    let file = fx.game.join("广告.txt");
    write(&file, AD_TXT);
    let mut store = Store::open_in_memory().unwrap();
    let samples = fx.samples();
    let config = fx.config();
    scan(&fx.game, Some(&samples), &config, Some(&mut store), &CancelToken::new()).unwrap();
    let meta = fs::metadata(&file).unwrap();
    let key = (plcpak_core::fsutil::cache_key(&file), meta.len(), plcpak_core::fsutil::mtime_ns(&meta));
    assert_eq!(store.cached_hashes(&[key]).len(), 1);
    // NTFS 的修改时间按系统时钟刻度更新，同一刻度内重写会得到相同 mtime。
    std::thread::sleep(std::time::Duration::from_millis(50));
    write(&file, b"AD-2");
    let report = scan(&fx.game, Some(&samples), &config, Some(&mut store), &CancelToken::new()).unwrap();
    assert!(report.items.is_empty());
}

#[test]
fn bug6_deadline_marks_report_incomplete() {
    let fx = Fixture::new();
    for i in 0..3000 {
        write(&fx.game.join(format!("d{}", i % 30)).join(format!("f{i}.dat")), b"x");
    }
    let report = scan_with_deadline(
        &fx.game,
        Some(&fx.samples()),
        &fx.config(),
        None,
        &CancelToken::new(),
        Some(Instant::now()),
    )
    .unwrap();
    assert!(report.incomplete);
}

#[test]
fn cancelled_token_stops_scan() {
    let fx = Fixture::new();
    write(&fx.game.join("a.txt"), b"x");
    let cancel = CancelToken::new();
    cancel.cancel();
    let result = scan(&fx.game, Some(&fx.samples()), &fx.config(), None, &cancel);
    assert_eq!(result.unwrap_err(), Cancelled);
}

#[test]
fn no_samples_means_no_items_but_counts_files() {
    let fx = Fixture::new();
    write(&fx.game.join("a.txt"), b"x");
    let report = scan(&fx.game, None, &fx.config(), None, &CancelToken::new()).unwrap();
    assert_eq!(report.scanned, 1);
    assert!(report.items.is_empty());
}
```

- [ ] **Step 3: 运行测试确认失败**

Run: `cd rust; cargo test -p plcpak-core --test scan_tests; cargo test -p plcpak-core --lib scan`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 4: 实现**

替换 `scan.rs` 中三个 `todo!()`，并加私有类型与函数：

```rust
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
    mut store: Option<&mut Store>,
    cancel: &CancelToken,
    deadline: Option<Instant>,
) -> Result<ScanReport, Cancelled> {
    let mut report = ScanReport::default();
    let (files, dirs) = walk(target, cancel, deadline, &mut report)?;
    report.scanned = files.len();
    let Some(samples) = samples else { return Ok(report) };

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
        let Some(info) = samples.names.get(&file.name_lower) else { continue };
        if is_whitelisted(&file.rel_lower, &whitelist) {
            continue;
        }
        let meta = match std::fs::metadata(&file.path) {
            Ok(meta) => meta,
            Err(e) => {
                report.errors.push(format!("无法读取: {} - {e}", file.path.display()));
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
        to_hash.push(Candidate { entry: file, size, mtime_ns: mtime_ns(&meta) });
    }

    let use_cache = config.use_scan_cache && store.is_some();
    let keys: Vec<(String, u64, i64)> =
        to_hash.iter().map(|c| (cache_key(&c.entry.path), c.size, c.mtime_ns)).collect();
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
                cached.get(&keys[i].0).cloned().or_else(|| sha256_file(&c.entry.path).ok())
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
            report.errors.push(format!("无法读取: {}", candidate.entry.path.display()));
            continue;
        };
        if use_cache && !cached.contains_key(&keys[i].0) {
            new_rows.push((keys[i].0.clone(), candidate.size, candidate.mtime_ns, hash.clone()));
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
    if let (Some(store), true) = (store.as_deref_mut(), use_cache) {
        if let Err(e) = store.put_hashes(&new_rows) {
            report.errors.push(format!("写入扫描缓存失败: {e}"));
        }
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
        if folders.iter().any(|f| f.kind == MatchKind::Hash && is_under(&dir.rel, &f.rel)) {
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
        let kind = if total > 0 && hits * 2 >= total { MatchKind::Hash } else { MatchKind::NameOnly };
        folders.push(ScanItem { rel: dir.rel.clone(), path: dir.path.clone(), is_dir: true, kind });
    }
    items.retain(|item| {
        !folders.iter().any(|f| f.kind == MatchKind::Hash && is_under(&item.rel, &f.rel))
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
    let walker = jwalk::WalkDir::new(target).follow_links(false).skip_hidden(false).sort(false);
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
        let Ok(rel) = path.strip_prefix(target) else { continue };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let rel_lower = rel.to_lowercase();
        let name_lower = entry.file_name().to_string_lossy().to_lowercase();
        if file_type.is_dir() {
            dirs.push(DirEntry { path, rel, rel_lower, name_lower });
        } else if file_type.is_file() {
            files.push(FileEntry { path, rel, rel_lower, name_lower });
        }
    }
    Ok((files, dirs))
}

fn is_under(child: &str, parent: &str) -> bool {
    child.len() > parent.len() && child.starts_with(parent) && child.as_bytes()[parent.len()] == b'/'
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
```

`map_err(|_| Cancelled)` 只在线程池创建失败时触发；若 Clippy 报类型推断问题，把 `pool` 构建改为 `.expect("创建哈希线程池失败")`。

- [ ] **Step 5: 运行测试确认通过**

Run: `cd rust; cargo test -p plcpak-core`
Expected: PASS（scan_tests 11 个，lib 内 scan 2 个，其余前序测试照常通过）。

- [ ] **Step 6: 提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cd ..
git add rust/crates/plcpak-core/src/lib.rs rust/crates/plcpak-core/src/scan.rs rust/crates/plcpak-core/tests/common/mod.rs rust/crates/plcpak-core/tests/scan_tests.rs
git commit -m "feat(rust): 并行广告扫描，只按名字匹配不再删除，逐文件哈希缓存"
```

---

### Task 7: 清理（bug 9）

**Files:**
- Create: `rust/crates/plcpak-core/src/cleanup.rs`, `rust/crates/plcpak-core/tests/cleanup_tests.rs`
- Modify: `rust/crates/plcpak-core/src/lib.rs`

**Interfaces:**
- Consumes: `ScanItem`
- Produces:
  - `cleanup::CleanupOutcome { removed: Vec<String>, errors: Vec<String> }`
  - `cleanup::remove(target: &Path, items: &[&ScanItem], use_recycle_bin: bool) -> CleanupOutcome`；`removed` 每项形如 `广告.txt (deleted)` 或 `[文件夹] 老王论坛下载 (recycled)`
  - `cleanup::remove_path(path: &Path, is_dir: bool, use_recycle_bin: bool) -> io::Result<&'static str>`

- [ ] **Step 1: 写失败的测试**

`lib.rs` 加 `pub mod cleanup;`。

`rust/crates/plcpak-core/src/cleanup.rs`：

```rust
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
    todo!()
}

pub fn remove_path(path: &Path, is_dir: bool, use_recycle_bin: bool) -> io::Result<&'static str> {
    todo!()
}
```

`rust/crates/plcpak-core/tests/cleanup_tests.rs`：

```rust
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
    write(&fx.game.join("老王论坛下载").join("说明.txt"), AD_FOLDER_TXT);
    write(&fx.game.join("main.exe"), b"game");
    fs::create_dir_all(fx.game.join("save")).unwrap();
    let report = scan(&fx.game, Some(&fx.samples()), &fx.config(), None, &CancelToken::new()).unwrap();
    let selected = report.selected(false);
    let outcome = remove(&fx.game, &selected, false);

    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert_eq!(outcome.removed.len(), 2);
    assert!(outcome.removed.contains(&"ads/广告.txt (deleted)".to_string()));
    assert!(outcome.removed.contains(&"[文件夹] 老王论坛下载 (deleted)".to_string()));
    assert!(!fx.game.join("ads").exists(), "emptied parent should be removed");
    assert!(!fx.game.join("老王论坛下载").exists());
    assert!(fx.game.join("save").is_dir(), "pre-existing empty dir must stay");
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
    let report = scan(&fx.game, Some(&fx.samples()), &fx.config(), None, &CancelToken::new()).unwrap();

    let outcome = remove(&fx.game, &report.selected(false), false);
    assert_eq!(outcome.removed, vec!["老王论坛下载/说明.txt (deleted)".to_string()]);
    assert!(folder.join("a.dat").is_file());

    let report = scan(&fx.game, Some(&fx.samples()), &fx.config(), None, &CancelToken::new()).unwrap();
    let outcome = remove(&fx.game, &report.selected(true), false);
    assert_eq!(outcome.removed, vec!["[文件夹] 老王论坛下载 (deleted)".to_string()]);
    assert!(!folder.exists());
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cd rust; cargo test -p plcpak-core --test cleanup_tests`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 3: 实现**

```rust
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
                outcome.removed.push(format!("{prefix}{} ({mode})", item.rel));
                if let Some(parent) = item.path.parent() {
                    parents.push(parent.to_path_buf());
                }
            }
            Err(e) => outcome.errors.push(format!("无法删除: {} - {e}", item.path.display())),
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
            let Some(parent) = current.parent() else { break };
            current = parent.to_path_buf();
        }
    }
}
```

`fs::remove_dir` 只删空目录，非空时报错即停止上溯。

- [ ] **Step 4: 运行测试确认通过**

Run: `cd rust; cargo test -p plcpak-core --test cleanup_tests`
Expected: PASS，2 个测试。

- [ ] **Step 5: 提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cd ..
git add rust/crates/plcpak-core/src/lib.rs rust/crates/plcpak-core/src/cleanup.rs rust/crates/plcpak-core/tests/cleanup_tests.rs
git commit -m "feat(rust): 清理只回收本次删空的上级目录"
```

---

### Task 8: 7z 进程运行器（bug 3、4）

**Files:**
- Create: `rust/crates/plcpak-core/src/sevenzip.rs`, `rust/crates/plcpak-core/tests/sevenzip_tests.rs`
- Modify: `rust/crates/plcpak-core/src/lib.rs`

**Interfaces:**
- Consumes: `AppPaths::seven_zip_search_paths`、`Sink`、`ProgressMeter`、`CancelToken`、`Cancelled`
- Produces:
  - `sevenzip::find(paths: &AppPaths) -> Option<PathBuf>`
  - `sevenzip::RunResult { exit_code: i32, output: String }`
  - `sevenzip::RunError { Cancelled, Spawn(io::Error) }`
  - `sevenzip::run(exe: &Path, args: &[OsString], sink: &dyn Sink, meter: Option<&mut ProgressMeter>, cancel: &CancelToken) -> Result<RunResult, RunError>`
  - `sevenzip::test_integrity(exe: &Path, archive: &Path, cancel: &CancelToken) -> Result<bool, Cancelled>`
  - `sevenzip::parse_percent(segment: &str) -> Option<u8>`
  - `sevenzip::split_segments(bytes: &[u8], pending: &mut Vec<u8>) -> Vec<String>`
  - 测试辅助：`tests/common/mod.rs` 新增 `repo_seven_zip() -> Option<PathBuf>`

- [ ] **Step 1: 写失败的测试**

`lib.rs` 加 `pub mod sevenzip;`。

在 `tests/common/mod.rs` 末尾追加：

```rust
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
        Self { logs: Default::default(), percents: Default::default() }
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
```

`rust/crates/plcpak-core/src/sevenzip.rs`：

```rust
use std::ffi::OsString;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread;
use std::time::Duration;

use crate::cancel::{CancelToken, Cancelled};
use crate::events::{NullSink, ProgressMeter, Sink};
use crate::paths::AppPaths;

#[derive(Debug, Clone)]
pub struct RunResult {
    pub exit_code: i32,
    pub output: String,
}

#[derive(Debug)]
pub enum RunError {
    Cancelled,
    Spawn(io::Error),
}

pub fn find(paths: &AppPaths) -> Option<PathBuf> {
    paths.seven_zip_search_paths().into_iter().find(|p| p.is_file())
}

pub fn parse_percent(segment: &str) -> Option<u8> {
    todo!()
}

pub fn split_segments(bytes: &[u8], pending: &mut Vec<u8>) -> Vec<String> {
    todo!()
}

pub fn run(
    exe: &Path,
    args: &[OsString],
    sink: &dyn Sink,
    meter: Option<&mut ProgressMeter>,
    cancel: &CancelToken,
) -> Result<RunResult, RunError> {
    todo!()
}

pub fn test_integrity(exe: &Path, archive: &Path, cancel: &CancelToken) -> Result<bool, Cancelled> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_leading_percent_only() {
        assert_eq!(parse_percent(" 45% 12 + big.bin"), Some(45));
        assert_eq!(parse_percent("100%"), Some(100));
        assert_eq!(parse_percent("  7%"), Some(7));
        assert_eq!(parse_percent("Everything is Ok"), None);
        assert_eq!(parse_percent("file 50%.txt"), None);
        assert_eq!(parse_percent("250%"), None);
    }

    #[test]
    fn splits_on_cr_lf_and_backspace_across_chunks() {
        let mut pending = Vec::new();
        let first = split_segments(b"  3%\x08\x08\x08\x08 10", &mut pending);
        assert_eq!(first, vec!["  3%".to_string()]);
        let second = split_segments(b"%\rEverything is Ok\r\n", &mut pending);
        assert_eq!(second, vec![" 10%".to_string(), "Everything is Ok".to_string()]);
        assert!(pending.is_empty());
    }
}
```

`rust/crates/plcpak-core/tests/sevenzip_tests.rs`：

```rust
mod common;

use std::ffi::OsString;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use common::*;
use plcpak_core::cancel::CancelToken;
use plcpak_core::events::ProgressMeter;
use plcpak_core::sevenzip::{RunError, run, test_integrity};

fn args(list: &[&str], out: &Path, src: &Path) -> Vec<OsString> {
    let mut v: Vec<OsString> = list.iter().map(OsString::from).collect();
    v.push(out.into());
    v.push(src.into());
    v
}

#[test]
fn bug4_progress_is_reported_while_compressing() {
    let Some(exe) = repo_seven_zip() else {
        eprintln!("跳过：没有 dev/7-Zip-Zstandard/7z.exe");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    write(&src.join("a.bin"), &random_bytes(48 * 1024 * 1024, 1));
    let out = dir.path().join("a.7z");
    let sink = RecordingSink::new();
    let mut meter = ProgressMeter::new(48 * 1024 * 1024);
    let result = run(
        &exe,
        &args(&["a", "-t7z", "-m0=zstd", "-mx=19", "-mmt=1", "-bsp1", "-bb0", "-sccUTF-8"], &out, &src),
        &sink,
        Some(&mut meter),
        &CancelToken::new(),
    )
    .unwrap();
    assert_eq!(result.exit_code, 0, "{}", result.output);
    let percents = sink.percents.lock().unwrap().clone();
    let distinct: std::collections::BTreeSet<u8> = percents.iter().copied().collect();
    assert!(distinct.len() >= 2, "progress values: {percents:?}");
    assert!(test_integrity(&exe, &out, &CancelToken::new()).unwrap());
}

#[test]
fn bug3_cancel_kills_running_7z() {
    let Some(exe) = repo_seven_zip() else {
        eprintln!("跳过：没有 dev/7-Zip-Zstandard/7z.exe");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("src");
    write(&src.join("a.bin"), &random_bytes(256 * 1024 * 1024, 2));
    let out = dir.path().join("a.7z");
    let cancel = CancelToken::new();
    let trigger = cancel.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(500));
        trigger.cancel();
    });
    let started = Instant::now();
    let result = run(
        &exe,
        &args(&["a", "-t7z", "-m0=zstd", "-mx=22", "-mmt=1", "-bsp1", "-bb0"], &out, &src),
        &plcpak_core::events::NullSink,
        None,
        &cancel,
    );
    assert!(matches!(result, Err(RunError::Cancelled)));
    assert!(started.elapsed() < Duration::from_secs(5), "took {:?}", started.elapsed());
}

#[test]
fn missing_executable_is_spawn_error() {
    let result = run(
        Path::new("C:\\definitely\\not\\here\\7z.exe"),
        &[],
        &plcpak_core::events::NullSink,
        None,
        &CancelToken::new(),
    );
    assert!(matches!(result, Err(RunError::Spawn(_))));
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cd rust; cargo test -p plcpak-core --test sevenzip_tests; cargo test -p plcpak-core --lib sevenzip`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 3: 实现**

```rust
pub fn parse_percent(segment: &str) -> Option<u8> {
    let trimmed = segment.trim_start();
    let digits: String = trimmed.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || !trimmed[digits.len()..].starts_with('%') {
        return None;
    }
    digits.parse::<u8>().ok().filter(|p| *p <= 100)
}

pub fn split_segments(bytes: &[u8], pending: &mut Vec<u8>) -> Vec<String> {
    let mut segments = Vec::new();
    for &byte in bytes {
        if byte == b'\r' || byte == b'\n' || byte == 0x08 {
            if !pending.is_empty() {
                segments.push(String::from_utf8_lossy(pending).into_owned());
                pending.clear();
            }
        } else {
            pending.push(byte);
        }
    }
    segments
}

fn pump(mut reader: impl Read, tx: Sender<String>) {
    let mut buf = [0u8; 8192];
    let mut pending = Vec::new();
    loop {
        match reader.read(&mut buf) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                for segment in split_segments(&buf[..n], &mut pending) {
                    if tx.send(segment).is_err() {
                        return;
                    }
                }
            }
        }
    }
    if !pending.is_empty() {
        let _ = tx.send(String::from_utf8_lossy(&pending).into_owned());
    }
}

fn handle_segment(segment: &str, sink: &dyn Sink, meter: Option<&mut ProgressMeter>, output: &mut String) {
    if let Some(percent) = parse_percent(segment) {
        if let Some(progress) = meter.and_then(|m| m.update(percent)) {
            sink.progress(progress);
        }
        return;
    }
    output.push_str(segment);
    output.push('\n');
    let lower = segment.to_lowercase();
    if lower.contains("everything is ok") || lower.contains("error") || lower.contains("warning") {
        sink.log(segment.trim());
    }
}

pub fn run(
    exe: &Path,
    args: &[OsString],
    sink: &dyn Sink,
    mut meter: Option<&mut ProgressMeter>,
    cancel: &CancelToken,
) -> Result<RunResult, RunError> {
    let mut command = Command::new(exe);
    command.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = exe.parent().filter(|d| d.is_dir()) {
        command.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = command.spawn().map_err(RunError::Spawn)?;

    let (tx, rx) = mpsc::channel::<String>();
    let mut readers = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        let tx = tx.clone();
        readers.push(thread::spawn(move || pump(stdout, tx)));
    }
    if let Some(stderr) = child.stderr.take() {
        let tx = tx.clone();
        readers.push(thread::spawn(move || pump(stderr, tx)));
    }
    drop(tx);

    let mut output = String::new();
    loop {
        if cancel.is_cancelled() {
            let _ = child.kill();
            let _ = child.wait();
            for reader in readers {
                let _ = reader.join();
            }
            return Err(RunError::Cancelled);
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(segment) => handle_segment(&segment, sink, meter.as_deref_mut(), &mut output),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    for reader in readers {
        let _ = reader.join();
    }
    let status = child.wait().map_err(RunError::Spawn)?;
    Ok(RunResult { exit_code: status.code().unwrap_or(-1), output })
}

pub fn test_integrity(exe: &Path, archive: &Path, cancel: &CancelToken) -> Result<bool, Cancelled> {
    let args: Vec<OsString> =
        vec!["t".into(), archive.into(), "-sccUTF-8".into(), "-bsp0".into()];
    match run(exe, &args, &NullSink, None, cancel) {
        Ok(result) => Ok(result.exit_code == 0),
        Err(RunError::Cancelled) => Err(Cancelled),
        Err(RunError::Spawn(_)) => Ok(false),
    }
}
```

- [ ] **Step 4: 运行测试确认通过**

Run: `cd rust; cargo test -p plcpak-core --test sevenzip_tests -- --nocapture; cargo test -p plcpak-core --lib sevenzip`
Expected: PASS。`bug4_progress_is_reported_while_compressing` 大约 5–15 秒；若 `distinct.len()` 只有 1，把源数据从 48 MB 提到 96 MB 再跑，**不要**放宽断言。

- [ ] **Step 5: 提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cd ..
git add rust/crates/plcpak-core/src/lib.rs rust/crates/plcpak-core/src/sevenzip.rs rust/crates/plcpak-core/tests/common/mod.rs rust/crates/plcpak-core/tests/sevenzip_tests.rs
git commit -m "feat(rust): 7z 运行器支持实时进度与立即取消"
```

---

### Task 9: 7z 压缩与三档预设（bug 7）

预设（7z-zstd）：

| 预设 | 级别 | 线程 | `-md` |
|------|------|------|-------|
| 极速 Fastest | 3 | 逻辑核数 | 不加 |
| 均衡 Balanced | 7 | 逻辑核数 | 不加 |
| 最小体积 Smallest | 源 >20 GB：5；>10 GB：7；否则 11 | 2 / 3 / 4 | `1g` / `1536m` / `2g` |

「最小体积」与 v1.0.75 `CompressService.CompressWith7zZstd` 参数一致。`CompressThreads > 0` 时覆盖线程数。源大小超过分卷大小时加 `-v{VolumeSizeMB}m`。`SkipStoreCompress` 为真时加 `-ms=on`（与 v1.0.75 一致；该开关实际是「固实压缩」，名字沿用旧配置）。压缩前删除旧的同名输出及分卷；完成后若只有一个 `.001` 分卷，改名去掉 `.001`（不再比较写死的 1900 MB）；最后 `7z t` 校验。

**Files:**
- Create: `rust/crates/plcpak-core/src/compress.rs`, `rust/crates/plcpak-core/tests/compress_tests.rs`
- Modify: `rust/crates/plcpak-core/src/lib.rs`

**Interfaces:**
- Consumes: `sevenzip::{run, test_integrity, RunError}`、`ProgressMeter`、`Sink`、`CompressConfig`、`Preset`、`fsutil::{available_cores, format_size, file_name}`
- Produces:
  - `compress::Format { SevenZ, TarZst, Both }`，`Format::parse(&str) -> Option<Format>`，`wants_7z(self)`，`wants_tar(self)`，`label(self) -> &'static str`，`next(self) -> Format`
  - `compress::SevenZipPlan { level: u32, threads: u32, dict: Option<&'static str>, split: bool }`
  - `compress::plan_7z(preset: Preset, folder_size: u64, config: &CompressConfig, cores: u32) -> SevenZipPlan`
  - `compress::build_7z_args(plan: &SevenZipPlan, config: &CompressConfig, output: &Path, source: &Path) -> Vec<OsString>`
  - `compress::CompressOutcome { ok: bool, files: Vec<PathBuf> }`
  - `compress::compress_7z(exe: &Path, source: &Path, output: &Path, folder_size: u64, config: &CompressConfig, preset: Preset, sink: &dyn Sink, cancel: &CancelToken) -> Result<CompressOutcome, Cancelled>`
  - `compress::warn_disk_space(output: &Path, needed: u64, sink: &dyn Sink)`（Task 10 复用）

- [ ] **Step 1: 写失败的测试**

`lib.rs` 加 `pub mod compress;`。

`rust/crates/plcpak-core/src/compress.rs`：

```rust
use std::ffi::OsString;
use std::fs;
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
        todo!()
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

pub fn plan_7z(preset: Preset, folder_size: u64, config: &CompressConfig, cores: u32) -> SevenZipPlan {
    todo!()
}

pub fn build_7z_args(
    plan: &SevenZipPlan,
    config: &CompressConfig,
    output: &Path,
    source: &Path,
) -> Vec<OsString> {
    todo!()
}

pub fn warn_disk_space(output: &Path, needed: u64, sink: &dyn Sink) {
    todo!()
}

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
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    const MB: u64 = 1024 * 1024;

    #[test]
    fn smallest_matches_legacy_tiers() {
        let c = CompressConfig::default();
        let small = plan_7z(Preset::Smallest, 500 * MB, &c, 16);
        assert_eq!(small, SevenZipPlan { level: 11, threads: 4, dict: Some("2g"), split: false });
        let big = plan_7z(Preset::Smallest, 15 * 1024 * MB, &c, 16);
        assert_eq!((big.level, big.threads, big.dict), (7, 3, Some("1536m")));
        let huge = plan_7z(Preset::Smallest, 25 * 1024 * MB, &c, 16);
        assert_eq!((huge.level, huge.threads, huge.dict), (5, 2, Some("1g")));
        assert!(huge.split);
    }

    #[test]
    fn fast_presets_use_all_cores_and_config_override_wins() {
        let c = CompressConfig::default();
        assert_eq!(plan_7z(Preset::Fastest, MB, &c, 12), SevenZipPlan { level: 3, threads: 12, dict: None, split: false });
        assert_eq!(plan_7z(Preset::Balanced, MB, &c, 12).level, 7);
        let pinned = CompressConfig { compress_threads: 2, ..CompressConfig::default() };
        assert_eq!(plan_7z(Preset::Fastest, MB, &pinned, 12).threads, 2);
    }

    #[test]
    fn args_include_progress_switches_and_paths_last() {
        let c = CompressConfig::default();
        let plan = plan_7z(Preset::Smallest, 2000 * MB, &c, 8);
        let args = build_7z_args(&plan, &c, Path::new("D:\\out\\g.7z"), Path::new("D:\\g"));
        let args: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
        assert_eq!(
            args,
            vec![
                "a", "-t7z", "-m0=zstd", "-mx=11", "-mmt=4", "-md=2g", "-v1900m", "-ms=on", "-bsp1",
                "-bb0", "-sccUTF-8", "-y", "D:\\out\\g.7z", "D:\\g"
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
}
```

`rust/crates/plcpak-core/tests/compress_tests.rs`：

```rust
mod common;

use common::*;
use plcpak_core::cancel::CancelToken;
use plcpak_core::compress::compress_7z;
use plcpak_core::config::{CompressConfig, Preset};

#[test]
fn compress_7z_produces_single_verified_archive() {
    let Some(exe) = repo_seven_zip() else {
        eprintln!("跳过：没有 dev/7-Zip-Zstandard/7z.exe");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("游戏 A");
    write(&src.join("data").join("a.bin"), &random_bytes(256 * 1024, 3));
    write(&src.join("readme.txt"), "说明".repeat(1000).as_bytes());
    let out = dir.path().join("游戏 A.7z");
    let config = CompressConfig { use_recycle_bin: false, ..CompressConfig::default() };
    let size = plcpak_core::fsutil::dir_size(&src);
    let outcome = compress_7z(&exe, &src, &out, size, &config, Preset::Fastest, &RecordingSink::new(), &CancelToken::new()).unwrap();
    assert!(outcome.ok);
    assert_eq!(outcome.files, vec![out.clone()]);
}

#[test]
fn bug7_single_volume_is_renamed_without_size_threshold() {
    let Some(exe) = repo_seven_zip() else {
        eprintln!("跳过：没有 dev/7-Zip-Zstandard/7z.exe");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("zeros");
    write(&src.join("z.bin"), &vec![0u8; 3 * 1024 * 1024]);
    let out = dir.path().join("zeros.7z");
    let config = CompressConfig { volume_size_mb: 1, use_recycle_bin: false, ..CompressConfig::default() };
    let size = plcpak_core::fsutil::dir_size(&src);
    let sink = RecordingSink::new();
    let outcome = compress_7z(&exe, &src, &out, size, &config, Preset::Fastest, &sink, &CancelToken::new()).unwrap();
    assert!(outcome.ok, "{:?}", sink.logs.lock().unwrap());
    assert_eq!(outcome.files, vec![out.clone()]);
    assert!(out.is_file());
    assert!(!dir.path().join("zeros.7z.001").exists());
}

#[test]
fn real_split_keeps_numbered_volumes() {
    let Some(exe) = repo_seven_zip() else {
        eprintln!("跳过：没有 dev/7-Zip-Zstandard/7z.exe");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("rand");
    write(&src.join("r.bin"), &random_bytes(3 * 1024 * 1024, 4));
    let out = dir.path().join("rand.7z");
    let config = CompressConfig { volume_size_mb: 1, use_recycle_bin: false, ..CompressConfig::default() };
    let size = plcpak_core::fsutil::dir_size(&src);
    let outcome = compress_7z(&exe, &src, &out, size, &config, Preset::Fastest, &RecordingSink::new(), &CancelToken::new()).unwrap();
    assert!(outcome.ok);
    assert!(outcome.files.len() >= 3);
    assert!(dir.path().join("rand.7z.001").is_file());
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cd rust; cargo test -p plcpak-core --lib compress; cargo test -p plcpak-core --test compress_tests`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 3: 实现**

```rust
impl Format {
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "7z" => Some(Self::SevenZ),
            "tar.zst" => Some(Self::TarZst),
            "both" => Some(Self::Both),
            _ => None,
        }
    }
}

pub fn plan_7z(preset: Preset, folder_size: u64, config: &CompressConfig, cores: u32) -> SevenZipPlan {
    let gb = folder_size as f64 / GB;
    let (level, threads, dict) = match preset {
        Preset::Fastest => (3, cores, None),
        Preset::Balanced => (7, cores, None),
        Preset::Smallest if gb > 20.0 => (5, 2, Some("1g")),
        Preset::Smallest if gb > 10.0 => (7, 3, Some("1536m")),
        Preset::Smallest => (11, 4, Some("2g")),
    };
    let threads = if config.compress_threads > 0 { config.compress_threads as u32 } else { threads.max(1) };
    let volume = config.volume_size_mb.max(1) as u64 * 1024 * 1024;
    SevenZipPlan { level, threads, dict, split: folder_size > volume }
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
            sink.log(&format!("磁盘可用空间: {}, 预计需要: {}", format_size(free), format_size(needed)));
            if (free as f64) < needed as f64 * 0.6 {
                sink.log("警告: 磁盘空间可能不足!");
            }
        }
        None => sink.log("警告: 无法检查磁盘空间"),
    }
}

fn list_artifacts(output: &Path) -> Vec<PathBuf> {
    let Some(dir) = output.parent() else { return Vec::new() };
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
                        || name
                            .strip_prefix(&format!("{base}."))
                            .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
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
        2 => "错误原因: 致命错误。常见原因：输出与源路径冲突、磁盘空间不足、没有写入权限、源文件被占用",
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
    let split = if plan.split { format!("，分卷 {}MB", config.volume_size_mb) } else { String::new() };
    sink.log(&format!("预设: {}，级别={} 线程={}{split}", preset.label(), plan.level, plan.threads));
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
    sink.log(&format!("压缩耗时: {}", format_hms(started.elapsed().as_secs())));
    if result.exit_code != 0 {
        sink.log(&format!("[X] 7z-zstd 压缩失败! 退出代码: {}", result.exit_code));
        sink.log(exit_code_hint(result.exit_code));
        return Ok(CompressOutcome { ok: false, files: list_artifacts(output) });
    }

    let mut files = list_artifacts(output);
    if files.len() == 1 && file_name(&files[0]).to_lowercase().ends_with(".001") {
        if fs::rename(&files[0], output).is_ok() {
            sink.log(&format!("只有一卷，已重命名为 {}", file_name(output)));
            files = vec![output.to_path_buf()];
        }
    }
    sink.log("生成的文件:");
    for file in &files {
        let len = fs::metadata(file).map(|m| m.len()).unwrap_or(0);
        sink.log(&format!("  - {} ({})", file_name(file), format_size(len)));
    }
    let main = if output.is_file() { output.to_path_buf() } else { files.first().cloned().unwrap_or_else(|| output.to_path_buf()) };
    let ok = sevenzip::test_integrity(exe, &main, cancel)?;
    sink.log(&format!("归档校验: {}", if ok { "[OK]" } else { "[失败]" }));
    Ok(CompressOutcome { ok, files })
}
```

`compress.rs` 用到 `sysinfo`，已在依赖里。

- [ ] **Step 4: 运行测试确认通过**

Run: `cd rust; cargo test -p plcpak-core --lib compress; cargo test -p plcpak-core --test compress_tests -- --nocapture`
Expected: PASS（lib 4 个，集成 3 个）。

- [ ] **Step 5: 提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cd ..
git add rust/crates/plcpak-core/src/lib.rs rust/crates/plcpak-core/src/compress.rs rust/crates/plcpak-core/tests/compress_tests.rs
git commit -m "feat(rust): 7z-zstd 三档预设与单卷改名修复"
```

---

### Task 10: tar.zst 流式压缩

预设（zstd）：极速 级别 3、线程 = 逻辑核数；均衡 级别 9、线程 = 逻辑核数；最小体积 按 v1.0.75 `CompressService.BuildZstdArgs` 的内存 × 大小表取级别和线程：

| 内存 | >20 GB | >10 GB | >4 GB | >2 GB | 其余 |
|------|--------|--------|-------|-------|------|
| ≥64 GB | 5 / 2 | 7 / 3 | 11 / 6 | 11 / 8 | 11 / 8 |
| ≥32 GB | 4 / 2 | 6 / 3 | 10 / 6 | 10 / 8 | 10 / 8 |
| ≥16 GB | 3 / 1 | 5 / 2 | 8 / 4 | 9 / 6 | 9 / 8 |
| <16 GB | 1 / 1 | 3 / 1 | 5 / 2 | 6 / 2 | 7 / 4 |

`CompressThreads > 0` 时覆盖线程数。归档内根目录名是源文件夹名（与 `7z a -ttar out src` 一致）。先写 `<输出>.partial`，成功后改名；失败或取消时删除 `.partial`。

**Files:**
- Modify: `rust/crates/plcpak-core/src/compress.rs`, `rust/crates/plcpak-core/tests/compress_tests.rs`

**Interfaces:**
- Consumes: Task 9 的 `CompressOutcome`、`warn_disk_space`；`ProgressMeter`、`Sink`、`CancelToken`
- Produces:
  - `compress::zstd_plan(preset: Preset, folder_size: u64, total_memory_gb: f64, config: &CompressConfig, cores: u32) -> (i32, u32)`
  - `compress::compress_tar_zst(source: &Path, output: &Path, folder_size: u64, config: &CompressConfig, preset: Preset, total_memory_gb: f64, sink: &dyn Sink, cancel: &CancelToken) -> Result<CompressOutcome, Cancelled>`

- [ ] **Step 1: 写失败的测试**

在 `compress.rs` 的 `tests` 模块里追加：

```rust
    #[test]
    fn zstd_plan_fast_presets_and_legacy_table() {
        let c = CompressConfig::default();
        assert_eq!(zstd_plan(Preset::Fastest, 1024 * MB, 32.0, &c, 16), (3, 16));
        assert_eq!(zstd_plan(Preset::Balanced, 1024 * MB, 32.0, &c, 16), (9, 16));
        assert_eq!(zstd_plan(Preset::Smallest, 1024 * MB, 64.0, &c, 16), (11, 8));
        assert_eq!(zstd_plan(Preset::Smallest, 5 * 1024 * MB, 32.0, &c, 16), (10, 6));
        assert_eq!(zstd_plan(Preset::Smallest, 3 * 1024 * MB, 16.0, &c, 16), (9, 6));
        assert_eq!(zstd_plan(Preset::Smallest, 25 * 1024 * MB, 8.0, &c, 16), (1, 1));
        let pinned = CompressConfig { compress_threads: 3, ..CompressConfig::default() };
        assert_eq!(zstd_plan(Preset::Fastest, MB, 32.0, &pinned, 16), (3, 3));
    }
```

并在 `compress.rs` 加函数签名：

```rust
pub fn zstd_plan(
    preset: Preset,
    folder_size: u64,
    total_memory_gb: f64,
    config: &CompressConfig,
    cores: u32,
) -> (i32, u32) {
    todo!()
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
    todo!()
}
```

在 `tests/compress_tests.rs` 追加：

```rust
use std::io::Read;
use std::thread;
use std::time::Duration;

use plcpak_core::cancel::Cancelled;
use plcpak_core::compress::compress_tar_zst;

#[test]
fn tar_zst_round_trips_with_folder_root() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("游戏 B");
    let payload = random_bytes(300_000, 5);
    write(&src.join("sub").join("data.bin"), &payload);
    write(&src.join("说明.txt"), "你好".as_bytes());
    let out = dir.path().join("游戏 B.tar.zst");
    let config = CompressConfig::default();
    let size = plcpak_core::fsutil::dir_size(&src);
    let outcome = compress_tar_zst(&src, &out, size, &config, Preset::Fastest, 16.0, &RecordingSink::new(), &CancelToken::new()).unwrap();
    assert!(outcome.ok);
    assert!(!dir.path().join("游戏 B.tar.zst.partial").exists());

    let decoder = zstd::stream::read::Decoder::new(std::fs::File::open(&out).unwrap()).unwrap();
    let mut archive = tar::Archive::new(decoder);
    let mut found = std::collections::HashMap::new();
    for entry in archive.entries().unwrap() {
        let mut entry = entry.unwrap();
        let path = entry.path().unwrap().to_string_lossy().replace('\\', "/");
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        found.insert(path, bytes);
    }
    assert_eq!(found.get("游戏 B/sub/data.bin"), Some(&payload));
    assert_eq!(found.get("游戏 B/说明.txt").map(|b| b.as_slice()), Some("你好".as_bytes()));
}

#[test]
fn tar_zst_cancel_removes_partial_output() {
    let dir = tempfile::tempdir().unwrap();
    let src = dir.path().join("big");
    for i in 0..8 {
        write(&src.join(format!("f{i}.bin")), &random_bytes(32 * 1024 * 1024, 10 + i));
    }
    let out = dir.path().join("big.tar.zst");
    let cancel = CancelToken::new();
    let trigger = cancel.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        trigger.cancel();
    });
    let size = plcpak_core::fsutil::dir_size(&src);
    let config = CompressConfig { compress_threads: 1, ..CompressConfig::default() };
    let result = compress_tar_zst(&src, &out, size, &config, Preset::Smallest, 64.0, &RecordingSink::new(), &cancel);
    assert_eq!(result.unwrap_err(), Cancelled);
    assert!(!out.exists());
    assert!(!dir.path().join("big.tar.zst.partial").exists());
}
```

在 `rust/crates/plcpak-core/Cargo.toml` 的 `[dev-dependencies]` 加：

```toml
zstd.workspace = true
tar.workspace = true
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cd rust; cargo test -p plcpak-core --lib compress; cargo test -p plcpak-core --test compress_tests tar_zst`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 3: 实现**

在 `compress.rs` 顶部 `use` 区加：

```rust
use std::io::{self, BufWriter, Write};
```

实现：

```rust
fn legacy_zstd(memory_gb: f64, size_gb: f64) -> (i32, u32) {
    if memory_gb >= 64.0 {
        if size_gb > 20.0 { (5, 2) } else if size_gb > 10.0 { (7, 3) } else if size_gb > 4.0 { (11, 6) } else { (11, 8) }
    } else if memory_gb >= 32.0 {
        if size_gb > 20.0 { (4, 2) } else if size_gb > 10.0 { (6, 3) } else if size_gb > 4.0 { (10, 6) } else { (10, 8) }
    } else if memory_gb >= 16.0 {
        if size_gb > 20.0 { (3, 1) } else if size_gb > 10.0 { (5, 2) } else if size_gb > 4.0 { (8, 4) } else if size_gb > 2.0 { (9, 6) } else { (9, 8) }
    } else if size_gb > 20.0 { (1, 1) } else if size_gb > 10.0 { (3, 1) } else if size_gb > 4.0 { (5, 2) } else if size_gb > 2.0 { (6, 2) } else { (7, 4) }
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
    let threads = if config.compress_threads > 0 { config.compress_threads as u32 } else { threads.max(1) };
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
    let mut encoder = zstd::stream::write::Encoder::new(BufWriter::with_capacity(8 << 20, file), level)?;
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
    let (level, threads) = zstd_plan(preset, folder_size, total_memory_gb, config, available_cores());
    sink.log(&format!("预设: {}，级别={level} 线程={threads}", preset.label()));
    warn_disk_space(output, folder_size, sink);

    let partial = output.with_file_name(format!("{}.partial", file_name(output)));
    let started = Instant::now();
    match write_tar_zst(source, &partial, level, threads, folder_size, sink, cancel) {
        Ok(()) => {
            let _ = fs::remove_file(output);
            if let Err(e) = fs::rename(&partial, output) {
                let _ = fs::remove_file(&partial);
                sink.log(&format!("[X] 无法写入输出文件: {e}"));
                return Ok(CompressOutcome::default());
            }
            let len = fs::metadata(output).map(|m| m.len()).unwrap_or(0);
            sink.log(&format!("压缩耗时: {}", format_hms(started.elapsed().as_secs())));
            sink.log("[OK] tar.zst 压缩完成!");
            sink.log(&format!("  - {} ({})", file_name(output), format_size(len)));
            Ok(CompressOutcome { ok: true, files: vec![output.to_path_buf()] })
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
```

- [ ] **Step 4: 运行测试确认通过**

Run: `cd rust; cargo test -p plcpak-core`
Expected: PASS。

- [ ] **Step 5: 提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cd ..
git add rust/crates/plcpak-core/Cargo.toml rust/crates/plcpak-core/src/compress.rs rust/crates/plcpak-core/tests/compress_tests.rs rust/Cargo.lock
git commit -m "feat(rust): tar.zst 流式多线程压缩，不写临时 tar"
```

---

### Task 11: 流水线 Engine

行为对齐 v1.0.75 `PipelineOrchestrator.RunCliAsync`，并有这些改动：同一路径只扫描一次；`Clean` 只删 `selected(include_name_only)`；确认条件为「待删数 > 0 且 ≥ `AdConfirmThreshold` 且未 `Force`」，未确认时跳过该路径的删除**和压缩**；tar.zst 不要求 7z；`Preview` 存在时不删除。

**Files:**
- Create: `rust/crates/plcpak-core/src/pipeline.rs`, `rust/crates/plcpak-core/tests/pipeline_tests.rs`
- Modify: `rust/crates/plcpak-core/src/lib.rs`

**Interfaces:**
- Consumes: 前面所有模块
- Produces:
  - `pipeline::Options { preview, clean, compress, force: bool, format: Format, preset: Preset, include_name_only: bool }`
  - `pipeline::PathResult`（serde camelCase）：`path: String, exists: bool, scanned: usize, matched: usize, removed: usize, matched_files: Vec<String>, name_only_files: Vec<String>, incomplete: bool, compressed: bool, compress_output: Option<String>, compress_ok: bool, error: Option<String>`
  - `pipeline::Engine { paths: AppPaths, config: CompressConfig, store: Option<Store>, samples: Option<AdSamples>, seven_zip: Option<PathBuf> }`（`Send`）
  - `Engine::open(paths: AppPaths) -> Engine`、`Engine::reload_config(&mut self)`、`Engine::save_config(&self) -> io::Result<()>`
  - `Engine::preview(&mut self, path: &Path, cancel: &CancelToken) -> Result<ScanReport, Cancelled>`
  - `Engine::run(&mut self, inputs: &[PathBuf], opts: &Options, confirm: &mut dyn FnMut(&str) -> bool, sink: &dyn Sink, cancel: &CancelToken) -> (i32, Vec<PathResult>)`
  - `pipeline::item_label(item: &ScanItem) -> String`（目录为 `[文件夹] rel`）

- [ ] **Step 1: 写失败的测试**

`lib.rs` 加 `pub mod pipeline;`。

`rust/crates/plcpak-core/src/pipeline.rs`：

```rust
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
use crate::samples::AdSamples;
use crate::scan::{self, MatchKind, ScanItem, ScanReport};
use crate::sevenzip;
use crate::store::Store;

#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub preview: bool,
    pub clean: bool,
    pub compress: bool,
    pub force: bool,
    pub format: Format,
    pub preset: Preset,
    pub include_name_only: bool,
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
    if item.is_dir { format!("[文件夹] {}", item.rel) } else { item.rel.clone() }
}

impl Engine {
    pub fn open(paths: AppPaths) -> Self {
        todo!()
    }

    pub fn reload_config(&mut self) {
        self.config = config::load(&self.paths.config_path());
    }

    pub fn save_config(&self) -> io::Result<()> {
        config::save(&self.paths.config_path(), &self.config)
    }

    pub fn preview(&mut self, path: &Path, cancel: &CancelToken) -> Result<ScanReport, Cancelled> {
        scan::scan(path, self.samples.as_ref(), &self.config, self.store.as_mut(), cancel)
    }

    pub fn run(
        &mut self,
        inputs: &[PathBuf],
        opts: &Options,
        confirm: &mut dyn FnMut(&str) -> bool,
        sink: &dyn Sink,
        cancel: &CancelToken,
    ) -> (i32, Vec<PathResult>) {
        todo!()
    }
}
```

`rust/crates/plcpak-core/tests/pipeline_tests.rs`：

```rust
mod common;

use common::*;
use plcpak_core::cancel::CancelToken;
use plcpak_core::compress::Format;
use plcpak_core::config::Preset;
use plcpak_core::paths::AppPaths;
use plcpak_core::pipeline::{Engine, Options};

fn engine(fx: &Fixture) -> Engine {
    Engine::open(AppPaths::with_data_root(fx.dir.path(), &fx.data))
}

fn opts() -> Options {
    Options {
        preview: false,
        clean: true,
        compress: false,
        force: false,
        format: Format::TarZst,
        preset: Preset::Fastest,
        include_name_only: false,
    }
}

fn never(_: &str) -> bool {
    false
}

#[test]
fn preview_lists_but_does_not_delete() {
    let fx = Fixture::new();
    write(&fx.game.join("广告.txt"), AD_TXT);
    let mut e = engine(&fx);
    let sink = RecordingSink::new();
    let (code, results) = e.run(&[fx.game.clone()], &Options { preview: true, ..opts() }, &mut never, &sink, &CancelToken::new());
    assert_eq!(code, 0);
    assert_eq!(results[0].matched, 1);
    assert_eq!(results[0].matched_files, vec!["广告.txt".to_string()]);
    assert!(fx.game.join("广告.txt").exists());
    assert!(sink.logs.lock().unwrap().iter().any(|l| l.contains("[将删] 广告.txt")));
}

#[test]
fn clean_below_threshold_deletes_hash_matches_only() {
    let fx = Fixture::new();
    write(&fx.game.join("广告.txt"), AD_TXT);
    write(&fx.game.join("1.png"), b"GAME-PNG-REAL");
    let mut e = engine(&fx);
    let (code, results) = e.run(&[fx.game.clone()], &opts(), &mut never, &RecordingSink::new(), &CancelToken::new());
    assert_eq!(code, 0);
    assert_eq!(results[0].removed, 1);
    assert!(!fx.game.join("广告.txt").exists());
    assert!(fx.game.join("1.png").exists());
    let log = e.store.as_ref().unwrap().recent_cleanups(1).unwrap();
    assert_eq!(log[0].count, 1);
}

#[test]
fn above_threshold_needs_confirmation_and_skips_compress_when_refused() {
    let fx = Fixture::new();
    write(&fx.game.join("广告.txt"), AD_TXT);
    let mut e = engine(&fx);
    e.config.ad_confirm_threshold = 1;
    let mut asked = Vec::new();
    let mut refuse = |msg: &str| {
        asked.push(msg.to_string());
        false
    };
    let o = Options { compress: true, ..opts() };
    let (_, results) = e.run(&[fx.game.clone()], &o, &mut refuse, &RecordingSink::new(), &CancelToken::new());
    assert_eq!(asked, vec!["匹配 1 项，输入 Y 确认删除".to_string()]);
    assert_eq!(results[0].removed, 0);
    assert!(!results[0].compressed);
    assert!(fx.game.join("广告.txt").exists());

    let (_, results) = e.run(&[fx.game.clone()], &Options { force: true, ..o }, &mut never, &RecordingSink::new(), &CancelToken::new());
    assert_eq!(results[0].removed, 1);
    assert!(results[0].compress_ok);
}

#[test]
fn missing_path_reports_error_and_exit_1() {
    let fx = Fixture::new();
    let mut e = engine(&fx);
    let missing = fx.dir.path().join("nope");
    let (code, results) = e.run(&[missing], &opts(), &mut never, &RecordingSink::new(), &CancelToken::new());
    assert_eq!(code, 1);
    assert!(!results[0].exists);
    assert_eq!(results[0].error.as_deref(), Some("路径不存在"));
}

#[test]
fn tar_zst_compress_works_without_7z() {
    let fx = Fixture::new();
    write(&fx.game.join("main.dat"), &random_bytes(100_000, 9));
    let mut e = engine(&fx);
    e.seven_zip = None;
    let o = Options { clean: false, compress: true, ..opts() };
    let (code, results) = e.run(&[fx.game.clone()], &o, &mut never, &RecordingSink::new(), &CancelToken::new());
    assert_eq!(code, 0);
    assert!(results[0].compress_ok);
    let out = fx.dir.path().join("game.tar.zst");
    assert_eq!(results[0].compress_output.as_deref(), Some(out.to_string_lossy().as_ref()));
    assert!(out.is_file());
}

#[test]
fn seven_zip_format_without_7z_fails_fast() {
    let fx = Fixture::new();
    let mut e = engine(&fx);
    e.seven_zip = None;
    let o = Options { compress: true, format: Format::SevenZ, ..opts() };
    let sink = RecordingSink::new();
    let (code, results) = e.run(&[fx.game.clone()], &o, &mut never, &sink, &CancelToken::new());
    assert_eq!(code, 1);
    assert!(results.is_empty());
    assert!(sink.logs.lock().unwrap().iter().any(|l| l == "[错误] 找不到 7z.exe"));
}
```

- [ ] **Step 2: 运行测试确认失败**

Run: `cd rust; cargo test -p plcpak-core --test pipeline_tests`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 3: 实现**

```rust
impl Engine {
    pub fn open(paths: AppPaths) -> Self {
        let config = config::load(&paths.config_path());
        let mut store = Store::open(&paths.db_path()).ok();
        let samples = AdSamples::load(&paths.ad_samples_dir(), store.as_mut());
        let seven_zip = sevenzip::find(&paths);
        Self { paths, config, store, samples, seven_zip }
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
            let mut result = PathResult { path: label.clone(), ..PathResult::default() };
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
                        result.matched_files = rep.items.iter().filter(|i| i.kind == MatchKind::Hash).map(item_label).collect();
                        result.name_only_files = rep.items.iter().filter(|i| i.kind == MatchKind::NameOnly).map(item_label).collect();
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
                    rep.scanned, result.matched, result.name_only_files.len()
                ));
                for file in &result.matched_files {
                    sink.log(&format!("  [将删] {file}"));
                }
                for file in &result.name_only_files {
                    sink.log(&format!("  [仅名字，默认保留] {file}"));
                }
            }

            if let (true, false, Some(rep)) = (opts.clean, opts.preview, report.as_ref()) {
                let selected = rep.selected(opts.include_name_only);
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
                    match compress::compress_7z(&exe, input, &out, size, &self.config, opts.preset, sink, cancel) {
                        Ok(o) => {
                            all_ok &= o.ok;
                            sink.log(&format!("[{label}] 7z => {} {}", out.display(), if o.ok { "[OK]" } else { "[失败]" }));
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
                    match compress::compress_tar_zst(input, &out, size, &self.config, opts.preset, memory_gb, sink, cancel) {
                        Ok(o) => {
                            all_ok &= o.ok;
                            sink.log(&format!("[{label}] tar.zst => {} {}", out.display(), if o.ok { "[OK]" } else { "[失败]" }));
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
```

- [ ] **Step 4: 运行测试确认通过**

Run: `cd rust; cargo test -p plcpak-core`
Expected: PASS。

- [ ] **Step 5: 提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cd ..
git add rust/crates/plcpak-core/src/lib.rs rust/crates/plcpak-core/src/pipeline.rs rust/crates/plcpak-core/tests/pipeline_tests.rs
git commit -m "feat(rust): 快速处理流水线 Engine"
```

---

### Task 12: plcpak-cli（与 v1.0.75 参数兼容）

兼容参数：`-Path`（后接多个路径）、直接写路径、`-Preview`、`-Clean`、`-Compress`（都不写时等于 `-Clean -Compress`）、`-Format 7z|tar.zst|both`（默认 `7z`）、`-Force`、`-Json`、`-NoGui`、`-Help`/`-h`/`--help`、`-Version`/`--version`、`-ShowConfig`、`-SetConfig` 加 `-VolumeSizeMB`、`-AdConfirmThreshold`、`-AdScanTimeoutSec`、`-CompressThreads`、`-UseRecycleBin`、`-PreviewBeforeClean`、`-SkipStoreCompress`、`-TempDir`（`-` 清空）。参数名不区分大小写，`--kebab-case` 形式同样接受。新增：`-Preset fastest|balanced|smallest`（也可 `-SetConfig -Preset`）、`-IncludeNameOnly`。任何以 `-Job`/`--job` 开头的参数：stderr 打印 `发布与任务命令请使用 PLCPak WinUI。`，退出码 2。未知参数：`错误: 未知参数 X`，退出码 1。`-Json` 输出：

```json
{ "version": "2.0.0-alpha.1", "exitCode": 0, "paths": [ PathResult... ], "log": [ "..." ] }
```

**Files:**
- Create: `rust/crates/plcpak-cli/Cargo.toml`, `rust/crates/plcpak-cli/src/main.rs`, `rust/crates/plcpak-cli/src/lib.rs`, `rust/crates/plcpak-cli/src/args.rs`, `rust/crates/plcpak-cli/src/sink.rs`, `rust/crates/plcpak-cli/tests/cli_tests.rs`, `rust/crates/plcpak-cli/快速处理.bat`
- Modify: `rust/Cargo.toml`（members 加 `crates/plcpak-cli`）

**Interfaces:**
- Consumes: `Engine`、`Options`、`PathResult`、`Format`、`Preset`、`config::{save, load}`、`AppPaths::for_tool_executable`、`version::cli_display_name`、`CancelToken`
- Produces: `plcpak_cli::run(args: &[String], cancel: &CancelToken) -> i32`（TUI 复用）

- [ ] **Step 1: 清单与骨架**

`rust/Cargo.toml` 的 `members` 改为：

```toml
members = ["crates/plcpak-core", "crates/plcpak-cli"]
```

`rust/crates/plcpak-cli/Cargo.toml`：

```toml
[package]
name = "plcpak-cli"
version.workspace = true
edition.workspace = true

[lib]
name = "plcpak_cli"
path = "src/lib.rs"

[[bin]]
name = "plcpak-cli"
path = "src/main.rs"

[dependencies]
plcpak-core = { path = "../plcpak-core" }
serde.workspace = true
serde_json.workspace = true
ctrlc.workspace = true

[dev-dependencies]
assert_cmd.workspace = true
predicates.workspace = true
tempfile.workspace = true
serde_json.workspace = true
```

`rust/crates/plcpak-cli/src/main.rs`：

```rust
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cancel = plcpak_core::cancel::CancelToken::new();
    let handler = cancel.clone();
    let _ = ctrlc::set_handler(move || handler.cancel());
    std::process::exit(plcpak_cli::run(&args, &cancel));
}
```

- [ ] **Step 2: 写失败的测试**

`rust/crates/plcpak-cli/src/args.rs`：

```rust
pub fn has_flag(args: &[String], names: &[&str]) -> bool {
    todo!()
}

pub fn get_option(args: &[String], names: &[&str]) -> Option<String> {
    todo!()
}

pub fn is_job_command(args: &[String]) -> bool {
    todo!()
}

pub fn collect_paths(args: &[String]) -> Result<Vec<String>, String> {
    todo!()
}

pub fn parse_bool(value: &str) -> Option<bool> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn flags_are_case_insensitive() {
        assert!(has_flag(&v(&["-preview"]), &["-Preview", "--preview"]));
        assert_eq!(get_option(&v(&["-FORMAT", "tar.zst"]), &["-Format"]), Some("tar.zst".into()));
        assert_eq!(get_option(&v(&["-Format"]), &["-Format"]), None);
    }

    #[test]
    fn collects_bare_and_path_option_values() {
        let args = v(&["D:\\a b", "-Path", "D:\\c", "D:\\d", "-Format", "7z", "-Force", "D:\\e"]);
        assert_eq!(collect_paths(&args).unwrap(), v(&["D:\\a b", "D:\\c", "D:\\d", "D:\\e"]));
    }

    #[test]
    fn reports_unknown_and_missing_values() {
        assert_eq!(collect_paths(&v(&["-Bogus"])).unwrap_err(), "错误: 未知参数 -Bogus");
        assert_eq!(collect_paths(&v(&["-Format"])).unwrap_err(), "错误: -Format 需要参数");
        assert_eq!(collect_paths(&v(&["-Path"])).unwrap_err(), "错误: -Path 需要至少一个路径");
    }

    #[test]
    fn negative_numbers_are_values() {
        assert_eq!(collect_paths(&v(&["-CompressThreads", "-1"])).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn job_commands_detected() {
        assert!(is_job_command(&v(&["-JobList"])));
        assert!(is_job_command(&v(&["--job-run"])));
        assert!(!is_job_command(&v(&["D:\\jobs"])));
    }

    #[test]
    fn bool_words() {
        assert_eq!(parse_bool("是"), Some(true));
        assert_eq!(parse_bool("No"), Some(false));
        assert_eq!(parse_bool("maybe"), None);
    }
}
```

`rust/crates/plcpak-cli/src/sink.rs`：

```rust
use std::sync::Mutex;

use plcpak_core::events::{Progress, Sink};

pub struct CliSink {
    json: bool,
    logs: Mutex<Vec<String>>,
    last: Mutex<Option<u8>>,
}

impl CliSink {
    pub fn new(json: bool) -> Self {
        Self { json, logs: Mutex::new(Vec::new()), last: Mutex::new(None) }
    }

    pub fn take_logs(&self) -> Vec<String> {
        std::mem::take(&mut *self.logs.lock().unwrap())
    }
}

impl Sink for CliSink {
    fn log(&self, line: &str) {
        if self.json {
            self.logs.lock().unwrap().push(line.to_string());
        } else if line.starts_with("[错误]") {
            eprintln!("{line}");
        } else {
            println!("{line}");
        }
    }

    fn progress(&self, progress: Progress) {
        if self.json {
            return;
        }
        let mut last = self.last.lock().unwrap();
        let show = match *last {
            None => true,
            Some(prev) => {
                (progress.percent == 100 && prev != 100)
                    || progress.percent >= prev.saturating_add(10)
                    || progress.percent < prev
            }
        };
        if show {
            *last = Some(progress.percent);
            println!("  进度 {}", progress.summary());
        }
    }
}
```

`rust/crates/plcpak-cli/src/lib.rs`：

```rust
mod args;
mod sink;

use plcpak_core::cancel::CancelToken;

pub fn run(args: &[String], cancel: &CancelToken) -> i32 {
    todo!()
}
```

`rust/crates/plcpak-cli/tests/cli_tests.rs`：

```rust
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
    cli(&data_dir(dir.path())).arg("--version").assert().success().stdout(contains("PLCPak CLI v2.0.0-alpha.1"));
}

#[test]
fn job_commands_exit_2() {
    let dir = tempfile::tempdir().unwrap();
    cli(&data_dir(dir.path())).arg("-JobList").assert().code(2).stderr(contains("请使用 PLCPak WinUI"));
}

#[test]
fn no_args_prints_usage() {
    let dir = tempfile::tempdir().unwrap();
    cli(&data_dir(dir.path())).assert().success().stdout(contains("用法"));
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
    let output = cli(&data).args(["-Preview", "-Json", "-Path"]).arg(&game).output().unwrap();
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
    cli(&data).args(["-SetConfig", "-VolumeSizeMB", "1000", "-Preset", "smallest"]).assert().success().stdout(contains("已保存压缩配置"));
    let output = cli(&data).args(["-ShowConfig", "-Json"]).output().unwrap();
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["config"]["VolumeSizeMB"], 1000);
    assert_eq!(report["config"]["Preset"], "Smallest");
    cli(&data).args(["-SetConfig", "-VolumeSizeMB", "0"]).assert().code(1).stderr(contains("分卷大小 需要 1 到 100000 的整数"));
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
```

- [ ] **Step 3: 运行测试确认失败**

Run: `cd rust; cargo test -p plcpak-cli`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 4: 实现 `args.rs`**

```rust
const VALUE_OPTIONS: &[&str] = &[
    "-format", "--format", "-volumesizemb", "--volume-size", "-adconfirmthreshold",
    "--ad-confirm-threshold", "-adscantimeoutsec", "--ad-scan-timeout", "-compressthreads",
    "--compress-threads", "-userecyclebin", "--use-recycle-bin", "-previewbeforeclean",
    "--preview-before-clean", "-skipstorecompress", "--skip-store-compress", "-tempdir",
    "--temp-dir", "-preset", "--preset",
];

const FLAGS: &[&str] = &[
    "-preview", "--preview", "-clean", "--clean", "-compress", "--compress", "-force", "--force",
    "-json", "--json", "-nogui", "--no-gui", "-help", "-h", "--help", "-version", "--version",
    "-showconfig", "--show-config", "-setconfig", "--set-config", "-includenameonly",
    "--include-name-only",
];

fn eq(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

pub fn has_flag(args: &[String], names: &[&str]) -> bool {
    args.iter().any(|a| names.iter().any(|n| eq(a, n)))
}

pub fn get_option(args: &[String], names: &[&str]) -> Option<String> {
    args.windows(2)
        .find(|pair| names.iter().any(|n| eq(&pair[0], n)))
        .map(|pair| pair[1].clone())
}

pub fn is_job_command(args: &[String]) -> bool {
    args.iter().any(|a| {
        let lower = a.to_lowercase();
        lower.starts_with("-job") || lower.starts_with("--job")
    })
}

fn looks_like_negative_number(arg: &str) -> bool {
    let mut chars = arg.chars();
    chars.next() == Some('-') && chars.next().is_some_and(|c| c.is_ascii_digit())
}

fn is_option_token(arg: &str) -> bool {
    !looks_like_negative_number(arg) && arg.starts_with('-') && arg.len() > 1
}

pub fn collect_paths(args: &[String]) -> Result<Vec<String>, String> {
    let mut paths = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        let lower = arg.to_lowercase();
        if lower == "-path" || lower == "--path" {
            let mut any = false;
            while i + 1 < args.len() && !is_option_token(&args[i + 1]) {
                i += 1;
                paths.push(args[i].clone());
                any = true;
            }
            if !any {
                return Err("错误: -Path 需要至少一个路径".into());
            }
        } else if VALUE_OPTIONS.contains(&lower.as_str()) {
            if i + 1 >= args.len() || is_option_token(&args[i + 1]) {
                return Err(format!("错误: {arg} 需要参数"));
            }
            i += 1;
        } else if is_option_token(arg) {
            if !FLAGS.contains(&lower.as_str()) {
                return Err(format!("错误: 未知参数 {arg}"));
            }
        } else {
            paths.push(arg.clone());
        }
        i += 1;
    }
    Ok(paths)
}

pub fn parse_bool(value: &str) -> Option<bool> {
    match value.trim().to_lowercase().as_str() {
        "true" | "1" | "yes" | "y" | "是" => Some(true),
        "false" | "0" | "no" | "n" | "否" => Some(false),
        _ => None,
    }
}
```

- [ ] **Step 5: 实现 `lib.rs`**

```rust
mod args;
mod sink;

use std::io::{self, BufRead, IsTerminal, Write};
use std::path::PathBuf;

use plcpak_core::cancel::CancelToken;
use plcpak_core::compress::Format;
use plcpak_core::config::{CompressConfig, Preset};
use plcpak_core::paths::AppPaths;
use plcpak_core::pipeline::{Engine, Options, PathResult};
use plcpak_core::version::{VERSION, cli_display_name};

use args::{collect_paths, get_option, has_flag, is_job_command, parse_bool};
use sink::CliSink;

pub fn run(args: &[String], cancel: &CancelToken) -> i32 {
    if is_job_command(args) {
        eprintln!("发布与任务命令请使用 PLCPak WinUI。");
        return 2;
    }
    if has_flag(args, &["-Version", "--version"]) {
        println!("{}", cli_display_name());
        return 0;
    }
    if args.is_empty() {
        print_usage();
        return 0;
    }
    if has_flag(args, &["-h", "--help", "-Help"]) {
        print_help();
        return 0;
    }
    let paths = AppPaths::for_tool_executable();
    if has_flag(args, &["-ShowConfig", "--show-config", "-SetConfig", "--set-config"]) {
        return run_config(args, paths);
    }
    run_pipeline(args, paths, cancel)
}

fn report_error(json: bool, lines: &[String]) {
    if json {
        write_json_report(1, &[], lines);
    } else {
        for line in lines {
            eprintln!("{line}");
        }
    }
}

fn write_json_report(exit_code: i32, paths: &[PathResult], log: &[String]) {
    let report = serde_json::json!({
        "version": VERSION,
        "exitCode": exit_code,
        "paths": paths,
        "log": log,
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
}

fn update_int(
    args: &[String],
    names: &[&str],
    label: &str,
    min: i32,
    max: i32,
    any: &mut bool,
    assign: &mut dyn FnMut(i32),
) -> Result<(), String> {
    if !has_flag(args, names) {
        return Ok(());
    }
    *any = true;
    match get_option(args, names).and_then(|raw| raw.parse::<i32>().ok()) {
        Some(value) if (min..=max).contains(&value) => {
            assign(value);
            Ok(())
        }
        _ => Err(format!("错误: {label} 需要 {min} 到 {max} 的整数")),
    }
}

fn update_bool(
    args: &[String],
    names: &[&str],
    label: &str,
    any: &mut bool,
    assign: &mut dyn FnMut(bool),
) -> Result<(), String> {
    if !has_flag(args, names) {
        return Ok(());
    }
    *any = true;
    match get_option(args, names).as_deref().and_then(parse_bool) {
        Some(value) => {
            assign(value);
            Ok(())
        }
        None => Err(format!("错误: {label} 需要 true 或 false")),
    }
}

fn apply_config(args: &[String], c: &mut CompressConfig) -> Result<(), String> {
    let mut any = false;
    update_int(args, &["-VolumeSizeMB", "--volume-size"], "分卷大小", 1, 100_000, &mut any, &mut |v| c.volume_size_mb = v)?;
    update_int(args, &["-AdConfirmThreshold", "--ad-confirm-threshold"], "广告确认阈值", 0, 1_000_000, &mut any, &mut |v| c.ad_confirm_threshold = v)?;
    update_int(args, &["-AdScanTimeoutSec", "--ad-scan-timeout"], "扫描超时", 1, 86_400, &mut any, &mut |v| c.ad_scan_timeout_sec = v)?;
    update_int(args, &["-CompressThreads", "--compress-threads"], "压缩线程", 0, 256, &mut any, &mut |v| c.compress_threads = v)?;
    update_bool(args, &["-UseRecycleBin", "--use-recycle-bin"], "使用回收站", &mut any, &mut |v| c.use_recycle_bin = v)?;
    update_bool(args, &["-PreviewBeforeClean", "--preview-before-clean"], "删除前预览", &mut any, &mut |v| c.preview_before_clean = v)?;
    update_bool(args, &["-SkipStoreCompress", "--skip-store-compress"], "固实压缩(-ms=on)", &mut any, &mut |v| c.skip_store_compress = v)?;
    if has_flag(args, &["-TempDir", "--temp-dir"]) {
        any = true;
        let raw = get_option(args, &["-TempDir", "--temp-dir"]).ok_or("错误: -TempDir 需要路径，或用 - 清空")?;
        c.temp_dir = if raw == "-" { String::new() } else { raw };
    }
    if has_flag(args, &["-Preset", "--preset"]) {
        any = true;
        let raw = get_option(args, &["-Preset", "--preset"]).unwrap_or_default();
        c.preset = Preset::parse(&raw).ok_or("错误: -Preset 只能是 fastest、balanced 或 smallest")?;
    }
    if !any {
        return Err("错误: -SetConfig 需要至少一个配置项，例如 -VolumeSizeMB 1900".into());
    }
    Ok(())
}

fn print_config_summary(c: &CompressConfig, path: &std::path::Path) {
    let yes_no = |b: bool| if b { "是" } else { "否" };
    println!("文件: {}", path.display());
    println!("预设: {}", c.preset.label());
    println!("分卷大小: {} MB", c.volume_size_mb);
    println!("广告确认阈值: {}", c.ad_confirm_threshold);
    println!("扫描超时: {} 秒", c.ad_scan_timeout_sec);
    println!("哈希上限: {} MB", c.hash_max_file_mb);
    println!("删除前预览: {}", yes_no(c.preview_before_clean));
    println!("使用回收站: {}", yes_no(c.use_recycle_bin));
    println!("压缩线程: {}", if c.compress_threads <= 0 { "自动".to_string() } else { c.compress_threads.to_string() });
    println!("固实压缩(-ms=on): {}", yes_no(c.skip_store_compress));
    println!("临时目录: {}", if c.temp_dir.trim().is_empty() { "(默认)" } else { c.temp_dir.as_str() });
}

fn run_config(args: &[String], paths: AppPaths) -> i32 {
    let json = has_flag(args, &["-Json", "--json"]);
    let saving = has_flag(args, &["-SetConfig", "--set-config"]);
    let config_path = paths.config_path();
    let mut config = plcpak_core::config::load(&config_path);
    if saving {
        if let Err(error) = apply_config(args, &mut config) {
            report_error(json, &[error]);
            return 1;
        }
        if let Err(e) = plcpak_core::config::save(&config_path, &config) {
            report_error(json, &[format!("错误: 无法保存压缩配置 - {e}")]);
            return 1;
        }
    }
    if json {
        let report = serde_json::json!({
            "version": VERSION,
            "path": config_path.display().to_string(),
            "saved": saving,
            "config": config,
        });
        println!("{}", serde_json::to_string_pretty(&report).unwrap_or_default());
    } else {
        println!("{}", cli_display_name());
        println!("{}", if saving { "已保存压缩配置" } else { "压缩配置" });
        print_config_summary(&config, &config_path);
    }
    if has_flag(args, &["-Preview", "--preview", "-Clean", "--clean", "-Compress", "--compress"]) {
        eprintln!("压缩配置已处理。预览或压缩请单独运行。");
    }
    0
}

fn run_pipeline(args: &[String], paths: AppPaths, cancel: &CancelToken) -> i32 {
    let json = has_flag(args, &["-Json", "--json"]);
    let inputs = match collect_paths(args) {
        Ok(inputs) => inputs,
        Err(error) => {
            report_error(json, &[error]);
            return 1;
        }
    };
    if inputs.is_empty() {
        report_error(json, &["错误: 请传入要处理的路径。例如 plcpak-cli.exe \"D:\\文件夹\"".into()]);
        return 1;
    }
    let preview = has_flag(args, &["-Preview", "--preview"]);
    let mut clean = has_flag(args, &["-Clean", "--clean"]);
    let mut compress = has_flag(args, &["-Compress", "--compress"]);
    if !preview && !clean && !compress {
        clean = true;
        compress = true;
    }
    if preview {
        clean = false;
    }
    let format = match get_option(args, &["-Format", "--format"]) {
        None => Format::SevenZ,
        Some(raw) => match Format::parse(&raw) {
            Some(format) => format,
            None => {
                report_error(json, &["错误: -Format 只能是 7z、tar.zst 或 both".into()]);
                return 1;
            }
        },
    };

    let mut engine = Engine::open(paths);
    let preset = match get_option(args, &["-Preset", "--preset"]) {
        None => engine.config.preset,
        Some(raw) => match Preset::parse(&raw) {
            Some(preset) => preset,
            None => {
                report_error(json, &["错误: -Preset 只能是 fastest、balanced 或 smallest".into()]);
                return 1;
            }
        },
    };
    if compress && format.wants_7z() && engine.seven_zip.is_none() {
        let mut lines = vec!["错误: 找不到 7z.exe".to_string(), "已搜索:".to_string()];
        lines.extend(engine.paths.seven_zip_search_paths().iter().map(|p| format!("  {}", p.display())));
        report_error(json, &lines);
        return 1;
    }

    if !json {
        println!("{}", cli_display_name());
        println!("配置: {}", engine.paths.config_path().display());
        if let (true, Some(exe)) = (compress && format.wants_7z(), engine.seven_zip.as_ref()) {
            println!("7z: {}", exe.display());
        }
        if compress {
            println!("格式: {}  预设: {}", format.label(), preset.label());
        }
        if inputs.len() == 1 {
            println!("处理: {}", inputs[0]);
        } else {
            println!("处理 {} 项:", inputs.len());
            for input in &inputs {
                println!("  {input}");
            }
        }
    }

    let options = Options {
        preview,
        clean,
        compress,
        force: has_flag(args, &["-Force", "--force"]),
        format,
        preset,
        include_name_only: has_flag(args, &["-IncludeNameOnly", "--include-name-only"]),
    };
    let interactive = !json && io::stdin().is_terminal();
    let mut confirm = |message: &str| -> bool {
        if !interactive {
            return false;
        }
        print!("{message}: ");
        let _ = io::stdout().flush();
        let mut line = String::new();
        if io::stdin().lock().read_line(&mut line).is_err() {
            return false;
        }
        matches!(line.trim().to_lowercase().as_str(), "y" | "yes")
    };
    let sink = CliSink::new(json);
    let inputs: Vec<PathBuf> = inputs.iter().map(PathBuf::from).collect();
    let (code, results) = engine.run(&inputs, &options, &mut confirm, &sink, cancel);

    if json {
        write_json_report(code, &results, &sink.take_logs());
    } else {
        for result in &results {
            if let (true, Some(output)) = (result.compress_ok, result.compress_output.as_ref()) {
                println!("完成 => {output}");
            } else if compress && result.exists && std::path::Path::new(&result.path).is_file() {
                println!("未压缩（只打包文件夹）: {}", result.path);
            }
        }
    }
    code
}

fn print_usage() {
    println!("{}", cli_display_name());
    println!("用法: plcpak-cli.exe \"D:\\文件夹或压缩包\"");
    println!("可以一次传入多个路径。按已保存的配置去广告并压缩为 7z。");
    println!("也可以把文件夹拖到 快速处理.bat 上。其它参数见 --help。");
}

fn print_help() {
    println!(
        "{name}
快速处理：去广告并压缩。发布与任务请使用 PLCPak WinUI。

直接处理:
  plcpak-cli.exe \"D:\\文件夹\"
  plcpak-cli.exe \"D:\\甲\" \"D:\\乙\"
  把文件夹拖到 快速处理.bat 上（路径含空格时保留引号）

可选:
  -Preview                     只预览广告，不删除、不压缩
  -Clean / -Compress           只做其中一步；都不写则两步都做
  -Format 7z|tar.zst|both      默认 7z；tar.zst 不需要 7z.exe
  -Preset fastest|balanced|smallest
                               极速 / 均衡 / 最小体积；默认读配置（均衡）
  -IncludeNameOnly             连同「仅名字匹配」项一起删除（默认保留）
  -Force                       跳过删除确认
  -Path <路径...>              与直接写路径相同
  -ShowConfig                  查看 compress-config.json
  -SetConfig -VolumeSizeMB 1900 -Preset fastest
  -Json                        以 JSON 输出（version 为 {version}）
  --version                    只打印版本
  -NoGui                       兼容旧命令，没有额外效果

找不到 7z.exe 时会列出搜索过的路径并退出（代码 1）。
带 -Job / --job 的参数会直接退出（代码 2）。
环境变量 PLCPAK_DATA_DIR 可指定数据目录。",
        name = cli_display_name(),
        version = VERSION
    );
}
```

- [ ] **Step 6: 拖放脚本**

`rust/crates/plcpak-cli/快速处理.bat`（保存为 UTF-8 无 BOM；内容只用 ASCII 注释，避免代码页问题）：

```bat
@echo off
setlocal EnableExtensions
rem Drag folders onto this bat, or run: quick.bat "D:\path with spaces" "D:\other"
rem Keep %* as is. %~1 strips quotes and splits paths that contain spaces.
set "EXE=%~dp0plcpak-cli.exe"
if not exist "%EXE%" set "EXE=%~dp0..\..\target\release\plcpak-cli.exe"
if not exist "%EXE%" (
  echo plcpak-cli.exe was not found.
  echo %~dp0plcpak-cli.exe
  echo %~dp0..\..\target\release\plcpak-cli.exe
  exit /b 1
)
"%EXE%" %*
set "ERR=%ERRORLEVEL%"
if not "%ERR%"=="0" pause
exit /b %ERR%
```

- [ ] **Step 7: 运行测试确认通过**

Run: `cd rust; cargo test -p plcpak-cli`
Expected: PASS（args 6 个，cli_tests 8 个）。

- [ ] **Step 8: 手动冒烟**

```powershell
cd rust; cargo build --release -p plcpak-cli
.\target\release\plcpak-cli.exe --version
.\target\release\plcpak-cli.exe -ShowConfig
```

Expected：第一行 `PLCPak CLI v2.0.0-alpha.1`；`-ShowConfig` 的 `文件:` 指向 `F:\Projects\PLCPak\dev\compress-config.json`（向上探测到仓库 `dev/`）。

- [ ] **Step 9: 提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cd ..
git add rust/Cargo.toml rust/Cargo.lock rust/crates/plcpak-cli
git commit -m "feat(rust): plcpak-cli，参数兼容 v1.0.75"
```

---

### Task 13: plcpak-tui（ratatui）

交互与 v1.0.75 TUI 一致并补上预设：输入路径后 Enter 加入队列；队列非空且输入框为空时 Enter 开始处理（去广告 + 压缩）；F2 预览所选；F3 设置；F4 切换格式（7z → tar.zst → 两者）；F5 切换预设；Del 移除；↑/↓ 选择；Esc 有输入时清空、否则退出；运行中 Esc 取消；Ctrl+V / 拖放走括号粘贴。删除确认弹窗：Y 删除，N/Esc 跳过。带参数或非交互终端时转给 `plcpak_cli::run`（`-Version` 例外：打印横幅与 TUI 名称）。

**Files:**
- Create: `rust/crates/plcpak-tui/Cargo.toml`, `rust/crates/plcpak-tui/assets/banner.hex`, `rust/crates/plcpak-tui/src/main.rs`, `rust/crates/plcpak-tui/src/banner.rs`, `rust/crates/plcpak-tui/src/input.rs`, `rust/crates/plcpak-tui/src/app.rs`
- Modify: `rust/Cargo.toml`（members 加 `crates/plcpak-tui`）

**Interfaces:**
- Consumes: `plcpak_cli::run`、`Engine`、`Options`、`PathResult`、`ScanReport`、`MatchKind`、`Format`、`Preset`、`Progress`、`Sink`、`CancelToken`、`version::tui_display_name`、`pipeline::item_label`
- Produces: 可执行文件 `plcpak-tui.exe`

- [ ] **Step 1: 提取像素表**

仓库根目录执行：

```powershell
New-Item -ItemType Directory -Force rust/crates/plcpak-tui/assets | Out-Null
$src = Get-Content winui/src/PLCPak.Tui/PixelBannerData.cs -Raw
$m = [regex]::Match($src, '"""(?<hex>[0-9a-fA-F\s]+?)"""')
($m.Groups['hex'].Value -replace '\s','') | Set-Content -NoNewline -Encoding ascii rust/crates/plcpak-tui/assets/banner.hex
(Get-Item rust/crates/plcpak-tui/assets/banner.hex).Length
```

Expected：最后一行输出 `4992`。

- [ ] **Step 2: 清单**

`rust/Cargo.toml` 的 `members` 改为：

```toml
members = ["crates/plcpak-core", "crates/plcpak-cli", "crates/plcpak-tui"]
```

`rust/crates/plcpak-tui/Cargo.toml`：

```toml
[package]
name = "plcpak-tui"
version.workspace = true
edition.workspace = true

[[bin]]
name = "plcpak-tui"
path = "src/main.rs"

[dependencies]
plcpak-core = { path = "../plcpak-core" }
plcpak-cli = { path = "../plcpak-cli" }
ratatui.workspace = true
ctrlc.workspace = true
```

- [ ] **Step 3: 写失败的测试**

`rust/crates/plcpak-tui/src/input.rs`：

```rust
pub fn parse_dropped(text: &str) -> Vec<String> {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_paths_keep_spaces() {
        assert_eq!(parse_dropped("\"D:\\a b\" \"D:\\c\""), vec!["D:\\a b".to_string(), "D:\\c".to_string()]);
    }

    #[test]
    fn unquoted_lines_are_separate_paths() {
        assert_eq!(parse_dropped("D:\\x\r\nD:\\y\n"), vec!["D:\\x".to_string(), "D:\\y".to_string()]);
    }

    #[test]
    fn single_unquoted_path_with_spaces_stays_whole() {
        assert_eq!(parse_dropped("  D:\\my game  "), vec!["D:\\my game".to_string()]);
    }
}
```

`rust/crates/plcpak-tui/src/banner.rs`：

```rust
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

const HEX: &str = include_str!("../assets/banner.hex");
pub const COLUMNS: usize = 26;
pub const PIXEL_ROWS: usize = 32;

pub fn rgb() -> Vec<u8> {
    todo!()
}

pub fn lines(stride: usize) -> Vec<Line<'static>> {
    todo!()
}

pub fn print_ansi(side: &[String]) {
    todo!()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixel_table_has_expected_size() {
        assert_eq!(rgb().len(), COLUMNS * PIXEL_ROWS * 3);
    }

    #[test]
    fn full_banner_has_16_rows_of_26_cells() {
        let lines = lines(1);
        assert_eq!(lines.len(), PIXEL_ROWS / 2);
        assert!(lines.iter().all(|l| l.spans.len() == COLUMNS));
        assert_eq!(super::lines(2).len(), PIXEL_ROWS / 4);
    }
}
```

`rust/crates/plcpak-tui/src/main.rs`：

```rust
mod app;
mod banner;
mod input;

use std::io::IsTerminal;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let interactive = std::io::stdin().is_terminal() && std::io::stdout().is_terminal();
    if args.iter().any(|a| a.eq_ignore_ascii_case("-version") || a == "--version") {
        banner::print_ansi(&[
            "PLCPak".to_string(),
            plcpak_core::version::tui_display_name(),
            "快速处理 · 去广告 · 压缩".to_string(),
        ]);
        return;
    }
    if !args.is_empty() || !interactive {
        if args.is_empty() {
            banner::print_ansi(&[plcpak_core::version::tui_display_name()]);
            println!("没有交互终端。用法与 plcpak-cli 相同，例如: plcpak-tui -Preview -Path \"D:\\游戏\"");
            return;
        }
        let cancel = plcpak_core::cancel::CancelToken::new();
        let handler = cancel.clone();
        let _ = ctrlc::set_handler(move || handler.cancel());
        std::process::exit(plcpak_cli::run(&args, &cancel));
    }
    std::process::exit(app::run());
}
```

`rust/crates/plcpak-tui/src/app.rs` 暂时只放：

```rust
pub fn run() -> i32 {
    todo!()
}
```

- [ ] **Step 4: 运行测试确认失败**

Run: `cd rust; cargo test -p plcpak-tui`
Expected: FAIL，`not yet implemented`。

- [ ] **Step 5: 实现 `input.rs` 与 `banner.rs`**

`input.rs`：

```rust
fn push_trimmed(out: &mut Vec<String>, text: &str) {
    let trimmed = text.trim();
    if !trimmed.is_empty() {
        out.push(trimmed.to_string());
    }
}

pub fn parse_dropped(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    if !text.contains('"') {
        for line in text.lines() {
            push_trimmed(&mut out, line);
        }
        return out;
    }
    let mut in_quotes = false;
    let mut current = String::new();
    for ch in text.chars() {
        match ch {
            '"' => {
                if in_quotes {
                    push_trimmed(&mut out, &current);
                    current.clear();
                }
                in_quotes = !in_quotes;
            }
            c if in_quotes => current.push(c),
            c if c.is_whitespace() => {
                push_trimmed(&mut out, &current);
                current.clear();
            }
            c => current.push(c),
        }
    }
    push_trimmed(&mut out, &current);
    out
}
```

`banner.rs`：

```rust
pub fn rgb() -> Vec<u8> {
    HEX.trim()
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap_or("00"), 16).unwrap_or(0))
        .collect()
}

pub fn lines(stride: usize) -> Vec<Line<'static>> {
    let rgb = rgb();
    let stride = stride.max(1);
    (0..PIXEL_ROWS / 2)
        .step_by(stride)
        .map(|row| {
            let spans: Vec<Span<'static>> = (0..COLUMNS)
                .map(|x| {
                    let top = ((row * 2) * COLUMNS + x) * 3;
                    let bottom = ((row * 2 + 1) * COLUMNS + x) * 3;
                    Span::styled(
                        "▀",
                        Style::default()
                            .fg(Color::Rgb(rgb[top], rgb[top + 1], rgb[top + 2]))
                            .bg(Color::Rgb(rgb[bottom], rgb[bottom + 1], rgb[bottom + 2])),
                    )
                })
                .collect();
            Line::from(spans)
        })
        .collect()
}

pub fn print_ansi(side: &[String]) {
    let rgb = rgb();
    for row in 0..PIXEL_ROWS / 2 {
        let mut line = String::new();
        for x in 0..COLUMNS {
            let t = ((row * 2) * COLUMNS + x) * 3;
            let b = ((row * 2 + 1) * COLUMNS + x) * 3;
            line.push_str(&format!(
                "\x1b[38;2;{};{};{}m\x1b[48;2;{};{};{}m▀",
                rgb[t], rgb[t + 1], rgb[t + 2], rgb[b], rgb[b + 1], rgb[b + 2]
            ));
        }
        line.push_str("\x1b[0m");
        if let Some(text) = side.get(row / 2).filter(|_| row % 2 == 0) {
            line.push_str("  ");
            line.push_str(text);
        }
        println!("{line}");
    }
}
```

- [ ] **Step 6: 实现 `app.rs`**

```rust
use std::io;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use plcpak_core::cancel::{CancelToken, Cancelled};
use plcpak_core::compress::Format;
use plcpak_core::events::{Progress, Sink};
use plcpak_core::paths::AppPaths;
use plcpak_core::pipeline::{Engine, Options, PathResult, item_label};
use plcpak_core::scan::{MatchKind, ScanReport};
use plcpak_core::version::tui_display_name;
use ratatui::crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEvent, KeyEventKind,
    KeyModifiers,
};
use ratatui::crossterm::execute;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Gauge, List, ListItem, ListState, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};

use crate::banner;
use crate::input::parse_dropped;

enum Msg {
    Log(String),
    Progress(Progress),
    Confirm(String, Sender<bool>),
    RunDone(Box<Engine>, i32, Vec<PathResult>),
    PreviewDone(Box<Engine>, PathBuf, Result<ScanReport, Cancelled>),
}

struct ChannelSink(Sender<Msg>);

impl Sink for ChannelSink {
    fn log(&self, line: &str) {
        let _ = self.0.send(Msg::Log(line.to_string()));
    }
    fn progress(&self, progress: Progress) {
        let _ = self.0.send(Msg::Progress(progress));
    }
}

enum Screen {
    Main,
    Running,
    Confirm(String, Sender<bool>),
    Preview(String, Vec<String>),
    Config,
}

const CONFIG_FIELDS: [&str; 7] = [
    "分卷大小（MB）",
    "广告确认阈值",
    "扫描超时（秒）",
    "压缩线程（0=自动）",
    "哈希上限（MB，0=不限）",
    "使用回收站",
    "压缩预设",
];

struct App {
    engine: Option<Box<Engine>>,
    queue: Vec<PathBuf>,
    selected: usize,
    input: String,
    format: Format,
    notice: Option<(String, bool)>,
    screen: Screen,
    logs: Vec<String>,
    progress: Option<Progress>,
    cancel: CancelToken,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    config_cursor: usize,
    editing: Option<String>,
    quit: bool,
}

pub fn run() -> i32 {
    let engine = Engine::open(AppPaths::for_tool_executable());
    let (tx, rx) = mpsc::channel();
    let mut app = App {
        engine: Some(Box::new(engine)),
        queue: Vec::new(),
        selected: 0,
        input: String::new(),
        format: Format::SevenZ,
        notice: None,
        screen: Screen::Main,
        logs: Vec::new(),
        progress: None,
        cancel: CancelToken::new(),
        tx,
        rx,
        config_cursor: 0,
        editing: None,
        quit: false,
    };
    let mut terminal = ratatui::init();
    let _ = execute!(io::stdout(), EnableBracketedPaste);
    let result = main_loop(&mut terminal, &mut app);
    let _ = execute!(io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("致命错误: {e}");
            1
        }
    }
}

fn main_loop(terminal: &mut DefaultTerminal, app: &mut App) -> io::Result<()> {
    while !app.quit {
        while let Ok(msg) = app.rx.try_recv() {
            app.on_msg(msg);
        }
        terminal.draw(|frame| draw(frame, app))?;
        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key) if key.kind == KeyEventKind::Press => app.on_key(key),
                Event::Paste(text) => app.on_paste(&text),
                _ => {}
            }
        }
    }
    Ok(())
}

impl App {
    fn notice(&mut self, text: impl Into<String>, error: bool) {
        self.notice = Some((text.into(), error));
    }

    fn add_paths(&mut self, text: &str) {
        for raw in parse_dropped(text) {
            let path = PathBuf::from(raw.trim_matches('"'));
            if !path.exists() {
                self.notice(format!("路径不存在: {}", path.display()), true);
                continue;
            }
            if self.queue.iter().any(|p| p == &path) {
                continue;
            }
            self.queue.push(path);
            self.selected = self.queue.len() - 1;
            self.notice(format!("已加入，共 {} 项", self.queue.len()), false);
        }
    }

    fn on_paste(&mut self, text: &str) {
        if matches!(self.screen, Screen::Main) {
            self.add_paths(text);
        } else if matches!(self.screen, Screen::Config) {
            if let Some(edit) = self.editing.as_mut() {
                edit.extend(text.trim().chars().filter(char::is_ascii_digit));
            }
        }
    }

    fn on_msg(&mut self, msg: Msg) {
        match msg {
            Msg::Log(line) => {
                self.logs.push(line);
                if self.logs.len() > 500 {
                    self.logs.drain(..100);
                }
            }
            Msg::Progress(progress) => self.progress = Some(progress),
            Msg::Confirm(text, reply) => self.screen = Screen::Confirm(text, reply),
            Msg::RunDone(engine, code, results) => {
                self.engine = Some(engine);
                self.screen = Screen::Main;
                self.progress = None;
                let done: Vec<String> =
                    results.iter().filter(|r| r.compress_ok).map(|r| r.path.clone()).collect();
                self.queue.retain(|p| !done.contains(&p.display().to_string()));
                self.selected = self.selected.min(self.queue.len().saturating_sub(1));
                if code == 0 {
                    self.notice(format!("完成：{} 项", results.len()), false);
                } else {
                    let reason = results
                        .iter()
                        .find_map(|r| r.error.clone())
                        .unwrap_or_else(|| "有项目失败或被跳过，详见日志".into());
                    self.notice(reason, true);
                }
            }
            Msg::PreviewDone(engine, path, result) => {
                self.engine = Some(engine);
                match result {
                    Ok(report) => {
                        let mut lines: Vec<String> = report
                            .items
                            .iter()
                            .map(|i| match i.kind {
                                MatchKind::Hash => format!("[将删] {}", item_label(i)),
                                MatchKind::NameOnly => format!("[仅名字，默认保留] {}", item_label(i)),
                            })
                            .collect();
                        if lines.is_empty() {
                            lines.push("没有找到广告。".into());
                        }
                        if report.incomplete {
                            lines.push("[警告] 扫描超时，结果不完整".into());
                        }
                        let title = format!(
                            " 预览 {}：扫描 {} 个文件，将删 {}，仅名字 {} ",
                            path.display(),
                            report.scanned,
                            report.count(MatchKind::Hash),
                            report.count(MatchKind::NameOnly)
                        );
                        self.screen = Screen::Preview(title, lines);
                    }
                    Err(Cancelled) => {
                        self.screen = Screen::Main;
                        self.notice("预览已取消", true);
                    }
                }
            }
        }
    }

    fn on_key(&mut self, key: KeyEvent) {
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            if matches!(self.screen, Screen::Running | Screen::Confirm(..)) {
                self.cancel.cancel();
            } else {
                self.quit = true;
            }
            return;
        }
        // 先只判断当前是哪个界面，不持有 self.screen 的借用，分支里才能调用 &mut self 方法。
        if matches!(self.screen, Screen::Main) {
            self.on_main_key(key);
        } else if matches!(self.screen, Screen::Running) {
            if key.code == KeyCode::Esc {
                self.cancel.cancel();
                self.notice("正在取消…", true);
            }
        } else if matches!(self.screen, Screen::Confirm(..)) {
            let answer = match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') => Some(true),
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => Some(false),
                _ => None,
            };
            if let Some(answer) = answer {
                if let Screen::Confirm(_, reply) = std::mem::replace(&mut self.screen, Screen::Running) {
                    let _ = reply.send(answer);
                }
            }
        } else if matches!(self.screen, Screen::Preview(..)) {
            if matches!(key.code, KeyCode::Esc | KeyCode::Enter) {
                self.screen = Screen::Main;
            }
        } else {
            self.on_config_key(key);
        }
    }

    fn on_main_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Char(c) => self.input.push(c),
            KeyCode::Backspace => {
                self.input.pop();
            }
            KeyCode::Enter => {
                if !self.input.trim().is_empty() {
                    let text = std::mem::take(&mut self.input);
                    self.add_paths(&text);
                } else if !self.queue.is_empty() {
                    self.start_run();
                } else {
                    self.notice("先输入或拖入路径", true);
                }
            }
            KeyCode::Up => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down => {
                if self.selected + 1 < self.queue.len() {
                    self.selected += 1;
                }
            }
            KeyCode::Delete => {
                if self.selected < self.queue.len() {
                    self.queue.remove(self.selected);
                    self.selected = self.selected.min(self.queue.len().saturating_sub(1));
                }
            }
            KeyCode::F(2) => self.start_preview(),
            KeyCode::F(3) => {
                self.config_cursor = 0;
                self.editing = None;
                self.screen = Screen::Config;
            }
            KeyCode::F(4) => {
                self.format = self.format.next();
                self.notice(format!("格式 {}", self.format.label()), false);
            }
            KeyCode::F(5) => {
                let outcome = self.engine.as_mut().map(|engine| {
                    engine.config.preset = engine.config.preset.next();
                    (engine.config.preset.label(), engine.save_config())
                });
                match outcome {
                    Some((label, Ok(()))) => self.notice(format!("预设 {label}"), false),
                    Some((_, Err(e))) => self.notice(format!("保存配置失败: {e}"), true),
                    None => {}
                }
            }
            KeyCode::Esc => {
                if self.input.is_empty() {
                    self.quit = true;
                } else {
                    self.input.clear();
                }
            }
            _ => {}
        }
    }

    fn start_run(&mut self) {
        let Some(mut engine) = self.engine.take() else { return };
        let inputs = self.queue.clone();
        let options = Options {
            preview: false,
            clean: true,
            compress: true,
            force: false,
            format: self.format,
            preset: engine.config.preset,
            include_name_only: false,
        };
        self.cancel = CancelToken::new();
        let cancel = self.cancel.clone();
        let tx = self.tx.clone();
        self.logs.clear();
        self.progress = None;
        self.screen = Screen::Running;
        thread::spawn(move || {
            let sink = ChannelSink(tx.clone());
            let confirm_tx = tx.clone();
            let mut confirm = move |message: &str| -> bool {
                let (reply_tx, reply_rx) = mpsc::channel();
                if confirm_tx.send(Msg::Confirm(message.to_string(), reply_tx)).is_err() {
                    return false;
                }
                reply_rx.recv().unwrap_or(false)
            };
            let (code, results) = engine.run(&inputs, &options, &mut confirm, &sink, &cancel);
            let _ = tx.send(Msg::RunDone(engine, code, results));
        });
    }

    fn start_preview(&mut self) {
        let Some(path) = self.queue.get(self.selected).cloned() else {
            self.notice("队列为空", true);
            return;
        };
        let Some(mut engine) = self.engine.take() else { return };
        self.cancel = CancelToken::new();
        let cancel = self.cancel.clone();
        let tx = self.tx.clone();
        self.screen = Screen::Running;
        self.logs = vec![format!("正在扫描 {} …", path.display())];
        thread::spawn(move || {
            let result = engine.preview(&path, &cancel);
            let _ = tx.send(Msg::PreviewDone(engine, path, result));
        });
    }

    fn config_value(&self, index: usize) -> String {
        let Some(engine) = self.engine.as_ref() else { return String::new() };
        let c = &engine.config;
        match index {
            0 => c.volume_size_mb.to_string(),
            1 => c.ad_confirm_threshold.to_string(),
            2 => c.ad_scan_timeout_sec.to_string(),
            3 => c.compress_threads.to_string(),
            4 => c.hash_max_file_mb.to_string(),
            5 => if c.use_recycle_bin { "是".into() } else { "否".into() },
            _ => c.preset.label().into(),
        }
    }

    fn on_config_key(&mut self, key: KeyEvent) {
        if self.editing.is_some() {
            match key.code {
                KeyCode::Char(c) if c.is_ascii_digit() => {
                    if let Some(edit) = self.editing.as_mut() {
                        edit.push(c);
                    }
                }
                KeyCode::Backspace => {
                    if let Some(edit) = self.editing.as_mut() {
                        edit.pop();
                    }
                }
                KeyCode::Esc => self.editing = None,
                KeyCode::Enter => {
                    let text = self.editing.take().unwrap_or_default();
                    self.apply_numeric(&text);
                }
                _ => {}
            }
            return;
        }
        match key.code {
            KeyCode::Up => self.config_cursor = self.config_cursor.saturating_sub(1),
            KeyCode::Down => self.config_cursor = (self.config_cursor + 1).min(CONFIG_FIELDS.len() - 1),
            KeyCode::Esc => self.screen = Screen::Main,
            KeyCode::Enter | KeyCode::Char(' ') => match self.config_cursor {
                5 | 6 => {
                    if let Some(engine) = self.engine.as_mut() {
                        if self.config_cursor == 5 {
                            engine.config.use_recycle_bin = !engine.config.use_recycle_bin;
                        } else {
                            engine.config.preset = engine.config.preset.next();
                        }
                    }
                    self.save_config();
                }
                _ => self.editing = Some(String::new()),
            },
            _ => {}
        }
    }

    fn apply_numeric(&mut self, text: &str) {
        let Ok(value) = text.parse::<i32>() else {
            self.notice("请输入整数", true);
            return;
        };
        let (min, max) = match self.config_cursor {
            0 => (1, 100_000),
            1 => (0, 1_000_000),
            2 => (1, 86_400),
            3 => (0, 256),
            _ => (0, 100_000),
        };
        if !(min..=max).contains(&value) {
            self.notice(format!("需要 {min} 到 {max} 的整数"), true);
            return;
        }
        if let Some(engine) = self.engine.as_mut() {
            let c = &mut engine.config;
            match self.config_cursor {
                0 => c.volume_size_mb = value,
                1 => c.ad_confirm_threshold = value,
                2 => c.ad_scan_timeout_sec = value,
                3 => c.compress_threads = value,
                _ => c.hash_max_file_mb = value,
            }
        }
        self.save_config();
    }

    fn save_config(&mut self) {
        let result = self.engine.as_ref().map(|e| e.save_config());
        match result {
            Some(Ok(())) => self.notice("已保存压缩配置", false),
            Some(Err(e)) => self.notice(format!("保存配置失败: {e}"), true),
            None => {}
        }
    }
}

fn draw(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let banner_height: u16 = if area.height >= 34 { 16 } else if area.height >= 26 { 8 } else { 0 };
    let [top, body, input, status] = Layout::vertical([
        Constraint::Length(banner_height),
        Constraint::Min(5),
        Constraint::Length(3),
        Constraint::Length(1),
    ])
    .areas(area);
    if banner_height > 0 {
        draw_banner(frame, top, if banner_height == 16 { 1 } else { 2 }, app);
    }
    match &app.screen {
        Screen::Main => draw_queue(frame, body, app),
        Screen::Running | Screen::Confirm(..) => draw_running(frame, body, app),
        Screen::Preview(title, lines) => {
            let items: Vec<ListItem> = lines.iter().map(|l| ListItem::new(l.as_str())).collect();
            frame.render_widget(List::new(items).block(Block::bordered().title(title.as_str())), body);
        }
        Screen::Config => draw_config(frame, body, app),
    }
    let input_title = " 路径：拖入或输入后 Enter 加入；队列非空时空输入 Enter 开始 ";
    frame.render_widget(
        Paragraph::new(format!("{}▏", app.input)).block(Block::bordered().title(input_title)),
        input,
    );
    let preset = app.engine.as_ref().map(|e| e.config.preset.label()).unwrap_or("…");
    let status_line = match &app.notice {
        Some((text, true)) => Line::from(Span::styled(text.as_str(), Style::default().fg(Color::LightRed))),
        Some((text, false)) => Line::from(Span::styled(text.as_str(), Style::default().fg(Color::LightGreen))),
        None => Line::from(format!(
            "Enter 开始  F2 预览  F3 设置  F4 格式:{}  F5 预设:{preset}  Del 移除  Esc 退出",
            app.format.label()
        )),
    };
    frame.render_widget(Paragraph::new(status_line), status);
    if let Screen::Confirm(text, _) = &app.screen {
        let popup = centered(area, 50, 7);
        frame.render_widget(Clear, popup);
        frame.render_widget(
            Paragraph::new(format!("{text}\n\nY 删除    N 跳过"))
                .wrap(Wrap { trim: true })
                .block(Block::bordered().title(" 确认删除 ")),
            popup,
        );
    }
}

fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width);
    let height = height.min(area.height);
    Rect { x: area.x + (area.width - width) / 2, y: area.y + (area.height - height) / 2, width, height }
}

fn draw_banner(frame: &mut Frame, area: Rect, stride: usize, app: &App) {
    let [left, right] =
        Layout::horizontal([Constraint::Length(banner::COLUMNS as u16 + 2), Constraint::Min(10)]).areas(area);
    frame.render_widget(Paragraph::new(banner::lines(stride)), left);
    let (seven_zip, data) = match app.engine.as_ref() {
        Some(e) => (
            e.seven_zip.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "未找到（只能用 tar.zst）".into()),
            e.paths.data_root.display().to_string(),
        ),
        None => ("…".into(), "…".into()),
    };
    let text = vec![
        Line::from(""),
        Line::from(Span::styled("PLCPak", Style::default().fg(Color::Rgb(110, 225, 220)).add_modifier(Modifier::BOLD))),
        Line::from(Span::styled(tui_display_name(), Style::default().fg(Color::Rgb(210, 228, 236)))),
        Line::from(Span::styled("快速处理 · 去广告 · 压缩", Style::default().fg(Color::Rgb(168, 184, 196)))),
        Line::from(""),
        Line::from(format!("7z: {seven_zip}")),
        Line::from(format!("数据: {data}")),
    ];
    frame.render_widget(Paragraph::new(text), right);
}

fn draw_queue(frame: &mut Frame, area: Rect, app: &App) {
    let items: Vec<ListItem> = if app.queue.is_empty() {
        vec![ListItem::new("队列为空。把文件夹拖进窗口，或在下方输入路径。")]
    } else {
        app.queue.iter().map(|p| ListItem::new(p.display().to_string())).collect()
    };
    let mut state = ListState::default().with_selected((!app.queue.is_empty()).then_some(app.selected));
    let list = List::new(items)
        .block(Block::bordered().title(format!(" 队列（{}） ", app.queue.len())))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("› ");
    frame.render_stateful_widget(list, area, &mut state);
}

fn draw_running(frame: &mut Frame, area: Rect, app: &App) {
    let [logs, gauge] = Layout::vertical([Constraint::Min(3), Constraint::Length(3)]).areas(area);
    let visible = logs.height.saturating_sub(2) as usize;
    let start = app.logs.len().saturating_sub(visible);
    let items: Vec<ListItem> = app.logs[start..].iter().map(|l| ListItem::new(l.as_str())).collect();
    frame.render_widget(List::new(items).block(Block::bordered().title(" 处理中（Esc 取消） ")), logs);
    let (ratio, label) = match app.progress {
        Some(p) => (f64::from(p.percent) / 100.0, p.summary()),
        None => (0.0, "准备中…".to_string()),
    };
    frame.render_widget(
        Gauge::default()
            .block(Block::bordered())
            .gauge_style(Style::default().fg(Color::Rgb(110, 225, 220)))
            .ratio(ratio)
            .label(label),
        gauge,
    );
}

fn draw_config(frame: &mut Frame, area: Rect, app: &App) {
    let items: Vec<ListItem> = CONFIG_FIELDS
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let value = match (&app.editing, i == app.config_cursor) {
                (Some(edit), true) => format!("{edit}▏"),
                _ => app.config_value(i),
            };
            ListItem::new(format!("{name:<20} {value}"))
        })
        .collect();
    let mut state = ListState::default().with_selected(Some(app.config_cursor));
    let list = List::new(items)
        .block(Block::bordered().title(" 压缩配置：↑↓ 选择，Enter 修改/切换，Esc 返回 "))
        .highlight_style(Style::default().add_modifier(Modifier::REVERSED))
        .highlight_symbol("› ");
    frame.render_stateful_widget(list, area, &mut state);
}
```

`Engine` 用 `Box` 在线程间传递，避免 `Msg` 过大（Clippy `large_enum_variant`）。

- [ ] **Step 7: 运行测试确认通过**

Run: `cd rust; cargo test -p plcpak-tui`
Expected: PASS，5 个测试。

- [ ] **Step 8: 手动验收**

```powershell
cd rust; cargo build --release -p plcpak-tui
.\target\release\plcpak-tui.exe --version
.\target\release\plcpak-tui.exe
```

在 Windows Terminal 里逐项确认，并把结果写进提交说明：

1. 启动后显示 26×16 像素头像、`PLCPak TUI v2.0.0-alpha.1`、7z 路径。
2. 从资源管理器把一个测试文件夹拖进窗口，出现在队列里；路径带空格也只占一项。
3. F2 显示预览，`[将删]` 与 `[仅名字，默认保留]` 分开列出。
4. F4、F5 切换格式和预设，底栏同步变化；F5 后 `dev\compress-config.json` 里 `Preset` 改变。
5. Enter 开始后进度条在动，显示 MB/s；Esc 后 1 秒内回到队列界面，提示失败或取消。
6. 窗口高度不足 26 行时不显示头像，界面不错位。

- [ ] **Step 9: 提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cd ..
git add rust/Cargo.toml rust/Cargo.lock rust/crates/plcpak-tui
git commit -m "feat(rust): plcpak-tui 交互界面"
```

---

### Task 14: 基准数据、对比脚本与扫描基准

**Files:**
- Create: `rust/crates/plcpak-benchgen/Cargo.toml`, `rust/crates/plcpak-benchgen/src/main.rs`, `rust/bench/run-bench.ps1`, `rust/crates/plcpak-core/benches/scan.rs`, `rust/README.md`
- Modify: `rust/Cargo.toml`（members 加 `crates/plcpak-benchgen`），`rust/crates/plcpak-core/Cargo.toml`（加 `[[bench]]`）
- Create（运行后生成）：`docs/superpowers/bench/m1-results.md`

**Interfaces:**
- Consumes: `plcpak-cli.exe`、v1.0.75 `PLCPak.Cli.exe`（脚本内 `dotnet publish`）
- Produces: `plcpak-benchgen s1 --out <dir> --data <data_dir> [--files N] [--total-mb M]`、`plcpak-benchgen s2 --out <dir> [--gb G]`

- [ ] **Step 1: 生成器**

`rust/Cargo.toml` 的 `members` 改为：

```toml
members = ["crates/plcpak-core", "crates/plcpak-cli", "crates/plcpak-tui", "crates/plcpak-benchgen"]
```

`rust/crates/plcpak-benchgen/Cargo.toml`：

```toml
[package]
name = "plcpak-benchgen"
version.workspace = true
edition.workspace = true
publish = false

[dependencies]
anyhow.workspace = true
serde_json.workspace = true
sha2.workspace = true
hex.workspace = true
```

`rust/crates/plcpak-benchgen/src/main.rs`：

```rust
use std::fs;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use sha2::{Digest, Sha256};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn fill(&mut self, buf: &mut [u8]) {
        for chunk in buf.chunks_mut(8) {
            let v = self.next().to_le_bytes();
            chunk.copy_from_slice(&v[..chunk.len()]);
        }
    }
}

const WORDS: &[&str] = &["the", "game", "save", "level", "player", "item", "勇者", "魔王", "对话", "剧情", "背景", "音效", "data", "script", "event", "map"];

fn write_text(path: &Path, len: usize, rng: &mut Rng) -> Result<()> {
    let mut w = BufWriter::new(fs::File::create(path)?);
    let mut written = 0;
    while written < len {
        let word = WORDS[rng.below(WORDS.len() as u64) as usize];
        w.write_all(word.as_bytes())?;
        w.write_all(b" ")?;
        written += word.len() + 1;
    }
    Ok(())
}

fn write_random(path: &Path, len: usize, rng: &mut Rng) -> Result<()> {
    let mut w = BufWriter::new(fs::File::create(path)?);
    let mut buf = vec![0u8; 1 << 20];
    let mut left = len;
    while left > 0 {
        let n = left.min(buf.len());
        rng.fill(&mut buf[..n]);
        w.write_all(&buf[..n])?;
        left -= n;
    }
    Ok(())
}

fn arg(args: &[String], name: &str) -> Option<String> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1].clone())
}

/// S1：约 `files` 个文件、总量约 `total_mb` MB 的游戏目录；在数据目录写 20 个样本与一个样本目录，
/// 并在 S1 中植入 100 个样本副本、200 个同名同大小的诱饵和 10 个样本目录。
fn s1(out: &Path, data: &Path, files: usize, total_mb: usize) -> Result<()> {
    let mut rng = Rng(0x5eed_0001);
    let samples = data.join("AD-Samples");
    fs::create_dir_all(&samples)?;
    let mut sample_files = Vec::new();
    for i in 0..20 {
        let path = samples.join(format!("广告说明{i:02}.txt"));
        let len = 4096 + rng.below(2 * 1024 * 1024) as usize;
        write_random(&path, len, &mut rng)?;
        sample_files.push(path);
    }
    let folder = samples.join("老王论坛下载");
    fs::create_dir_all(&folder)?;
    write_random(&folder.join("请先阅读.url"), 512, &mut rng)?;
    let mut manifest_files = Vec::new();
    for path in sample_files.iter().chain([folder.join("请先阅读.url")].iter()) {
        let bytes = fs::read(path)?;
        manifest_files.push(serde_json::json!({
            "name": path.file_name().unwrap().to_string_lossy(),
            "sha256": hex::encode(Sha256::digest(&bytes)),
            "size": bytes.len(),
        }));
    }
    let manifest = serde_json::json!({ "version": 1, "folders": ["老王论坛下载"], "files": manifest_files });
    fs::write(samples.join("ad-manifest.json"), serde_json::to_vec_pretty(&manifest)?)?;

    fs::create_dir_all(out)?;
    let avg = (total_mb * 1024 * 1024) / files.max(1);
    for i in 0..files {
        let dir = out.join(format!("d{:03}", i % 400)).join(format!("s{:02}", i % 23));
        fs::create_dir_all(&dir)?;
        let len = (avg / 2 + rng.below(avg as u64) as usize).max(16);
        let path = dir.join(format!("f{i:06}.dat"));
        if i % 3 == 0 { write_text(&path, len, &mut rng)? } else { write_random(&path, len, &mut rng)? }
    }
    for i in 0..100 {
        let src = &sample_files[i % sample_files.len()];
        let dir = out.join(format!("d{:03}", rng.below(400))).join(format!("extra{i:03}"));
        fs::create_dir_all(&dir)?;
        fs::copy(src, dir.join(src.file_name().unwrap()))?;
    }
    for i in 0..200 {
        let src = &sample_files[i % sample_files.len()];
        let len = fs::metadata(src)?.len() as usize;
        let dir = out.join(format!("d{:03}", rng.below(400))).join(format!("decoy{i:03}"));
        fs::create_dir_all(&dir)?;
        write_random(&dir.join(src.file_name().unwrap()), len, &mut rng)?;
    }
    for i in 0..10 {
        let dir = out.join(format!("d{:03}", i * 37)).join("老王论坛下载");
        fs::create_dir_all(&dir)?;
        fs::copy(folder.join("请先阅读.url"), dir.join("请先阅读.url"))?;
    }
    fs::write(
        data.join("compress-config.json"),
        r#"{ "UseRecycleBin": false, "AdConfirmThreshold": 1000000, "UseScanCache": true }"#,
    )?;
    Ok(())
}

/// S2：`gb` GB，64 MB 一个文件，一半随机、一半文本。
fn s2(out: &Path, gb: usize) -> Result<()> {
    let mut rng = Rng(0x5eed_0002);
    fs::create_dir_all(out)?;
    let count = gb * 16;
    for i in 0..count {
        let path = out.join(format!("pack{i:04}.bin"));
        if i % 2 == 0 { write_random(&path, 64 << 20, &mut rng)? } else { write_text(&path, 64 << 20, &mut rng)? }
    }
    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let out = PathBuf::from(arg(&args, "--out").context("需要 --out")?);
    match args.first().map(String::as_str) {
        Some("s1") => {
            let data = PathBuf::from(arg(&args, "--data").context("需要 --data")?);
            let files = arg(&args, "--files").map(|v| v.parse()).transpose()?.unwrap_or(30_000);
            let total_mb = arg(&args, "--total-mb").map(|v| v.parse()).transpose()?.unwrap_or(2048);
            s1(&out, &data, files, total_mb)
        }
        Some("s2") => s2(&out, arg(&args, "--gb").map(|v| v.parse()).transpose()?.unwrap_or(10)),
        _ => bail!("用法: plcpak-benchgen s1 --out <dir> --data <data> [--files N] [--total-mb M] | s2 --out <dir> [--gb G]"),
    }
}
```

Run: `cd rust; cargo build --release -p plcpak-benchgen; .\target\release\plcpak-benchgen.exe s1 --out $env:TEMP\pb-test\s1 --data $env:TEMP\pb-test\data --files 300 --total-mb 20`
Expected：成功退出；`$env:TEMP\pb-test\data\AD-Samples\ad-manifest.json` 存在。然后 `.\target\release\plcpak-cli.exe -Preview -Json -Path $env:TEMP\pb-test\s1`（设 `$env:PLCPAK_DATA_DIR = "$env:TEMP\pb-test\data"`）的 `paths[0].matched` 为 `110`（100 个副本 + 10 个样本目录）。

- [ ] **Step 2: criterion 扫描基准**

在 `rust/crates/plcpak-core/Cargo.toml` 末尾加：

```toml
[[bench]]
name = "scan"
harness = false
```

`rust/crates/plcpak-core/benches/scan.rs`：

```rust
use std::fs;

use criterion::{Criterion, criterion_group, criterion_main};
use plcpak_core::cancel::CancelToken;
use plcpak_core::config::CompressConfig;
use plcpak_core::samples::AdSamples;
use plcpak_core::scan::scan;
use plcpak_core::store::Store;

fn bench_scan(c: &mut Criterion) {
    let dir = tempfile::tempdir().unwrap();
    let samples_dir = dir.path().join("AD-Samples");
    fs::create_dir_all(&samples_dir).unwrap();
    fs::write(samples_dir.join("广告.txt"), vec![1u8; 64 * 1024]).unwrap();
    let game = dir.path().join("game");
    for i in 0..3000 {
        let sub = game.join(format!("d{}", i % 50));
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join(format!("f{i}.dat")), [i as u8; 256]).unwrap();
        if i % 30 == 0 {
            fs::write(sub.join("广告.txt"), vec![1u8; 64 * 1024]).unwrap();
        }
    }
    let samples = AdSamples::load(&samples_dir, None).unwrap();
    let config = CompressConfig::default();
    let cancel = CancelToken::new();

    c.bench_function("scan_3000_no_cache", |b| {
        b.iter(|| scan(&game, Some(&samples), &config, None, &cancel).unwrap())
    });
    let mut store = Store::open_in_memory().unwrap();
    scan(&game, Some(&samples), &config, Some(&mut store), &cancel).unwrap();
    c.bench_function("scan_3000_warm_cache", |b| {
        b.iter(|| scan(&game, Some(&samples), &config, Some(&mut store), &cancel).unwrap())
    });
}

criterion_group!(benches, bench_scan);
criterion_main!(benches);
```

Run: `cd rust; cargo bench -p plcpak-core --bench scan`
Expected：两个基准都输出时间，`warm_cache` 不慢于 `no_cache`。

- [ ] **Step 3: 对比脚本**

`rust/bench/run-bench.ps1`：

```powershell
param(
    [string]$Root = (Join-Path $env:TEMP 'plcpak-bench'),
    [int]$S1Files = 30000,
    [int]$S1TotalMB = 2048,
    [int]$S2GB = 10,
    [int]$Runs = 3,
    [switch]$SkipS2
)
$ErrorActionPreference = 'Stop'
$repo = Resolve-Path (Join-Path $PSScriptRoot '..\..')
$rust = Join-Path $repo 'rust'

Write-Host '构建 v1.0.75 CLI 与 Rust CLI…'
$csApp = Join-Path $Root 'cs\app'
$csData = Join-Path $Root 'cs\data'
$rsData = Join-Path $Root 'rs-data'
dotnet publish (Join-Path $repo 'winui\src\PLCPak.Cli\PLCPak.Cli.csproj') -c Release -r win-x64 --self-contained true -o $csApp | Out-Null
Push-Location $rust
cargo build --release -p plcpak-cli -p plcpak-benchgen
Pop-Location
$rsExe = Join-Path $rust 'target\release\plcpak-cli.exe'
$csExe = Join-Path $csApp 'PLCPak.Cli.exe'
$gen = Join-Path $rust 'target\release\plcpak-benchgen.exe'

$s1 = Join-Path $Root 's1\game'
$s2 = Join-Path $Root 's2\pack'
if (-not (Test-Path $s1)) {
    Write-Host "生成 S1（$S1Files 个文件，约 $S1TotalMB MB）…"
    & $gen s1 --out $s1 --data $rsData --files $S1Files --total-mb $S1TotalMB
}
if (-not $SkipS2 -and -not (Test-Path $s2)) {
    Write-Host "生成 S2（$S2GB GB）…"
    & $gen s2 --out $s2 --gb $S2GB
}

New-Item -ItemType Directory -Force $csData | Out-Null
Copy-Item (Join-Path $rsData 'AD-Samples') $csData -Recurse -Force
foreach ($d in @($csData, $rsData)) {
    Copy-Item (Join-Path $repo 'dev\7-Zip-Zstandard') $d -Recurse -Force
}
'{ "UseRecycleBin": false, "AdConfirmThreshold": 1000000, "UseScanCache": false }' | Set-Content -Encoding utf8 (Join-Path $csData 'compress-config.json')

function Measure-Median([scriptblock]$Block, [scriptblock]$Before = {}) {
    $times = @()
    for ($i = 0; $i -lt $Runs; $i++) {
        & $Before
        $times += (Measure-Command $Block).TotalSeconds
    }
    ($times | Sort-Object)[[int][math]::Floor($times.Count / 2)]
}

function Rs([string[]]$a) { $env:PLCPAK_DATA_DIR = $rsData; & $rsExe @a | Out-Null; Remove-Item Env:PLCPAK_DATA_DIR }
function Cs([string[]]$a) { & $csExe @a | Out-Null }
function Clear-Outputs { Get-ChildItem (Split-Path $s2) -File | Remove-Item -Force }

$rows = @()
function Add-Row($name, $cs, $rs) {
    $script:rows += [pscustomobject]@{ 项 = $name; 'v1.0.75 (s)' = [math]::Round($cs, 2); 'Rust (s)' = [math]::Round($rs, 2); 倍数 = [math]::Round($cs / [math]::Max($rs, 0.001), 1) }
}

Write-Host '启动（--version × 10）…'
$csStart = (Measure-Median { 1..10 | ForEach-Object { Cs @('--version') } }) / 10
$rsStart = (Measure-Median { 1..10 | ForEach-Object { Rs @('--version') } }) / 10
Add-Row '进程启动' $csStart $rsStart

Write-Host 'S1 首次扫描…'
Cs @('-Preview', '-Json', '-Path', $s1); Rs @('-Preview', '-Json', '-Path', $s1)
$csScan = Measure-Median { Cs @('-Preview', '-Json', '-Path', $s1) }
$rsScan = Measure-Median { Rs @('-Preview', '-Json', '-Path', $s1) } { Remove-Item (Join-Path $rsData 'plcpak.db*') -Force -ErrorAction SilentlyContinue }
Add-Row 'S1 首次扫描' $csScan $rsScan

Write-Host 'S1 重复预览…'
Rs @('-Preview', '-Json', '-Path', $s1)
$rsRepeat = Measure-Median { Rs @('-Preview', '-Json', '-Path', $s1) }
Add-Row 'S1 重复预览（v1.0.75 关闭缓存）' $csScan $rsRepeat

if (-not $SkipS2) {
    Write-Host 'S2 7z（v1.0.75 参数 vs Rust 最小体积 / 极速）…'
    $cs7z = Measure-Median { Cs @('-Compress', '-Format', '7z', '-Force', '-Path', $s2) } { Clear-Outputs }
    $rs7zSmall = Measure-Median { Rs @('-Compress', '-Format', '7z', '-Preset', 'smallest', '-Force', '-Path', $s2) } { Clear-Outputs }
    $rs7zFast = Measure-Median { Rs @('-Compress', '-Format', '7z', '-Preset', 'fastest', '-Force', '-Path', $s2) } { Clear-Outputs }
    $fastSize = (Get-ChildItem (Split-Path $s2) -File | Measure-Object Length -Sum).Sum
    Clear-Outputs; Cs @('-Compress', '-Format', '7z', '-Force', '-Path', $s2)
    $csSize = (Get-ChildItem (Split-Path $s2) -File | Measure-Object Length -Sum).Sum
    Add-Row 'S2 7z 最小体积' $cs7z $rs7zSmall
    Add-Row ("S2 7z 极速（体积 +{0:P0}）" -f (($fastSize - $csSize) / $csSize)) $cs7z $rs7zFast

    Write-Host 'S2 tar.zst…'
    $csTar = Measure-Median { Cs @('-Compress', '-Format', 'tar.zst', '-Force', '-Path', $s2) } { Clear-Outputs }
    $rsTar = Measure-Median { Rs @('-Compress', '-Format', 'tar.zst', '-Preset', 'smallest', '-Force', '-Path', $s2) } { Clear-Outputs }
    Add-Row 'S2 tar.zst（同级别）' $csTar $rsTar
    Clear-Outputs
}

$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name
$mem = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB)
$table = $rows | ConvertTo-Csv -NoTypeInformation | ConvertFrom-Csv
$md = @("# 里程碑 1 基准结果", "", "日期：$(Get-Date -Format 'yyyy-MM-dd HH:mm')；CPU：$cpu；内存：$mem GB；每项取 $Runs 次中位数。", "", "| 项 | v1.0.75 (s) | Rust (s) | 倍数 |", "|----|-------------|----------|------|")
foreach ($r in $table) { $md += "| $($r.项) | $($r.'v1.0.75 (s)') | $($r.'Rust (s)') | $($r.倍数)× |" }
$outFile = Join-Path $repo 'docs\superpowers\bench\m1-results.md'
New-Item -ItemType Directory -Force (Split-Path $outFile) | Out-Null
$md -join "`n" | Set-Content -Encoding utf8 $outFile
$rows | Format-Table -AutoSize
Write-Host "结果已写入 $outFile"
```

- [ ] **Step 4: 先用小规模跑通脚本**

Run（仓库根目录）：

```powershell
powershell -ExecutionPolicy Bypass -File rust\bench\run-bench.ps1 -Root $env:TEMP\plcpak-bench-small -S1Files 2000 -S1TotalMB 100 -S2GB 1 -Runs 1
```

Expected：脚本跑完，打印表格，生成 `docs\superpowers\bench\m1-results.md`。

- [ ] **Step 5: 正式基准**

Run：

```powershell
powershell -ExecutionPolicy Bypass -File rust\bench\run-bench.ps1
```

S2 的 7z「最小体积」在 10 GB 上可能要几十分钟，属正常。跑完后对照设计文档「速度目标」表逐项判断：

| 项 | 目标 |
|----|------|
| S1 首次扫描 | ≥ 10× |
| S1 重复预览 | ≥ 10× |
| S2 tar.zst | ≥ 2× |
| S2 7z 极速 | 约 10× |
| S2 7z 最小体积 | ≥ 1.0× |

未达标的项：在 `m1-results.md` 末尾写一段「未达标」，列出该项、实测倍数、`cargo bench` 或 Windows 性能分析器看到的瓶颈。**不要**通过改基准数据或改测量方式来凑数。

- [ ] **Step 6: README**

`rust/README.md`：

````markdown
# PLCPak Rust

里程碑 1：快速处理（去广告 + 压缩）的命令行与终端界面。设计见 `docs/superpowers/specs/2026-12-22-rust-rewrite-design.md`。

## 构建与测试

```powershell
cd rust
cargo test --workspace
cargo build --release
```

产物在 `rust\target\release\`：`plcpak-cli.exe`、`plcpak-tui.exe`。

## 用法

```powershell
.\target\release\plcpak-cli.exe "D:\游戏"                     # 去广告并压缩为 7z（预设读配置，默认均衡）
.\target\release\plcpak-cli.exe -Preview "D:\游戏"            # 只预览
.\target\release\plcpak-cli.exe -Format tar.zst -Preset fastest "D:\游戏"
.\target\release\plcpak-tui.exe                               # 交互界面
```

数据目录按 v1.0.75 规则查找（开发时为仓库 `dev\`），也可用环境变量 `PLCPAK_DATA_DIR` 指定。只按名字匹配的文件默认不删，加 `-IncludeNameOnly` 才删。

## 基准

```powershell
powershell -ExecutionPolicy Bypass -File rust\bench\run-bench.ps1
```

结果写入 `docs\superpowers\bench\m1-results.md`。
````

- [ ] **Step 7: 提交**

```powershell
cd rust; cargo fmt --all; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace; cd ..
git add rust/Cargo.toml rust/Cargo.lock rust/crates/plcpak-benchgen rust/crates/plcpak-core/Cargo.toml rust/crates/plcpak-core/benches/scan.rs rust/bench/run-bench.ps1 rust/README.md docs/superpowers/bench/m1-results.md
git commit -m "bench(rust): 基准数据生成、v1.0.75 对比脚本与里程碑 1 结果"
```

---

## 完成标准

- `cd rust; cargo fmt --all -- --check; cargo clippy --workspace --all-targets -- -D warnings; cargo test --workspace` 全部通过。
- GitHub Actions 的 `rust` 任务通过。
- 设计文档 bug 1–7、9 每条都有对应测试：bug 1 `bug1_same_name_different_content_png_is_kept`；bug 2 三个 `bug2_*`；bug 3 `bug3_cancel_kills_running_7z`；bug 4 `bug4_progress_is_reported_while_compressing`；bug 5 `bug5_cache_sees_new_ad_in_deep_subfolder`；bug 6 `bug6_deadline_marks_report_incomplete` 与 `oversize_candidate_is_name_only`；bug 7 `bug7_single_volume_is_renamed_without_size_threshold`；bug 9 `removes_selected_items_and_only_parents_it_emptied`。
- `docs/superpowers/bench/m1-results.md` 已生成，未达标项已写明原因。
- Task 13 Step 8 的六项手动检查结果写在 TUI 提交说明里。

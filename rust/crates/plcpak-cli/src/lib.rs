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
    if has_flag(
        args,
        &["-ShowConfig", "--show-config", "-SetConfig", "--set-config"],
    ) {
        return run_config(args, paths);
    }
    if has_flag(
        args,
        &[
            "-AddSample",
            "--add-sample",
            "-SyncManifest",
            "--sync-manifest",
            "-ListSamples",
            "--list-samples",
        ],
    ) {
        return run_samples(args, paths);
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
    println!(
        "{}",
        serde_json::to_string_pretty(&report).unwrap_or_default()
    );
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
    update_int(
        args,
        &["-VolumeSizeMB", "--volume-size"],
        "分卷大小",
        1,
        100_000,
        &mut any,
        &mut |v| c.volume_size_mb = v,
    )?;
    update_int(
        args,
        &["-AdConfirmThreshold", "--ad-confirm-threshold"],
        "广告确认阈值",
        0,
        1_000_000,
        &mut any,
        &mut |v| c.ad_confirm_threshold = v,
    )?;
    update_int(
        args,
        &["-AdScanTimeoutSec", "--ad-scan-timeout"],
        "扫描超时",
        1,
        86_400,
        &mut any,
        &mut |v| c.ad_scan_timeout_sec = v,
    )?;
    update_int(
        args,
        &["-CompressThreads", "--compress-threads"],
        "压缩线程",
        0,
        256,
        &mut any,
        &mut |v| c.compress_threads = v,
    )?;
    update_bool(
        args,
        &["-UseRecycleBin", "--use-recycle-bin"],
        "使用回收站",
        &mut any,
        &mut |v| c.use_recycle_bin = v,
    )?;
    update_bool(
        args,
        &["-PreviewBeforeClean", "--preview-before-clean"],
        "删除前预览",
        &mut any,
        &mut |v| c.preview_before_clean = v,
    )?;
    update_bool(
        args,
        &["-SkipStoreCompress", "--skip-store-compress"],
        "固实压缩(-ms=on)",
        &mut any,
        &mut |v| c.skip_store_compress = v,
    )?;
    if has_flag(args, &["-TempDir", "--temp-dir"]) {
        any = true;
        let raw = get_option(args, &["-TempDir", "--temp-dir"])
            .ok_or("错误: -TempDir 需要路径，或用 - 清空")?;
        c.temp_dir = if raw == "-" { String::new() } else { raw };
    }
    if has_flag(args, &["-Preset", "--preset"]) {
        any = true;
        let raw = get_option(args, &["-Preset", "--preset"]).unwrap_or_default();
        c.preset =
            Preset::parse(&raw).ok_or("错误: -Preset 只能是 fastest、balanced 或 smallest")?;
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
    println!(
        "压缩线程: {}",
        if c.compress_threads <= 0 {
            "自动".to_string()
        } else {
            c.compress_threads.to_string()
        }
    );
    println!("固实压缩(-ms=on): {}", yes_no(c.skip_store_compress));
    println!(
        "临时目录: {}",
        if c.temp_dir.trim().is_empty() {
            "(默认)"
        } else {
            c.temp_dir.as_str()
        }
    );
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
        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_default()
        );
    } else {
        println!("{}", cli_display_name());
        println!(
            "{}",
            if saving {
                "已保存压缩配置"
            } else {
                "压缩配置"
            }
        );
        print_config_summary(&config, &config_path);
    }
    if has_flag(
        args,
        &[
            "-Preview",
            "--preview",
            "-Clean",
            "--clean",
            "-Compress",
            "--compress",
        ],
    ) {
        eprintln!("压缩配置已处理。预览或压缩请单独运行。");
    }
    0
}

fn run_samples(args: &[String], paths: AppPaths) -> i32 {
    let json = has_flag(args, &["-Json", "--json"]);
    let adding = has_flag(args, &["-AddSample", "--add-sample"]);
    let syncing = has_flag(args, &["-SyncManifest", "--sync-manifest"]);
    let listing = has_flag(args, &["-ListSamples", "--list-samples"]);
    let mut engine = Engine::open(paths);
    let mut stats = None;
    if adding {
        let inputs = match collect_paths(args) {
            Ok(inputs) => inputs,
            Err(error) => {
                report_error(json, &[error]);
                return 1;
            }
        };
        if inputs.is_empty() {
            report_error(
                json,
                &["错误: -AddSample 需要至少一个文件或文件夹路径".into()],
            );
            return 1;
        }
        let paths: Vec<std::path::PathBuf> = inputs.iter().map(std::path::PathBuf::from).collect();
        match engine.import_samples(&paths) {
            Ok(result) => stats = Some(result),
            Err(e) => {
                report_error(json, &[format!("错误: 无法加入样本库 - {e}")]);
                return 1;
            }
        }
    } else if syncing {
        match engine.sync_manifest() {
            Ok(result) => stats = Some(result),
            Err(e) => {
                report_error(json, &[format!("错误: 无法同步样本清单 - {e}")]);
                return 1;
            }
        }
    }
    let counts = engine.sample_counts();
    if json {
        let report = serde_json::json!({
            "version": VERSION,
            "exitCode": 0,
            "samples": counts,
            "import": stats,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&report).unwrap_or_default()
        );
    } else {
        println!("{}", cli_display_name());
        if let Some(stats) = &stats {
            if adding {
                println!(
                    "已加入样本库：复制 {}，新增 {}，更新 {}，跳过 {}",
                    stats.copied, stats.added, stats.updated, stats.skipped
                );
            } else if syncing {
                println!(
                    "已同步样本清单：新增 {}，更新 {}，跳过 {}",
                    stats.added, stats.updated, stats.skipped
                );
            }
            for error in &stats.errors {
                eprintln!("[警告] {error}");
            }
        } else if listing {
            println!("样本库: {}", counts.root);
        }
        println!("样本文件 {}，广告文件夹 {}", counts.files, counts.folders);
    }
    if stats
        .as_ref()
        .is_some_and(|s| !s.errors.is_empty() && s.added == 0 && s.updated == 0)
    {
        1
    } else {
        0
    }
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
        report_error(
            json,
            &["错误: 请传入要处理的路径。例如 plcpak-cli.exe \"D:\\文件夹\"".into()],
        );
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
                report_error(
                    json,
                    &["错误: -Preset 只能是 fastest、balanced 或 smallest".into()],
                );
                return 1;
            }
        },
    };
    if compress && format.wants_7z() && engine.seven_zip.is_none() {
        let mut lines = vec!["错误: 找不到 7z.exe".to_string(), "已搜索:".to_string()];
        lines.extend(
            engine
                .paths
                .seven_zip_search_paths()
                .iter()
                .map(|p| format!("  {}", p.display())),
        );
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
        selected_rels: None,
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
  -AddSample <路径...>         把文件或文件夹复制进 AD-Samples 并更新清单
  -SyncManifest                按 AD-Samples 现有文件重写 ad-manifest.json
  -ListSamples                 查看样本库路径和数量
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

use std::path::PathBuf;
use std::sync::Mutex;

use plcpak_core::cancel::CancelToken;
use plcpak_core::compress::Format;
use plcpak_core::config::{CompressConfig, Preset};
use plcpak_core::events::{Progress, Sink};
use plcpak_core::paths::AppPaths;
use plcpak_core::pipeline::{Engine, Options};
use plcpak_core::samples::{ImportStats, SampleCounts};
use plcpak_core::scan::MatchKind;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, State};

struct AppState {
    engine: Mutex<Engine>,
    cancel: Mutex<CancelToken>,
}

struct EventSink {
    app: AppHandle,
}

impl Sink for EventSink {
    fn log(&self, line: &str) {
        let _ = self.app.emit("job-log", line.to_string());
    }

    fn progress(&self, progress: Progress) {
        let _ = self.app.emit("job-progress", progress);
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    version: String,
    data_root: String,
    seven_zip: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanItemDto {
    rel: String,
    is_dir: bool,
    kind: MatchKind,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScanDto {
    path: String,
    scanned: usize,
    incomplete: bool,
    items: Vec<ScanItemDto>,
    errors: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RunRequest {
    paths: Vec<String>,
    selected: Vec<SelectedPath>,
    format: String,
    preset: String,
    compress: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SelectedPath {
    path: String,
    rels: Vec<String>,
}

#[tauri::command]
fn app_info(state: State<AppState>) -> Result<AppInfo, String> {
    let engine = state.engine.lock().map_err(|e| e.to_string())?;
    Ok(AppInfo {
        version: plcpak_core::version::VERSION.to_string(),
        data_root: engine.paths.data_root.display().to_string(),
        seven_zip: engine.seven_zip.as_ref().map(|p| p.display().to_string()),
    })
}

#[tauri::command]
fn scan_path(state: State<AppState>, path: String) -> Result<ScanDto, String> {
    let mut engine = state.engine.lock().map_err(|e| e.to_string())?;
    let cancel = CancelToken::new();
    let report = engine
        .preview(PathBuf::from(&path).as_path(), &cancel)
        .map_err(|e| e.to_string())?;
    Ok(ScanDto {
        path,
        scanned: report.scanned,
        incomplete: report.incomplete,
        items: report
            .items
            .into_iter()
            .map(|item| ScanItemDto {
                rel: item.rel,
                is_dir: item.is_dir,
                kind: item.kind,
            })
            .collect(),
        errors: report.errors,
    })
}

#[tauri::command]
fn load_settings(state: State<AppState>) -> Result<CompressConfig, String> {
    let engine = state.engine.lock().map_err(|e| e.to_string())?;
    Ok(engine.config.clone())
}

#[tauri::command]
fn save_settings(state: State<AppState>, config: CompressConfig) -> Result<(), String> {
    let mut engine = state.engine.lock().map_err(|e| e.to_string())?;
    engine.config = config;
    engine.save_config().map_err(|e| e.to_string())
}

#[tauri::command]
fn cancel_job(state: State<AppState>) -> Result<(), String> {
    let cancel = state.cancel.lock().map_err(|e| e.to_string())?;
    cancel.cancel();
    Ok(())
}

fn dialog_paths(picked: Option<Vec<tauri_plugin_dialog::FilePath>>) -> Vec<String> {
    picked
        .unwrap_or_default()
        .into_iter()
        .filter_map(|path| path.into_path().ok())
        .map(|path| path.display().to_string())
        .collect()
}

#[tauri::command]
async fn pick_folders(app: AppHandle) -> Result<Vec<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let picked =
        tauri::async_runtime::spawn_blocking(move || app.dialog().file().blocking_pick_folders())
            .await
            .map_err(|e| e.to_string())?;
    Ok(dialog_paths(picked))
}

#[tauri::command]
async fn pick_files(app: AppHandle) -> Result<Vec<String>, String> {
    use tauri_plugin_dialog::DialogExt;
    let picked =
        tauri::async_runtime::spawn_blocking(move || app.dialog().file().blocking_pick_files())
            .await
            .map_err(|e| e.to_string())?;
    Ok(dialog_paths(picked))
}

#[tauri::command]
fn open_path(path: String) -> Result<(), String> {
    #[cfg(windows)]
    let mut command = std::process::Command::new("explorer");
    #[cfg(not(windows))]
    let mut command = std::process::Command::new("xdg-open");
    command.arg(&path).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn path_is_dir(path: String) -> bool {
    PathBuf::from(path).is_dir()
}

#[tauri::command]
fn sample_info(state: State<AppState>) -> Result<SampleCounts, String> {
    let engine = state.engine.lock().map_err(|e| e.to_string())?;
    Ok(engine.sample_counts())
}

#[tauri::command]
fn add_samples(state: State<AppState>, paths: Vec<String>) -> Result<ImportStats, String> {
    let mut engine = state.engine.lock().map_err(|e| e.to_string())?;
    let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
    engine.import_samples(&paths).map_err(|e| e.to_string())
}

#[tauri::command]
fn sync_samples(state: State<AppState>) -> Result<ImportStats, String> {
    let mut engine = state.engine.lock().map_err(|e| e.to_string())?;
    engine.sync_manifest().map_err(|e| e.to_string())
}

#[tauri::command]
fn run_job(
    app: AppHandle,
    state: State<AppState>,
    request: RunRequest,
) -> Result<serde_json::Value, String> {
    let format = Format::parse(&request.format).ok_or("格式只能是 7z、tar.zst 或 both")?;
    let preset = Preset::parse(&request.preset).ok_or("预设只能是极速、均衡或最小体积")?;
    let cancel = CancelToken::new();
    {
        let mut slot = state.cancel.lock().map_err(|e| e.to_string())?;
        *slot = cancel.clone();
    }
    let mut engine = state.engine.lock().map_err(|e| e.to_string())?;
    engine.reload_config();
    let sink = EventSink { app };
    let mut results = Vec::new();
    let mut exit = 0;
    for path in &request.paths {
        let rels = request
            .selected
            .iter()
            .find(|item| item.path == *path)
            .map(|item| item.rels.clone())
            .unwrap_or_default();
        let options = Options {
            preview: false,
            clean: true,
            compress: request.compress,
            force: true,
            format,
            preset,
            include_name_only: false,
            selected_rels: Some(rels),
        };
        let mut confirm = |_message: &str| true;
        let inputs = [PathBuf::from(path)];
        let (code, mut one) = engine.run(&inputs, &options, &mut confirm, &sink, &cancel);
        if code != 0 {
            exit = code;
        }
        results.append(&mut one);
        if cancel.is_cancelled() {
            break;
        }
    }
    Ok(serde_json::json!({ "exitCode": exit, "paths": results }))
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let engine = Engine::open(AppPaths::for_tool_executable());
            app.manage(AppState {
                engine: Mutex::new(engine),
                cancel: Mutex::new(CancelToken::new()),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            scan_path,
            load_settings,
            save_settings,
            cancel_job,
            open_path,
            pick_folders,
            pick_files,
            path_is_dir,
            sample_info,
            add_samples,
            sync_samples,
            run_job
        ])
        .run(tauri::generate_context!())
        .expect("启动 PLCPak 失败");
}

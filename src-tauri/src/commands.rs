use crate::cleaner;
use crate::models::{
    AppInfo, CleanRequest, CleanResult, DiskInfo, HistoryEntry, ProtectedPath, ScanResult,
    SecurityStatus, Settings,
};
use crate::path_safety;
use crate::platform;
use crate::rules;
use crate::scanner;
use crate::state::AppState;
use crate::storage;
use chrono::Local;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, State};
use uuid::Uuid;

#[allow(clippy::too_many_arguments)]
fn history_entry(
    kind: &str,
    started_at: String,
    bytes: u64,
    item_count: u64,
    status: &str,
    mode: Option<String>,
    platform: &str,
    rules_version: u32,
) -> HistoryEntry {
    HistoryEntry {
        id: Uuid::new_v4().to_string(),
        kind: kind.to_string(),
        started_at,
        finished_at: Local::now().to_rfc3339(),
        bytes,
        item_count,
        status: status.to_string(),
        mode,
        platform: platform.to_string(),
        rules_version,
    }
}

fn push_history(state: &AppState, entry: HistoryEntry) {
    let dir = state.data_dir();
    let Ok(mut history) = state.history.lock() else {
        return;
    };
    history.insert(0, entry);
    history.truncate(100);
    if let Err(error) = storage::save_history(&dir, &history) {
        log::warn!("save history failed: {error}");
    }
}

#[tauri::command]
pub fn get_app_info(state: State<'_, AppState>) -> Result<AppInfo, String> {
    let rule_file = rules::load_rules()?;
    Ok(AppInfo {
        name: "Win C Cleaner".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        platform: platform::current_platform().to_string(),
        is_admin: platform::is_admin(),
        rules_version: rule_file.version,
        rule_count: rule_file.rules.len(),
        data_dir: state.data_dir().to_string_lossy().to_string(),
    })
}

#[tauri::command]
pub fn get_disk_info() -> Result<DiskInfo, String> {
    Ok(platform::disk_info())
}

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    state
        .settings
        .lock()
        .map(|settings| settings.clone())
        .map_err(|_| "读取设置失败".to_string())
}

#[tauri::command]
pub fn save_settings(state: State<'_, AppState>, settings: Settings) -> Result<Settings, String> {
    storage::save_settings(&state.data_dir(), &settings)?;
    let mut current = state
        .settings
        .lock()
        .map_err(|_| "保存设置失败".to_string())?;
    *current = settings.clone();
    Ok(settings)
}

#[tauri::command]
pub fn get_history(state: State<'_, AppState>) -> Result<Vec<HistoryEntry>, String> {
    state
        .history
        .lock()
        .map(|history| history.clone())
        .map_err(|_| "读取历史失败".to_string())
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> Result<(), String> {
    let mut history = state
        .history
        .lock()
        .map_err(|_| "清空历史失败".to_string())?;
    history.clear();
    storage::save_history(&state.data_dir(), &history)
}

#[tauri::command]
pub fn get_protected_paths() -> Result<Vec<ProtectedPath>, String> {
    Ok(path_safety::protected_paths())
}

#[tauri::command]
pub fn get_security_status() -> Result<SecurityStatus, String> {
    Ok(platform::security_status())
}

#[tauri::command]
pub async fn scan(app: AppHandle, state: State<'_, AppState>) -> Result<ScanResult, String> {
    let settings = state
        .settings
        .lock()
        .map_err(|_| "读取设置失败".to_string())?
        .clone();
    state.cancel.store(false, Ordering::SeqCst);
    let cancel = state.cancel.clone();
    let app_for_scan = app.clone();
    let result =
        tauri::async_runtime::spawn_blocking(move || scanner::scan(app_for_scan, settings, cancel))
            .await
            .map_err(|error| format!("扫描任务失败: {error}"))??;

    if let Ok(mut current) = state.scan.lock() {
        *current = Some(result.clone());
    }

    push_history(
        &state,
        history_entry(
            "scan",
            result.started_at.clone(),
            result.bytes_found,
            result.items.len() as u64,
            "completed",
            None,
            &result.platform,
            result.rules_version,
        ),
    );

    Ok(result)
}

#[tauri::command]
pub fn cancel_scan(state: State<'_, AppState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub async fn clean(
    state: State<'_, AppState>,
    request: CleanRequest,
) -> Result<CleanResult, String> {
    let scan = state
        .scan
        .lock()
        .map_err(|_| "读取扫描结果失败".to_string())?
        .clone()
        .ok_or_else(|| "请先扫描后再清理".to_string())?;
    let settings = state
        .settings
        .lock()
        .map_err(|_| "读取设置失败".to_string())?
        .clone();

    let item_count = request.item_ids.len() as u64;
    let mode = request.mode.as_str().to_string();
    let request_for_clean = request.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        cleaner::clean(&scan, &settings, &request_for_clean)
    })
    .await
    .map_err(|error| format!("清理任务失败: {error}"))??;

    let status = if result.failed_count > 0 {
        "partial"
    } else {
        "completed"
    };
    push_history(
        &state,
        history_entry(
            "clean",
            Local::now().to_rfc3339(),
            result.processed_bytes,
            item_count,
            status,
            Some(mode),
            platform::current_platform(),
            rules::load_rules().map(|file| file.version).unwrap_or(0),
        ),
    );

    Ok(result)
}

#[tauri::command]
pub fn open_path(path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !path.exists() {
        return Err("路径不存在".to_string());
    }
    opener::open(&path).map_err(|error| format!("打开路径失败: {error}"))
}

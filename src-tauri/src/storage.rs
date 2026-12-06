use crate::models::{HistoryEntry, Settings};
use std::fs;
use std::path::Path;

const MAX_HISTORY: usize = 100;

fn settings_path(dir: &Path) -> std::path::PathBuf {
    dir.join("settings.json")
}

fn history_path(dir: &Path) -> std::path::PathBuf {
    dir.join("history.json")
}

pub fn ensure_dir(dir: &Path) -> Result<(), String> {
    fs::create_dir_all(dir).map_err(|error| format!("创建数据目录失败: {error}"))
}

pub fn load_settings(dir: &Path) -> Settings {
    let path = settings_path(dir);
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Settings>(&text) {
            Ok(settings) => settings,
            Err(error) => {
                log::warn!("settings.json parse failed: {error}");
                Settings::default()
            }
        },
        Err(_) => Settings::default(),
    }
}

pub fn save_settings(dir: &Path, settings: &Settings) -> Result<(), String> {
    ensure_dir(dir)?;
    let text = serde_json::to_string_pretty(settings)
        .map_err(|error| format!("序列化设置失败: {error}"))?;
    fs::write(settings_path(dir), text).map_err(|error| format!("保存设置失败: {error}"))
}

pub fn load_history(dir: &Path) -> Vec<HistoryEntry> {
    let path = history_path(dir);
    match fs::read_to_string(&path) {
        Ok(text) => match serde_json::from_str::<Vec<HistoryEntry>>(&text) {
            Ok(mut history) => {
                history.truncate(MAX_HISTORY);
                history
            }
            Err(error) => {
                log::warn!("history.json parse failed: {error}");
                Vec::new()
            }
        },
        Err(_) => Vec::new(),
    }
}

pub fn save_history(dir: &Path, history: &[HistoryEntry]) -> Result<(), String> {
    ensure_dir(dir)?;
    let text = serde_json::to_string_pretty(history)
        .map_err(|error| format!("序列化历史失败: {error}"))?;
    fs::write(history_path(dir), text).map_err(|error| format!("保存历史失败: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = Settings::default();
        settings.exclusions.push("~/keep-me".to_string());
        settings.use_trash = false;
        save_settings(dir.path(), &settings).unwrap();
        let loaded = load_settings(dir.path());
        assert_eq!(loaded.exclusions, settings.exclusions);
        assert!(!loaded.use_trash);
    }

    #[test]
    fn history_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let entry = HistoryEntry {
            id: "test".to_string(),
            kind: "scan".to_string(),
            started_at: "2026-01-01T00:00:00Z".to_string(),
            finished_at: "2026-01-01T00:00:01Z".to_string(),
            bytes: 1024,
            item_count: 2,
            status: "completed".to_string(),
            mode: None,
            platform: "windows".to_string(),
            rules_version: 1,
        };
        save_history(dir.path(), std::slice::from_ref(&entry)).unwrap();
        let loaded = load_history(dir.path());
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, "test");
    }
}

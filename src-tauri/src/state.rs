use crate::models::{HistoryEntry, ScanResult, Settings};
use crate::storage;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, OnceLock};
use tauri::{AppHandle, Manager};

pub struct AppState {
    pub scan: Mutex<Option<ScanResult>>,
    pub cancel: Arc<AtomicBool>,
    pub settings: Mutex<Settings>,
    pub history: Mutex<Vec<HistoryEntry>>,
    data_dir: OnceLock<PathBuf>,
}

impl AppState {
    pub fn new() -> Self {
        Self {
            scan: Mutex::new(None),
            cancel: Arc::new(AtomicBool::new(false)),
            settings: Mutex::new(Settings::default()),
            history: Mutex::new(Vec::new()),
            data_dir: OnceLock::new(),
        }
    }

    pub fn init(&self, app: &AppHandle) {
        let dir = app
            .path()
            .app_data_dir()
            .unwrap_or_else(|_| std::env::temp_dir().join("win-c-cleaner"));
        let _ = storage::ensure_dir(&dir);
        if let Ok(mut settings) = self.settings.lock() {
            *settings = storage::load_settings(&dir);
        }
        if let Ok(mut history) = self.history.lock() {
            *history = storage::load_history(&dir);
        }
        let _ = self.data_dir.set(dir);
    }

    pub fn data_dir(&self) -> PathBuf {
        self.data_dir
            .get()
            .cloned()
            .unwrap_or_else(|| std::env::temp_dir().join("win-c-cleaner"))
    }
}

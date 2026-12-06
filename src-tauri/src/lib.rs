mod cleaner;
mod commands;
mod models;
mod path_safety;
mod platform;
mod rules;
mod scanner;
mod state;
mod storage;

use commands::{
    cancel_scan, clean, clear_history, get_app_info, get_disk_info, get_history,
    get_protected_paths, get_security_status, get_settings, open_path, save_settings, scan,
};
use state::AppState;
use tauri::Manager;

pub fn run() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    tauri::Builder::default()
        .manage(AppState::new())
        .setup(|app| {
            let state = app.state::<AppState>();
            state.init(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            get_disk_info,
            get_settings,
            save_settings,
            get_history,
            clear_history,
            get_protected_paths,
            get_security_status,
            scan,
            cancel_scan,
            clean,
            open_path
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

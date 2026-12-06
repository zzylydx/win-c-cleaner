import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppInfo,
  CleanRequest,
  CleanResult,
  DiskInfo,
  HistoryEntry,
  ProtectedPath,
  ScanProgress,
  ScanResult,
  SecurityStatus,
  Settings,
} from "./types";

export const api = {
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  getDiskInfo: () => invoke<DiskInfo>("get_disk_info"),
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  getHistory: () => invoke<HistoryEntry[]>("get_history"),
  clearHistory: () => invoke<void>("clear_history"),
  getProtectedPaths: () => invoke<ProtectedPath[]>("get_protected_paths"),
  getSecurityStatus: () => invoke<SecurityStatus>("get_security_status"),
  scan: () => invoke<ScanResult>("scan"),
  cancelScan: () => invoke<void>("cancel_scan"),
  clean: (request: CleanRequest) => invoke<CleanResult>("clean", { request }),
  openPath: (path: string) => invoke<void>("open_path", { path }),
  onScanProgress: (handler: (progress: ScanProgress) => void): Promise<UnlistenFn> =>
    listen<ScanProgress>("scan-progress", (event) => handler(event.payload)),
};

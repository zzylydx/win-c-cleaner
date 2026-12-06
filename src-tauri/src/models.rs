use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Risk {
    Safe,
    Review,
    Protected,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub name: String,
    pub category: String,
    pub risk: Risk,
    pub platforms: Vec<String>,
    #[serde(default)]
    pub default_selected: bool,
    pub paths: Vec<String>,
    #[serde(default)]
    pub requires_admin: bool,
    #[serde(default)]
    pub process_guard: Vec<String>,
    #[serde(default)]
    pub min_age_days: u64,
    #[serde(default)]
    pub min_size_mb: u64,
    pub impact: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RuleFile {
    pub version: u32,
    pub rules: Vec<Rule>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct DiskInfo {
    pub mount: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    pub used_bytes: u64,
    pub free_percent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanItem {
    pub id: String,
    pub rule_id: String,
    pub name: String,
    pub category: String,
    pub risk: Risk,
    pub paths: Vec<String>,
    pub size: u64,
    pub file_count: u64,
    pub last_modified: Option<String>,
    pub impact: String,
    pub default_selected: bool,
    pub selectable: bool,
    pub blocked_reason: Option<String>,
    pub requires_admin: bool,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub session_id: String,
    pub started_at: String,
    pub finished_at: String,
    pub duration_ms: u64,
    pub files_scanned: u64,
    pub skipped_count: u64,
    pub bytes_found: u64,
    pub items: Vec<ScanItem>,
    pub disk: DiskInfo,
    pub rules_version: u32,
    pub platform: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanProgress {
    pub phase: String,
    pub current_rule: String,
    pub files_scanned: u64,
    pub bytes_found: u64,
    pub rule_index: usize,
    pub rule_total: usize,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CleanMode {
    Recycle,
    Permanent,
}

impl CleanMode {
    pub fn as_str(self) -> &'static str {
        match self {
            CleanMode::Recycle => "recycle",
            CleanMode::Permanent => "permanent",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanRequest {
    pub item_ids: Vec<String>,
    pub mode: CleanMode,
    pub confirmation: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanAction {
    pub item_id: String,
    pub path: String,
    pub status: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanResult {
    pub processed_bytes: u64,
    pub deleted_count: u64,
    pub skipped_count: u64,
    pub failed_count: u64,
    pub actions: Vec<CleanAction>,
    pub disk: DiskInfo,
    pub mode: CleanMode,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub id: String,
    pub kind: String,
    pub started_at: String,
    pub finished_at: String,
    pub bytes: u64,
    pub item_count: u64,
    pub status: String,
    pub mode: Option<String>,
    pub platform: String,
    pub rules_version: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    #[serde(default)]
    pub exclusions: Vec<String>,
    #[serde(default = "default_true")]
    pub use_trash: bool,
    #[serde(default = "default_true")]
    pub show_report: bool,
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default)]
    pub allow_admin: bool,
}

fn default_true() -> bool {
    true
}

fn default_language() -> String {
    "zh-CN".to_string()
}

fn default_theme() -> String {
    "system".to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            exclusions: Vec::new(),
            use_trash: true,
            show_report: true,
            language: default_language(),
            theme: default_theme(),
            allow_admin: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    pub name: String,
    pub version: String,
    pub platform: String,
    pub is_admin: bool,
    pub rules_version: u32,
    pub rule_count: usize,
    pub data_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtectedPath {
    pub path: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecurityStatus {
    pub software: Vec<String>,
    pub note: String,
}

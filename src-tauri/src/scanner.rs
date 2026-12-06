use crate::models::{Risk, Rule, ScanItem, ScanProgress, ScanResult, Settings};
use crate::path_safety::{
    canonicalize_lenient, expand_pattern, expand_rule_paths, is_protected, is_reparse_point,
    is_within,
};
use crate::platform;
use crate::rules;
use chrono::{DateTime, Local};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use sysinfo::{ProcessExt, System, SystemExt};
use tauri::{AppHandle, Emitter};
use uuid::Uuid;
use walkdir::WalkDir;

#[derive(Debug, Default, Clone)]
pub struct PathStats {
    pub size: u64,
    pub files: u64,
    pub skipped: u64,
    pub last_modified: Option<SystemTime>,
}

fn normalized_process_name(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    lower.strip_suffix(".exe").unwrap_or(&lower).to_string()
}

fn running_processes() -> HashSet<String> {
    let mut system = System::new_all();
    system.refresh_processes();
    system
        .processes()
        .values()
        .map(|process| normalized_process_name(process.name()))
        .collect()
}

fn is_excluded(path: &Path, exclusions: &[PathBuf]) -> bool {
    exclusions.iter().any(|excluded| is_within(path, excluded))
}

/// Read-only measurement of a set of paths. Never deletes or modifies files.
pub fn measure_paths<F>(
    paths: &[PathBuf],
    min_age_days: u64,
    exclusions: &[PathBuf],
    cancel: Option<&AtomicBool>,
    mut on_progress: F,
) -> Result<PathStats, String>
where
    F: FnMut(u64, u64),
{
    let cutoff = if min_age_days == 0 {
        None
    } else {
        SystemTime::now().checked_sub(Duration::from_secs(min_age_days * 86_400))
    };
    let mut stats = PathStats::default();

    for path in paths {
        if let Some(cancel) = cancel {
            if cancel.load(Ordering::Relaxed) {
                return Err("扫描已取消".to_string());
            }
        }
        if is_excluded(path, exclusions) || is_protected(path).is_some() || is_reparse_point(path) {
            stats.skipped += 1;
            continue;
        }

        let metadata = match std::fs::symlink_metadata(path) {
            Ok(metadata) => metadata,
            Err(_) => {
                stats.skipped += 1;
                continue;
            }
        };

        if metadata.is_file() {
            if let Some(cutoff) = cutoff {
                if metadata
                    .modified()
                    .map(|time| time > cutoff)
                    .unwrap_or(false)
                {
                    continue;
                }
            }
            stats.size = stats.size.saturating_add(metadata.len());
            stats.files += 1;
            if let Ok(modified) = metadata.modified() {
                stats.last_modified = Some(match stats.last_modified {
                    Some(current) if current >= modified => current,
                    _ => modified,
                });
            }
            on_progress(stats.files, stats.size);
            continue;
        }

        if !metadata.is_dir() {
            stats.skipped += 1;
            continue;
        }

        let walker = WalkDir::new(path)
            .follow_links(false)
            .into_iter()
            .filter_entry(|entry| {
                let entry_path = entry.path();
                !is_reparse_point(entry_path)
                    && !is_excluded(entry_path, exclusions)
                    && is_protected(entry_path).is_none()
            });

        for entry in walker {
            if let Some(cancel) = cancel {
                if cancel.load(Ordering::Relaxed) {
                    return Err("扫描已取消".to_string());
                }
            }
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    stats.skipped += 1;
                    continue;
                }
            };
            if !entry.file_type().is_file() {
                continue;
            }
            let file_metadata = match entry.metadata() {
                Ok(metadata) => metadata,
                Err(_) => {
                    stats.skipped += 1;
                    continue;
                }
            };
            if let Some(cutoff) = cutoff {
                if file_metadata
                    .modified()
                    .map(|time| time > cutoff)
                    .unwrap_or(false)
                {
                    continue;
                }
            }
            stats.size = stats.size.saturating_add(file_metadata.len());
            stats.files += 1;
            if let Ok(modified) = file_metadata.modified() {
                stats.last_modified = Some(match stats.last_modified {
                    Some(current) if current >= modified => current,
                    _ => modified,
                });
            }
            on_progress(stats.files, stats.size);
        }
    }

    Ok(stats)
}

fn format_time(time: Option<SystemTime>) -> Option<String> {
    time.map(|value| {
        let datetime: DateTime<Local> = value.into();
        datetime.to_rfc3339()
    })
}

pub fn scan(
    app: AppHandle,
    settings: Settings,
    cancel: Arc<AtomicBool>,
) -> Result<ScanResult, String> {
    let started = Instant::now();
    let started_at = Local::now().to_rfc3339();
    let platform_name = platform::current_platform();
    let rule_file = rules::load_rules()?;
    let rules: Vec<Rule> = rule_file
        .rules
        .into_iter()
        .filter(|rule| {
            rule.platforms
                .iter()
                .any(|item| item == platform_name || item == "all")
        })
        .collect();

    let exclusions: Vec<PathBuf> = settings
        .exclusions
        .iter()
        .filter_map(|pattern| expand_pattern(pattern).ok())
        .map(|value| canonicalize_lenient(Path::new(&value)))
        .collect();

    let running = running_processes();
    let counters = Arc::new((AtomicU64::new(0), AtomicU64::new(0)));
    let total_rules = rules.len();
    let mut items = Vec::new();
    let mut skipped_count = 0u64;
    let mut bytes_found = 0u64;

    for (index, rule) in rules.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err("扫描已取消".to_string());
        }

        let paths = expand_rule_paths(rule);
        if paths.is_empty() {
            continue;
        }

        let last_emit = Arc::new(std::sync::Mutex::new(Instant::now()));
        let app_for_progress = app.clone();
        let rule_name = rule.name.clone();
        let counters_for_progress = counters.clone();
        let path_stats = measure_paths(
            &paths,
            rule.min_age_days,
            &exclusions,
            Some(&cancel),
            |files, bytes| {
                let mut last = last_emit.lock().unwrap();
                if last.elapsed() < Duration::from_millis(180) {
                    return;
                }
                *last = Instant::now();
                let progress = ScanProgress {
                    phase: "scanning".to_string(),
                    current_rule: rule_name.clone(),
                    files_scanned: counters_for_progress.0.load(Ordering::Relaxed) + files,
                    bytes_found: counters_for_progress.1.load(Ordering::Relaxed) + bytes,
                    rule_index: index + 1,
                    rule_total: total_rules,
                };
                let _ = app_for_progress.emit("scan-progress", progress);
            },
        )?;

        counters.0.fetch_add(path_stats.files, Ordering::Relaxed);
        counters.1.fetch_add(path_stats.size, Ordering::Relaxed);
        skipped_count = skipped_count.saturating_add(path_stats.skipped);
        bytes_found = bytes_found.saturating_add(path_stats.size);

        let process_block = rule
            .process_guard
            .iter()
            .find(|process| running.contains(&normalized_process_name(process)));

        let mut blocked_reason = None;
        if rule.requires_admin && !settings.allow_admin {
            blocked_reason = Some("需要管理员权限（P1 功能，当前版本不执行）".to_string());
        } else if rule.requires_admin && !platform::is_admin() {
            blocked_reason = Some("需要管理员权限".to_string());
        } else if let Some(process) = process_block {
            blocked_reason = Some(format!("检测到 {process} 正在运行，请关闭后重新扫描"));
        } else if path_stats.files == 0 {
            blocked_reason = Some("未发现可清理文件".to_string());
        }

        let selectable =
            rule.risk != Risk::Protected && blocked_reason.is_none() && path_stats.files > 0;
        let min_size = rule.min_size_mb.saturating_mul(1024 * 1024);
        let default_selected = rule.default_selected
            && rule.risk == Risk::Safe
            && selectable
            && path_stats.size >= min_size;

        let _ = app.emit(
            "scan-progress",
            ScanProgress {
                phase: "scanning".to_string(),
                current_rule: rule.name.clone(),
                files_scanned: counters.0.load(Ordering::Relaxed),
                bytes_found: counters.1.load(Ordering::Relaxed),
                rule_index: index + 1,
                rule_total: total_rules,
            },
        );

        items.push(ScanItem {
            id: rule.id.clone(),
            rule_id: rule.id.clone(),
            name: rule.name.clone(),
            category: rule.category.clone(),
            risk: rule.risk,
            paths: paths
                .iter()
                .map(|path| path.to_string_lossy().to_string())
                .collect(),
            size: path_stats.size,
            file_count: path_stats.files,
            last_modified: format_time(path_stats.last_modified),
            impact: rule.impact.clone(),
            default_selected,
            selectable,
            blocked_reason,
            requires_admin: rule.requires_admin,
            note: rule.note.clone(),
        });
    }

    if cancel.load(Ordering::Relaxed) {
        return Err("扫描已取消".to_string());
    }

    let finished_at = Local::now().to_rfc3339();
    let duration_ms = started.elapsed().as_millis() as u64;
    let result = ScanResult {
        session_id: Uuid::new_v4().to_string(),
        started_at,
        finished_at,
        duration_ms,
        files_scanned: counters.0.load(Ordering::Relaxed),
        skipped_count,
        bytes_found,
        items,
        disk: platform::disk_info(),
        rules_version: rule_file.version,
        platform: platform_name.to_string(),
    };

    let _ = app.emit(
        "scan-progress",
        ScanProgress {
            phase: "done".to_string(),
            current_rule: "扫描完成".to_string(),
            files_scanned: result.files_scanned,
            bytes_found: result.bytes_found,
            rule_index: total_rules,
            rule_total: total_rules,
        },
    );

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn measures_files_and_directories() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("cache");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("a.bin"), vec![0u8; 100]).unwrap();
        fs::write(root.join("sub").join("b.bin"), vec![0u8; 200]).unwrap();

        let stats =
            measure_paths(&[root], 0, &[], Some(&AtomicBool::new(false)), |_, _| {}).unwrap();
        assert_eq!(stats.files, 2);
        assert_eq!(stats.size, 300);
    }

    #[test]
    fn respects_exclusions() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("cache");
        fs::create_dir_all(root.join("keep")).unwrap();
        fs::write(root.join("drop.bin"), vec![0u8; 100]).unwrap();
        fs::write(root.join("keep").join("keep.bin"), vec![0u8; 200]).unwrap();

        let stats = measure_paths(
            std::slice::from_ref(&root),
            0,
            &[root.join("keep")],
            None,
            |_, _| {},
        )
        .unwrap();
        assert_eq!(stats.files, 1);
        assert_eq!(stats.size, 100);
    }

    #[test]
    fn cancellation_is_honored() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("cache");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.bin"), vec![0u8; 10]).unwrap();
        let cancel = AtomicBool::new(true);
        let result = measure_paths(&[root], 0, &[], Some(&cancel), |_, _| {});
        assert!(result.is_err());
    }

    #[cfg(unix)]
    #[test]
    fn does_not_follow_symlinks() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("cache");
        let outside = dir.path().join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("secret.bin"), vec![0u8; 500]).unwrap();
        symlink(&outside, root.join("link")).unwrap();

        let stats = measure_paths(&[root], 0, &[], None, |_, _| {}).unwrap();
        assert_eq!(stats.files, 0);
        assert_eq!(stats.size, 0);
    }
}

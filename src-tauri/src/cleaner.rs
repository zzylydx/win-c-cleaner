use crate::models::{CleanAction, CleanMode, CleanRequest, CleanResult, ScanResult, Settings};
use crate::path_safety::{
    expand_pattern, expand_rule_paths, is_protected, is_reparse_point, is_within,
    validate_delete_target,
};
use crate::platform;
use crate::rules;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;
use walkdir::WalkDir;

fn validate_confirmation(request: &CleanRequest) -> Result<(), String> {
    match request.mode {
        CleanMode::Recycle if request.confirmation != "清理" => {
            Err("请确认清理操作：回收站模式需要输入“清理”".to_string())
        }
        CleanMode::Permanent if request.confirmation != "永久删除" => {
            Err("永久删除需要输入“永久删除”".to_string())
        }
        _ => Ok(()),
    }
}

fn path_size(path: &Path) -> u64 {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(_) => return 0,
    };
    if metadata.is_file() {
        return metadata.len();
    }
    if !metadata.is_dir() || is_reparse_point(path) {
        return 0;
    }
    WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| !is_reparse_point(entry.path()))
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_file())
        .filter_map(|entry| entry.metadata().ok())
        .map(|metadata| metadata.len())
        .sum()
}

fn delete_tree(path: &Path) -> Result<(), String> {
    if is_reparse_point(path) {
        return Err("目标是符号链接/junction，已跳过".to_string());
    }
    let metadata = fs::symlink_metadata(path).map_err(|error| format!("读取目标失败: {error}"))?;
    if metadata.is_file() {
        return fs::remove_file(path).map_err(|error| format!("删除文件失败: {error}"));
    }
    if !metadata.is_dir() {
        return Err("目标不是普通文件或目录".to_string());
    }

    let entries: Vec<walkdir::DirEntry> = WalkDir::new(path)
        .follow_links(false)
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("遍历目标失败: {error}"))?;

    if entries.iter().any(|entry| is_reparse_point(entry.path())) {
        return Err("目标树包含符号链接/junction，已跳过".to_string());
    }

    let mut first_error: Option<String> = None;
    for entry in entries.iter().rev() {
        let result = if entry.file_type().is_dir() {
            fs::remove_dir(entry.path())
        } else {
            fs::remove_file(entry.path())
        };
        if let Err(error) = result {
            if first_error.is_none() {
                first_error = Some(format!("{}: {error}", entry.path().display()));
            }
        }
    }

    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn remove_target(path: &Path, mode: CleanMode) -> Result<(), String> {
    match mode {
        CleanMode::Recycle => {
            trash::delete(path).map_err(|error| format!("移入回收站失败: {error}"))
        }
        CleanMode::Permanent => delete_tree(path),
    }
}

fn push_action(
    actions: &mut Vec<CleanAction>,
    item_id: &str,
    path: &Path,
    status: &str,
    error: Option<String>,
) {
    actions.push(CleanAction {
        item_id: item_id.to_string(),
        path: path.to_string_lossy().to_string(),
        status: status.to_string(),
        error,
    });
}

pub fn clean(
    scan: &ScanResult,
    settings: &Settings,
    request: &CleanRequest,
) -> Result<CleanResult, String> {
    validate_confirmation(request)?;
    if request.item_ids.is_empty() {
        return Err("没有选择任何清理项".to_string());
    }

    let started = Instant::now();
    let selected: HashSet<&str> = request.item_ids.iter().map(String::as_str).collect();
    let exclusions: Vec<PathBuf> = settings
        .exclusions
        .iter()
        .filter_map(|pattern| expand_pattern(pattern).ok())
        .map(|value| crate::path_safety::canonicalize_lenient(Path::new(&value)))
        .collect();

    let mut actions = Vec::new();
    let mut processed_bytes = 0u64;
    let mut deleted_count = 0u64;
    let mut skipped_count = 0u64;
    let mut failed_count = 0u64;

    for item in scan
        .items
        .iter()
        .filter(|item| selected.contains(item.id.as_str()))
    {
        if !item.selectable {
            skipped_count += 1;
            push_action(
                &mut actions,
                &item.id,
                Path::new(item.paths.first().map(String::as_str).unwrap_or("")),
                "skipped",
                Some(
                    item.blocked_reason
                        .clone()
                        .unwrap_or_else(|| "该项当前不可清理".to_string()),
                ),
            );
            continue;
        }
        if item.requires_admin {
            skipped_count += 1;
            push_action(
                &mut actions,
                &item.id,
                Path::new(item.paths.first().map(String::as_str).unwrap_or("")),
                "skipped",
                Some("需要管理员权限（P1 功能）".to_string()),
            );
            continue;
        }

        let rule = match rules::rule_by_id(&item.rule_id) {
            Some(rule) => rule,
            None => {
                failed_count += 1;
                push_action(
                    &mut actions,
                    &item.id,
                    Path::new(""),
                    "failed",
                    Some("找不到对应的清理规则".to_string()),
                );
                continue;
            }
        };
        let rule_roots = expand_rule_paths(&rule);
        if rule_roots.is_empty() {
            skipped_count += 1;
            push_action(
                &mut actions,
                &item.id,
                Path::new(""),
                "skipped",
                Some("规则路径已不存在".to_string()),
            );
            continue;
        }

        for path_text in &item.paths {
            let root = PathBuf::from(path_text);
            if !root.exists() {
                skipped_count += 1;
                push_action(
                    &mut actions,
                    &item.id,
                    &root,
                    "skipped",
                    Some("路径已不存在".to_string()),
                );
                continue;
            }
            if is_protected(&root).is_some() || is_reparse_point(&root) {
                skipped_count += 1;
                push_action(
                    &mut actions,
                    &item.id,
                    &root,
                    "skipped",
                    Some("受保护路径或重解析点".to_string()),
                );
                continue;
            }

            let metadata = match fs::symlink_metadata(&root) {
                Ok(metadata) => metadata,
                Err(error) => {
                    failed_count += 1;
                    push_action(
                        &mut actions,
                        &item.id,
                        &root,
                        "failed",
                        Some(format!("读取路径失败: {error}")),
                    );
                    continue;
                }
            };

            let targets: Vec<PathBuf> = if metadata.is_file() {
                vec![root.clone()]
            } else if metadata.is_dir() {
                match fs::read_dir(&root) {
                    Ok(entries) => entries
                        .filter_map(Result::ok)
                        .map(|entry| entry.path())
                        .collect(),
                    Err(error) => {
                        failed_count += 1;
                        push_action(
                            &mut actions,
                            &item.id,
                            &root,
                            "failed",
                            Some(format!("读取目录失败: {error}")),
                        );
                        continue;
                    }
                }
            } else {
                skipped_count += 1;
                push_action(
                    &mut actions,
                    &item.id,
                    &root,
                    "skipped",
                    Some("不是普通文件或目录".to_string()),
                );
                continue;
            };

            for target in targets {
                if !is_within(&target, &root) {
                    skipped_count += 1;
                    push_action(
                        &mut actions,
                        &item.id,
                        &target,
                        "skipped",
                        Some("目标越出规则根目录".to_string()),
                    );
                    continue;
                }
                if is_reparse_point(&target) {
                    skipped_count += 1;
                    push_action(
                        &mut actions,
                        &item.id,
                        &target,
                        "skipped",
                        Some("符号链接/junction，已跳过".to_string()),
                    );
                    continue;
                }
                if let Err(error) = validate_delete_target(&target, &rule_roots, &exclusions) {
                    skipped_count += 1;
                    push_action(&mut actions, &item.id, &target, "skipped", Some(error));
                    continue;
                }

                let target_bytes = path_size(&target);
                match remove_target(&target, request.mode) {
                    Ok(()) => {
                        deleted_count += 1;
                        processed_bytes = processed_bytes.saturating_add(target_bytes);
                        push_action(&mut actions, &item.id, &target, "deleted", None);
                    }
                    Err(error) => {
                        failed_count += 1;
                        push_action(&mut actions, &item.id, &target, "failed", Some(error));
                    }
                }
            }
        }
    }

    Ok(CleanResult {
        processed_bytes,
        deleted_count,
        skipped_count,
        failed_count,
        actions,
        disk: platform::disk_info(),
        mode: request.mode,
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Risk;

    fn request(mode: CleanMode, confirmation: &str) -> CleanRequest {
        CleanRequest {
            item_ids: vec!["x".to_string()],
            mode,
            confirmation: confirmation.to_string(),
        }
    }

    #[test]
    fn confirmation_is_required() {
        assert!(validate_confirmation(&request(CleanMode::Recycle, "清理")).is_ok());
        assert!(validate_confirmation(&request(CleanMode::Recycle, "")).is_err());
        assert!(validate_confirmation(&request(CleanMode::Permanent, "永久删除")).is_ok());
        assert!(validate_confirmation(&request(CleanMode::Permanent, "清理")).is_err());
    }

    #[test]
    fn permanent_delete_removes_tree() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("cache");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("a.bin"), vec![0u8; 10]).unwrap();
        fs::write(root.join("sub").join("b.bin"), vec![0u8; 20]).unwrap();

        delete_tree(&root).unwrap();
        assert!(!root.exists());
    }

    #[cfg(unix)]
    #[test]
    fn permanent_delete_refuses_symlink_tree() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("cache");
        let outside = dir.path().join("outside");
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(outside.join("keep.bin"), vec![0u8; 20]).unwrap();
        symlink(&outside, root.join("link")).unwrap();

        assert!(delete_tree(&root).is_err());
        assert!(outside.join("keep.bin").exists());
    }

    #[test]
    fn path_size_sums_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("cache");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.bin"), vec![0u8; 7]).unwrap();
        fs::write(root.join("b.bin"), vec![0u8; 5]).unwrap();
        assert_eq!(path_size(&root), 12);
    }

    #[test]
    fn empty_selection_is_rejected() {
        let scan = ScanResult {
            session_id: "s".to_string(),
            started_at: "t".to_string(),
            finished_at: "t".to_string(),
            duration_ms: 0,
            files_scanned: 0,
            skipped_count: 0,
            bytes_found: 0,
            items: Vec::new(),
            disk: Default::default(),
            rules_version: 1,
            platform: "windows".to_string(),
        };
        let req = CleanRequest {
            item_ids: Vec::new(),
            mode: CleanMode::Recycle,
            confirmation: "清理".to_string(),
        };
        assert!(clean(&scan, &Settings::default(), &req).is_err());
    }

    #[test]
    fn risk_enum_round_trips() {
        let json = serde_json::to_string(&Risk::Review).unwrap();
        assert_eq!(json, "\"review\"");
    }
}

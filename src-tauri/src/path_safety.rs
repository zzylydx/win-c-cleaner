use crate::models::{ProtectedPath, Rule};
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

/// Expand `%VAR%`, `${VAR}` and a leading `~` in a rule path.
pub fn expand_pattern(input: &str) -> Result<String, String> {
    let mut value = input.trim().to_string();
    if value.is_empty() {
        return Err("路径为空".to_string());
    }

    if value.starts_with('~') {
        let home = dirs::home_dir().ok_or_else(|| "无法定位用户目录".to_string())?;
        let rest = value
            .trim_start_matches('~')
            .trim_start_matches(['\\', '/']);
        value = if rest.is_empty() {
            home.to_string_lossy().to_string()
        } else {
            home.join(rest).to_string_lossy().to_string()
        };
    }

    let chars: Vec<char> = value.chars().collect();
    let mut out = String::with_capacity(value.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' {
            if let Some(end) = chars[i + 1..].iter().position(|c| *c == '%') {
                let name: String = chars[i + 1..i + 1 + end].iter().collect();
                if name.is_empty() {
                    out.push('%');
                    i += 1;
                    continue;
                }
                let val =
                    env::var(&name).map_err(|_| format!("环境变量不存在或不可用: %{name}%"))?;
                out.push_str(&val);
                i += end + 2;
                continue;
            }
        }
        if chars[i] == '$' && i + 1 < chars.len() && chars[i + 1] == '{' {
            if let Some(end) = chars[i + 2..].iter().position(|c| *c == '}') {
                let name: String = chars[i + 2..i + 2 + end].iter().collect();
                let val =
                    env::var(&name).map_err(|_| format!("环境变量不存在或不可用: ${{{name}}}"))?;
                out.push_str(&val);
                i += end + 3;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }

    if out.contains('%') || out.contains("${") {
        return Err(format!("路径包含未展开的变量: {input}"));
    }
    validate_pattern(&out)?;
    Ok(out)
}

fn validate_pattern(value: &str) -> Result<(), String> {
    let lowered = value.to_lowercase();
    if value.starts_with(r"\\") {
        return Err("拒绝 UNC 或设备路径".to_string());
    }
    if lowered.contains(r"\\.\") || lowered.contains("globalroot") {
        return Err("拒绝设备路径".to_string());
    }
    if Path::new(value)
        .components()
        .any(|component| matches!(component, Component::ParentDir))
    {
        return Err("路径中不允许出现 ..".to_string());
    }
    if value.contains('\0') {
        return Err("路径包含非法字符".to_string());
    }
    Ok(())
}

pub fn strip_unc_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path
}

pub fn canonicalize_lenient(path: &Path) -> PathBuf {
    match fs::canonicalize(path) {
        Ok(canonical) => strip_unc_prefix(canonical),
        Err(_) => {
            let absolute = if path.is_absolute() {
                path.to_path_buf()
            } else {
                env::current_dir()
                    .unwrap_or_else(|_| PathBuf::from("."))
                    .join(path)
            };
            strip_unc_prefix(absolute)
        }
    }
}

pub fn normalize_for_compare(path: &Path) -> String {
    let mut text = path.to_string_lossy().to_string();
    if cfg!(windows) {
        text = text.replace('/', "\\");
        text = text.to_lowercase();
    }
    let separator = if cfg!(windows) { '\\' } else { '/' };
    while text.len() > 1 && text.ends_with(separator) {
        text.pop();
    }
    if text.is_empty() {
        separator.to_string()
    } else {
        text
    }
}

pub fn is_within(path: &Path, root: &Path) -> bool {
    let path_text = normalize_for_compare(path);
    let root_text = normalize_for_compare(root);
    if path_text == root_text {
        return true;
    }
    let separator = if cfg!(windows) { '\\' } else { '/' };
    let prefix = if root_text.ends_with(separator) {
        root_text
    } else {
        format!("{root_text}{separator}")
    };
    path_text.starts_with(&prefix)
}

pub fn is_reparse_point(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        return fs::symlink_metadata(path)
            .map(|metadata| metadata.file_attributes() & 0x400 != 0)
            .unwrap_or(false);
    }
    #[cfg(unix)]
    {
        return fs::symlink_metadata(path)
            .map(|metadata| metadata.file_type().is_symlink())
            .unwrap_or(false);
    }
    #[allow(unreachable_code)]
    false
}

fn push_unique(paths: &mut Vec<PathBuf>, path: PathBuf) {
    let normalized = normalize_for_compare(&path);
    if !paths
        .iter()
        .any(|existing| normalize_for_compare(existing) == normalized)
    {
        paths.push(path);
    }
}

/// Expand every path pattern of a rule into existing, canonicalized paths.
pub fn expand_rule_paths(rule: &Rule) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for pattern in &rule.paths {
        let expanded = match expand_pattern(pattern) {
            Ok(value) => value,
            Err(error) => {
                log::warn!("rule {} path {} skipped: {}", rule.id, pattern, error);
                continue;
            }
        };

        let glob_pattern = if cfg!(windows) {
            expanded.replace('\\', "/")
        } else {
            expanded.clone()
        };
        let has_glob =
            glob_pattern.contains('*') || glob_pattern.contains('?') || glob_pattern.contains('[');

        if has_glob {
            match glob::glob(&glob_pattern) {
                Ok(entries) => {
                    for entry in entries.flatten() {
                        let canonical = canonicalize_lenient(&entry);
                        if canonical.exists() {
                            push_unique(&mut paths, canonical);
                        }
                    }
                }
                Err(error) => log::warn!("invalid glob {}: {}", glob_pattern, error),
            }
        } else {
            let canonical = canonicalize_lenient(Path::new(&expanded));
            if canonical.exists() {
                push_unique(&mut paths, canonical);
            }
        }
    }
    paths
}

fn push_protected(out: &mut Vec<ProtectedPath>, path: Option<PathBuf>, reason: &str) {
    if let Some(path) = path {
        let path = canonicalize_lenient(&path);
        let text = path.to_string_lossy().to_string();
        if !out.iter().any(|item| item.path == text) {
            out.push(ProtectedPath {
                path: text,
                reason: reason.to_string(),
            });
        }
    }
}

static PROTECTED_CACHE: OnceLock<Vec<ProtectedPath>> = OnceLock::new();

pub fn protected_paths() -> Vec<ProtectedPath> {
    PROTECTED_CACHE.get_or_init(build_protected_paths).clone()
}

fn build_protected_paths() -> Vec<ProtectedPath> {
    let mut out = Vec::new();

    #[cfg(windows)]
    {
        let system_root = env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        let program_files =
            env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
        let program_files_x86 =
            env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".to_string());
        let program_data =
            env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".to_string());

        for (name, reason) in [
            ("System32", "系统核心目录"),
            ("SysWOW64", "系统核心目录"),
            ("WinSxS", "组件存储，只能通过 DISM 维护"),
            ("Installer", "MSI 卸载/修复依赖"),
        ] {
            push_protected(
                &mut out,
                Some(PathBuf::from(&system_root).join(name)),
                reason,
            );
        }
        push_protected(
            &mut out,
            Some(PathBuf::from(&program_files)),
            "已安装程序目录",
        );
        push_protected(
            &mut out,
            Some(PathBuf::from(&program_files_x86)),
            "已安装程序目录",
        );
        push_protected(
            &mut out,
            Some(PathBuf::from(&program_data).join("Package Cache")),
            "程序安装/修复依赖",
        );
        push_protected(
            &mut out,
            Some(PathBuf::from(&system_root).join("System32").join("config")),
            "注册表配置",
        );
    }

    #[cfg(target_os = "macos")]
    {
        for (path, reason) in [
            ("/System", "macOS 系统目录"),
            ("/Library", "系统级资源与配置"),
            ("/Applications", "已安装应用"),
            ("/private", "系统私有目录"),
        ] {
            push_protected(&mut out, Some(PathBuf::from(path)), reason);
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for (path, reason) in [
            ("/usr", "系统程序与库"),
            ("/etc", "系统配置"),
            ("/bin", "系统命令"),
            ("/sbin", "系统命令"),
            ("/lib", "系统库"),
            ("/boot", "启动文件"),
            ("/proc", "内核虚拟文件系统"),
            ("/sys", "内核虚拟文件系统"),
        ] {
            push_protected(&mut out, Some(PathBuf::from(path)), reason);
        }
    }

    if let Some(home) = dirs::home_dir() {
        push_protected(&mut out, Some(home.join(".ssh")), "SSH 私钥与配置");
        push_protected(&mut out, Some(home.join(".gnupg")), "GPG 私钥与配置");
        push_protected(&mut out, Some(home.join(".aws")), "云服务凭据");
        push_protected(&mut out, Some(home.join(".kube")), "Kubernetes 凭据");
    }

    for (path, reason) in [
        (dirs::desktop_dir(), "个人桌面文件"),
        (dirs::document_dir(), "个人文档"),
        (dirs::download_dir(), "个人下载文件"),
        (dirs::picture_dir(), "个人图片"),
        (dirs::video_dir(), "个人视频"),
        (dirs::audio_dir(), "个人音频"),
    ] {
        push_protected(&mut out, path, reason);
    }

    out
}

pub fn is_protected(path: &Path) -> Option<String> {
    PROTECTED_CACHE
        .get_or_init(build_protected_paths)
        .iter()
        .find(|item| is_within(path, Path::new(&item.path)))
        .map(|item| item.reason.clone())
}

pub fn validate_delete_target(
    path: &Path,
    rule_roots: &[PathBuf],
    exclusions: &[PathBuf],
) -> Result<(), String> {
    if !path.exists() {
        return Err("目标不存在".to_string());
    }
    if is_reparse_point(path) {
        return Err("目标是符号链接/junction，已跳过".to_string());
    }
    if let Some(reason) = is_protected(path) {
        return Err(format!("受保护路径（{reason}）"));
    }
    if !rule_roots.iter().any(|root| is_within(path, root)) {
        return Err("目标不在规则白名单根目录内".to_string());
    }
    if exclusions.iter().any(|excluded| is_within(path, excluded)) {
        return Err("目标位于用户排除目录".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containment_does_not_match_sibling_prefix() {
        let root = Path::new("/tmp/cleaner-root");
        assert!(is_within(Path::new("/tmp/cleaner-root/a"), root));
        assert!(!is_within(Path::new("/tmp/cleaner-root-other/a"), root));
    }

    #[test]
    fn rejects_parent_directory_patterns() {
        assert!(expand_pattern("../secret").is_err());
        assert!(expand_pattern("/tmp/../etc").is_err());
    }

    #[test]
    fn expands_home_and_env_vars() {
        #[cfg(unix)]
        {
            let expanded = expand_pattern("~/.cache/pip").unwrap();
            assert!(expanded.contains(".cache/pip"));
            let home = expand_pattern("${HOME}").unwrap();
            assert!(!home.contains("${"));
        }
        #[cfg(windows)]
        {
            let expanded = expand_pattern("%TEMP%").unwrap();
            assert!(!expanded.contains('%'));
        }
    }

    #[cfg(unix)]
    #[test]
    fn detects_symlink_as_reparse_point() {
        use std::os::unix::fs::symlink;
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        fs::create_dir(&target).unwrap();
        let link = dir.path().join("link");
        symlink(&target, &link).unwrap();
        assert!(is_reparse_point(&link));
        assert!(!is_reparse_point(&target));
    }

    #[test]
    fn delete_target_must_be_inside_rule_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("root");
        fs::create_dir(&root).unwrap();
        let inside = root.join("file.tmp");
        fs::write(&inside, b"x").unwrap();
        let outside = dir.path().join("outside.tmp");
        fs::write(&outside, b"x").unwrap();

        assert!(validate_delete_target(&inside, std::slice::from_ref(&root), &[]).is_ok());
        assert!(validate_delete_target(&outside, &[root], &[]).is_err());
    }
}

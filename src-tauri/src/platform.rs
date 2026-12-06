use crate::models::{DiskInfo, SecurityStatus};
use std::env;
use std::path::Path;
use sysinfo::{ProcessExt, System, SystemExt};

pub fn current_platform() -> &'static str {
    #[cfg(windows)]
    {
        "windows"
    }
    #[cfg(target_os = "macos")]
    {
        "macos"
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        "linux"
    }
}

pub fn is_admin() -> bool {
    #[cfg(windows)]
    {
        return unsafe { windows_sys::Win32::UI::Shell::IsUserAnAdmin() != 0 };
    }
    #[cfg(unix)]
    {
        return unsafe { libc::geteuid() == 0 };
    }
    #[allow(unreachable_code)]
    false
}

pub fn disk_info() -> DiskInfo {
    let mount = if cfg!(windows) {
        let drive = env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
        format!("{drive}\\")
    } else {
        "/".to_string()
    };
    let path = Path::new(&mount);
    let total = fs2::total_space(path).unwrap_or(0);
    let free = fs2::available_space(path).unwrap_or(0);
    let used = total.saturating_sub(free);
    let free_percent = if total == 0 {
        0.0
    } else {
        (free as f64 / total as f64) * 100.0
    };
    DiskInfo {
        mount,
        total_bytes: total,
        free_bytes: free,
        used_bytes: used,
        free_percent,
    }
}

pub fn security_status() -> SecurityStatus {
    let mut system = System::new_all();
    system.refresh_processes();

    let mut software = Vec::new();
    for process in system.processes().values() {
        let name = process.name().to_lowercase();
        let name = name.strip_suffix(".exe").unwrap_or(&name);
        let label = match name {
            "msmpeng" | "windefend" | "securityhealthservice" => "Windows Defender",
            "hipstray" | "hipsdaemon" | "hipsvc" | "huorong" => "第三方安全软件",
            "360tray" | "360safe" | "zhudongfangyu" | "360rp" => "第三方安全软件",
            "qqpctray" | "qqpcrtp" | "qmpersonal" => "第三方安全软件",
            "kxetray" | "kxe" | "kav" => "第三方安全软件",
            "avp" | "avastui" | "avgnt" | "mcshield" => "第三方安全软件",
            _ => continue,
        };
        if !software.iter().any(|item| item == label) {
            software.push(label.to_string());
        }
    }

    let note = if software.is_empty() {
        "未检测到已知安全软件；系统级操作仍可能被系统策略拦截。".to_string()
    } else if software.iter().any(|item| item == "第三方安全软件") {
        "检测到第三方安全软件；系统级清理可能被自保护拦截，助手不会自动关闭防护。".to_string()
    } else {
        "检测到 Windows Defender；系统级清理仍可能被策略拦截。".to_string()
    };

    SecurityStatus { software, note }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn platform_is_known() {
        assert!(matches!(current_platform(), "windows" | "macos" | "linux"));
    }

    #[test]
    fn disk_info_is_sane() {
        let info = disk_info();
        assert!(info.total_bytes >= info.free_bytes);
        if info.total_bytes > 0 {
            assert!(info.free_percent >= 0.0 && info.free_percent <= 100.0);
        }
    }
}

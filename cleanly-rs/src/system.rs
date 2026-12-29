//! System inventory: installed apps, startup items, protection status and a
//! best-effort "tuneup". Anything that needs privileges is reported, not faked.

use std::path::{Path, PathBuf};

use crate::util::dir_size;

#[derive(Debug, Clone)]
pub struct AppInfo {
    pub name: String,
    pub path: PathBuf,
    pub kind: &'static str,
    pub size: u64,
}

pub fn list_apps(include_size: bool) -> Vec<AppInfo> {
    let mut apps = Vec::new();

    #[cfg(target_os = "linux")]
    {
        let dirs = [
            PathBuf::from("/usr/share/applications"),
            dirs::home_dir().map(|h| h.join(".local/share/applications")).unwrap_or_default(),
        ];
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                    continue;
                }
                let name = read_desktop_name(&path)
                    .unwrap_or_else(|| path.file_name().unwrap_or_default().to_string_lossy().to_string());
                let size = if include_size { dir_size(&path) } else { 0 };
                apps.push(AppInfo {
                    name,
                    path,
                    kind: "desktop entry",
                    size,
                });
            }
        }
        // Manually installed software under /opt.
        if let Ok(entries) = std::fs::read_dir("/opt") {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let size = if include_size { dir_size(&path) } else { 0 };
                    apps.push(AppInfo {
                        name,
                        path: path.clone(),
                        kind: "/opt install",
                        size,
                    });
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Ok(entries) = std::fs::read_dir("/Applications") {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("app") {
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .trim_end_matches(".app")
                        .to_string();
                    let size = if include_size { dir_size(&path) } else { 0 };
                    apps.push(AppInfo {
                        name,
                        path: path.clone(),
                        kind: "application bundle",
                        size,
                    });
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        for key in ["ProgramFiles", "ProgramFiles(x86)"] {
            let Some(root) = std::env::var_os(key).map(PathBuf::from) else { continue };
            let Ok(entries) = std::fs::read_dir(root) else { continue };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let size = if include_size { dir_size(&path) } else { 0 };
                    apps.push(AppInfo {
                        name,
                        path: path.clone(),
                        kind: "Program Files",
                        size,
                    });
                }
            }
        }
    }

    apps.sort_by_key(|a| a.name.to_lowercase());
    apps
}

#[cfg(target_os = "linux")]
fn read_desktop_name(path: &Path) -> Option<String> {
    let content = std::fs::read_to_string(path).ok()?;
    for line in content.lines() {
        let line = line.trim();
        if let Some(name) = line.strip_prefix("Name=") {
            if !name.is_empty() {
                return Some(name.to_string());
            }
        }
        if let Some(rest) = line.strip_prefix("Name[") {
            // Localized name (e.g. Name[fr]=...) — only used as a fallback.
            let _ = rest;
        }
    }
    None
}

#[derive(Debug, Clone)]
pub struct StartupItem {
    pub name: String,
    pub path: PathBuf,
    pub enabled: bool,
    pub kind: &'static str,
}

pub fn list_startup() -> Vec<StartupItem> {
    let mut items = Vec::new();

    #[cfg(target_os = "linux")]
    {
        let dir = dirs::config_dir().map(|d| d.join("autostart"));
        if let Some(dir) = dir {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) != Some("desktop") {
                        continue;
                    }
                    let content = std::fs::read_to_string(&path).unwrap_or_default();
                    let hidden = content
                        .lines()
                        .any(|l| l.trim() == "Hidden=true");
                    items.push(StartupItem {
                        name: path
                            .file_stem()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_default(),
                        path,
                        enabled: !hidden,
                        kind: "autostart entry",
                    });
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let dir = dirs::home_dir().map(|h| h.join("Library/LaunchAgents"));
        if let Some(dir) = dir {
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                    let enabled = !name.ends_with(".disabled");
                    items.push(StartupItem {
                        name: name.trim_end_matches(".disabled").to_string(),
                        path,
                        enabled,
                        kind: "LaunchAgent",
                    });
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(startup) = dirs::home_dir().map(|h| {
            h.join("AppData/Roaming/Microsoft/Windows/Start Menu/Programs/Startup")
        }) {
            if let Ok(entries) = std::fs::read_dir(&startup) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let name = path.file_name().unwrap_or_default().to_string_lossy().to_string();
                    let disabled = name.to_lowercase().ends_with(".disabled");
                    items.push(StartupItem {
                        name: name.trim_end_matches(".disabled").to_string(),
                        path,
                        enabled: !disabled,
                        kind: "startup shortcut",
                    });
                }
            }
        }
    }

    items.sort_by_key(|i| i.name.to_lowercase());
    items
}

/// Enable or disable a startup item per-OS.
///
/// Linux: toggles `Hidden=true` in the .desktop file (atomic rewrite, .bak kept).
/// macOS/Windows: renames to `<name>.disabled` / back, matching the original app.
pub fn set_startup_enabled(item: &StartupItem, enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        if item.path.extension().and_then(|e| e.to_str()) != Some("desktop") {
            return Err("not a desktop entry".to_string());
        }
        set_desktop_hidden(&item.path, !enabled)
    }

    #[cfg(not(target_os = "linux"))]
    {
        let disabled_suffix = ".disabled";
        let current_disabled = item
            .path
            .file_name()
            .and_then(|n| n.to_str())
            .map(|n| n.ends_with(disabled_suffix))
            .unwrap_or(false);
        if current_disabled == enabled {
            return Ok(());
        }
        let file_name = item.path.file_name().unwrap_or_default().to_string_lossy().to_string();
        let new_name = if enabled {
            file_name.strip_prefix(disabled_suffix).map(|s| s.to_string()).unwrap_or(file_name)
        } else {
            format!("{file_name}{disabled_suffix}")
        };
        let target = item.path.with_file_name(new_name);
        std::fs::rename(&item.path, &target).map_err(|e| format!("rename failed: {e}"))?;
        Ok(())
    }
}

#[cfg(target_os = "linux")]
fn set_desktop_hidden(path: &Path, hidden: bool) -> Result<(), String> {
    let content = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut lines: Vec<String> = content.lines().map(|l| l.to_string()).collect();

    let hidden_index = lines
        .iter()
        .position(|l| l.trim_start().starts_with("Hidden="));
    let entry_index = lines
        .iter()
        .position(|l| l.trim() == "[Desktop Entry]");

    let Some(entry_index) = entry_index else {
        return Err("no [Desktop Entry] group".to_string());
    };

    match hidden_index {
        Some(idx) => {
            let current = lines[idx]
                .split_once('=')
                .map(|(_, v)| v.trim().to_lowercase());
            if current.as_deref() == Some(if hidden { "true" } else { "false" }) {
                return Ok(());
            }
            lines[idx] = if hidden { "Hidden=true".to_string() } else { "Hidden=false".to_string() };
        }
        None => {
            lines.insert(entry_index + 1, if hidden { "Hidden=true" } else { "Hidden=false" }.to_string());
        }
    }

    let tmp = path.with_extension("desktop.tmp");
    std::fs::write(&tmp, lines.join("\n") + "\n").map_err(|e| e.to_string())?;
    // Keep a backup before the first edit so a mistake is reversible.
    let backup = path.with_extension("desktop.bak");
    if !backup.exists() {
        let _ = std::fs::copy(path, &backup);
    }
    std::fs::rename(&tmp, path).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[derive(Debug, Clone)]
pub struct ProtectionCheck {
    pub name: String,
    pub enabled: bool,
    pub detail: String,
}

/// Best-effort check of protections the OS exposes. Never claims more than
/// the platform actually reports.
pub fn check_protection() -> Vec<ProtectionCheck> {
    let mut checks = Vec::new();

    #[cfg(target_os = "linux")]
    {
        let ufw = Command::new("ufw").args(["status"]).output();
        match ufw {
            Ok(out) if out.status.success() => {
                let text = String::from_utf8_lossy(&out.stdout);
                let active = text.contains("Status: active");
                checks.push(ProtectionCheck {
                    name: "Firewall (ufw)".to_string(),
                    enabled: active,
                    detail: if active {
                        "ufw reports active".to_string()
                    } else {
                        "ufw is installed but inactive".to_string()
                    },
                });
            }
            _ => {}
        }

        let firewalld = Command::new("firewall-cmd").args(["--state"]).output();
        match firewalld {
            Ok(out) if out.status.success() => {
                let state = String::from_utf8_lossy(&out.stdout);
                let active = state.trim() == "running";
                checks.push(ProtectionCheck {
                    name: "Firewall (firewalld)".to_string(),
                    enabled: active,
                    detail: if active { "firewalld is running".to_string() } else { "firewalld is not running".to_string() },
                });
            }
            _ => {}
        }

        if checks.is_empty() {
            checks.push(ProtectionCheck {
                name: "Firewall".to_string(),
                enabled: false,
                detail: "no known firewall manager found (ufw/firewalld); this is not proof that the firewall is off"
                    .to_string(),
            });
        }
    }

    #[cfg(target_os = "macos")]
    {
        checks.push(ProtectionCheck {
            name: "Firewall / XProtect".to_string(),
            enabled: false,
            detail: "not checked: macOS requires privileged/entitled APIs to read these states reliably"
                .to_string(),
        });
    }

    #[cfg(target_os = "windows")]
    {
        checks.push(ProtectionCheck {
            name: "Defender / Firewall".to_string(),
            enabled: false,
            detail: "not checked in this build; use Windows Security to inspect Defender and the firewall"
                .to_string(),
        });
    }

    checks
}

use std::process::Command;

#[derive(Debug, Default)]
pub struct TuneupAction {
    pub name: String,
    pub ok: bool,
    pub detail: String,
}

/// Best-effort tuneup. DNS flushing is safe; dropping caches needs root and
/// is optional. Nothing here fakes a RAM "cleanup": there is no portable,
/// safe way to shrink another process's memory footprint.
pub fn tuneup(apply: bool) -> Vec<TuneupAction> {
    // `apply` only gates the Linux page-cache drop; other platforms ignore it.
    #[cfg(not(target_os = "linux"))]
    let _ = apply;

    let mut actions = Vec::new();

    let dns = match std::env::var("OS").unwrap_or_default().as_str() {
        "Windows_NT" => run_command("ipconfig", &["/flushdns"]),
        _ => match std::env::consts::OS {
            "macos" => {
                let first = run_command("dscacheutil", &["-flushcache"]);
                let second = run_command("killall", &["-HUP", "mDNSResponder"]);
                match (first, second) {
                (Ok(()), Ok(())) => Ok(()),
                _ => Err("DNS flush command failed".to_string()),
            }
            }
            _ => run_command("resolvectl", &["flush-caches"]),
        },
    };
    actions.push(TuneupAction {
        name: "Flush DNS cache".to_string(),
        ok: dns.is_ok(),
        detail: dns.map(|_| "cache flushed".to_string())
            .unwrap_or_else(|e| format!("not applied: {e} (may need root or a different resolver)")),
    });

    #[cfg(target_os = "linux")]
    if apply {
        match std::fs::write("/proc/sys/vm/drop_caches", "3") {
            Ok(()) => actions.push(TuneupAction {
                name: "Drop OS page cache".to_string(),
                ok: true,
                detail: "page cache dropped (root required)".to_string(),
            }),
            Err(e) => actions.push(TuneupAction {
                name: "Drop OS page cache".to_string(),
                ok: false,
                detail: format!("not applied: needs root ({e})"),
            }),
        }
    }

    actions.push(TuneupAction {
        name: "Release process memory".to_string(),
        ok: true,
        detail: "no-op by design: freeing another process's RSS safely is not portable, so this is skipped rather than faked"
            .to_string(),
    });

    actions
}

fn run_command(program: &str, args: &[&str]) -> Result<(), String> {
    let output = Command::new(program).args(args).output().map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(format!("{} exited with {}", program, output.status))
    }
}

/// Convenience: directory size for an app, used by `--size`.
pub fn app_size(path: &Path) -> u64 {
    dir_size(path)
}
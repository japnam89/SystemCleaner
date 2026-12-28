//! Cross-platform helpers: size formatting, safe walking, path guards.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Format a byte count using binary units (1024-based), two decimals.
pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.2} {}", UNITS[unit])
}

/// Seconds since the Unix epoch, or `None` when the time is unusable.
pub fn modified_secs(meta: &std::fs::Metadata) -> Option<u64> {
    meta.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_secs())
}

/// One regular file discovered while walking a tree.
#[derive(Debug, Clone)]
pub struct FileEntry {
    pub path: PathBuf,
    pub size: u64,
    pub modified: Option<u64>,
}

impl FileEntry {
    pub fn new(path: PathBuf, size: u64, modified: Option<u64>) -> Self {
        Self { path, size, modified }
    }
}

/// Result of walking a directory tree.
#[derive(Debug, Default)]
pub struct WalkResult {
    pub files: Vec<FileEntry>,
    pub symlinks_skipped: usize,
    pub errors: usize,
}

/// Recursively collect regular files below `root`.
///
/// Symlinks are never followed (they can escape the root or create loops) and
/// unreadable directories are counted rather than aborting the walk.
pub fn walk(root: &Path) -> WalkResult {
    let mut result = WalkResult::default();
    walk_into(root, &mut result);
    result
}

fn walk_into(dir: &Path, result: &mut WalkResult) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => {
            result.errors += 1;
            return;
        }
    };

    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(_) => {
                result.errors += 1;
                continue;
            }
        };
        let file_type = match entry.file_type() {
            Ok(ft) => ft,
            Err(_) => {
                result.errors += 1;
                continue;
            }
        };
        let path = entry.path();

        if file_type.is_symlink() {
            // Never follow links out of the tree.
            result.symlinks_skipped += 1;
        } else if file_type.is_dir() {
            walk_into(&path, result);
        } else if file_type.is_file() {
            let meta = match entry.metadata() {
                Ok(meta) => meta,
                Err(_) => {
                    result.errors += 1;
                    continue;
                }
            };
            result.files.push(FileEntry::new(path, meta.len(), modified_secs(&meta)));
        } else {
            // Sockets, FIFOs, devices: not removable by a cleaner.
            result.symlinks_skipped += 1;
        }
    }
}

/// Total size of all regular files below `root` (symlinks skipped).
pub fn dir_size(root: &Path) -> u64 {
    walk(root).files.iter().map(|f| f.size).sum()
}

/// Paths that must never be chosen as a cleanup root, even by mistake.
const DENYLIST: &[&str] = &[
    "/", "/usr", "/etc", "/bin", "/sbin", "/lib", "/lib64", "/boot", "/dev", "/proc", "/sys",
    "/run", "/var/lib", "/var/log", "/root", "/opt", "/srv", "/tmp",
];

/// Validate a user-supplied cleanup root.
///
/// Rejects filesystem roots, system directories, the home directory itself and
/// anything that does not exist. Returns the canonical path.
pub fn validate_clean_root(root: &Path) -> Result<PathBuf, String> {
    let canonical = std::fs::canonicalize(root)
        .map_err(|e| format!("cannot access {}: {e}", root.display()))?;

    if canonical == Path::new("/") {
        return Err("refusing to clean /".to_string());
    }
    if DENYLIST.iter().any(|d| canonical == Path::new(d)) {
        return Err(format!("refusing to clean system directory {}", canonical.display()));
    }
    if let Some(home) = dirs::home_dir() {
        if canonical == home {
            return Err("refusing to clean your home directory itself; pick a folder inside it".to_string());
        }
    }
    if !canonical.is_dir() {
        return Err(format!("{} is not a directory", canonical.display()));
    }
    Ok(canonical)
}

/// True when `path` is equal to or inside `root` (both canonical).
pub fn is_within(root: &Path, path: &Path) -> bool {
    path == root || path.starts_with(root)
}

/// True when the age in days is at least `min_days`.
pub fn older_than_days(modified: Option<u64>, min_days: u64) -> bool {
    let Some(modified) = modified else { return false; };
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    now.saturating_sub(modified) >= min_days.saturating_mul(86_400)
}

/// Short human label for a path's parent, used in messages.
pub fn short_path(path: &Path, max: usize) -> String {
    let text = path.display().to_string();
    if text.len() <= max {
        return text;
    }
    let start = text.len().saturating_sub(max);
    format!("…{}", &text[start..])
}
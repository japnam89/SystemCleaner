//! Discovery of cleanup targets, grouped by what is safe to remove and when it
//! becomes safe to remove it.

use std::path::{Path, PathBuf};

use crate::util::{dir_size, walk};

/// What kind of junk a target holds. The category decides age and whether it is
/// allowed to be removed permanently at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// Caches apps rebuild on their own (browser cache, app caches).
    AppCache,
    /// Browser profile cache directories specifically.
    BrowserCache,
    /// OS/temporary directories that may hold in-use files.
    Temp,
    /// Log files.
    Logs,
    /// Core/minidumps and crash logs.
    CrashDumps,
    /// The user's trash: user data, recoverable but reclaimable once emptied.
    Trash,
    /// User documents/downloads: never touched implicitly.
    UserFiles,
    /// A directory the user passed explicitly. Always quarantined, never
    /// permanently deleted, whatever it contains.
    Custom,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::AppCache => "App cache",
            Category::BrowserCache => "Browser cache",
            Category::Temp => "Temp files",
            Category::Logs => "Logs",
            Category::CrashDumps => "Crash dumps",
            Category::Trash => "Trash",
            Category::UserFiles => "User files",
            Category::Custom => "Custom",
        }
    }

    /// Caches/temp/logs can be removed permanently (with `--permanent`).
    /// Trash and user files are never permanent: they move to quarantine instead.
    pub fn rebuildable(self) -> bool {
        !matches!(self, Category::Trash | Category::UserFiles | Category::Custom)
    }

    /// Default age in days before a file counts as junk. `0` = any age.
    pub fn default_age_days(self) -> u64 {
        match self {
            Category::AppCache | Category::BrowserCache | Category::Temp => 1,
            Category::Logs => 7,
            Category::CrashDumps => 0,
            Category::Trash | Category::UserFiles | Category::Custom => 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Target {
    pub path: PathBuf,
    pub category: Category,
}

impl Target {
    pub fn new(path: PathBuf, category: Category) -> Self {
        Self { path, category }
    }

    pub fn exists(&self) -> bool {
        self.path.is_dir()
    }
}

fn home() -> Option<PathBuf> {
    dirs::home_dir()
}

fn push(targets: &mut Vec<Target>, path: PathBuf, category: Category) {
    if path.is_dir() {
        targets.push(Target::new(path, category));
    }
}

/// The built-in target list for the current platform. Missing paths are simply
/// absent — a clean run must never fail because a browser or app is not installed.
pub fn default_targets() -> Vec<Target> {
    let mut targets = Vec::new();
    let Some(home) = home() else {
        return targets;
    };

    #[cfg(target_os = "linux")]
    {
        push(&mut targets, home.join(".cache"), Category::AppCache);
        push(&mut targets, PathBuf::from("/tmp"), Category::Temp);
        push(&mut targets, home.join(".local/share/Trash"), Category::Trash);
        push(&mut targets, home.join("Downloads"), Category::UserFiles);
        push(&mut targets, home.join(".cache/google-chrome"), Category::BrowserCache);
        push(&mut targets, home.join(".cache/chromium"), Category::BrowserCache);
        push(&mut targets, home.join(".cache/microsoft-edge"), Category::BrowserCache);
    }

    #[cfg(target_os = "macos")]
    {
        push(&mut targets, home.join("Library/Caches"), Category::AppCache);
        push(&mut targets, home.join("Library/Logs"), Category::Logs);
        push(&mut targets, PathBuf::from("/tmp"), Category::Temp);
        push(&mut targets, home.join(".Trash"), Category::Trash);
        push(&mut targets, home.join("Downloads"), Category::UserFiles);
        push(&mut targets, home.join("Library/Caches/google-chrome"), Category::BrowserCache);
        push(&mut targets, home.join("Library/Caches/Microsoft Edge"), Category::BrowserCache);
    }

    #[cfg(target_os = "windows")]
    {
        if let Some(local) = dirs::cache_dir() {
            push(&mut targets, local.join("Temp"), Category::Temp);
        }
        if let Some(local) = dirs::data_local_dir() {
            push(&mut targets, local.join("Temp"), Category::Temp);
            push(
                &mut targets,
                local.join("Google/Chrome/User Data/Default/Cache"),
                Category::BrowserCache,
            );
            push(
                &mut targets,
                local.join("Google/Chrome/User Data/Default/Code Cache"),
                Category::BrowserCache,
            );
            push(
                &mut targets,
                local.join("Microsoft Edge/User Data/Default/Cache"),
                Category::BrowserCache,
            );
            push(&mut targets, local.join("CrashDumps"), Category::CrashDumps);
        }
        if let Some(win) = dirs::system_dir() {
            push(&mut targets, win.join("Temp"), Category::Temp);
        }
        push(&mut targets, home.join("Downloads"), Category::UserFiles);
    }

    // De-duplicate identical paths (e.g. $LOCALAPPDATA/Temp listed twice).
    targets.sort_by(|a, b| a.path.cmp(&b.path));
    targets.dedup_by(|a, b| a.path == b.path);
    targets
}

#[derive(Debug)]
pub struct ScanOutcome {
    pub target: Target,
    pub size: u64,
    pub files: usize,
    pub errors: usize,
    pub symlinks_skipped: usize,
}

impl ScanOutcome {
    pub fn rebuildable(&self) -> bool {
        self.target.category.rebuildable()
    }

    pub fn age_days(&self) -> u64 {
        self.target.category.default_age_days()
    }
}

/// Measure every target without modifying anything.
pub fn scan_targets(targets: &[Target]) -> Vec<ScanOutcome> {
    targets
        .iter()
        .map(|target| {
            let result = walk(&target.path);
            let size = result.files.iter().map(|f| f.size).sum::<u64>();
            ScanOutcome {
                target: target.clone(),
                size,
                files: result.files.len(),
                errors: result.errors,
                symlinks_skipped: result.symlinks_skipped,
            }
        })
        .collect()
}

/// Convenient measured size for a single path (used by `space`).
pub fn size_of(path: &Path) -> u64 {
    if path.is_dir() {
        dir_size(path)
    } else {
        std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
    }
}
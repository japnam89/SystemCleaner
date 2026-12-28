//! Safe removal: quarantine by default, permanent deletion only for
//! rebuildable junk and only with explicit opt-in.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::scan::{self, Category, Target};
use crate::util;

pub struct CleanOptions {
    /// Actually move/delete anything. Dry run when false.
    pub apply: bool,
    /// Permanently delete rebuildable junk instead of quarantining it.
    pub permanent: bool,
    /// Include user files (Downloads, Trash). These are quarantined, never deleted.
    pub include_user_files: bool,
    /// Override the per-category age threshold in days.
    pub max_age_days: Option<u64>,
    /// Extra directories to scan. Quarantined only, never permanently deleted.
    pub extra_paths: Vec<PathBuf>,
    /// Override the quarantine location (default: OS data dir / cleanly/trash).
    pub quarantine_dir: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct Item {
    pub path: PathBuf,
    pub size: u64,
    pub action: &'static str,
    pub reason: String,
}

#[derive(Debug, Default)]
pub struct CleanReport {
    pub items: Vec<Item>,
    pub scanned_bytes: u64,
    /// Bytes held by junk that was eligible (whether or not it was freed).
    pub reclaimable_bytes: u64,
    /// Bytes that no longer occupy disk (permanent deletions only).
    pub freed_bytes: u64,
    pub quarantined_bytes: u64,
    pub moved: usize,
    pub failed: usize,
    pub skipped_too_new: usize,
    pub skipped_user_files: usize,
    pub failed_paths: Vec<(PathBuf, String)>,
    pub dry_run: bool,
    pub permanent: bool,
    pub include_user_files: bool,
}

impl CleanReport {
    pub fn total_items(&self) -> usize {
        self.items.len()
    }
}

/// Where removed items go, so "clean" is reversible.
pub struct Quarantine {
    root: PathBuf,
}

impl Quarantine {
    pub fn new() -> Result<Self, String> {
        Self::new_with_dir(default_quarantine_dir())
    }

    pub fn new_with_dir(root: PathBuf) -> Result<Self, String> {
        std::fs::create_dir_all(&root)
            .map_err(|e| format!("cannot create quarantine dir {}: {e}", root.display()))?;
        Ok(Self { root })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Move `path` into the quarantine root. Returns the destination.
    pub fn move_in(&self, path: &Path) -> std::io::Result<PathBuf> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n,
            None => return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "path has no file name")),
        };
        let dest = self.root.join(format!("{stamp}_{name}"));
        match std::fs::rename(path, &dest) {
            Ok(()) => Ok(dest),
            Err(err) if err.kind() == std::io::ErrorKind::CrossesDevices => {
                // Different filesystem: copy, verify size, then remove the original.
                std::fs::copy(path, &dest)?;
                let src_len = std::fs::metadata(path)?.len();
                let dst_len = std::fs::metadata(&dest)?.len();
                if src_len != dst_len {
                    let _ = std::fs::remove_file(&dest);
                    return Err(std::io::Error::other("copy size mismatch during quarantine"));
                }
                std::fs::remove_file(path)?;
                Ok(dest)
            }
            Err(err) => Err(err),
        }
    }
}

pub fn default_quarantine_dir() -> PathBuf {
    let base = dirs::data_local_dir().unwrap_or_else(|| {
        dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
    });
    base.join("cleanly").join("trash")
}

fn category_for_extra(_path: &Path) -> Category {
    // Custom paths are always handled as recoverable junk, even if the name
    // suggests otherwise; permanent deletion is never allowed for them.
    Category::AppCache
}

fn is_custom(target: &Target, extras: &[PathBuf]) -> bool {
    extras.iter().any(|extra| util::is_within(extra, &target.path) || extra == &target.path)
}

/// Run the cleanup. With `apply == false` this only reports what would happen.
pub fn run_clean(options: &CleanOptions) -> Result<CleanReport, String> {
    // Explicit paths replace the built-in target list: cleaning one folder must
    // never silently include the user's whole temp directory.
    let targets: Vec<Target> = if options.extra_paths.is_empty() {
        scan::default_targets()
    } else {
        options
            .extra_paths
            .iter()
            .map(|path| {
                let canonical = util::validate_clean_root(path)?;
                Ok(Target::new(canonical, category_for_extra(path)))
            })
            .collect::<Result<Vec<Target>, String>>()?
    };
    run_clean_targets(&targets, &options.extra_paths, options)
}

/// Core cleanup loop over an explicit target list (used by tests and by callers
/// that need their own targets).
pub fn run_clean_targets(
    targets: &[Target],
    extras: &[PathBuf],
    options: &CleanOptions,
) -> Result<CleanReport, String> {
    let quarantine = if options.apply {
        let dir = options
            .quarantine_dir
            .clone()
            .unwrap_or_else(default_quarantine_dir);
        Some(Quarantine::new_with_dir(dir)?)
    } else {
        None
    };

    let mut report = CleanReport {
        dry_run: !options.apply,
        permanent: options.permanent,
        include_user_files: options.include_user_files,
        ..Default::default()
    };

    for target in targets {
        if !target.exists() {
            continue;
        }
        if target.category == Category::UserFiles && !options.include_user_files {
            // Still report the size so users can see what they are missing.
            report.skipped_user_files += 1;
            continue;
        }

        let walk = util::walk(&target.path);
        let scanned: u64 = walk.files.iter().map(|f| f.size).sum();
        report.scanned_bytes += scanned;
        let mut eligible_bytes: u64 = 0;

        let age_days = options.max_age_days.unwrap_or(target.category.default_age_days());
        let allow_permanent = options.permanent
            && target.category.rebuildable()
            && !is_custom(target, extras);

        for file in walk.files {
            let too_new = !util::older_than_days(file.modified, age_days);
            if too_new {
                report.skipped_too_new += 1;
                continue;
            }
            eligible_bytes += file.size;

            let action = if !options.apply {
                if allow_permanent {
                    "would-delete"
                } else {
                    "would-quarantine"
                }
            } else if allow_permanent {
                "deleted"
            } else {
                "quarantined"
            };

            if options.apply {
                let outcome = if allow_permanent {
                    match std::fs::remove_file(&file.path) {
                        Ok(()) => Ok(()),
                        Err(e) => Err(e.to_string()),
                    }
                } else if let Some(q) = &quarantine {
                    q.move_in(&file.path).map(|_| ()).map_err(|e| e.to_string())
                } else {
                    Ok(())
                };

                match outcome {
                    Ok(()) => {
                        report.moved += 1;
                        if allow_permanent {
                            report.freed_bytes += file.size;
                        } else {
                            report.quarantined_bytes += file.size;
                        }
                        report.items.push(Item {
                            path: file.path,
                            size: file.size,
                            action,
                            reason: if allow_permanent {
                                "rebuildable junk, permanently deleted".to_string()
                            } else {
                                "moved to quarantine (recoverable)".to_string()
                            },
                        });
                    }
                    Err(e) => {
                        report.failed += 1;
                        let reason = e.clone();
                        report.failed_paths.push((file.path.clone(), e));
                        report.items.push(Item {
                            path: file.path,
                            size: file.size,
                            action: "failed",
                            reason,
                        });
                    }
                }
            } else {
                report.items.push(Item {
                    path: file.path,
                    size: file.size,
                    action,
                    reason: if allow_permanent {
                        "rebuildable junk".to_string()
                    } else {
                        "recoverable".to_string()
                    },
                });
            }
        }
        report.reclaimable_bytes += eligible_bytes;
    }

    // Nothing else is removed: no directory pruning, no "empty trash" magic.
    Ok(report)
}

/// Human-readable summary of a clean report.
pub fn summarize(report: &CleanReport) -> String {
    let mut out = String::new();
    if report.dry_run {
        out.push_str("DRY RUN — nothing was changed.\n\n");
    }
    out.push_str(&format!(
        "Scanned: {} across {} eligible file(s)\n",
        util::format_bytes(report.scanned_bytes),
        report.items.len()
    ));
    out.push_str(&format!(
        "Reclaimable: {}\nFreed: {}\nQuarantined: {}\n",
        util::format_bytes(report.reclaimable_bytes),
        util::format_bytes(report.freed_bytes),
        util::format_bytes(report.quarantined_bytes),
    ));
    out.push_str(&format!(
        "Moved/removed: {}\nFailed: {}\nSkipped (too new): {}\nSkipped (user files): {}\n",
        report.moved,
        report.failed,
        report.skipped_too_new,
        report.skipped_user_files,
    ));

    if !report.failed_paths.is_empty() {
        out.push_str("\nFailures:\n");
        for (path, err) in &report.failed_paths {
            out.push_str(&format!("  {}: {}\n", util::short_path(path, 120), err));
        }
    }
    out
}
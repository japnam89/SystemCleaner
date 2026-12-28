//! CLI: a safe system cleaner. Anything destructive needs `--apply`, and
//! defaults to moving files to a quarantine folder instead of deleting them.

use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};

use cleanly_rs::{clean, dupes, scan, space, system, util};

#[derive(Parser, Debug)]
#[command(
    name = "cleanly",
    version,
    about = "Safe, cross-platform system cleaner and space auditor",
    after_help = "Safety model: without --apply nothing is changed. Caches/temp/logs are\nquarantined (recoverable) by default; --permanent deletes only rebuildable\njunk, and only with --apply. User files are never touched unless\n--include-user-files, and then they are quarantined, not deleted."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Show what is on disk and what is safe to clean (default)
    Scan {
        /// Extra directories to report on (replaces the built-in list)
        #[arg(short, long)]
        paths: Vec<PathBuf>,
        /// Emit JSON instead of a table
        #[arg(long)]
        json: bool,
    },
    /// Clean caches, temp files and logs
    Clean {
        /// Actually move/delete files (without this it is a dry run)
        #[arg(long)]
        apply: bool,
        /// Permanently delete rebuildable junk instead of quarantining it
        #[arg(long)]
        permanent: bool,
        /// Include user files (Downloads/Trash). They are quarantined, never deleted
        #[arg(long)]
        include_user_files: bool,
        /// Override the age threshold in days (default: per category)
        #[arg(long)]
        max_age_days: Option<u64>,
        /// Extra directories to clean (replaces built-in targets; quarantine only, never permanent)
        #[arg(short, long)]
        paths: Vec<PathBuf>,
        /// How many individual items to print (JSON always includes all)
        #[arg(long, default_value_t = 40)]
        limit: usize,
        /// Where moved files go (default: OS data dir / cleanly/trash)
        #[arg(long)]
        quarantine_dir: Option<PathBuf>,
        /// Emit JSON instead of a table
        #[arg(long)]
        json: bool,
    },
    /// Find files with identical content (keeps the newest copy)
    Dupes {
        /// Directories to scan (default: ~/Downloads)
        roots: Vec<PathBuf>,
        /// Ignore files smaller than this many megabytes
        #[arg(long, default_value_t = 0)]
        min_size_mb: u64,
        /// Actually move/remove duplicate copies
        #[arg(long)]
        apply: bool,
        /// Permanently delete redundant copies (instead of quarantining)
        #[arg(long)]
        permanent: bool,
        /// How many groups to print
        #[arg(long, default_value_t = 40)]
        limit: usize,
        /// Where moved copies go (default: OS data dir / cleanly/trash)
        #[arg(long)]
        quarantine_dir: Option<PathBuf>,
        /// Emit JSON instead of a table
        #[arg(long)]
        json: bool,
    },
    /// List large files
    Large {
        /// Directory to scan (default: $HOME)
        #[arg(default_value = "")]
        path: String,
        /// Minimum size in megabytes (default: 512)
        #[arg(long, default_value_t = 512)]
        min_size_mb: u64,
        /// Emit JSON instead of a table
        #[arg(long)]
        json: bool,
    },
    /// Show where space goes: a tree plus extension breakdown
    Space {
        /// Directory to inspect (default: .)
        #[arg(default_value = ".")]
        path: String,
        /// Tree depth (default: 2)
        #[arg(long, default_value_t = 2)]
        depth: usize,
        /// Emit JSON instead of a table
        #[arg(long)]
        json: bool,
    },
    /// List installed applications
    Apps {
        /// Include directory sizes (slow on many apps)
        #[arg(long)]
        size: bool,
        /// Emit JSON instead of a table
        #[arg(long)]
        json: bool,
    },
    /// List, enable or disable startup items
    Startup {
        /// Enable an item (substring match on the name)
        #[arg(long)]
        enable: Option<String>,
        /// Disable an item (substring match on the name)
        #[arg(long)]
        disable: Option<String>,
        /// Emit JSON instead of a table
        #[arg(long)]
        json: bool,
    },
    /// Check firewall/security state the OS exposes
    Protection {
        /// Emit JSON instead of a table
        #[arg(long)]
        json: bool,
    },
    /// Best-effort tuneup (DNS flush; optional cache drop with --apply)
    Tuneup {
        /// Apply privileged steps that need root
        #[arg(long)]
        apply: bool,
        /// Emit JSON instead of a table
        #[arg(long)]
        json: bool,
    },
}

fn main() {
    let cli = Cli::parse();
    let command = cli.command.unwrap_or(Command::Scan { paths: Vec::new(), json: false });
    let code = match run(command) {
        Ok(()) => 0,
        Err(err) => {
            eprintln!("error: {err}");
            1
        }
    };
    std::process::exit(code);
}

fn run(command: Command) -> Result<(), String> {
    match command {
        Command::Scan { paths, json } => cmd_scan(&paths, json),
        Command::Clean { apply, permanent, include_user_files, max_age_days, paths, limit, quarantine_dir, json } => {
            cmd_clean(
                clean::CleanOptions {
                    apply,
                    permanent,
                    include_user_files,
                    max_age_days,
                    extra_paths: paths,
                    quarantine_dir,
                },
                limit,
                json,
            )
        }
        Command::Dupes { roots, min_size_mb, apply, permanent, limit, quarantine_dir, json } => {
            cmd_dupes(&roots, min_size_mb, apply, permanent, limit, quarantine_dir, json)
        }
        Command::Large { path, min_size_mb, json } => cmd_large(Path::new(&path), min_size_mb, json),
        Command::Space { path, depth, json } => cmd_space(Path::new(&path), depth, json),
        Command::Apps { size, json } => cmd_apps(size, json),
        Command::Startup { enable, disable, json } => cmd_startup(enable.as_deref(), disable.as_deref(), json),
        Command::Protection { json } => cmd_protection(json),
        Command::Tuneup { apply, json } => cmd_tuneup(apply, json),
    }
}

fn default_downloads() -> PathBuf {
    dirs::home_dir().map(|h| h.join("Downloads")).unwrap_or_else(|| PathBuf::from("."))
}

fn cmd_scan(extra: &[PathBuf], json: bool) -> Result<(), String> {
    let targets: Vec<scan::Target> = if extra.is_empty() {
        scan::default_targets()
    } else {
        extra
            .iter()
            .map(|path| {
                let canonical = util::validate_clean_root(path)?;
                Ok(scan::Target::new(canonical, scan::Category::Custom))
            })
            .collect::<Result<Vec<scan::Target>, String>>()?
    };
    let outcomes = scan::scan_targets(&targets);

    let total_size: u64 = outcomes.iter().map(|o| o.size).sum();
    let reclaimable: u64 = outcomes
        .iter()
        .filter(|o| o.rebuildable())
        .map(|o| o.size)
        .sum();

    if json {
        let value = serde_json::json!({
            "total_bytes": total_size,
            "reclaimable_bytes": reclaimable,
            "targets": outcomes.iter().map(|o| serde_json::json!({
                "path": o.target.path,
                "category": o.target.category.label(),
                "rebuildable": o.rebuildable(),
                "size_bytes": o.size,
                "files": o.files,
                "errors": o.errors,
            })).collect::<Vec<_>>(),
        });
        println!("{}", serde_json::to_string_pretty(&value).unwrap_or_default());
        return Ok(());
    }

    println!("cleanly — disk snapshot\n");
    println!("{:<18}{:>12}{:>8}  path", "category", "size", "files");
    println!("{}", "-".repeat(96));
    for o in &outcomes {
        println!(
            "{:<18}{:>12}{:>8}  {}",
            o.target.category.label(),
            util::format_bytes(o.size),
            o.files,
            o.target.path.display()
        );
    }
    println!("{}", "-".repeat(96));
    println!(
        "{:<18}{:>12}{:>8}  ",
        "total",
        util::format_bytes(total_size),
        outcomes.iter().map(|o| o.files).sum::<usize>()
    );
    println!();
    println!("Rebuildable junk found: {}", util::format_bytes(reclaimable));
    println!();
    println!("Next steps:");
    if reclaimable > 0 {
        println!("  cleanly clean                 # dry run: what would be quarantined");
        println!("  cleanly clean --apply         # move junk to quarantine (recoverable)");
        println!("  cleanly clean --apply --permanent  # actually delete rebuildable junk");
    } else {
        println!("  Nothing reclaimable in the default targets. Try: cleanly space");
    }
    println!("  cleanly dupes                 # find duplicate files");
    println!("  cleanly space                 # see where space goes");
    Ok(())
}

fn cmd_clean(opts: clean::CleanOptions, limit: usize, json: bool) -> Result<(), String> {
    let report = clean::run_clean(&opts)?;

    if json {
        let data = serde_json::json!({
            "dry_run": report.dry_run,
            "permanent": report.permanent,
            "include_user_files": report.include_user_files,
            "scanned_bytes": report.scanned_bytes,
            "reclaimable_bytes": report.reclaimable_bytes,
            "freed_bytes": report.freed_bytes,
            "quarantined_bytes": report.quarantined_bytes,
            "moved": report.moved,
            "failed": report.failed,
            "skipped_too_new": report.skipped_too_new,
            "skipped_user_files": report.skipped_user_files,
            "items": report.items.iter().map(|i| serde_json::json!({
                "path": i.path,
                "size": i.size,
                "action": i.action,
                "reason": i.reason,
            })).collect::<Vec<_>>(),
            "failures": report.failed_paths.iter().map(|(p, e)| serde_json::json!({
                "path": p, "error": e,
            })).collect::<Vec<_>>(),
        });
        println!("{}", serde_json::to_string_pretty(&data).unwrap_or_default());
        return Ok(());
    }

    println!("{}", clean::summarize(&report));
    if report.items.is_empty() {
        return Ok(());
    }

    println!("Items (showing first {} of {}):",
        limit.min(report.items.len()),
        report.items.len());
    for item in report.items.iter().take(limit) {
        println!(
            "  {:<18} {:>12}  {}",
            item.action,
            util::format_bytes(item.size),
            util::short_path(&item.path, 140)
        );
    }
    if report.items.len() > limit {
        println!("  ... and {} more (use --json or a larger --limit)", report.items.len() - limit);
    }
    if report.dry_run {
        println!();
        println!("Re-run with --apply to execute. Caches move to a quarantine folder;");
        println!("use --permanent only for rebuildable junk and only with --apply.");
    }
    Ok(())
}

fn cmd_dupes(
    roots: &[PathBuf],
    min_size_mb: u64,
    apply: bool,
    permanent: bool,
    limit: usize,
    quarantine_dir: Option<PathBuf>,
    json: bool,
) -> Result<(), String> {
    let roots: Vec<PathBuf> = if roots.is_empty() {
        vec![default_downloads()]
    } else {
        roots.to_vec()
    };

    let min_size = min_size_mb.saturating_mul(1024 * 1024);
    let scan = dupes::find_duplicates(&roots, min_size)?;

    if json {
        let quarantine = if apply && !permanent {
            Some(match quarantine_dir {
                Some(dir) => clean::Quarantine::new_with_dir(dir)?,
                None => clean::Quarantine::new()?,
            })
        } else {
            None
        };
        let removal = dupes::remove_duplicates(&scan.groups, apply, permanent, quarantine.as_ref());
        let data = serde_json::json!({
            "roots": roots,
            "apply": apply,
            "permanent": permanent,
            "files_scanned": scan.files_scanned,
            "bytes_scanned": scan.bytes,
            "groups": scan.groups.iter().enumerate().map(|(i, g)| serde_json::json!({
                "index": i + 1,
                "hash": g.hash,
                "size": g.size,
                "keeper": g.keeper,
                "duplicates": g.duplicates.iter().map(|d| d.path.clone()).collect::<Vec<_>>(),
                "wasted_bytes": g.wasted_bytes(),
            })).collect::<Vec<_>>(),
            "wasted_bytes": scan.wasted_bytes(),
            "removed": removal.removed,
            "removed_bytes": removal.bytes,
            "failed": removal.failed,
        });
        println!("{}", serde_json::to_string_pretty(&data).unwrap_or_default());
        return Ok(());
    }

    println!(
        "Duplicate scan of {} ({} files, {})",
        if roots.len() == 1 {
            roots[0].display().to_string()
        } else {
            format!("{} dirs", roots.len())
        },
        scan.files_scanned,
        util::format_bytes(scan.bytes)
    );
    println!();

    if scan.groups.is_empty() {
        println!("No duplicate files found.");
        return Ok(());
    }

    for (i, group) in scan.groups.iter().take(limit).enumerate() {
        println!("{}", dupes::format_group(i, group));
    }
    if scan.groups.len() > limit {
        println!("... and {} more groups\n", scan.groups.len() - limit);
    }

    println!(
        "Groups: {} — reclaimable: {}\n",
        scan.groups.len(),
        util::format_bytes(scan.wasted_bytes())
    );

    if !apply {
        println!("Dry run. Re-run with --apply to move redundant copies to quarantine");
        println!("(the newest copy is kept). Use --permanent to delete them instead.");
        return Ok(());
    }

    let quarantine = if permanent {
        None
    } else {
        Some(match quarantine_dir {
            Some(dir) => clean::Quarantine::new_with_dir(dir)?,
            None => clean::Quarantine::new()?,
        })
    };
    let removal = dupes::remove_duplicates(&scan.groups, true, permanent, quarantine.as_ref());
    println!(
        "{} duplicate copy(s) handled — {} recovered, {} failed",
        removal.removed,
        util::format_bytes(removal.bytes),
        removal.failed
    );
    for (path, err) in &removal.failures {
        println!("  failed: {} — {}", util::short_path(path, 140), err);
    }
    Ok(())
}

fn cmd_large(path: &Path, min_size_mb: u64, json: bool) -> Result<(), String> {
    let root = if path.as_os_str().is_empty() {
        dirs::home_dir().unwrap_or_else(|| PathBuf::from("."))
    } else {
        path.to_path_buf()
    };
    let min = min_size_mb.saturating_mul(1024 * 1024);
    let files = space::large_files(&root, min);

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "root": root,
                "min_size_mb": min_size_mb,
                "count": files.len(),
                "bytes": files.iter().map(|f| f.size).sum::<u64>(),
                "files": files.iter().map(|f| serde_json::json!({
                    "path": f.path, "size": f.size, "modified": f.modified,
                })).collect::<Vec<_>>(),
            }))
            .unwrap_or_default()
        );
        return Ok(());
    }

    println!("Large files over {} under {}\n", util::format_bytes(min), root.display());
    if files.is_empty() {
        println!("None found.");
        return Ok(());
    }
    for (i, f) in files.iter().enumerate() {
        println!("{:>4}. {:>12}  {}", i + 1, util::format_bytes(f.size), util::short_path(&f.path, 160));
    }
    let total: u64 = files.iter().map(|f| f.size).sum();
    println!();
    println!("{} file(s), {}", files.len(), util::format_bytes(total));
    Ok(())
}

fn cmd_space(path: &Path, depth: usize, json: bool) -> Result<(), String> {
    let root = util::validate_clean_root(path)?;
    let tree = space::build_tree(&root, depth);
    let extensions = space::extension_breakdown(&root);

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "root": root,
                "total_bytes": tree.size,
                "file_count": tree.file_count,
                "extensions": extensions.iter().map(|(ext, size, count)| serde_json::json!({
                    "extension": ext, "bytes": size, "files": count,
                })).collect::<Vec<_>>(),
            }))
            .unwrap_or_default()
        );
        return Ok(());
    }

    println!("Space map: {}\n", root.display());
    let mut rendered = String::new();
    space::render_tree(&tree, 0, depth, &mut rendered);
    println!("{rendered}");

    println!("Largest extensions:");
    for (ext, size, count) in extensions.iter().take(15) {
        println!("  {:<12} {:>12}  {} file(s)", ext, util::format_bytes(*size), count);
    }
    Ok(())
}

fn cmd_apps(include_size: bool, json: bool) -> Result<(), String> {
    let apps = system::list_apps(include_size);

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "count": apps.len(),
                "apps": apps.iter().map(|a| serde_json::json!({
                    "name": a.name, "path": a.path, "kind": a.kind, "size_bytes": a.size,
                })).collect::<Vec<_>>(),
            }))
            .unwrap_or_default()
        );
        return Ok(());
    }

    println!(
        "{} installed {}:",
        apps.len(),
        if apps.len() == 1 { "entry" } else { "entries" }
    );
    println!();
    for app in &apps {
        let size = if include_size {
            format!(" {}", util::format_bytes(app.size))
        } else {
            String::new()
        };
        println!("  {:<48} {:<20}{}", app.name, app.kind, size);
        println!("      {}", app.path.display());
    }
    if !include_size {
        println!();
        println!("Pass --size to include directory sizes (slow).");
    }
    Ok(())
}

fn cmd_startup(enable: Option<&str>, disable: Option<&str>, json: bool) -> Result<(), String> {
    let items = system::list_startup();

    if let Some(pattern) = enable.or(disable) {
        let want_enabled = enable.is_some();
        let matches: Vec<&system::StartupItem> = items
            .iter()
            .filter(|i| i.name.to_lowercase().contains(&pattern.to_lowercase()))
            .collect();

        if matches.is_empty() {
            return Err(format!("no startup item matching '{pattern}'"));
        }
        if matches.len() > 1 {
            return Err(format!("'{pattern}' matches {} items — be more specific", matches.len()));
        }

        let item = matches[0];
        system::set_startup_enabled(item, want_enabled)?;
        let updated = system::list_startup();
        if json {
            println!(
                "{}",
                serde_json::to_string_pretty(&serde_json::json!({
                    "action": if want_enabled { "enabled" } else { "disabled" },
                    "name": item.name,
                    "path": item.path,
                    "items": updated.iter().map(|i| serde_json::json!({
                        "name": i.name, "path": i.path, "enabled": i.enabled,
                    })).collect::<Vec<_>>(),
                }))
                .unwrap_or_default()
            );
        } else {
            println!(
                "{}: {} ({})",
                if want_enabled { "enabled" } else { "disabled" },
                item.name,
                item.path.display()
            );
        }
        return Ok(());
    }

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "items": items.iter().map(|i| serde_json::json!({
                    "name": i.name, "path": i.path, "enabled": i.enabled, "kind": i.kind,
                })).collect::<Vec<_>>(),
            }))
            .unwrap_or_default()
        );
        return Ok(());
    }

    println!("Startup items ({} total):\n", items.len());
    for item in &items {
        println!(
            "  {} {:<44} {}",
            if item.enabled { "✅" } else { "⏹️" },
            item.name,
            item.path.display()
        );
    }
    println!();
    println!("Disable: cleanly startup --disable \"name\"");
    println!("Enable:  cleanly startup --enable \"name\"");
    Ok(())
}

fn cmd_protection(json: bool) -> Result<(), String> {
    let checks = system::check_protection();

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "checks": checks.iter().map(|c| serde_json::json!({
                    "name": c.name, "enabled": c.enabled, "detail": c.detail,
                })).collect::<Vec<_>>(),
            }))
            .unwrap_or_default()
        );
        return Ok(());
    }

    println!("Protection status (what the OS exposes):\n");
    for check in &checks {
        println!(
            "  {} {:<28} {}",
            if check.enabled { "✅" } else { "⚠️" },
            check.name,
            check.detail
        );
    }
    println!();
    println!("This inspects the system; it is not an antivirus and does not replace one.");
    Ok(())
}

fn cmd_tuneup(apply: bool, json: bool) -> Result<(), String> {
    let actions = system::tuneup(apply);

    if json {
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "apply": apply,
                "actions": actions.iter().map(|a| serde_json::json!({
                    "name": a.name, "ok": a.ok, "detail": a.detail,
                })).collect::<Vec<_>>(),
            }))
            .unwrap_or_default()
        );
        return Ok(());
    }

    println!("Tuneup (apply={}):\n", apply);
    for action in &actions {
        println!(
            "  {} {:<26} {}",
            if action.ok { "✅" } else { "⚠️" },
            action.name,
            action.detail
        );
    }
    println!();
    println!("Note: dropping OS cache may need root. Memory is not trimmed: there is");
    println!("no portable safe way to shrink another process's RSS.");
    Ok(())
}
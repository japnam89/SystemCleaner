slint::include_modules!();

use std::path::PathBuf;
use std::process::Command;
use std::thread;

use cleanly_rs::clean::{self, CleanOptions, Quarantine};
use cleanly_rs::dupes;
use cleanly_rs::scan;
use cleanly_rs::space;
use cleanly_rs::util;
use slint::{ModelRc, VecModel};
#[derive(Clone, Debug)]
enum Job {
    Scan,
    CleanDry,
    CleanApply { permanent: bool },
    Large,
    Duplicates,
    DuplicatesApply,
}

enum JobOutcome {
    Scan {
        rows: Vec<ScanRow>,
        summary: String,
        log: String,
        page: i32,
    },
    Clean {
        rows: Vec<CleanRow>,
        summary: String,
        log: String,
        page: i32,
    },
    Large {
        rows: Vec<LargeRow>,
        summary: String,
        log: String,
        page: i32,
    },
    Duplicates {
        rows: Vec<DupRow>,
        summary: String,
        log: String,
        page: i32,
    },
}

impl JobOutcome {
    fn apply(self, ui: &App) {
        let data = ui.global::<AppData>();

        match self {
            JobOutcome::Scan {
                rows,
                summary,
                log,
                page,
            } => {
                data.set_scan_rows(ModelRc::new(VecModel::from(rows)));
                data.set_scan_summary(summary.into());
                data.set_log(log.into());
                data.set_page(page);
            }
            JobOutcome::Clean {
                rows,
                summary,
                log,
                page,
            } => {
                data.set_clean_rows(ModelRc::new(VecModel::from(rows)));
                data.set_clean_summary(summary.into());
                data.set_log(log.into());
                data.set_page(page);
            }
            JobOutcome::Large {
                rows,
                summary,
                log,
                page,
            } => {
                data.set_large_rows(ModelRc::new(VecModel::from(rows)));
                data.set_large_summary(summary.into());
                data.set_log(log.into());
                data.set_page(page);
            }
            JobOutcome::Duplicates {
                rows,
                summary,
                log,
                page,
            } => {
                data.set_dup_rows(ModelRc::new(VecModel::from(rows)));
                data.set_dup_summary(summary.into());
                data.set_log(log.into());
                data.set_page(page);
            }
        }
    }
}

fn start_job(ui: &App, job: Job) {
    ui.global::<AppData>().set_busy(true);
    ui.global::<AppData>().set_armed(false);
    ui.global::<AppData>().set_status("Working…".into());

    let weak = ui.as_weak();
    thread::spawn(move || {
        let result = execute_job(&job);
        let _ = slint::invoke_from_event_loop(move || {
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let data = ui.global::<AppData>();
            data.set_busy(false);

            match result {
                Ok(outcome) => {
                    let status = match &outcome {
                        JobOutcome::Scan { .. } => "Scan complete",
                        JobOutcome::Clean { .. } => "Cleanup complete",
                        JobOutcome::Large { .. } => "Large-file scan complete",
                        JobOutcome::Duplicates { .. } => "Duplicate scan complete",
                    };
                    data.set_status(status.into());
                    outcome.apply(&ui);
                }
                Err(error) => {
                    data.set_status("Failed".into());
                    data.set_log(format!("Error: {error}\n").into());
                }
            }
        });
    });
}

fn execute_job(job: &Job) -> Result<JobOutcome, String> {
    match job {
        Job::Scan => scan_job(),
        Job::CleanDry => clean_job(false, false),
        Job::CleanApply { permanent } => clean_job(true, *permanent),
        Job::Large => large_job(),
        Job::Duplicates => duplicate_job(false),
        Job::DuplicatesApply => duplicate_job(true),
    }
}

fn scan_job() -> Result<JobOutcome, String> {
    let outcomes = scan::scan_targets(&scan::default_targets());
    let mut total = 0u64;
    let mut files = 0usize;
    let mut errors = 0usize;
    let mut rows = Vec::new();
    let mut log = String::new();

    for outcome in &outcomes {
        total += outcome.size;
        files += outcome.files;
        errors += outcome.errors;
        rows.push(ScanRow {
            path: util::short_path(&outcome.target.path, 180).into(),
            category: outcome.target.category.label().into(),
            size: util::format_bytes(outcome.size).into(),
            files: outcome.files.to_string().into(),
            rebuildable: outcome.rebuildable(),
        });
        log.push_str(&format!(
            "{}  [{}]  {}  |  {} files, {} errors  |  rebuildable: {}\n",
            outcome.target.path.display(),
            outcome.target.category.label(),
            util::format_bytes(outcome.size),
            outcome.files,
            outcome.errors,
            if outcome.rebuildable() { "yes" } else { "no" },
        ));
    }

    log.push_str(&format!(
        "\n{} targets — {} total, {} files, {} errors\n",
        outcomes.len(),
        util::format_bytes(total),
        files,
        errors
    ));

    let truncated = rows.len() < outcomes.len();
    Ok(JobOutcome::Scan {
        rows,
        summary: format!(
            "{} targets — {} total — {} files{}",
            outcomes.len(),
            util::format_bytes(total),
            files,
            if truncated { " (showing first)" } else { "" }
        ),
        log,
        page: 1,
    })
}

fn clean_job(apply: bool, permanent: bool) -> Result<JobOutcome, String> {
    let options = CleanOptions {
        apply,
        permanent,
        include_user_files: false,
        max_age_days: None,
        extra_paths: Vec::new(),
        quarantine_dir: None,
    };

    let report = clean::run_clean(&options).map_err(|error| error.to_string())?;
    let mut rows = Vec::new();
    for item in report.items.iter().take(6) {
        rows.push(CleanRow {
            path: util::short_path(&item.path, 180).into(),
            size: util::format_bytes(item.size).into(),
            action: item.action.into(),
            reason: item.reason.clone().into(),
        });
    }

    let mut log = format!(
        "{} — {} item(s)\nscanned: {}   reclaimable: {}\nquarantined: {}   freed: {}\nmoved: {}  failed: {}  skipped-new: {}  skipped-user: {}\n\n",
        if report.dry_run { "Dry run" } else { "Applied" },
        report.total_items(),
        util::format_bytes(report.scanned_bytes),
        util::format_bytes(report.reclaimable_bytes),
        util::format_bytes(report.quarantined_bytes),
        util::format_bytes(report.freed_bytes),
        report.moved,
        report.failed,
        report.skipped_too_new,
        report.skipped_user_files,
    );

    let log_truncated = report.items.len() > 500;
    for item in report.items.iter().take(500) {
        log.push_str(&format!(
            "{:>10}  {:<18} {} — {}\n",
            util::format_bytes(item.size),
            item.action,
            util::short_path(&item.path, 180),
            item.reason,
        ));
    }
    if log_truncated {
        log.push_str("... truncated\n");
    }
    for (path, error) in &report.failed_paths {
        log.push_str(&format!("FAILED {}: {}\n", path.display(), error));
    }

    let summary = format!(
        "{} — {} item(s) — {} reclaimable{}",
        if report.dry_run { "Dry run" } else { "Applied" },
        report.total_items(),
        util::format_bytes(report.reclaimable_bytes),
        if rows.len() < report.total_items() {
            " (showing first)"
        } else {
            ""
        },
    );

    Ok(JobOutcome::Clean {
        rows,
        summary,
        log,
        page: 2,
    })
}

fn large_job() -> Result<JobOutcome, String> {
    let root = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
    let files = space::large_files(&root, 512 * 1024 * 1024);
    let mut rows = Vec::new();
    let mut log = String::new();

    let total: u64 = files.iter().map(|file| file.size).sum();
    let log_truncated = files.len() > 500;
    for (index, file) in files.iter().take(500).enumerate() {
        let name = file
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("")
            .to_string();
        let ext = file
            .path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| format!(".{}", ext.to_lowercase()))
            .unwrap_or_else(|| "(none)".to_string());
        if index < 4 {
            rows.push(LargeRow {
                name: name.into(),
                path: file.path.display().to_string().into(),
                size: util::format_bytes(file.size).into(),
                ext: ext.clone().into(),
                modified: full_time(file.modified).into(),
            });
        }
        log.push_str(&format!(
            "{}  {}  {}  {}\n",
            util::format_bytes(file.size),
            full_time(file.modified),
            ext,
            file.path.display()
        ));
    }

    log.push_str(&format!(
        "\n{} files ≥ 512 MB under {} — {}\n",
        files.len(),
        root.display(),
        util::format_bytes(total)
    ));
    if log_truncated {
        log.push_str("... truncated\n");
    }

    let truncated = rows.len() < files.len();
    Ok(JobOutcome::Large {
        rows,
        summary: format!(
            "Home folder — {} files — {} total — {}{}",
            files.len(),
            util::format_bytes(total),
            root.display(),
            if truncated { " (showing first)" } else { "" }
        ),
        log,
        page: 3,
    })
}

fn duplicate_job(apply: bool) -> Result<JobOutcome, String> {
    let roots = duplicate_roots();
    let scan =
        dupes::find_duplicates(&roots, 50 * 1024 * 1024).map_err(|error| error.to_string())?;

    let mut rows = Vec::new();
    for group in scan.groups.iter().take(4) {
        let duplicates = group
            .duplicates
            .iter()
            .take(8)
            .map(|duplicate| util::short_path(&duplicate.path, 120))
            .collect::<Vec<_>>()
            .join("; ");
        rows.push(DupRow {
            title: format!("{} copies", group.duplicates.len() + 1).into(),
            size: util::format_bytes(group.wasted_bytes()).into(),
            keeper: util::short_path(&group.keeper, 120).into(),
            dups: if duplicates.is_empty() {
                "(none)".to_string().into()
            } else {
                duplicates.into()
            },
        });
    }

    let mut log = String::new();
    let mut moved = 0usize;
    let mut reclaimed = 0u64;
    let mut failed = 0usize;
    if apply {
        let quarantine = Quarantine::new().map_err(|error| error.to_string())?;
        let report = dupes::remove_duplicates(&scan.groups, true, false, Some(&quarantine));
        moved = report.removed;
        reclaimed = report.bytes;
        failed = report.failed;
        log.push_str(&format!(
            "Moved {} duplicate copies ({}); kept the newest copy in each group.\nFailed: {}\n\n",
            moved,
            util::format_bytes(reclaimed),
            failed,
        ));
        for (path, error) in &report.failures {
            log.push_str(&format!("FAILED {}: {}\n", path.display(), error));
        }
    } else {
        log.push_str(&format!(
            "{} groups — {} files scanned — {} wasted\n\n",
            scan.groups.len(),
            scan.files_scanned,
            util::format_bytes(scan.wasted_bytes()),
        ));
    }

    for (index, group) in scan.groups.iter().take(100).enumerate() {
        log.push_str(&dupes::format_group(index + 1, group));
    }
    if scan.groups.len() > 100 {
        log.push_str("... truncated\n");
    }

    let summary = if apply {
        format!(
            "Moved {} duplicate copies — {} reclaimed — {} failed",
            moved,
            util::format_bytes(reclaimed),
            failed
        )
    } else {
        format!(
            "{} groups — {} files scanned — {} wasted{}",
            scan.groups.len(),
            scan.files_scanned,
            util::format_bytes(scan.wasted_bytes()),
            if rows.len() < scan.groups.len() {
                " (showing first)"
            } else {
                ""
            },
        )
    };

    Ok(JobOutcome::Duplicates {
        rows,
        summary,
        log,
        page: 4,
    })
}

fn duplicate_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(home) = dirs::home_dir() {
        for name in ["Downloads", "Documents", "Desktop"] {
            let path = home.join(name);
            if path.is_dir() {
                roots.push(path);
            }
        }
        if roots.is_empty() {
            roots.push(home);
        }
    }
    roots
}

fn full_time(modified: Option<u64>) -> String {
    let Some(seconds) = modified else {
        return "—".to_string();
    };
    chrono::DateTime::<chrono::Utc>::from_timestamp(seconds as i64, 0)
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "—".to_string())
}

fn reveal_large(ui: &App, path: &str) {
    let path = PathBuf::from(path);
    let result: Result<(), String> = if cfg!(target_os = "macos") {
        Command::new("open")
            .arg("-R")
            .arg(&path)
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    } else if cfg!(target_os = "windows") {
        Command::new("explorer")
            .arg(format!("/select,{}", path.display()))
            .spawn()
            .map(|_| ())
            .map_err(|error| error.to_string())
    } else {
        match path.parent() {
            Some(directory) => Command::new("xdg-open")
                .arg(directory)
                .spawn()
                .map(|_| ())
                .map_err(|error| error.to_string()),
            None => Ok(()),
        }
    };

    let data = ui.global::<AppData>();
    let current = data.get_log();
    match result {
        Ok(()) => {
            data.set_status("Revealed in file manager".into());
            data.set_log(format!("{current}Revealed: {}\n", path.display()).into());
        }
        Err(error) => {
            data.set_status("Could not reveal file".into());
            data.set_log(
                format!("{current}Failed to reveal {}: {}\n", path.display(), error).into(),
            );
        }
    }
}

fn main() {
    let ui = App::new().expect("failed to initialize GUI");
    ui.global::<AppData>()
        .set_quarantine(clean::default_quarantine_dir().display().to_string().into());

    let ui_weak = ui.as_weak();
    let tab_weak = ui_weak.clone();
    ui.global::<Actions>().on_tab(move |page| {
        let Some(ui) = tab_weak.upgrade() else {
            return;
        };
        ui.global::<AppData>().set_page(page);
        ui.global::<AppData>().set_armed(false);
    });

    let scan_weak = ui_weak.clone();
    ui.global::<Actions>().on_scan(move || {
        let Some(ui) = scan_weak.upgrade() else {
            return;
        };
        start_job(&ui, Job::Scan);
    });

    let dry_weak = ui_weak.clone();
    ui.global::<Actions>().on_clean_dry(move || {
        let Some(ui) = dry_weak.upgrade() else {
            return;
        };
        start_job(&ui, Job::CleanDry);
    });

    let apply_weak = ui_weak.clone();
    ui.global::<Actions>().on_clean_apply(move || {
        let Some(ui) = apply_weak.upgrade() else {
            return;
        };
        let data = ui.global::<AppData>();
        if data.get_armed() {
            let permanent = data.get_permanent();
            start_job(&ui, Job::CleanApply { permanent });
        } else {
            data.set_armed(true);
            data.set_status("Apply armed — click again to quarantine".into());
        }
    });

    let large_weak = ui_weak.clone();
    ui.global::<Actions>().on_large(move || {
        let Some(ui) = large_weak.upgrade() else {
            return;
        };
        start_job(&ui, Job::Large);
    });

    let dupes_weak = ui_weak.clone();
    ui.global::<Actions>().on_dupes(move || {
        let Some(ui) = dupes_weak.upgrade() else {
            return;
        };
        start_job(&ui, Job::Duplicates);
    });

    let dupes_apply_weak = ui_weak.clone();
    ui.global::<Actions>().on_dupes_apply(move || {
        let Some(ui) = dupes_apply_weak.upgrade() else {
            return;
        };
        let data = ui.global::<AppData>();
        if data.get_armed() {
            start_job(&ui, Job::DuplicatesApply);
        } else {
            data.set_armed(true);
            data.set_status("Apply armed — click again to move duplicates".into());
        }
    });

    let reveal_weak = ui_weak.clone();
    ui.global::<Actions>().on_reveal_large(move |path| {
        let Some(ui) = reveal_weak.upgrade() else {
            return;
        };
        reveal_large(&ui, &path);
    });

    ui.run().unwrap();
}

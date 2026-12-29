slint::include_modules!();

use slint::ComponentHandle;

use cleanly_rs::scan::{self, default_targets};

fn clean_report(apply: bool) -> String {
    let options = cleanly_rs::clean::CleanOptions {
        apply,
        permanent: false,
        include_user_files: false,
        max_age_days: None,
        extra_paths: Vec::new(),
        quarantine_dir: None,
    };

    match cleanly_rs::clean::run_clean(&options) {
        Ok(report) => {
            let mut text = format!(
                "{} — {} item(s)\nscanned: {}   reclaimable: {}\nquarantined: {}   freed: {}\nmoved: {}  failed: {}  skipped-new: {}  skipped-user: {}\n\n",
                if report.dry_run { "Dry run" } else { "Quarantined" },
                report.total_items(),
                cleanly_rs::util::format_bytes(report.scanned_bytes),
                cleanly_rs::util::format_bytes(report.reclaimable_bytes),
                cleanly_rs::util::format_bytes(report.quarantined_bytes),
                cleanly_rs::util::format_bytes(report.freed_bytes),
                report.moved,
                report.failed,
                report.skipped_too_new,
                report.skipped_user_files,
            );

            for item in report.items.iter().take(200) {
                text.push_str(&format!(
                    "{:>10}  {:<14} {} — {}\n",
                    cleanly_rs::util::format_bytes(item.size),
                    item.action,
                    item.path.display(),
                    item.reason,
                ));
            }
            if report.items.len() > 200 {
                text.push_str("... truncated\n");
            }
            for (path, error) in &report.failed_paths {
                text.push_str(&format!("FAILED {}: {}\n", path.display(), error));
            }
            text
        }
        Err(error) => format!("cleanup failed: {error}\n"),
    }
}

fn main() {
    let ui = App::new().expect("failed to initialize GUI");
    let ui_weak = ui.as_weak();

    let scan_weak = ui_weak.clone();
    ui.on_scan(move || {
        let ui = scan_weak.upgrade().expect("UI gone");
        ui.set_busy(true);
        ui.set_armed(false);
        ui.set_log("Scanning...".into());

        let outcomes = scan::scan_targets(&default_targets());
        let mut total = 0u64;
        let mut files = 0usize;
        let mut errors = 0usize;
        let mut text = String::new();

        for o in &outcomes {
            total += o.size;
            files += o.files;
            errors += o.errors;
            text.push_str(&format!(
                "{}  [{}]  {}  |  {} files, {} errors  |  rebuildable: {}\n",
                o.target.path.display(),
                o.target.category.label(),
                cleanly_rs::util::format_bytes(o.size),
                o.files,
                o.errors,
                if o.rebuildable() { "yes" } else { "no" },
            ));
        }

        text.push_str(&format!(
            "\n{} targets — {} total, {} files, {} errors\n",
            outcomes.len(),
            cleanly_rs::util::format_bytes(total),
            files,
            errors
        ));

        ui.set_log(text.into());
        ui.set_busy(false);
    });

    let dry_weak = ui_weak.clone();
    ui.on_clean_dry(move || {
        let ui = dry_weak.upgrade().expect("UI gone");
        ui.set_busy(true);
        ui.set_armed(false);
        ui.set_log("Cleaning (dry run)...".into());
        let report = clean_report(false);
        ui.set_log(report.into());
        ui.set_busy(false);
    });

    let apply_weak = ui_weak.clone();
    ui.on_apply(move || {
        let ui = apply_weak.upgrade().expect("UI gone");
        ui.set_busy(true);
        ui.set_armed(false);
        ui.set_log("Quarantining...".into());
        let report = clean_report(true);
        ui.set_log(report.into());
        ui.set_busy(false);
    });

    ui.set_quarantine(
        cleanly_rs::clean::default_quarantine_dir()
            .display()
            .to_string()
            .into(),
    );
    ui.run().unwrap();
}

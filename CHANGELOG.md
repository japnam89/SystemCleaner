# Changelog

All notable changes to this project will be documented in this file.

### cleanly-gui (Slint) 0.3.0 — 2026-12-29
- Phase 2: Space Map, Speed (startup + tuneup), Applications inventory/reveal,
  and read-only Protection views, all using the cleanly-rs library and
  background jobs. App uninstall remains unavailable and is called out in the UI.

### cleanly-gui (Slint) 0.2.1 — 2026-12-29
- Large Files now displays filename, full path, extension, size, and full
  modified timestamp, plus a per-row **Reveal** button. macOS highlights the
  file in Finder, Windows selects it in Explorer, and Linux opens the parent
  folder with `xdg-open`. Visible rows are capped at four; the log retains all
  entries with the same details.

### cleanly-gui (Slint) 0.2.0 — 2026-12-29
- Phase 1 dashboard: Smart Scan, Cleanup, Large Files, and Duplicates tabs,
  with background worker jobs, busy state, and an activity log.
- Clean now supports permanent deletion of rebuildable caches/temp/logs only;
  user files and custom folders still quarantine. Apply requires two clicks.
- Large Files scans the home folder for files ≥ 512 MB; Duplicates scans
  Downloads/Documents/Desktop for content-identical files ≥ 50 MB and moves
  duplicates to quarantine (never deletes them).
- Lists show the first few rows with a “(showing first)” note; full details are
  in the activity log.
- Not included: file picker/custom paths, Space Map, Applications, Speed,
  Protection, Tuneup, and the AI assistant. macOS/Windows builds still need to
  be run on those platforms; this sandbox is Linux.

### cleanly-rs (Rust) — 2026-12-28
- New Rust CLI under `cleanly-rs/` implementing `scan`, `clean`, `dupes`, `large`, `space`, `apps`,
  `startup`, `protection`, and `tuneup`, each with `--json` output.
- Safety model: dry run by default, quarantine instead of deletion, permanent deletion limited to
  rebuildable junk with `--apply --permanent`, user files quarantined only when explicitly included,
  system/home roots refused, symlinks never followed, freed and quarantined bytes reported separately.
- 12 integration tests; `cargo clippy --all-targets` clean; Linux-verified only. macOS/Windows paths
  are written but not compiled or exercised here.
- The C# app is bumped to v2.5.4 for this release; its code is otherwise unchanged here.

### v2.5.4 - 2026-12-28
- Add `cleanly-rs`, a Rust CLI alternative under `cleanly-rs/` (scan/clean/dupes/large/space/apps/startup/protection/tuneup, JSON output, quarantine-first safety model). The C# app is versioned to v2.5.4 for this release with no functional changes; see PR #1.
- Feature: AI Smart Clean enhancements — allow selecting specific folders and drives to scan and clean. Users can now add custom folders or pick drives to include in scans.
- Feature: Include additional cleanup targets (optional checkboxes):
  - Clear Temp files (system and user temp folders)
  - Remove system crash dumps and minidumps
  - Empty Recycle Bin / Trash
  - Clear Downloads folder (optional)
  - Include system drivers folders (advanced; use with caution)
- Feature: Browser Cleaner improvements — fixed cross-thread crash and made cleanup asynchronous with limited concurrency and robust error handling for locked files.
- Dev: Add cross-platform publish scripts and a GitHub Actions workflow to produce self-contained artifacts for Windows, macOS, and Linux.
- Fix: UI/Build fixes (moved helper dialog class, updated version badge)

Released
--------
### v2.5.2 - 2026-09-09
- Fix: Browser cleanup crash when run from background thread. The cleanup now captures UI state on the UI thread and performs asynchronous, limited-concurrency file deletions to avoid cross-thread access and improve robustness.
- Enhancement: Add options and improved handling for additional cleanup targets:
  - Empty the Recycle Bin / Trash when selected.
  - Clear system and application temp folders (Windows %TEMP%, user temp, macOS /tmp, Linux /tmp).
  - Remove Windows crash dump and minidump files (.dmp) to free large diagnostic files.
  - Optionally clear the Downloads folder temporary files (user-selected) to remove stale installers and archives.
  - Skip files that are locked/in use and continue processing remaining items.

Released
--------
### v2.5.1 - 2026-09-08
- Add Linux support improvements:
  - Browser cache cleanup paths for Chrome/Chromium and Microsoft Edge on Linux
  - Installed applications discovery via .desktop files and /opt directory scanning
  - Limited uninstall support for /opt-installed apps; other removals should use the system package manager
- Improved localization:
  - Localized About tab text and buttons (Visit website, Donate)
  - Fixed Punjabi text issues and refreshed localization keys
- About tab: added PayPal donate button (opens PayPal.me link)
- README updated with cross-platform notes and diagnostic suggestions

Released
--------
### v2.5.0 - Initial Public Release
- AI Smart Cleaner core features: temp/cache cleaning, duplicate finder, tuneup helpers
- Browser cleanup for Chrome & Edge (Windows/macOS)
- App uninstaller, startup manager, and system specs view
- Localization support for English, French, Hindi, Punjabi
- Avalonia UI with Fluent theme (cross-platform UI)

Notes
-----
- The app version displayed in the UI is currently v2.5.0 (Program.cs). Unreleased changes are targeted for v2.5.1.
- When you are ready to release, update the version badge in Program.cs and move the Unreleased section under a released heading with a date.

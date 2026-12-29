# cleanly-gui

Minimal [Slint](https://slint.dev/) front end for `cleanly-rs`. It is a
separate binary that calls the same library the CLI uses, so the safety rules
and quarantine behavior stay in one place.

## Run

```bash
cd cleanly-gui
cargo run --release
```

Requires the `cleanly-rs` crate next to it (`../cleanly-rs`). On macOS you need
the Xcode command line tools; no extra Slint setup. On Linux you need a display
and the usual font development packages (fontconfig/freetype) if building from
source.

This scaffold uses Slint's software renderer, so it does not need OpenGL.

## What works (Phase 1)

- **Dashboard** — one-place cards for Smart Scan, Cleanup, Large Files, and
  Duplicates, plus an activity log.
- **Scan** — measures the default targets and lists path, category, size, file
  count, errors, and whether the category is rebuildable.
- **Clean** — dry run or apply. Use “Permanently delete rebuildables” only when
  you mean it: the core still refuses to permanently delete user files, custom
  folders, trash, or anything outside known rebuildable categories. Apply
  requires two clicks. Without permanent, everything goes to quarantine.
- **Large Files** — scans the home folder for files ≥ 512 MB, largest first.
  Each row shows the filename, full path, extension, size, and full modified
  timestamp. Use **Reveal** to open the containing folder in Finder/Explorer/
  file manager (macOS `open -R`, Windows `explorer /select`, Linux `xdg-open`).
  The first four rows are shown; the activity log has every file with the same
  details.
- **Duplicates** — scans Downloads/Documents/Desktop for content-identical
  files ≥ 50 MB. The newest copy is kept; the rest are moved to quarantine
  (never deleted). Apply requires two clicks.
- **Background jobs** — scan/clean/large/duplicates run on worker threads with
  a busy state and indeterminate progress; the window stays responsive. The
  activity log has full details; list views show the first few rows with a
  “(showing first)” note.

## Not wired yet

- File picker / custom paths; scans use built-in targets, the home folder, or
  common downloads/documents/desktop folders.
- Space Map, Applications, Speed/startup, Protection, and Tuneup views.
- AI assistant (requires API key storage, network calls, and a privacy review).
- macOS/Windows runtime verification: this sandbox is Linux. The code builds for
  the current platform; cross-platform builds need to be run on those OSes.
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

## What works

- **Scan** — measures the default targets and lists path, category, size, file
  count, errors, and whether the category is rebuildable.
- **Clean (dry run)** — runs the cleanup with `apply: false` and prints what
  would be quarantined.
- **Apply quarantine** — requires a second click, then moves eligible junk to
  the quarantine directory (`~/Library/Application Support/cleanly/trash` on
  macOS). Nothing is permanently deleted.

## Not wired yet

- Permanent deletion (`--permanent` equivalent).
- File picker / custom paths.
- Background worker thread and progress reporting: scan and clean currently run
  on the UI thread, so a large scan can pause the window.
- Tabs for duplicates, large files, space map, apps, startup, protection, and
  tuneup.

The next step is to move scan/clean onto a worker thread with progress events,
then add those views on top of the same core.
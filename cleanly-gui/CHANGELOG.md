# Changelog — cleanly-gui

## 0.3.0 — 2026-12-29

- Added Phase 2 views: Space Map (folder tree + extension breakdown), Speed
  (startup toggles + tuneup), Applications (inventory + reveal), and Protection
  (read-only checks).
- Added background jobs, model-backed lists, per-row reveal actions, and a
  startup toggle path that refreshes the list after updating the OS setting.
- Application uninstall remains intentionally unimplemented; the view is
  inventory/reveal only.

## 0.2.1 — 2026-12-29

- Large Files rows now show the filename, full path, extension, size, and full
  modification timestamp instead of a truncated path/relative date.
- Added per-file **Reveal** actions: macOS opens the file in Finder with its
  parent highlighted (`open -R`), Windows selects it in Explorer
  (`explorer /select,`), and Linux opens the containing folder with `xdg-open`.
- Large Files scans still cap the visible list at four rows; the log keeps the
  full list with paths, sizes, extensions, and timestamps.

## 0.1.1 — 2026-12-29

- First tagged release with changelog; no functional change since 0.1.0.
- Uses cleanly-rs 0.1.1 and Slint's software renderer (no OpenGL required).
- Permanent deletion, file picker/custom paths, background progress reporting,
  and the remaining views are still TODO.

## 0.1.0 — 2026-12-29

- Initial scaffold: Scan, Clean (dry run), and two-step Apply quarantine using
  the cleanly-rs library.

# cleanly-rs

A safe, cross-platform system cleaner and space auditor written in Rust — a
ground-up rewrite of the logic in [`SystemCleaner`](https://github.com/japnam89/SystemCleaner)
(a single-file Avalonia/.NET app), shaped by the feature set described at
[getcleanly.vercel.app](https://getcleanly.vercel.app/): smart scan, cleanup,
large files, duplicates, space map, startup items, installed apps, protection
check and a tuneup.

Unlike the original, it is a **CLI** (no GUI) and it defaults to **not
destructive**: without `--apply` nothing changes, and removal means *quarantine*
(a recoverable move) unless you explicitly opt into permanent deletion.

```
cleanly scan                 # what is on disk, what is safe to clean
cleanly clean                # dry run: what would be quarantined
cleanly clean --apply        # move junk to quarantine (recoverable)
cleanly clean --apply --permanent   # delete rebuildable junk for real
cleanly dupes                # duplicates, keeping the newest copy
cleanly dupes --apply        # move redundant copies to quarantine
cleanly large                # big files (default 512 MB)
cleanly space                # tree + extension breakdown
cleanly apps                 # installed application entries
cleanly startup              # startup items / toggle one
cleanly protection           # firewall state the OS exposes
cleanly tuneup               # DNS flush; optional cache drop with --apply
```

Every command accepts `--json` for scripting. `--paths DIR` replaces the built-in
target list (never adds to it), so cleaning one folder cannot silently include
`/tmp` or your whole home directory.

## Build & test

```
cargo build --release
cargo test
```

Binary: `target/release/cleanly`. Tested with Rust 1.101 on Linux; `cargo test`
runs 12 tests covering the safety rules below.

## Safety model (the point of the rewrite)

| Rule | Behaviour |
|---|---|
| Dry run by default | `clean` and `dupes` only report until `--apply` is given. |
| Quarantine, not delete | Moved files go to `~/…/cleanly/trash` (Linux: `~/.local/share/cleanly/trash`), recoverable by moving them back. |
| Permanent deletion | Only with `--apply --permanent`, only for rebuildable categories (app/browser cache, temp, logs, crash dumps). `--permanent` on user files or custom paths still quarantines. |
| User files | `~/Downloads` and the Trash are reported, never cleaned, unless `--include-user-files`; even then they are quarantined, not deleted. |
| Custom paths | Always quarantine-only, whatever the folder contains. |
| Guards | Refuses `/`, `/etc`, `/usr`, `/boot`, `/dev`, `/proc`, `/sys`, `/var/lib`, `/var/log`, `/root`, `/opt`, `/srv`, the home directory itself, and any non-existent path. |
| Symlinks | Never followed or removed; counted and skipped. |
| Errors | Locked/inaccessible files are counted and reported, never fatal, and never silently skipped. |

Quarantined data still occupies disk until you delete that folder — the tool
reports "quarantined" separately from "freed" so the number on screen is honest.
Emptying it is a deliberate, permanent act.

## What was deliberately *not* ported (and why)

The original `Program.cs` does things that are unsafe or misleading. This build
replaces them rather than copying them:

- **Deleting `~/Downloads`, the Trash, `/tmp` and browser profiles blindly.**
  Now: report only, quarantine by default, age thresholds per category
  (1 day cache/temp, 7 days logs), permanent only for rebuildables.
- **Deleting application directories to "uninstall".** That removes data and
  leaves broken entries; `apps` lists entries with their paths and lets you
  inspect them. Uninstall belongs to the OS/package manager.
- **`GC.Collect()` + "RAM trimmed" / "DNS cache flushed" claims.** There is no
  portable safe way to shrink another process's RSS; `tuneup` flushes DNS where
  the OS provides it, optionally drops the OS page cache with `--apply` (needs
  root), and says plainly that memory is not touched.
- **Built-in "check for updates"** that only printed a hard-coded version
  string. Not implemented — no update channel exists.
- **The AI assistant** (names/paths/sizes sent to Claude/OpenAI with your API
  key). Not implemented; no network calls, no data leaving the machine.
- **Protection "score / 100".** Replaced with an honest check of what the OS
  exposes (Linux: `ufw`/`firewalld`; macOS/Windows: explicitly "not checked").
- **Cross-platform GUI polish (Avalonia, 4 languages).** Not ported. The
  macOS/Windows code paths are written but this environment is Linux-only, so
  they are compiled-out here and **not** exercised by the tests.

## Mapping from the original

| Original (`Program.cs`) | cleanly-rs |
|---|---|
| `PerformCleanup` / `CleanDirectory` (recursive delete) | `clean::run_clean_targets`, quarantine-first, age filter, per-file errors |
| `GetJunkPaths` (temp, caches, logs) | `scan::default_targets` with categories and per-category ages |
| `PerformBrowserCleanupAsync` (Chrome/Edge, dumps, recycle bin) | `clean` targets per OS; Trash is reported not emptied |
| `FindDuplicates` (SHA-256 by size group) | `dupes::find_duplicates` (size buckets → chunked SHA-256) |
| `OnDeleteDuplicateClicked` (immediate delete) | `dupes::remove_duplicates`, keeps newest, quarantines by default |
| `PerformTuneup` (`GC.Collect`, `ipconfig /flushdns`) | `system::tuneup` — real DNS flush, honest no-op for memory |
| `LoadInstalledApps` (delete app dirs) | `system::list_apps` — list only |
| `LoadStartupItems` / `OnToggleStartupClicked` (`.disabled` rename) | `system::list_startup` / `set_startup_enabled` (Linux edits `Hidden=true` with a `.bak`, macOS/Windows rename) |
| `LoadSystemInfo` (drives, uptime) | `cleanly space` / `scan` (no GUI specs panel; add `system info` if wanted) |
| Localization (en/fr/hi/pa) and Avalonia UI | Not ported; single language, CLI |

## Limitations

- Linux is tested; macOS and Windows paths are written but unverified here.
- Duplicate detection uses content hashes but does not detect hard links or
  case-insensitive filename collisions; it also skips empty files.
- The quarantine is a plain directory, not an OS trash implementation, so it is
  not shown in a file manager's Trash (restore = move the file back).
- `protection` and `tuneup` depend on external tools being installed; when they
  are missing you get a warning, not a false "ok".
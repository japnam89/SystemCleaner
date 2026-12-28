# Changelog — cleanly-rs

## 0.1.1 — 2026-12-28

- Added this changelog and bumped the crate version.
- No functional change beyond the 0.1.0 implementation; this entry documents the release
  metadata and the safety/testing summary.

## 0.1.0 — 2026-12-28

- Initial release: `scan`, `clean`, `dupes`, `large`, `space`, `apps`, `startup`, `protection`,
  and `tuneup`, each with `--json` output.
- Safety model: dry runs by default, quarantine instead of deletion, permanent deletion limited to
  rebuildable junk with `--apply --permanent`, user files quarantined only when explicitly included,
  system/home roots refused, symlinks never followed, freed and quarantined bytes reported separately.
- 12 integration tests; `cargo clippy --all-targets` clean; verified on Linux only.
//! Integration tests for the safety model: dry runs, quarantine vs permanent
//! deletion, user-file protection, duplicate keep-newest, and path guards.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cleanly_rs::{clean, dupes, scan, space, util};

struct Fixture(tempfile::TempDir);

impl Fixture {
    fn new() -> Self {
        Self(tempfile::tempdir().expect("temp dir"))
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn trash(&self) -> PathBuf {
        self.path().join("trash")
    }
}

fn write(path: &Path, contents: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, contents).unwrap();
}

fn set_mtime(path: &Path, days_ago: u64) {
    let file = fs::File::options().write(true).open(path).unwrap();
    let past = SystemTime::now() - Duration::from_secs(days_ago * 86_400);
    file.set_times(fs::FileTimes::new().set_modified(past))
        .expect("set mtime");
}

fn opts(apply: bool, permanent: bool, include_user: bool, trash: &Path) -> clean::CleanOptions {
    clean::CleanOptions {
        apply,
        permanent,
        include_user_files: include_user,
        max_age_days: None,
        extra_paths: Vec::new(),
        quarantine_dir: Some(trash.to_path_buf()),
    }
}

fn targets(cache: &Path, downloads: &Path) -> Vec<scan::Target> {
    vec![
        scan::Target::new(cache.to_path_buf(), scan::Category::AppCache),
        scan::Target::new(downloads.to_path_buf(), scan::Category::UserFiles),
    ]
}

fn names_under(dir: &Path) -> Vec<String> {
    fn walk(dir: &Path, out: &mut Vec<String>) {
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out);
            } else {
                out.push(path.file_name().unwrap().to_string_lossy().to_string());
            }
        }
    }
    let mut out = Vec::new();
    if dir.exists() {
        walk(dir, &mut out);
    }
    out.sort();
    out
}

#[test]
fn dry_run_changes_nothing() {
    let fx = Fixture::new();
    let cache = fx.path().join("cache");
    let downloads = fx.path().join("Downloads");
    write(&cache.join("old-cache.bin"), b"0123456789");
    set_mtime(&cache.join("old-cache.bin"), 3);
    write(&cache.join("new-cache.bin"), b"new");
    write(&downloads.join("doc.txt"), b"important");

    let report = clean::run_clean_targets(
        &targets(&cache, &downloads),
        &[],
        &opts(false, false, false, &fx.trash()),
    )
    .unwrap();

    assert!(report.dry_run);
    assert!(cache.join("old-cache.bin").exists(), "dry run must not delete");
    assert!(cache.join("new-cache.bin").exists());
    assert!(downloads.join("doc.txt").exists());
    assert!(!fx.trash().join("old-cache.bin").exists());
    assert_eq!(report.reclaimable_bytes, 10, "only the old file is eligible");
    assert_eq!(report.moved, 0);
    assert_eq!(report.items[0].action, "would-quarantine");
}

#[test]
fn apply_quarantines_old_cache_and_keeps_new_files() {
    let fx = Fixture::new();
    let cache = fx.path().join("cache");
    let downloads = fx.path().join("Downloads");
    write(&cache.join("old-cache.bin"), b"0123456789");
    set_mtime(&cache.join("old-cache.bin"), 3);
    write(&cache.join("new-cache.bin"), b"new");
    write(&downloads.join("doc.txt"), b"important");

    let report = clean::run_clean_targets(
        &targets(&cache, &downloads),
        &[],
        &opts(true, false, false, &fx.trash()),
    )
    .unwrap();

    assert!(!report.dry_run);
    assert!(!cache.join("old-cache.bin").exists(), "old cache should be moved");
    assert!(cache.join("new-cache.bin").exists(), "new cache must survive");
    assert!(downloads.join("doc.txt").exists(), "user files must be skipped");
    assert!(names_under(&fx.trash()).iter().any(|n| n.ends_with("old-cache.bin")));
    assert_eq!(report.freed_bytes, 0, "quarantine does not free disk space");
    assert_eq!(report.quarantined_bytes, 10);
    assert_eq!(report.failed, 0);
}

#[test]
fn user_files_are_quarantined_only_when_explicitly_included() {
    let fx = Fixture::new();
    let cache = fx.path().join("cache");
    let downloads = fx.path().join("Downloads");
    write(&cache.join("old-cache.bin"), b"0123456789");
    set_mtime(&cache.join("old-cache.bin"), 3);
    write(&downloads.join("photo.jpg"), b"important data");
    write(&downloads.join("setup.exe"), b"installer");

    let report = clean::run_clean_targets(
        &targets(&cache, &downloads),
        &[],
        &opts(true, false, true, &fx.trash()),
    )
    .unwrap();

    assert!(!downloads.join("photo.jpg").exists());
    assert!(!downloads.join("setup.exe").exists());
    assert!(names_under(&fx.trash()).len() >= 2, "user files go to quarantine");
    assert!(report.freed_bytes < 100, "nothing user data should be permanently deleted");
}

#[test]
fn permanent_deletes_only_rebuildable_junk() {
    let fx = Fixture::new();
    let cache = fx.path().join("cache");
    let downloads = fx.path().join("Downloads");
    write(&cache.join("old-cache.bin"), b"0123456789");
    set_mtime(&cache.join("old-cache.bin"), 3);
    write(&downloads.join("doc.txt"), b"important");

    let report = clean::run_clean_targets(
        &targets(&cache, &downloads),
        &[],
        &opts(true, true, true, &fx.trash()),
    )
    .unwrap();

    assert!(!cache.join("old-cache.bin").exists(), "rebuildable junk can be deleted permanently");
    assert!(!downloads.join("doc.txt").exists(), "user file is moved, not deleted");
    assert!(names_under(&fx.trash()).iter().any(|n| n.ends_with("doc.txt")), "user file goes to quarantine");
    assert_eq!(report.freed_bytes, 10, "only the rebuildable junk frees space");
}

#[test]
fn permanent_never_deletes_custom_paths() {
    let fx = Fixture::new();
    let custom = fx.path().join("custom-cache");
    write(&custom.join("old.bin"), b"0123456789");
    set_mtime(&custom.join("old.bin"), 5);

    let report = clean::run_clean_targets(
        &[scan::Target::new(custom.clone(), scan::Category::AppCache)],
        std::slice::from_ref(&custom),
        &opts(true, true, false, &fx.trash()),
    )
    .unwrap();

    assert!(!custom.join("old.bin").exists(), "custom paths are quarantined, not deleted");
    assert!(names_under(&fx.trash()).iter().any(|n| n.ends_with("old.bin")));
    assert_eq!(report.freed_bytes, 0, "quarantine frees nothing");
    assert_eq!(report.quarantined_bytes, 10);
}

#[test]
fn rejects_system_and_home_as_targets() {
    assert!(util::validate_clean_root(Path::new("/")).is_err());
    assert!(util::validate_clean_root(Path::new("/etc")).is_err());
    let home = dirs::home_dir().expect("home");
    assert!(util::validate_clean_root(&home).is_err());

    let fx = Fixture::new();
    let sub = fx.path().join("some-cache");
    fs::create_dir_all(&sub).unwrap();
    assert!(util::validate_clean_root(&sub).is_ok());
}

#[test]
fn extra_path_rejects_root() {
    let fx = Fixture::new();
    let opts = clean::CleanOptions {
        apply: true,
        permanent: false,
        include_user_files: false,
        max_age_days: None,
        extra_paths: vec![PathBuf::from("/")],
        quarantine_dir: Some(fx.trash()),
    };
    assert!(clean::run_clean(&opts).is_err());
}

#[test]
fn duplicates_keep_newest_and_move_the_rest() {
    let fx = Fixture::new();
    let root = fx.path().join("Downloads");
    write(&root.join("a-old.txt"), b"identical content");
    write(&root.join("b-new.txt"), b"identical content");
    write(&root.join("c-different.txt"), b"something else");
    set_mtime(&root.join("a-old.txt"), 5);
    set_mtime(&root.join("b-new.txt"), 1);

    let scan = dupes::find_duplicates(std::slice::from_ref(&root), 0).unwrap();
    assert_eq!(scan.groups.len(), 1, "expected exactly one duplicate group");

    let group = &scan.groups[0];
    assert_eq!(group.keeper, root.join("b-new.txt"));
    assert_eq!(group.duplicates.len(), 1);
    assert_eq!(group.duplicates[0].path, root.join("a-old.txt"));
    assert_eq!(scan.wasted_bytes(), b"identical content".len() as u64);

    let quarantine = clean::Quarantine::new_with_dir(fx.trash().to_path_buf()).unwrap();
    let removal = dupes::remove_duplicates(&scan.groups, true, false, Some(&quarantine));
    assert_eq!(removal.removed, 1);
    assert_eq!(removal.failed, 0);
    assert!(!root.join("a-old.txt").exists(), "duplicate copy removed");
    assert!(root.join("b-new.txt").exists(), "keeper kept");
    assert!(root.join("c-different.txt").exists());
    assert!(names_under(&fx.trash()).iter().any(|n| n.ends_with("a-old.txt")));
}

#[test]
fn duplicate_permanent_delete_still_keeps_the_only_copy() {
    let fx = Fixture::new();
    let root = fx.path().join("Downloads");
    write(&root.join("one.bin"), b"unique data");
    set_mtime(&root.join("one.bin"), 1);

    let scan = dupes::find_duplicates(std::slice::from_ref(&root), 0).unwrap();
    assert!(scan.groups.is_empty(), "a single copy is not a duplicate");
    assert_eq!(scan.wasted_bytes(), 0);
}

#[test]
fn duplicate_permanent_delete_keeps_the_keeper() {
    let fx = Fixture::new();
    let root = fx.path().join("Downloads");
    write(&root.join("a.bin"), b"same bytes");
    write(&root.join("b.bin"), b"same bytes");
    set_mtime(&root.join("a.bin"), 5);
    set_mtime(&root.join("b.bin"), 1);

    let scan = dupes::find_duplicates(std::slice::from_ref(&root), 0).unwrap();
    assert_eq!(scan.groups.len(), 1);
    assert_eq!(scan.groups[0].keeper, root.join("b.bin"));

    let removal = dupes::remove_duplicates(&scan.groups, true, true, None);
    assert_eq!(removal.removed, 1);
    assert_eq!(removal.failed, 0);
    assert!(!root.join("a.bin").exists(), "redundant copy permanently removed");
    assert!(root.join("b.bin").exists(), "keeper survives --permanent");
}

#[test]
fn space_reports_sizes_and_extensions() {
    let fx = Fixture::new();
    let root = fx.path().join("tree");
    write(&root.join("big.bin"), &[7u8; 3 * 1024 * 1024]);
    write(&root.join("small.txt"), b"hi");
    write(&root.join("sub/nested.bin"), &[9u8; 1024]);

    let big = space::large_files(&root, 2 * 1024 * 1024);
    assert_eq!(big.len(), 1);
    assert_eq!(big[0].path, root.join("big.bin"));

    let exts: Vec<(String, u64, u64)> = space::extension_breakdown(&root);
    let bin = exts.iter().find(|(e, _, _)| e == ".bin").unwrap();
    assert_eq!(bin.1, 3 * 1024 * 1024 + 1024);
    assert_eq!(bin.2, 2);

    let tree = space::build_tree(&root, 2);
    assert_eq!(tree.size, 3 * 1024 * 1024 + 1024 + 2);
}

#[test]
fn format_binary_units() {
    assert_eq!(util::format_bytes(512), "512 B");
    assert_eq!(util::format_bytes(1024), "1.00 KB");
    assert_eq!(util::format_bytes(1024 * 1024), "1.00 MB");

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs();
    assert!(util::older_than_days(Some(now - 2 * 86_400), 1));
    assert!(!util::older_than_days(Some(now), 1));
}
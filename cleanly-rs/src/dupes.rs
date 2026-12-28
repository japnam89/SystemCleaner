//! Content-addressed duplicate detection: size first, then SHA-256.
//! The newest copy is kept; every other copy is a candidate for removal.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::clean::Quarantine;
use crate::util::{self, FileEntry};

#[derive(Debug, Clone)]
pub struct DupGroup {
    pub hash: String,
    pub size: u64,
    pub keeper: PathBuf,
    pub duplicates: Vec<FileEntry>,
}

impl DupGroup {
    pub fn wasted_bytes(&self) -> u64 {
        self.duplicates.iter().map(|d| d.size).sum()
    }
}

#[derive(Debug, Default)]
pub struct DupScan {
    pub groups: Vec<DupGroup>,
    pub files_scanned: usize,
    pub errors: usize,
    pub bytes: u64,
}

impl DupScan {
    pub fn wasted_bytes(&self) -> u64 {
        self.groups.iter().map(|g| g.wasted_bytes()).sum()
    }
}

/// Hash a file in chunks so multi-GB files don't get fully buffered.
fn hash_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;

    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 128 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

/// Find duplicate groups under `roots`. Empty files are ignored (they are not
/// worth reclaiming and would otherwise all "match").
pub fn find_duplicates(roots: &[PathBuf], min_size: u64) -> Result<DupScan, String> {
    let mut scan = DupScan::default();
    let mut seen_paths: HashMap<PathBuf, FileEntry> = HashMap::new();

    for root in roots {
        if !root.exists() {
            continue;
        }
        let walk = util::walk(root);
        scan.errors += walk.errors;
        for file in walk.files {
            if file.size == 0 || file.size < min_size {
                continue;
            }
            // Canonicalise to avoid scanning the same file twice via aliases.
            let key = std::fs::canonicalize(&file.path).unwrap_or_else(|_| file.path.clone());
            seen_paths.entry(key).or_insert(file);
        }
    }
    scan.files_scanned = seen_paths.len();
    scan.bytes = seen_paths.values().map(|f| f.size).sum();

    // Bucket by size; only sizes with collisions can contain duplicates.
    let mut by_size: HashMap<u64, Vec<FileEntry>> = HashMap::new();
    for file in seen_paths.values() {
        by_size.entry(file.size).or_default().push(file.clone());
    }

    for (_, mut candidates) in by_size {
        if candidates.len() < 2 {
            continue;
        }
        candidates.sort_by(|a, b| a.path.cmp(&b.path));

        let mut by_hash: HashMap<String, Vec<FileEntry>> = HashMap::new();
        for file in &candidates {
            match hash_file(&file.path) {
                Ok(hash) => {
                    by_hash.entry(hash).or_default().push(file.clone());
                }
                Err(err) => {
                    scan.errors += 1;
                    let _ = err;
                }
            }
        }

        for (hash, mut copies) in by_hash {
            if copies.len() < 2 {
                continue;
            }
            copies.sort_by(|a, b| {
                b.modified
                    .cmp(&a.modified)
                    .then_with(|| a.path.cmp(&b.path))
            });
            let keeper = copies[0].path.clone();
            let duplicates = copies[1..].to_vec();
            scan.groups.push(DupGroup {
                hash,
                size: candidates_first_size(&candidates),
                keeper,
                duplicates,
            });
        }
    }

    scan.groups.sort_by_key(|g| std::cmp::Reverse(g.wasted_bytes()));
    Ok(scan)
}

fn candidates_first_size(candidates: &[FileEntry]) -> u64 {
    candidates.first().map(|f| f.size).unwrap_or(0)
}

#[derive(Debug, Default)]
pub struct RemovalReport {
    pub removed: usize,
    pub bytes: u64,
    pub failed: usize,
    pub failures: Vec<(PathBuf, String)>,
}

/// Remove duplicate copies (never the keeper). `permanent` only deletes when
/// explicitly requested; otherwise copies go to quarantine.
pub fn remove_duplicates(
    groups: &[DupGroup],
    apply: bool,
    permanent: bool,
    quarantine: Option<&Quarantine>,
) -> RemovalReport {
    let mut report = RemovalReport::default();

    for group in groups {
        for dup in &group.duplicates {
            if !apply {
                report.removed += 1;
                report.bytes += dup.size;
                continue;
            }

            let outcome = if permanent {
                std::fs::remove_file(&dup.path).map_err(|e| e.to_string())
            } else if let Some(q) = quarantine {
                q.move_in(&dup.path).map(|_| ()).map_err(|e| e.to_string())
            } else {
                Ok(())
            };

            match outcome {
                Ok(()) => {
                    report.removed += 1;
                    report.bytes += dup.size;
                }
                Err(e) => {
                    report.failed += 1;
                    report.failures.push((dup.path.clone(), e));
                }
            }
        }
    }
    report
}

/// Format a group for humans, including where the keeper lives.
pub fn format_group(index: usize, group: &DupGroup) -> String {
    let mut out = format!(
        "{}. {} copy(s) of {} — {}\n   keep: {}\n",
        index + 1,
        group.duplicates.len() + 1,
        util::format_bytes(group.size),
        &group.hash[..group.hash.chars().take(12).collect::<String>().len()],
        group.keeper.display(),
    );
    for dup in &group.duplicates {
        out.push_str(&format!(
            "   - {} ({})\n",
            util::short_path(&dup.path, 160),
            util::format_bytes(dup.size)
        ));
    }
    out
}
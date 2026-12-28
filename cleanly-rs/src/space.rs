//! Space auditing: a "space map" of a directory, large files and extension
//! breakdown. Read-only.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::util::{self, FileEntry};

const MAX_NODES: usize = 400;

#[derive(Debug, Clone)]
pub struct DirNode {
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub file_count: usize,
    pub children: Vec<DirNode>,
}

/// Recursively aggregate sizes below `root`, stopping at `max_depth`.
pub fn build_tree(root: &Path, max_depth: usize) -> DirNode {
    let mut budget = MAX_NODES;
    let (size, files, children) = build_node(root, 0, max_depth, &mut budget);
    DirNode {
        name: root
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| root.display().to_string()),
        path: root.to_path_buf(),
        size,
        file_count: files,
        children,
    }
}

fn build_node(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    budget: &mut usize,
) -> (u64, usize, Vec<DirNode>) {
    let mut total: u64 = 0;
    let mut files: usize = 0;
    let mut children = Vec::new();

    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return (0, 0, Vec::new()),
    };

    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else { continue };
        if file_type.is_symlink() {
            continue;
        }
        let path = entry.path();
        if file_type.is_dir() {
            if *budget == 0 || depth >= max_depth {
                // Still count the size, but don't expand further.
                let (size, child_files) = size_and_files(&path);
                total += size;
                files += child_files;
                *budget = budget.saturating_sub(1);
                children.push(DirNode {
                    name: entry.file_name().to_string_lossy().to_string(),
                    path,
                    size,
                    file_count: files,
                    children: Vec::new(),
                });
                continue;
            }
            *budget -= 1;
            let (size, file_count, sub) = build_node(&path, depth + 1, max_depth, budget);
            total += size;
            files += file_count;
            children.push(DirNode {
                name: entry.file_name().to_string_lossy().to_string(),
                path,
                size,
                file_count,
                children: sub,
            });
        } else if file_type.is_file() {
            if let Ok(meta) = entry.metadata() {
                total += meta.len();
                files += 1;
            }
        }
    }

    children.sort_by_key(|c| std::cmp::Reverse(c.size));
    (total, files, children)
}

fn size_and_files(dir: &Path) -> (u64, usize) {
    let walk = util::walk(dir);
    let files = walk.files.len();
    let size: u64 = walk.files.iter().map(|f| f.size).sum();
    (size, files)
}

/// Files at least `min_bytes` below `root`, largest first.
pub fn large_files(root: &Path, min_bytes: u64) -> Vec<FileEntry> {
    let walk = util::walk(root);
    let mut files: Vec<FileEntry> = walk.files.into_iter().filter(|f| f.size >= min_bytes).collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.size));
    files
}

/// Bytes and counts per file extension (dotless lowercase, "(none)" for none).
pub fn extension_breakdown(root: &Path) -> Vec<(String, u64, u64)> {
    let walk = util::walk(root);
    let mut map: HashMap<String, (u64, u64)> = HashMap::new();
    for file in walk.files {
        let ext = file
            .path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| format!(".{}", e.to_lowercase()))
            .unwrap_or_else(|| "(none)".to_string());
        let entry = map.entry(ext).or_insert((0, 0));
        entry.0 += file.size;
        entry.1 += 1;
    }
    let mut out: Vec<(String, u64, u64)> = map
        .into_iter()
        .map(|(ext, (size, count))| (ext, size, count))
        .collect();
    out.sort_by_key(|(_, size, _)| std::cmp::Reverse(*size));
    out
}

/// Human-readable indented tree, top `max_depth` levels, largest first.
pub fn render_tree(node: &DirNode, depth: usize, max_depth: usize, out: &mut String) {
    if depth > max_depth {
        return;
    }
    out.push_str(&format!(
        "{}{}  {}\n",
        "    ".repeat(depth),
        util::format_bytes(node.size),
        node.name
    ));
    for child in &node.children {
        render_tree(child, depth + 1, max_depth, out);
    }
}
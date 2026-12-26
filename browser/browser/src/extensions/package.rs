//! Decides which archive entries may be written to disk, before any byte is written.
//! The zip reader feeds each entry here; nothing is extracted unless the whole plan passes.

use std::fmt;
use std::path::PathBuf;

use super::paths::{PathError, safe_relative_path};

/// Limits that stop zip bombs and runaway archives. Chrome's own limits are larger; these are ours.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub max_files: usize,
    pub max_total_bytes: u64,
    pub max_file_bytes: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { max_files: 5_000, max_total_bytes: 256 * 1024 * 1024, max_file_bytes: 64 * 1024 * 1024 }
    }
}

/// One entry as the zip reader reports it.
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub uncompressed_size: u64,
    pub is_dir: bool,
    /// Unix mode bits from the zip, when present. Symlinks are refused.
    pub unix_mode: Option<u32>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PackageError {
    Path(String, PathError),
    Symlink(String),
    TooManyFiles(usize),
    FileTooLarge(String, u64),
    TotalTooLarge(u64),
    DuplicateAfterNormalising(String),
    NoManifest,
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PackageError::Path(n, e) => write!(f, "entry '{n}': {e}"),
            PackageError::Symlink(n) => write!(f, "entry '{n}' is a symbolic link, which is not allowed"),
            PackageError::TooManyFiles(n) => write!(f, "package has more than {n} files"),
            PackageError::FileTooLarge(n, s) => write!(f, "entry '{n}' is {s} bytes, over the per-file limit"),
            PackageError::TotalTooLarge(s) => write!(f, "package expands to {s} bytes, over the total limit"),
            PackageError::DuplicateAfterNormalising(n) => write!(f, "two entries map to '{n}' (case or separator)"),
            PackageError::NoManifest => write!(f, "package has no manifest.json at its root"),
        }
    }
}

/// A checked entry: where it goes, relative to the extension folder.
#[derive(Debug, PartialEq, Eq)]
pub struct Planned {
    pub index: usize,
    pub path: PathBuf,
    pub is_dir: bool,
}

/// Checks every entry and returns the write plan. Fails on the first problem, so nothing is half
/// extracted when the archive is bad.
pub fn plan_extraction(entries: &[Entry], limits: Limits) -> Result<Vec<Planned>, PackageError> {
    if entries.len() > limits.max_files {
        return Err(PackageError::TooManyFiles(limits.max_files));
    }
    let mut total = 0u64;
    let mut seen = std::collections::HashSet::new();
    let mut plan = Vec::with_capacity(entries.len());
    let mut has_manifest = false;

    for (index, e) in entries.iter().enumerate() {
        if e.unix_mode.map_or(false, |m| m & 0o170000 == 0o120000) {
            return Err(PackageError::Symlink(e.name.clone()));
        }
        let path = safe_relative_path(&e.name).map_err(|err| PackageError::Path(e.name.clone(), err))?;
        if !e.is_dir {
            if e.uncompressed_size > limits.max_file_bytes {
                return Err(PackageError::FileTooLarge(e.name.clone(), e.uncompressed_size));
            }
            total = total.saturating_add(e.uncompressed_size);
            if total > limits.max_total_bytes {
                return Err(PackageError::TotalTooLarge(total));
            }
        }
        // Windows and macOS file systems are case-insensitive, so two names that differ only by case clash.
        let key = path.to_string_lossy().replace('\\', "/").to_ascii_lowercase();
        if !seen.insert(key.clone()) {
            return Err(PackageError::DuplicateAfterNormalising(e.name.clone()));
        }
        if key == "manifest.json" {
            has_manifest = true;
        }
        plan.push(Planned { index, path, is_dir: e.is_dir });
    }
    if !has_manifest {
        return Err(PackageError::NoManifest);
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, size: u64) -> Entry {
        Entry { name: name.into(), uncompressed_size: size, is_dir: false, unix_mode: None }
    }

    #[test]
    fn plans_a_normal_package() {
        let entries = vec![file("manifest.json", 10), Entry { name: "js/".into(), uncompressed_size: 0, is_dir: true, unix_mode: None }, file("js/a.js", 5)];
        let plan = plan_extraction(&entries, Limits::default()).unwrap();
        assert_eq!(plan.len(), 3);
        assert!(plan[1].is_dir);
    }

    #[test]
    fn refuses_traversal_entries() {
        let entries = vec![file("manifest.json", 1), file("../../AppData/x.js", 1)];
        assert!(matches!(plan_extraction(&entries, Limits::default()), Err(PackageError::Path(_, _))));
    }

    #[test]
    fn refuses_symlinks_even_with_safe_names() {
        // 0o120777 is S_IFLNK with rwx for everyone.
        let link = Entry { name: "link.js".into(), uncompressed_size: 0, is_dir: false, unix_mode: Some(0o120777) };
        let entries = vec![file("manifest.json", 1), link];
        assert_eq!(plan_extraction(&entries, Limits::default()), Err(PackageError::Symlink("link.js".into())));
    }

    #[test]
    fn enforces_size_limits() {
        let small = Limits { max_files: 10, max_total_bytes: 100, max_file_bytes: 50 };
        assert!(matches!(plan_extraction(&[file("manifest.json", 60)], small), Err(PackageError::FileTooLarge(_, 60))));
        let many = vec![file("manifest.json", 40), file("a.js", 40), file("b.js", 40)];
        assert!(matches!(plan_extraction(&many, small), Err(PackageError::TotalTooLarge(_))));
        let count = Limits { max_files: 1, ..small };
        assert!(matches!(plan_extraction(&[file("manifest.json", 1), file("a", 1)], count), Err(PackageError::TooManyFiles(1))));
    }

    #[test]
    fn refuses_names_that_clash_on_case_insensitive_disks() {
        let entries = vec![file("manifest.json", 1), file("A.js", 1), file("a.JS", 1)];
        assert!(matches!(plan_extraction(&entries, Limits::default()), Err(PackageError::DuplicateAfterNormalising(_))));
    }

    #[test]
    fn requires_manifest_at_root() {
        assert_eq!(plan_extraction(&[file("sub/manifest.json", 1)], Limits::default()), Err(PackageError::NoManifest));
    }
}

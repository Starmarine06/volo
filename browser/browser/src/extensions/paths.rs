//! Checks that a path from a package (zip entry, manifest reference) stays inside the
//! extension folder. Applies Windows rules as well as POSIX ones, because the browser runs on Windows.

use std::fmt;
use std::path::{Component, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathError {
    Empty,
    Absolute,
    DriveOrStream,
    ParentComponent,
    EmptyComponent,
    ReservedName(String),
    ControlCharacter,
}

impl fmt::Display for PathError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PathError::Empty => write!(f, "path is empty"),
            PathError::Absolute => write!(f, "path is absolute"),
            PathError::DriveOrStream => write!(f, "path has a drive letter or stream separator"),
            PathError::ParentComponent => write!(f, "path goes up with '..' or names '.'"),
            PathError::EmptyComponent => write!(f, "path has an empty component"),
            PathError::ReservedName(n) => write!(f, "'{n}' is a reserved Windows device name"),
            PathError::ControlCharacter => write!(f, "path has a control character"),
        }
    }
}

const RESERVED: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Returns a relative path that cannot leave its base folder on any platform, or the reason it can't.
/// Accepts both '/' and '\' as separators, since zip archives made on Windows use '\'.
pub fn safe_relative_path(raw: &str) -> Result<PathBuf, PathError> {
    if raw.is_empty() {
        return Err(PathError::Empty);
    }
    if raw.chars().any(|c| c.is_control()) {
        return Err(PathError::ControlCharacter);
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        return Err(PathError::Absolute);
    }
    // "C:" or "C:foo" (drive relative) or "name:stream" (alternate data stream)
    if raw.contains(':') {
        return Err(PathError::DriveOrStream);
    }
    let mut out = PathBuf::new();
    for part in raw.split(['/', '\\']) {
        if part.is_empty() {
            // A trailing separator is harmless for a file name, but "a//b" is not allowed.
            // The caller passes directory entries with a trailing '/', so only skip the last one.
            if part.len() == raw.len() || raw.ends_with(['/', '\\']) && part == raw.rsplit(['/', '\\']).next().unwrap_or("") {
                continue;
            }
            return Err(PathError::EmptyComponent);
        }
        if part == "." || part == ".." {
            return Err(PathError::ParentComponent);
        }
        let stem = part.split('.').next().unwrap_or("").to_ascii_uppercase();
        if RESERVED.contains(&stem.as_str()) {
            return Err(PathError::ReservedName(part.to_string()));
        }
        out.push(part);
    }
    // Belt and braces: the result must have only normal components.
    if out.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(PathError::ParentComponent);
    }
    if out.as_os_str().is_empty() {
        return Err(PathError::Empty);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_plain_nested_paths() {
        assert_eq!(safe_relative_path("js/content.js").unwrap(), PathBuf::from("js").join("content.js"));
        assert_eq!(safe_relative_path("a\\b.css").unwrap(), PathBuf::from("a").join("b.css"));
    }

    #[test]
    fn rejects_traversal_in_every_spelling() {
        for p in ["../x", "a/../../x", "a\\..\\x", "./x", "a/./b", "..", "a/.."] {
            assert_eq!(safe_relative_path(p), Err(PathError::ParentComponent), "{p}");
        }
    }

    #[test]
    fn rejects_absolute_and_drive_paths() {
        assert_eq!(safe_relative_path("/etc/passwd"), Err(PathError::Absolute));
        assert_eq!(safe_relative_path("\\\\server\\share"), Err(PathError::Absolute));
        assert_eq!(safe_relative_path("C:/x"), Err(PathError::DriveOrStream));
        assert_eq!(safe_relative_path("x.js:Zone.Identifier"), Err(PathError::DriveOrStream));
    }

    #[test]
    fn rejects_reserved_device_names() {
        assert!(matches!(safe_relative_path("js/CON.js"), Err(PathError::ReservedName(_))));
        assert!(matches!(safe_relative_path("nul"), Err(PathError::ReservedName(_))));
        assert!(matches!(safe_relative_path("lpt9.txt"), Err(PathError::ReservedName(_))));
        assert!(safe_relative_path("console.js").is_ok());
    }

    #[test]
    fn rejects_empty_and_control_chars() {
        assert_eq!(safe_relative_path(""), Err(PathError::Empty));
        assert_eq!(safe_relative_path("a\u{0}b"), Err(PathError::ControlCharacter));
        assert_eq!(safe_relative_path("a//b"), Err(PathError::EmptyComponent));
    }
}

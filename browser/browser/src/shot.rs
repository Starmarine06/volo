//! Screenshots of the visible page. Each one is saved as a PNG in Pictures\Screenshots and put on
//! the clipboard. Nothing here runs unless the user asks for a screenshot.

use std::path::{Path, PathBuf};

use servo::RgbaImage;

/// Pictures\Screenshots in the user's profile.
pub fn folder() -> PathBuf {
    let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
    Path::new(&home).join("Pictures").join("Screenshots")
}

/// Saves the image under a new name in `dir` and returns the file written.
pub fn save(image: &RgbaImage, dir: &Path) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("Could not create {}: {error}", dir.display()))?;
    let (year, month, day, hour, minute, second) = crate::win::local_time();
    let stem = format!("Screenshot {year:04}-{month:02}-{day:02} {hour:02}.{minute:02}.{second:02}");
    let mut path = dir.join(format!("{stem}.png"));
    let mut number = 2;
    while path.exists() {
        path = dir.join(format!("{stem} ({number}).png"));
        number += 1;
    }
    image.save(&path).map_err(|error| format!("Could not save the screenshot: {error}"))?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_do_not_overwrite_and_file_is_png() {
        let dir = std::env::temp_dir().join(format!("browser-shot-test-{}", std::process::id()));
        let image = RgbaImage::new(4, 3);
        let first = save(&image, &dir).expect("first save");
        let second = save(&image, &dir).expect("second save");
        assert_ne!(first, second);
        assert_eq!(first.extension().and_then(|e| e.to_str()), Some("png"));
        let bytes = std::fs::read(&first).expect("read back");
        assert_eq!(&bytes[..4], &[0x89, b'P', b'N', b'G']);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

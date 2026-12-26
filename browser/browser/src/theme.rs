//! The Customise theme: validation of what the UI stores, and the wallpaper copy kept in the profile.
//!
//! Stored theme values come back from disk and from the page, so they are checked before anything
//! uses them. A missing field stays missing (the UI fills it in); a wrong one is dropped.

use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

/// The largest source file the picker accepts.
pub const MAX_SOURCE_BYTES: u64 = 8 * 1024 * 1024;
/// The largest encoded wallpaper the core keeps or sends.
pub const MAX_ENCODED_BYTES: usize = 1024 * 1024;
/// The largest theme object that is stored.
const MAX_THEME_BYTES: usize = 4096;
const WALLPAPER_FILE: &str = "wallpaper.jpg";
// These lists match the presets, wallpapers and home flags that the start page's Customise panel uses.
const PRESETS: &[&str] = &["cobalt", "signal", "voltage", "ember", "neon", "ops", "paper"];
const MODES: &[&str] = &["dark", "light", "system"];
const WALLPAPERS: &[&str] = &["plain", "grid", "aurora", "halftone", "stripes", "sunset"];
const DENSITIES: &[&str] = &["compact", "cosy", "roomy"];
const HOME_FLAGS: &[&str] = &["search", "clock", "clock24", "topSites", "asleep", "bookmarks"];
/// Optional colour overrides. An empty string means "derive it from the preset and the accent".
const COLOUR_TOKENS: &[&str] = &["bg", "surface", "text", "sun", "horizon", "ground"];

/// Returns the theme to store: an object with only valid fields, or null for the default.
/// Accepts the old plain string ("dark", "light" or "system"), which means the mode.
pub fn sanitize(value: &Value) -> Value {
    let object = match value {
        Value::String(mode) if MODES.contains(&mode.as_str()) => {
            let mut object = Map::new();
            object.insert("mode".into(), json!(mode));
            object
        }
        Value::Object(object) => object.clone(),
        _ => return Value::Null,
    };
    let mut out = Map::new();
    for (key, field) in &object {
        let clean = match key.as_str() {
            "preset" => choice(field, PRESETS),
            "mode" => choice(field, MODES),
            "density" => choice(field, DENSITIES),
            "accent" | "secondary" => colour(field),
            "radius" => number(field, 0.0, 16.0),
            "panelAlpha" => number(field, 0.0, 100.0),
            "wallpaper" => wallpaper(field),
            "colors" => colours(field),
            "home" => flags(field, HOME_FLAGS),
            _ => None,
        };
        if let Some(clean) = clean {
            out.insert(key.clone(), clean);
        }
    }
    if out.is_empty() {
        return Value::Null;
    }
    let value = Value::Object(out);
    if value.to_string().len() > MAX_THEME_BYTES {
        return Value::Null;
    }
    value
}

fn choice(value: &Value, allowed: &[&str]) -> Option<Value> {
    value.as_str().filter(|s| allowed.contains(s)).map(|s| json!(s))
}

fn colour(value: &Value) -> Option<Value> {
    let text = value.as_str()?;
    let hex = text.strip_prefix('#')?;
    (hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| json!(text.to_ascii_lowercase()))
}

/// Colour overrides: only known tokens, each "" (derived) or a #rrggbb colour.
fn colours(value: &Value) -> Option<Value> {
    let object = value.as_object()?;
    let mut out = Map::new();
    for (key, field) in object {
        if !COLOUR_TOKENS.contains(&key.as_str()) {
            continue;
        }
        let clean = if field.as_str() == Some("") { Some(json!("")) } else { colour(field) };
        if let Some(clean) = clean {
            out.insert(key.clone(), clean);
        }
    }
    Some(Value::Object(out))
}

fn number(value: &Value, low: f64, high: f64) -> Option<Value> {
    let n = value.as_f64().filter(|n| n.is_finite())?;
    Some(json!(n.clamp(low, high).round()))
}

fn wallpaper(value: &Value) -> Option<Value> {
    let object = value.as_object()?;
    let mut out = Map::new();
    for (key, field) in object {
        let clean = match key.as_str() {
            "kind" => choice(field, &["builtin", "custom"]),
            "id" => choice(field, WALLPAPERS),
            "dim" => number(field, 0.0, 80.0),
            "blur" => number(field, 0.0, 12.0),
            _ => None,
        };
        if let Some(clean) = clean {
            out.insert(key.clone(), clean);
        }
    }
    Some(Value::Object(out))
}

fn flags(value: &Value, allowed: &[&str]) -> Option<Value> {
    let object = value.as_object()?;
    let mut out = Map::new();
    for (key, field) in object {
        if allowed.contains(&key.as_str())
            && let Some(flag) = field.as_bool()
        {
            out.insert(key.clone(), json!(flag));
        }
    }
    Some(Value::Object(out))
}

/// The custom wallpaper's file in the profile folder.
pub fn wallpaper_path(dir: &Path) -> PathBuf {
    dir.join(WALLPAPER_FILE)
}

/// Stores the encoded wallpaper through a temporary file, so a crash never leaves half an image.
pub fn save_wallpaper(dir: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let path = wallpaper_path(dir);
    let temp = path.with_extension("jpg.tmp");
    let mut file = std::fs::File::create(&temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temp, &path)
}

/// Deletes the stored copy. A missing file is not an error.
pub fn remove_wallpaper(dir: &Path) {
    let _ = std::fs::remove_file(wallpaper_path(dir));
}

/// The stored copy as a data URL, or None when there is none or it is too large to send.
pub fn wallpaper_data_url(dir: &Path) -> Option<String> {
    let path = wallpaper_path(dir);
    let size = std::fs::metadata(&path).ok()?.len();
    if size == 0 || size > MAX_ENCODED_BYTES as u64 {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(format!("data:image/jpeg;base64,{}", base64(&bytes)))
}

/// Decodes a picked image, resizes it to 1920 px on the long edge and re-encodes it as JPEG
/// no larger than 1 MB. Returns a user-facing message when the file cannot be used.
pub fn encode_wallpaper(source: &[u8]) -> Result<Vec<u8>, &'static str> {
    const UNREADABLE: &str = "That image could not be read";
    let reader = image::ImageReader::new(Cursor::new(source))
        .with_guessed_format()
        .map_err(|_| UNREADABLE)?;
    let (width, height) = reader.into_dimensions().map_err(|_| UNREADABLE)?;
    // A decoded image takes about four bytes a pixel; refuse huge canvases before decoding.
    if u64::from(width) * u64::from(height) > 40_000_000 {
        return Err("That image is too large");
    }
    let image = image::load_from_memory(source).map_err(|_| UNREADABLE)?;
    for (edge, quality) in [(1920, 80), (1920, 60), (1280, 70), (1280, 50)] {
        let resized = image.thumbnail(edge, edge).to_rgb8();
        let mut out = Vec::new();
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
        let (w, h) = resized.dimensions();
        use image::ImageEncoder;
        encoder
            .write_image(resized.as_raw(), w, h, image::ExtendedColorType::Rgb8)
            .map_err(|_| UNREADABLE)?;
        if out.len() <= MAX_ENCODED_BYTES {
            return Ok(out);
        }
    }
    Err("That image is too detailed to store")
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_customise_field_survives_a_round_trip() {
        let theme = json!({
            "preset": "cobalt", "mode": "dark", "accent": "#FFD23F", "secondary": "#5ce1ff",
            "density": "cosy", "radius": 12, "panelAlpha": 85,
            "colors": {"bg": "#061030", "surface": "", "text": "nope", "unknown": "#000000"},
            "wallpaper": {"kind": "builtin", "id": "sunset", "dim": 20, "blur": 4},
            "home": {"search": true, "clock": true, "clock24": false, "topSites": true, "asleep": true, "bookmarks": false}
        });
        let clean = sanitize(&theme);
        assert_eq!(clean["preset"], "cobalt");
        assert_eq!(clean["accent"], "#ffd23f");
        assert_eq!(clean["panelAlpha"], 85.0);
        assert_eq!(clean["colors"], json!({"bg": "#061030", "surface": ""}));
        assert_eq!(clean["wallpaper"]["id"], "sunset");
        assert_eq!(clean["home"], json!({"search": true, "clock": true, "clock24": false, "topSites": true, "asleep": true, "bookmarks": false}));
        // Clean output is stable: sanitising it again changes nothing.
        assert_eq!(sanitize(&clean), clean);
    }

    #[test]
    fn old_string_becomes_mode() {
        assert_eq!(sanitize(&json!("light")), json!({"mode": "light"}));
        assert_eq!(sanitize(&json!("purple")), Value::Null);
        assert_eq!(sanitize(&Value::Null), Value::Null);
    }

    #[test]
    fn invalid_fields_are_dropped_and_missing_stay_missing() {
        let theme = sanitize(&json!({
            "preset": "neon", "accent": "#FF00aa", "secondary": "red", "radius": 40,
            "density": "huge", "wallpaper": {"kind": "builtin", "id": "../x", "dim": 200, "blur": -3},
            "home": {"clock": true, "evil": true, "clock24": "yes"}, "extra": 1
        }));
        assert_eq!(theme["preset"], "neon");
        assert_eq!(theme["accent"], "#ff00aa");
        assert!(theme.get("secondary").is_none());
        assert_eq!(theme["radius"], 16.0);
        assert!(theme.get("density").is_none());
        assert_eq!(theme["wallpaper"], json!({"kind": "builtin", "dim": 80.0, "blur": 0.0}));
        assert_eq!(theme["home"], json!({"clock": true}));
        assert!(theme.get("extra").is_none());
    }

    #[test]
    fn base64_matches_known_values() {
        assert_eq!(base64(b""), "");
        assert_eq!(base64(b"f"), "Zg==");
        assert_eq!(base64(b"fo"), "Zm8=");
        assert_eq!(base64(b"foo"), "Zm9v");
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
    }

    #[test]
    fn wallpaper_is_resized_and_encoded() {
        let mut png = Vec::new();
        let img = image::RgbImage::from_pixel(3000, 1500, image::Rgb([10, 200, 90]));
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let jpeg = encode_wallpaper(&png).unwrap();
        assert!(jpeg.len() <= MAX_ENCODED_BYTES);
        let decoded = image::load_from_memory(&jpeg).unwrap();
        assert_eq!(decoded.width(), 1920);
        assert!(encode_wallpaper(b"not an image").is_err());
    }
}

//! The start page's widget layout, kept in its own file in the profile folder. Each save is written
//! to a temporary file and synced before it replaces the old one, and the last good copy is kept as
//! a backup. Loading checks and clamps every value; damaged data falls back to the backup, then to
//! the default layout (null).

use std::io::Write;
use std::path::Path;

use serde_json::{Map, Value, json};

const FILE: &str = "start-layout.json";
const BACKUP: &str = "start-layout.bak.json";
const TEMP: &str = "start-layout.tmp";
const MAX_WIDGETS: usize = 64;
const MAX_ID_LEN: usize = 40;
const MIN_SIZE: f64 = 0.02;
const MAX_DATA_LEN: usize = 32 * 1024;

/// A clean copy of a layout, or None if it is not one. Positions and sizes are fractions of the
/// stage, so they are clamped to keep each widget inside it.
pub fn sanitize(raw: &Value) -> Option<Value> {
    let object = raw.as_object()?;
    if object.get("version").and_then(Value::as_u64) != Some(1) {
        return None;
    }
    let mode = if object.get("mode").and_then(Value::as_str) == Some("free") { "free" } else { "grid" };
    let widgets = object.get("widgets")?.as_object()?;
    let mut out = Map::new();
    for (id, value) in widgets.iter().take(MAX_WIDGETS) {
        let plain_id = !id.is_empty()
            && id.len() <= MAX_ID_LEN
            && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if !plain_id {
            continue;
        }
        let Some(fields) = value.as_object() else { continue };
        let number = |key: &str| fields.get(key).and_then(Value::as_f64).filter(|n| n.is_finite());
        let (Some(w), Some(h), Some(x), Some(y)) = (number("w"), number("h"), number("x"), number("y")) else {
            continue;
        };
        let w = w.clamp(MIN_SIZE, 1.0);
        let h = h.clamp(MIN_SIZE, 1.0);
        let x = x.clamp(0.0, 1.0 - w);
        let y = y.clamp(0.0, 1.0 - h);
        let mut widget = json!({"x": x, "y": y, "w": w, "h": h});
        // A widget's own data (notes, to-do items, quick links) is kept if it is small enough.
        if let Some(data) = fields.get("data").filter(|d| !d.is_null()) {
            if data.to_string().len() <= MAX_DATA_LEN {
                widget["data"] = data.clone();
            }
        }
        out.insert(id.clone(), widget);
    }
    if out.is_empty() {
        return None;
    }
    Some(json!({"version": 1, "mode": mode, "widgets": out}))
}

fn read_clean(path: &Path) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    sanitize(&serde_json::from_str::<Value>(&text).ok()?)
}

/// The saved layout, or null for the default. Never fails: damaged files are ignored.
pub fn load(dir: &Path) -> Value {
    read_clean(&dir.join(FILE)).or_else(|| read_clean(&dir.join(BACKUP))).unwrap_or(Value::Null)
}

/// Saves a layout from the start page. Null removes the saved layout, so the default returns.
pub fn save(dir: &Path, layout: &Value) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|error| format!("The layout could not be saved: {error}"))?;
    let current = dir.join(FILE);
    let backup = dir.join(BACKUP);
    if layout.is_null() {
        let _ = std::fs::remove_file(&current);
        let _ = std::fs::remove_file(&backup);
        return Ok(());
    }
    let clean = sanitize(layout).ok_or_else(|| "The layout was not valid, so it was not saved.".to_owned())?;
    let text = serde_json::to_string_pretty(&clean).map_err(|error| error.to_string())?;
    let temp = dir.join(TEMP);
    let write = || -> std::io::Result<()> {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    };
    write().map_err(|error| format!("The layout could not be saved: {error}"))?;
    // Keep the previous good copy, so one bad save never loses the layout.
    if read_clean(&current).is_some() {
        std::fs::copy(&current, &backup).map_err(|error| format!("The layout could not be saved: {error}"))?;
    }
    std::fs::rename(&temp, &current).map_err(|error| format!("The layout could not be saved: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("browser-layout-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn values_are_clamped_and_bad_entries_dropped() {
        let raw = json!({"version": 1, "mode": "weird", "widgets": {
            "clock": {"x": 0.9, "y": -3, "w": 0.5, "h": 2},
            "../evil": {"x": 0, "y": 0, "w": 0.1, "h": 0.1},
            "notes": {"x": "a", "y": 0, "w": 0.1, "h": 0.1}
        }});
        let clean = sanitize(&raw).expect("valid layout");
        assert_eq!(clean["mode"], "grid");
        let clock = &clean["widgets"]["clock"];
        assert_eq!(clock["x"], json!(0.5));
        assert_eq!(clock["y"], json!(0.0));
        assert_eq!(clock["h"], json!(1.0));
        assert!(clean["widgets"].get("../evil").is_none());
        assert!(clean["widgets"].get("notes").is_none());
        assert!(sanitize(&json!({"version": 2, "widgets": {}})).is_none());
    }

    #[test]
    fn widget_data_is_kept_when_small() {
        let raw = json!({"version": 1, "widgets": {
            "notes": {"x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2, "data": {"text": "buy milk"}},
            "todo": {"x": 0.4, "y": 0.1, "w": 0.2, "h": 0.2, "data": "x".repeat(40 * 1024)}
        }});
        let clean = sanitize(&raw).expect("valid layout");
        assert_eq!(clean["widgets"]["notes"]["data"]["text"], "buy milk");
        assert!(clean["widgets"]["todo"].get("data").is_none());
    }

    #[test]
    fn save_load_and_backup_after_damage() {
        let dir = dir("roundtrip");
        let first = json!({"version": 1, "mode": "free", "widgets": {"clock": {"x": 0.1, "y": 0.1, "w": 0.2, "h": 0.2}}});
        let second = json!({"version": 1, "mode": "grid", "widgets": {"notes": {"x": 0.3, "y": 0.3, "w": 0.2, "h": 0.2}}});
        save(&dir, &first).expect("first save");
        save(&dir, &second).expect("second save");
        assert_eq!(load(&dir)["mode"], "grid");
        // Damage the current file: the previous good copy is used instead.
        std::fs::write(dir.join(FILE), "{ not json").expect("damage");
        assert_eq!(load(&dir)["mode"], "free");
        // Reset returns the default.
        save(&dir, &Value::Null).expect("reset");
        assert!(load(&dir).is_null());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

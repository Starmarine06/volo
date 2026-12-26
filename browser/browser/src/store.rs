//! Everything the browser remembers between runs, as JSON files in the profile folder.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

const HISTORY_LIMIT: usize = 10_000;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub search: String,
    pub vertical_tabs: bool,
    pub block_ads: bool,
    pub restore_session: bool,
    /// Minutes before a background tab is unloaded. 0 turns it off.
    pub sleep_minutes: u32,
    /// Present ourselves as Firefox, which many sites require.
    pub firefox_identity: bool,
    pub download_dir: String,
    /// "origin feature" -> allowed.
    pub permissions: HashMap<String, bool>,
    /// Page zoom per host.
    pub zoom: HashMap<String, f32>,
    /// The Customise theme object, or null for the default. Drives the browser's own pages only.
    /// Checked by `theme::sanitize` before use.
    pub theme: Value,
    /// Open the downloads flyout when a download starts.
    pub flyout_on_download: bool,
    /// Hosts whose tabs never go to sleep.
    pub sleep_exceptions: Vec<String>,
    /// Frames per second while the browser is in front. 0 follows the monitor's refresh rate.
    pub frame_rate: u32,
    /// No native title bar: the browser draws its own minimise, maximise and close buttons and drag area.
    pub custom_window: bool,
    /// Game mode: when a full-screen game is in front, lower the frame rate, sleep background tabs
    /// sooner and keep the downloads panel closed.
    pub game_mode: bool,
}

impl Default for Settings {
    fn default() -> Self {
        let home = std::env::var("USERPROFILE").unwrap_or_else(|_| ".".into());
        Self {
            search: crate::omnibox::SEARCH_ENGINES[0].1.into(),
            vertical_tabs: false,
            block_ads: true,
            restore_session: true,
            sleep_minutes: 5,
            firefox_identity: true,
            download_dir: Path::new(&home).join("Downloads").to_string_lossy().into_owned(),
            permissions: HashMap::new(),
            zoom: HashMap::new(),
            theme: Value::Null,
            flyout_on_download: true,
            sleep_exceptions: Vec::new(),
            frame_rate: 0,
            custom_window: true,
            game_mode: true,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Visit {
    pub url: String,
    pub title: String,
    pub time: u64,
    pub count: u32,
}

#[derive(Clone, Serialize, Deserialize, PartialEq)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct SavedTab {
    pub url: String,
    pub title: String,
}

#[derive(Default, Serialize, Deserialize)]
pub struct Session {
    pub tabs: Vec<SavedTab>,
    pub active: usize,
}

pub struct Store {
    pub dir: PathBuf,
    pub settings: Settings,
    pub history: Vec<Visit>,
    pub bookmarks: Vec<Bookmark>,
    /// Downloads from last time. Taken by the download manager when the browser starts.
    pub downloads: Vec<crate::download::Record>,
    history_dirty: bool,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// A missing file gives the default. A damaged one is kept aside, never overwritten.
fn read<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(bytes) = std::fs::read(path) else { return T::default() };
    serde_json::from_slice(&bytes).unwrap_or_else(|error| {
        eprintln!("{}: {error}; keeping a copy", path.display());
        let _ = std::fs::copy(path, path.with_extension("damaged.json"));
        T::default()
    })
}

/// Writes through a temporary file so a crash cannot leave a half-written one. The data is
/// flushed to disk before the rename, so a power cut cannot leave the new name on an empty file.
fn write<T: Serialize>(path: &Path, value: &T) {
    let temp = path.with_extension("tmp");
    let result = serde_json::to_vec(value)
        .map_err(std::io::Error::other)
        .and_then(|bytes| {
            let mut file = std::fs::File::create(&temp)?;
            file.write_all(&bytes)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&temp, path));
    if let Err(error) = result {
        eprintln!("could not save {}: {error}", path.display());
    }
}

impl Store {
    pub fn open(dir: PathBuf) -> Self {
        Self {
            settings: read(&dir.join("settings.json")),
            history: read(&dir.join("history.json")),
            bookmarks: read(&dir.join("bookmarks.json")),
            downloads: read(&dir.join("downloads.json")),
            history_dirty: false,
            dir,
        }
    }

    pub fn save_settings(&self) {
        write(&self.dir.join("settings.json"), &self.settings);
    }

    pub fn save_bookmarks(&self) {
        write(&self.dir.join("bookmarks.json"), &self.bookmarks);
    }

    pub fn save_downloads(&self, list: &[crate::download::Record]) {
        write(&self.dir.join("downloads.json"), &list);
    }

    /// History changes on every page, so it is written on a timer rather than each time.
    pub fn save_history(&mut self) {
        if std::mem::take(&mut self.history_dirty) {
            write(&self.dir.join("history.json"), &self.history);
        }
    }

    pub fn session(&self) -> Session {
        read(&self.dir.join("session.json"))
    }

    pub fn save_session(&self, session: &Session) {
        write(&self.dir.join("session.json"), session);
    }

    pub fn visit(&mut self, url: &str) {
        if !url.starts_with("http://") && !url.starts_with("https://") {
            return;
        }
        // Newest last. A repeat visit moves to the end.
        let old = self.history.iter().rposition(|v| v.url == url).map(|i| self.history.remove(i));
        let (title, count) = old.map_or((String::new(), 0), |v| (v.title, v.count));
        self.history.push(Visit { url: url.into(), title, time: now(), count: count + 1 });
        if self.history.len() > HISTORY_LIMIT {
            self.history.drain(..self.history.len() - HISTORY_LIMIT);
        }
        self.history_dirty = true;
    }

    pub fn set_title(&mut self, url: &str, title: &str) {
        if let Some(visit) = self.history.iter_mut().rev().find(|v| v.url == url) {
            visit.title = title.into();
            self.history_dirty = true;
        }
    }

    pub fn clear_history(&mut self) {
        self.history.clear();
        self.history_dirty = true;
        self.save_history();
    }

    pub fn is_bookmarked(&self, url: &str) -> bool {
        self.bookmarks.iter().any(|b| b.url == url)
    }

    pub fn toggle_bookmark(&mut self, url: &str, title: &str) {
        if self.is_bookmarked(url) {
            self.bookmarks.retain(|b| b.url != url);
        } else {
            self.bookmarks.push(Bookmark { url: url.into(), title: title.into() });
        }
        self.save_bookmarks();
    }

    /// Bookmarks first, then the most visited history, matching every typed word.
    pub fn suggest(&self, text: &str, limit: usize) -> Vec<Bookmark> {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        if words.is_empty() {
            return Vec::new();
        }
        let matches = |url: &str, title: &str| {
            let hay = format!("{url} {title}").to_lowercase();
            words.iter().all(|w| hay.contains(w))
        };
        let mut found: Vec<Bookmark> =
            self.bookmarks.iter().filter(|b| matches(&b.url, &b.title)).take(limit).cloned().collect();
        let mut visits: Vec<&Visit> = self.history.iter().filter(|v| matches(&v.url, &v.title)).collect();
        visits.sort_by_key(|v| std::cmp::Reverse((v.count, v.time)));
        for visit in visits {
            if found.len() >= limit {
                break;
            }
            if !found.iter().any(|b| b.url == visit.url) {
                found.push(Bookmark { url: visit.url.clone(), title: visit.title.clone() });
            }
        }
        found
    }

    /// Adds bookmarks from a Chrome, Edge or Brave "Bookmarks" file. Returns how many were new.
    pub fn import_chromium(&mut self, path: &Path) -> Result<usize, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let json: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let mut added = 0;
        let mut stack: Vec<&serde_json::Value> =
            json["roots"].as_object().map(|roots| roots.values().collect()).unwrap_or_default();
        stack.reverse();
        while let Some(node) = stack.pop() {
            if let Some(children) = node["children"].as_array() {
                stack.extend(children.iter().rev());
            } else if let Some(url) = node["url"].as_str()
                && (url.starts_with("http://") || url.starts_with("https://"))
                && !self.is_bookmarked(url)
            {
                self.bookmarks.push(Bookmark { url: url.into(), title: node["name"].as_str().unwrap_or(url).into() });
                added += 1;
            }
        }
        self.save_bookmarks();
        Ok(added)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store(name: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("browser-test-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for file in ["settings.json", "history.json", "bookmarks.json", "session.json"] {
            let _ = std::fs::remove_file(dir.join(file));
        }
        Store::open(dir)
    }

    #[test]
    fn history_counts_orders_and_persists() {
        let mut s = store("history");
        s.visit("https://a.test/");
        s.visit("https://b.test/");
        s.visit("https://a.test/");
        s.visit("file:///secret");
        s.set_title("https://a.test/", "Apple");
        s.save_history();
        let again = Store::open(s.dir.clone());
        assert_eq!(again.history.len(), 2);
        assert_eq!(again.history[1].url, "https://a.test/");
        assert_eq!(again.history[1].count, 2);
        assert_eq!(again.suggest("apple", 5)[0].url, "https://a.test/");
        assert!(again.suggest("", 5).is_empty());
    }

    #[test]
    fn imports_nested_bookmarks_once() {
        let mut s = store("import");
        let file = s.dir.join("chrome.json");
        std::fs::write(&file, r#"{"roots":{"bookmark_bar":{"children":[{"name":"A","url":"https://a.test/"},
            {"name":"folder","children":[{"name":"B","url":"https://b.test/"},{"name":"J","url":"javascript:1"}]}]}}}"#).unwrap();
        assert_eq!(s.import_chromium(&file), Ok(2));
        assert_eq!(s.import_chromium(&file), Ok(0));
        assert_eq!(Store::open(s.dir.clone()).bookmarks.len(), 2);
    }

    #[test]
    fn damaged_file_is_kept() {
        let s = store("damaged");
        std::fs::write(s.dir.join("bookmarks.json"), "{oops").unwrap();
        let again = Store::open(s.dir.clone());
        assert!(again.bookmarks.is_empty());
        assert!(s.dir.join("bookmarks.damaged.json").exists());
    }
}

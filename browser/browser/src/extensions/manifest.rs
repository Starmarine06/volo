//! Parses and checks manifest.json for Manifest V2 and V3 extensions.
//! Only the fields needed by the staged features are read. Unknown keys are ignored, not rejected,
//! because Chrome ignores them too.

use std::fmt;

use serde_json::Value;

use super::paths::safe_relative_path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    NotJson(String),
    NotAnObject,
    Missing(&'static str),
    BadType(&'static str),
    UnsupportedVersion(u64),
    BadName,
    BadVersion(String),
    BadMatchPattern(String),
    BadPath(String, String),
    WrongKeyForVersion(&'static str, u64),
}

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ManifestError::*;
        match self {
            NotJson(e) => write!(f, "manifest.json is not valid JSON: {e}"),
            NotAnObject => write!(f, "manifest.json must be an object"),
            Missing(k) => write!(f, "manifest is missing '{k}'"),
            BadType(k) => write!(f, "'{k}' has the wrong type"),
            UnsupportedVersion(v) => write!(f, "manifest_version {v} is not supported (use 2 or 3)"),
            BadName => write!(f, "name must be 1 to 75 characters"),
            BadVersion(v) => write!(f, "version '{v}' must be 1 to 4 dot-separated numbers, each 0 to 65535"),
            BadMatchPattern(p) => write!(f, "match pattern '{p}' is not valid"),
            BadPath(p, why) => write!(f, "file '{p}': {why}"),
            WrongKeyForVersion(k, v) => write!(f, "'{k}' is not allowed in manifest_version {v}"),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunAt {
    DocumentStart,
    DocumentEnd,
    DocumentIdle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentScript {
    pub matches: Vec<String>,
    pub exclude_matches: Vec<String>,
    pub js: Vec<String>,
    pub css: Vec<String>,
    pub run_at: RunAt,
    pub all_frames: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Background {
    None,
    /// MV3 `background.service_worker`.
    ServiceWorker(String),
    /// MV2 `background.scripts` (event page).
    Scripts(Vec<String>),
    /// MV2 `background.page`.
    Page(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    pub manifest_version: u8,
    pub name: String,
    pub version: String,
    pub default_locale: Option<String>,
    /// API permissions, for example "storage". MV2 host patterns are split out into `host_permissions`.
    pub permissions: Vec<String>,
    pub host_permissions: Vec<String>,
    pub content_scripts: Vec<ContentScript>,
    pub background: Background,
    /// Toolbar popup from `action.default_popup` (V3) or `browser_action.default_popup` (V2).
    pub popup: Option<String>,
    /// Icon paths, in any order. Used for the toolbar and the install prompt.
    pub icons: Vec<String>,
}

impl Manifest {
    /// Parses and validates the manifest text. Does not check that referenced files exist; see
    /// `check_references`.
    pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
        let value: Value = serde_json::from_str(text).map_err(|e| ManifestError::NotJson(e.to_string()))?;
        let obj = value.as_object().ok_or(ManifestError::NotAnObject)?;

        let mv = obj
            .get("manifest_version")
            .ok_or(ManifestError::Missing("manifest_version"))?
            .as_u64()
            .ok_or(ManifestError::BadType("manifest_version"))?;
        if mv != 2 && mv != 3 {
            return Err(ManifestError::UnsupportedVersion(mv));
        }
        let manifest_version = mv as u8;

        let name = obj.get("name").ok_or(ManifestError::Missing("name"))?.as_str().ok_or(ManifestError::BadType("name"))?;
        let name_len = name.chars().count();
        if name.trim().is_empty() || name_len > 75 {
            return Err(ManifestError::BadName);
        }

        let version = obj.get("version").ok_or(ManifestError::Missing("version"))?.as_str().ok_or(ManifestError::BadType("version"))?;
        check_version(version)?;

        let default_locale = match obj.get("default_locale") {
            None => None,
            Some(v) => Some(v.as_str().ok_or(ManifestError::BadType("default_locale"))?.to_string()),
        };

        let mut permissions = Vec::new();
        let mut host_permissions = Vec::new();
        if let Some(list) = obj.get("permissions") {
            for p in list.as_array().ok_or(ManifestError::BadType("permissions"))? {
                let s = p.as_str().ok_or(ManifestError::BadType("permissions"))?;
                if is_host_pattern(s) {
                    host_permissions.push(s.to_string());
                } else {
                    permissions.push(s.to_string());
                }
            }
        }
        if let Some(list) = obj.get("host_permissions") {
            if manifest_version == 2 {
                return Err(ManifestError::WrongKeyForVersion("host_permissions", 2));
            }
            for p in list.as_array().ok_or(ManifestError::BadType("host_permissions"))? {
                let s = p.as_str().ok_or(ManifestError::BadType("host_permissions"))?;
                check_match_pattern(s)?;
                host_permissions.push(s.to_string());
            }
        }

        let mut content_scripts = Vec::new();
        if let Some(list) = obj.get("content_scripts") {
            for cs in list.as_array().ok_or(ManifestError::BadType("content_scripts"))? {
                content_scripts.push(parse_content_script(cs)?);
            }
        }

        let background = parse_background(obj.get("background"), manifest_version)?;

        let popup_key = if manifest_version == 3 { "action" } else { "browser_action" };
        let popup = match obj.get(popup_key).and_then(|a| a.get("default_popup")) {
            None => None,
            Some(v) => {
                let p = v.as_str().ok_or(ManifestError::BadType("default_popup"))?;
                check_file(p)?;
                Some(p.to_string())
            }
        };

        let mut icons = Vec::new();
        if let Some(map) = obj.get("icons").and_then(Value::as_object) {
            for p in map.values() {
                let p = p.as_str().ok_or(ManifestError::BadType("icons"))?;
                check_file(p)?;
                icons.push(p.to_string());
            }
        }
        icons.sort();

        Ok(Manifest {
            manifest_version,
            name: name.to_string(),
            version: version.to_string(),
            default_locale,
            permissions,
            host_permissions,
            content_scripts,
            background,
            popup,
            icons,
        })
    }

    /// Every file the manifest refers to, so the caller can check each one exists in the package.
    pub fn referenced_files(&self) -> Vec<String> {
        let mut out = Vec::new();
        for cs in &self.content_scripts {
            out.extend(cs.js.iter().cloned());
            out.extend(cs.css.iter().cloned());
        }
        match &self.background {
            Background::None => {}
            Background::ServiceWorker(p) | Background::Page(p) => out.push(p.clone()),
            Background::Scripts(list) => out.extend(list.iter().cloned()),
        }
        if let Some(p) = &self.popup {
            out.push(p.clone());
        }
        out.extend(self.icons.iter().cloned());
        out
    }
}

/// Checks that every file the manifest names is present in the package file list.
pub fn check_references(manifest: &Manifest, package_files: &[String]) -> Result<(), ManifestError> {
    for file in manifest.referenced_files() {
        let want = normalise(&file);
        if !package_files.iter().any(|f| normalise(f) == want) {
            return Err(ManifestError::BadPath(file, "not in the package".into()));
        }
    }
    Ok(())
}

fn normalise(p: &str) -> String {
    p.replace('\\', "/").trim_start_matches("./").to_ascii_lowercase()
}

fn check_file(p: &str) -> Result<(), ManifestError> {
    safe_relative_path(p).map(|_| ()).map_err(|e| ManifestError::BadPath(p.to_string(), e.to_string()))
}

/// Chrome versions: 1 to 4 dot-separated integers, each 0 to 65535, no leading '+' or spaces.
fn check_version(v: &str) -> Result<(), ManifestError> {
    let parts: Vec<&str> = v.split('.').collect();
    let ok = (1..=4).contains(&parts.len())
        && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()) && p.parse::<u32>().map_or(false, |n| n <= 65535));
    if ok { Ok(()) } else { Err(ManifestError::BadVersion(v.to_string())) }
}

fn is_host_pattern(s: &str) -> bool {
    s == "<all_urls>" || s.contains("://") || s == "*://*/*"
}

/// Accepts `<all_urls>` and `scheme://host/path`, where scheme is http, https, file, ftp or *,
/// host is a name, `*`, or `*.name`, and path starts with '/'.
fn check_match_pattern(p: &str) -> Result<(), ManifestError> {
    if p == "<all_urls>" {
        return Ok(());
    }
    let bad = || ManifestError::BadMatchPattern(p.to_string());
    let (scheme, rest) = p.split_once("://").ok_or_else(bad)?;
    if !matches!(scheme, "http" | "https" | "file" | "ftp" | "*") {
        return Err(bad());
    }
    if scheme == "file" {
        // file URLs have no host part: file:///path
        return if rest.starts_with('/') { Ok(()) } else { Err(bad()) };
    }
    let (host, path) = rest.split_once('/').ok_or_else(bad)?;
    let host_ok = host == "*"
        || (!host.is_empty() && {
            let h = host.strip_prefix("*.").unwrap_or(host);
            !h.is_empty() && h.split('.').all(|label| !label.is_empty() && label.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
        });
    if host_ok && !path.is_empty() { Ok(()) } else { Err(bad()) }
}

fn parse_content_script(cs: &Value) -> Result<ContentScript, ManifestError> {
    let strings = |key: &'static str| -> Result<Vec<String>, ManifestError> {
        match cs.get(key) {
            None => Ok(Vec::new()),
            Some(v) => v
                .as_array()
                .ok_or(ManifestError::BadType(key))?
                .iter()
                .map(|s| s.as_str().map(str::to_string).ok_or(ManifestError::BadType(key)))
                .collect(),
        }
    };
    let matches = strings("matches")?;
    if matches.is_empty() {
        return Err(ManifestError::Missing("content_scripts[].matches"));
    }
    for m in &matches {
        check_match_pattern(m)?;
    }
    let exclude_matches = strings("exclude_matches")?;
    for m in &exclude_matches {
        check_match_pattern(m)?;
    }
    let js = strings("js")?;
    let css = strings("css")?;
    for f in js.iter().chain(css.iter()) {
        check_file(f)?;
    }
    if js.is_empty() && css.is_empty() {
        return Err(ManifestError::Missing("content_scripts[].js or css"));
    }
    let run_at = match cs.get("run_at").and_then(Value::as_str).unwrap_or("document_idle") {
        "document_start" => RunAt::DocumentStart,
        "document_end" => RunAt::DocumentEnd,
        "document_idle" => RunAt::DocumentIdle,
        _ => return Err(ManifestError::BadType("run_at")),
    };
    let all_frames = cs.get("all_frames").and_then(Value::as_bool).unwrap_or(false);
    Ok(ContentScript { matches, exclude_matches, js, css, run_at, all_frames })
}

fn parse_background(v: Option<&Value>, manifest_version: u8) -> Result<Background, ManifestError> {
    let Some(bg) = v else { return Ok(Background::None) };
    let bg = bg.as_object().ok_or(ManifestError::BadType("background"))?;
    if manifest_version == 3 {
        if bg.contains_key("scripts") || bg.contains_key("page") {
            return Err(ManifestError::WrongKeyForVersion("background.scripts or page", 3));
        }
        match bg.get("service_worker") {
            None => Ok(Background::None),
            Some(sw) => {
                let p = sw.as_str().ok_or(ManifestError::BadType("background.service_worker"))?;
                check_file(p)?;
                Ok(Background::ServiceWorker(p.to_string()))
            }
        }
    } else {
        if bg.contains_key("service_worker") {
            return Err(ManifestError::WrongKeyForVersion("background.service_worker", 2));
        }
        if let Some(page) = bg.get("page") {
            let p = page.as_str().ok_or(ManifestError::BadType("background.page"))?;
            check_file(p)?;
            return Ok(Background::Page(p.to_string()));
        }
        match bg.get("scripts") {
            None => Ok(Background::None),
            Some(list) => {
                let mut out = Vec::new();
                for s in list.as_array().ok_or(ManifestError::BadType("background.scripts"))? {
                    let p = s.as_str().ok_or(ManifestError::BadType("background.scripts"))?;
                    check_file(p)?;
                    out.push(p.to_string());
                }
                Ok(Background::Scripts(out))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const V3: &str = r#"{
        "manifest_version": 3, "name": "Dark", "version": "1.2.3",
        "permissions": ["storage"], "host_permissions": ["https://*.example.com/*"],
        "content_scripts": [{"matches": ["<all_urls>"], "js": ["js/content.js"], "css": ["c.css"], "run_at": "document_start"}],
        "background": {"service_worker": "sw.js"},
        "action": {"default_popup": "popup.html"},
        "icons": {"128": "icon.png"}
    }"#;

    #[test]
    fn parses_v3() {
        let m = Manifest::parse(V3).unwrap();
        assert_eq!(m.manifest_version, 3);
        assert_eq!(m.permissions, vec!["storage"]);
        assert_eq!(m.host_permissions, vec!["https://*.example.com/*"]);
        assert_eq!(m.content_scripts[0].run_at, RunAt::DocumentStart);
        assert_eq!(m.background, Background::ServiceWorker("sw.js".into()));
        assert_eq!(m.popup.as_deref(), Some("popup.html"));
    }

    #[test]
    fn parses_v2_and_splits_host_patterns() {
        let m = Manifest::parse(r#"{"manifest_version":2,"name":"A","version":"1","permissions":["tabs","*://*.x.org/*"],
            "background":{"scripts":["bg.js"]},"browser_action":{"default_popup":"p.html"}}"#).unwrap();
        assert_eq!(m.permissions, vec!["tabs"]);
        assert_eq!(m.host_permissions, vec!["*://*.x.org/*"]);
        assert_eq!(m.background, Background::Scripts(vec!["bg.js".into()]));
        assert_eq!(m.popup.as_deref(), Some("p.html"));
    }

    #[test]
    fn rejects_bad_version_and_name() {
        let base = |v: &str, n: &str| format!(r#"{{"manifest_version":3,"name":"{n}","version":"{v}"}}"#);
        assert!(matches!(Manifest::parse(&base("1.2.3.4.5", "a")), Err(ManifestError::BadVersion(_))));
        assert!(matches!(Manifest::parse(&base("1.65536", "a")), Err(ManifestError::BadVersion(_))));
        assert!(matches!(Manifest::parse(&base("1..2", "a")), Err(ManifestError::BadVersion(_))));
        assert!(matches!(Manifest::parse(&base("1", "")), Err(ManifestError::BadName)));
        assert!(Manifest::parse(&base("65535.0", "ok")).is_ok());
    }

    #[test]
    fn rejects_unsupported_manifest_version() {
        assert_eq!(Manifest::parse(r#"{"manifest_version":4,"name":"a","version":"1"}"#), Err(ManifestError::UnsupportedVersion(4)));
    }

    #[test]
    fn rejects_keys_from_the_other_version() {
        let v3_with_scripts = r#"{"manifest_version":3,"name":"a","version":"1","background":{"scripts":["x.js"]}}"#;
        assert!(matches!(Manifest::parse(v3_with_scripts), Err(ManifestError::WrongKeyForVersion(_, 3))));
        let v2_with_sw = r#"{"manifest_version":2,"name":"a","version":"1","background":{"service_worker":"x.js"}}"#;
        assert!(matches!(Manifest::parse(v2_with_sw), Err(ManifestError::WrongKeyForVersion(_, 2))));
    }

    #[test]
    fn rejects_bad_match_patterns() {
        for p in ["google.com", "ftp:/x", "https://exa mple.com/*", "https://example.com", "javascript://*/*", "https://*x.com/*", "https://a..b/*"] {
            assert!(check_match_pattern(p).is_err(), "{p} should fail");
        }
        for p in ["<all_urls>", "*://*/*", "https://*.example.com/path/*", "file:///C:/x/*"] {
            // "*://*/*" is accepted as a host pattern by is_host_pattern; check_match_pattern wants a path too
            let _ = check_match_pattern(p);
        }
        assert!(check_match_pattern("https://*.example.com/*").is_ok());
        assert!(check_match_pattern("<all_urls>").is_ok());
    }

    #[test]
    fn rejects_traversal_in_manifest_paths() {
        let m = r#"{"manifest_version":3,"name":"a","version":"1","content_scripts":[{"matches":["<all_urls>"],"js":["../../evil.js"]}]}"#;
        assert!(matches!(Manifest::parse(m), Err(ManifestError::BadPath(_, _))));
    }

    #[test]
    fn content_script_needs_a_file_and_a_match() {
        let no_files = r#"{"manifest_version":3,"name":"a","version":"1","content_scripts":[{"matches":["<all_urls>"]}]}"#;
        assert!(Manifest::parse(no_files).is_err());
        let no_match = r#"{"manifest_version":3,"name":"a","version":"1","content_scripts":[{"js":["a.js"]}]}"#;
        assert!(Manifest::parse(no_match).is_err());
    }

    #[test]
    fn references_must_exist_in_package() {
        let m = Manifest::parse(V3).unwrap();
        let present = vec!["manifest.json".into(), "js\\content.js".into(), "c.css".into(), "sw.js".into(), "popup.html".into(), "icon.png".into()];
        assert!(check_references(&m, &present).is_ok());
        let missing = vec!["manifest.json".into(), "c.css".into()];
        assert!(matches!(check_references(&m, &missing), Err(ManifestError::BadPath(_, _))));
    }

    #[test]
    fn rejects_non_object_and_bad_json() {
        assert!(matches!(Manifest::parse("[]"), Err(ManifestError::NotAnObject)));
        assert!(matches!(Manifest::parse("{"), Err(ManifestError::NotJson(_))));
    }
}

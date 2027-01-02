//! Volo's core for phones: the pages, the toolbar commands and what is remembered. Address-bar rules
//! come straight from the desktop browser's source, so the two cannot drift apart.

#[allow(dead_code)]
#[path = "../../browser/browser/src/omnibox.rs"]
mod omnibox;

mod reader;
#[cfg(not(target_os = "ios"))] // Arti stays out of the iOS app
pub mod tor;
pub use reader::write_reader;

use std::path::Path;

use serde_json::json;
use url::{Url, form_urlencoded};

const THEME: &str = include_str!("theme.css");
/// The mascot and the waves of the desktop start page.
const ART: &str = include_str!("art.css");
const START: &str = include_str!("start.html");
const BAR: &str = include_str!("bar.html");
const TABS: &str = include_str!("tabs.html");
const PRIVATE: &str = include_str!("private.html");
const NOTE: &str = include_str!("private_note.html");
const NOTE_STYLE: &str = include_str!("private_note.css");
const SETTINGS: &str = include_str!("settings.html");
const TOUR: &str = include_str!("tour.html");
const HISTORY_LIMIT: usize = 100;
/// iOS runs on Apple's WebKit, which cannot do everything GeckoView can: the pages hide what it lacks.
const IOS: bool = cfg!(target_os = "ios");
const FAVORITES: [(&str, &str); 4] = [
    ("DuckDuckGo", "https://duckduckgo.com/"),
    ("Google", "https://www.google.com/"),
    ("Wikipedia", "https://www.wikipedia.org/"),
    ("YouTube", "https://m.youtube.com/"),
];

fn history(dir: &Path) -> Vec<String> {
    std::fs::read(dir.join("history.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

fn blocked(dir: &Path) -> u64 {
    std::fs::read_to_string(dir.join("blocked"))
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or(0)
}

fn theme() -> String {
    THEME.replacen("\n/*ART*/\n", &format!("\n{ART}"), 1)
}

fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

/// Whether a link is for another app: a phone number, mail address, place, store page and so on.
pub fn for_another_app(address: &str) -> bool {
    const OURS: &[&str] = &["http", "https", "file", "about", "data", "blob", "javascript", "resource",
        "moz-extension", "view-source", "content", "ws", "wss"];
    Url::parse(address).is_ok_and(|url| !OURS.contains(&url.scheme()))
}

/// The chosen search engine (an index into the desktop's list) and whether trackers are blocked.
pub fn settings(dir: &Path) -> (usize, bool) {
    let saved = saved_settings(dir);
    let engine = saved["engine"].as_u64().unwrap_or(0) as usize;
    let engine = if engine < omnibox::SEARCH_ENGINES.len() { engine } else { 0 };
    (engine, saved["blocking"].as_bool().unwrap_or(true))
}

fn saved_settings(dir: &Path) -> serde_json::Value {
    std::fs::read(dir.join("settings.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Whether the address bar stays a small strip until it is tapped.
pub fn keeps_bar_small(dir: &Path) -> bool {
    saved_settings(dir)["compact"].as_bool().unwrap_or(false)
}

fn save_settings(dir: &Path, engine: usize, blocking: bool, hide: bool) {
    write_all_settings(dir, engine, blocking, hide, keeps_bar_small(dir));
}

/// Whether private tabs go through Tor. Android only for now.
pub fn uses_tor(dir: &Path) -> bool {
    !IOS && saved_settings(dir)["tor"].as_bool().unwrap_or(true)
}

fn write_all_settings(dir: &Path, engine: usize, blocking: bool, hide: bool, compact: bool) {
    let mut all = saved_settings(dir);
    all["engine"] = engine.into();
    all["blocking"] = blocking.into();
    all["hide"] = hide.into();
    all["compact"] = compact.into();
    write_settings_file(dir, &all);
}

fn write_settings_file(dir: &Path, all: &serde_json::Value) {
    let _ = std::fs::write(dir.join("settings.json"), all.to_string());
}

/// Whether the first-launch setup is still to be done. Someone who already had tabs before setup
/// existed is not asked. The answer is written down, so tabs saved during setup cannot skip it.
pub fn needs_setup(dir: &Path) -> bool {
    let mut all = saved_settings(dir);
    match all["setup"].as_bool() {
        Some(done) => !done,
        None => {
            let old = dir.join("tabs.json").exists();
            all["setup"] = old.into();
            write_settings_file(dir, &all);
            !old
        }
    }
}

/// Keeps the open tabs for the next launch. Written beside the old file and renamed over it, so a
/// kill half-way through cannot lose them.
pub fn save_tabs(dir: &Path, tabs: &str) {
    let temp = dir.join("tabs.tmp");
    if std::fs::write(&temp, tabs).is_ok() {
        let _ = std::fs::rename(temp, dir.join("tabs.json"));
    }
}

/// The tabs of the last run, a JSON list of {url, title, active, state}. A damaged file gives none,
/// and an address that is not a web page comes back as "", the start page.
pub fn saved_tabs(dir: &Path) -> String {
    let mut tabs: Vec<serde_json::Value> = std::fs::read(dir.join("tabs.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default();
    tabs.retain(serde_json::Value::is_object);
    for tab in &mut tabs {
        if !is_web(tab["url"].as_str().unwrap_or("")) {
            tab["url"] = "".into();
        }
    }
    serde_json::Value::from(tabs).to_string()
}

const ADDONS: &str = "https://addons.mozilla.org/android/";

/// Whether site names are looked up over HTTPS (and only HTTPS pages loaded). On unless turned off.
pub fn hides_lookups(dir: &Path) -> bool {
    !IOS && saved_settings(dir)["hide"].as_bool().unwrap_or(true)
}

/// The words of the private screen, with the lookup line matching the setting.
fn with_note(dir: &Path, template: &str) -> String {
    let lookups = if IOS {
        "Your provider can read the names of the sites you visit."
    } else if uses_tor(dir) && template == PRIVATE {
        "Sent through Tor: sites do not see your address, and your provider does not see which sites you visit. It is slower, and some sites refuse Tor. This is not the Tor Browser: sites can still recognise your phone by its details."
    } else if hides_lookups(dir) {
        "Sent encrypted to Cloudflare, so your provider cannot read or change them. You can turn this off in Settings."
    } else {
        "Turned off: your provider can read every site name you look up."
    };
    template
        .replacen("/*NOTESTYLE*/", NOTE_STYLE, 1)
        .replacen("<!--NOTE-->", &NOTE.replace("{{LOOKUPS}}", lookups).replace("{{WATCHERS}}", if uses_tor(dir) {
            "With Tor on, your provider, network or employer can see that you use Tor, not which sites you visit. Sites still know you if you sign in."
        } else {
            "Your internet provider, your network and your employer can still see which servers you connect to. Only a VPN or Tor hides that."
        }), 1)
}

/// What a tab shows when a page cannot be loaded, as a data: address.
pub fn error_page(dir: &Path) -> String {
    let hint = if hides_lookups(dir) {
        "<p>Volo is set to look up site names through Cloudflare and to open secure (HTTPS) pages only. \
         Some networks block that: you can turn off <b>Hide site lookups</b> in Settings.</p>"
    } else {
        ""
    };
    let tor = if uses_tor(dir) {
        "<p>In a private tab, Tor may still be connecting, or this network blocks it. Try again in a minute.</p>"
    } else {
        ""
    };
    let html = format!(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'><title>Page not loaded</title>\
         <body style='margin:0;padding:64px 28px;background:#ece2d0;color:#3b2a1a;font:15px/1.55 system-ui,sans-serif'>\
         <h1 style='font-size:22px;color:#c4492f'>This page did not load</h1>\
         <p>Check the address and your connection, then reload.</p>{hint}{tor}"
    );
    let encoded: String = form_urlencoded::byte_serialize(html.as_bytes()).collect();
    format!("data:text/html;charset=utf-8,{}", encoded.replace('+', "%20"))
}

/// The page a new private tab opens on.
pub fn write_private(dir: &Path) -> std::io::Result<String> {
    write_page(dir, "private.html", &with_note(dir, PRIVATE))
}

/// Chrome Web Store and Edge Add-ons packages cannot be installed here, so their pages lead to the
/// Firefox add-on site instead: an extension's page or a store search becomes a search for the
/// same name, anything else in the store its front page. None for every other address.
pub fn store_redirect(address: &str) -> Option<String> {
    // Firefox add-ons cannot be installed on iOS, so there is nowhere better to send anyone.
    let url = Url::parse(address).ok()?;
    let mut parts: Vec<&str> = url.path_segments()?.filter(|p| !p.is_empty()).collect();
    let store_root = match url.host_str()? {
        "chromewebstore.google.com" => None,
        "chrome.google.com" => Some("webstore"),
        "microsoftedge.microsoft.com" => Some("addons"),
        _ => return None,
    };
    if let Some(root) = store_root {
        if parts.first() != Some(&root) {
            return None;
        }
        parts.remove(0);
    }
    // /detail/<name>/<id> and /search/<words>. A detail address with only an id names nothing.
    let name = match parts.iter().position(|p| *p == "detail" || *p == "search") {
        Some(at) if parts[at] == "search" => parts.get(at + 1),
        Some(at) if parts.len() > at + 2 => parts.get(at + 1),
        _ => None,
    };
    let Some(name) = name else { return Some(ADDONS.into()) };
    let words = form_urlencoded::parse(format!("n={name}").as_bytes()).next()?.1.replace('-', " ");
    let mut search = Url::parse(ADDONS).ok()?.join("search/").ok()?;
    search.query_pairs_mut().append_pair("q", &words);
    Some(search.into())
}

/// Puts a visited page at the top of the history.
pub fn visited(dir: &Path, url: &str) {
    if !is_web(url) {
        return;
    }
    let mut list = history(dir);
    list.retain(|old| old != url);
    list.insert(0, url.to_owned());
    list.truncate(HISTORY_LIMIT);
    let _ = std::fs::write(dir.join("history.json"), json!(list).to_string());
}

/// Counts one tracker the engine stopped.
pub fn tracker_blocked(dir: &Path) {
    let _ = std::fs::write(dir.join("blocked"), (blocked(dir) + 1).to_string());
}

fn write_page(dir: &Path, name: &str, html: &str) -> std::io::Result<String> {
    let path = dir.join(name);
    std::fs::write(&path, html.replacen("/*THEME*/", &theme(), 1))?;
    Url::from_file_path(&path)
        .map(String::from)
        .map_err(|()| std::io::Error::other("profile folder is not an absolute path"))
}

/// Writes the start page with this profile's data and returns its address.
pub fn write_start(dir: &Path) -> std::io::Result<String> {
    let data = json!({"favorites": FAVORITES, "history": history(dir), "blocked": blocked(dir), "ios": IOS});
    // "<" is escaped so no address can close the script tag early.
    let data = data.to_string().replace('<', "\\u003c");
    write_page(dir, "start.html", &START.replacen("/*DATA*/null", &data, 1))
}

/// A page filled with data. "<" is escaped so no title can close the script tag early.
fn write_data_page(dir: &Path, name: &str, template: &str, data: &serde_json::Value) -> std::io::Result<String> {
    let data = data.to_string().replace('<', "\\u003c");
    write_page(dir, name, &template.replacen("/*DATA*/null", &data, 1))
}

/// The tab switcher. `tabs` is a JSON list of {id, title, url, active}.
pub fn write_tabs(dir: &Path, tabs: &str) -> std::io::Result<String> {
    let tabs: serde_json::Value = serde_json::from_str(tabs)?;
    write_data_page(dir, "tabs.html", &with_note(dir, TABS), &tabs)
}

/// The settings page. `extensions` is a JSON list of {id, name}; `url` is the page behind it.
pub fn write_settings(dir: &Path, extensions: &str, url: &str) -> std::io::Result<String> {
    let extensions: serde_json::Value = serde_json::from_str(extensions)?;
    let (engine, blocking) = settings(dir);
    let engines: Vec<&str> = omnibox::SEARCH_ENGINES.iter().map(|(name, _)| *name).collect();
    let data = json!({"engine": engine, "engines": engines, "blocking": blocking, "hide": hides_lookups(dir), "compact": keeps_bar_small(dir), "tor": uses_tor(dir), "setup": saved_settings(dir)["setup"] == false, "web": is_document(url), "extensions": extensions, "ios": IOS});
    write_data_page(dir, "settings.html", SETTINGS, &data)
}

/// The slides that show a new user around, before setup. Also reachable from Settings.
pub fn write_tour(dir: &Path) -> std::io::Result<String> {
    let data = json!({"ios": IOS, "fresh": saved_settings(dir)["setup"] == false});
    write_data_page(dir, "tour.html", TOUR, &data)
}

pub fn write_bar(dir: &Path) -> std::io::Result<String> {
    write_page(dir, "bar.html", BAR)
}

/// What the toolbar shows, as the fragment of the toolbar page's address.
pub fn bar_state(url: &str, can_go_back: bool, loading: bool, tabs: u32, title: &str, icon: &str) -> String {
    // The start page and other pages of our own have neither.
    let (title, icon) = if is_document(url) { (title, icon) } else { ("", "") };
    let flag = |on: bool| if on { "1" } else { "0" };
    form_urlencoded::Serializer::new(String::new())
        // The start page and error pages show as an empty address bar.
        .append_pair("url", if is_document(url) { url } else { "" })
        .append_pair("back", flag(can_go_back))
        .append_pair("loading", flag(loading))
        .append_pair("tabs", &tabs.to_string())
        .append_pair("title", title)
        .append_pair("icon", icon)
        .finish()
}

fn query(url: &Url) -> Option<String> {
    url.query_pairs().find(|(key, _)| key == "q").map(|(_, v)| v.into_owned())
}

/// A website, or a PDF the app copied in from the phone: both have a title and page tools.
fn is_document(url: &str) -> bool {
    is_web(url) || (url.starts_with("file:") && url.split('#').next().is_some_and(|u| u.ends_with(".pdf")))
}

/// Turns an address from the toolbar or a panel into an action for the app. Settings the core owns
/// are changed here; the reply is then "settings" (show them again) or "blocking on|off".
pub fn command(dir: &Path, address: &str) -> String {
    let Ok(url) = Url::parse(address) else { return String::new() };
    if url.host_str() != Some("volo.invalid") {
        return String::new();
    }
    let (engine, blocking) = settings(dir);
    let hide = hides_lookups(dir);
    let mut path = url.path().trim_start_matches('/').splitn(2, '/');
    let (name, value) = (path.next().unwrap_or(""), path.next().unwrap_or(""));
    match (name, value) {
        ("back" | "reload" | "stop" | "home" | "tabs" | "settings" | "new" | "new-private" | "done" | "zap" | "restore" | "expand" | "slide" | "get-extensions" | "privacy-policy", "") => name.into(),
        ("find-open" | "find-next" | "find-prev" | "find-close" | "share" | "save" | "open-file" | "ext-file" | "print", "") => name.into(),
        ("page", "") => {
            let number = url.query_pairs().find(|(key, _)| key == "n").and_then(|(_, v)| v.parse().ok());
            if let (Some(document), Some(number)) = (query(&url), number) {
                reader::remember_page(dir, &document, number);
            }
            String::new()
        }
        ("night", "") => {
            reader::remember_night(dir, query(&url).as_deref() == Some("1"));
            String::new()
        }
        ("find", "") => query(&url).map_or_else(String::new, |text| format!("find {text}")),
        ("select" | "close", id) if id.parse::<u32>().is_ok() => format!("{name} {id}"),
        ("ext-remove", id) if !id.is_empty() => {
            // The id was percent-encoded to travel in the path.
            let decoded = form_urlencoded::parse(format!("i={id}").as_bytes()).next().map(|(_, v)| v.into_owned());
            decoded.map_or_else(String::new, |id| format!("ext-remove {id}"))
        }
        ("engine", index) => {
            if let Some(index) = index.parse().ok().filter(|i| *i < omnibox::SEARCH_ENGINES.len()) {
                save_settings(dir, index, blocking, hide);
            }
            "settings".into()
        }
        ("blocking", on @ ("on" | "off")) => {
            save_settings(dir, engine, on == "on", hide);
            format!("blocking {on}")
        }
        ("hide", on @ ("on" | "off")) => {
            save_settings(dir, engine, blocking, on == "on");
            format!("hide {on}")
        }
        ("tor", on @ ("on" | "off")) => {
            let mut all = saved_settings(dir);
            all["tor"] = (on == "on").into();
            write_settings_file(dir, &all);
            format!("tor {on}")
        }
        ("compact", on @ ("on" | "off")) => {
            write_all_settings(dir, engine, blocking, hide, on == "on");
            format!("compact {on}")
        }
        ("typing", "on" | "off") => format!("typing {value}"),
        ("tour", "") => "tour".into(),
        // A new user goes on to setup, anyone else back to their page.
        ("tour-done", "") => (if saved_settings(dir)["setup"] == false { "settings" } else { "done" }).into(),
        ("setup-done", "") => {
            let mut all = saved_settings(dir);
            all["setup"] = true.into();
            write_settings_file(dir, &all);
            "done".into()
        }
        ("clear-history", "") => {
            let _ = std::fs::remove_file(dir.join("history.json"));
            "clear-history".into()
        }
        ("go", "") => {
            query(&url)
                .and_then(|text| omnibox::resolve(&text, omnibox::SEARCH_ENGINES[engine].1))
                // Only web addresses: a typed file: or javascript: address goes nowhere.
                .filter(|target| is_web(target.as_str()))
                .map_or_else(|| "typing off".into(), |target| format!("load {target}"))
        }
        _ => String::new(),
    }
}

#[cfg(target_os = "android")]
mod android;
#[cfg(any(target_os = "ios", test))]
mod ios;

#[cfg(test)]
mod tests {
    use super::*;

    fn profile(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("volo-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn tor_for_private_tabs_is_on_until_turned_off_and_stays_off() {
        let dir = profile("tor");
        assert!(super::uses_tor(&dir));
        assert_eq!(command(&dir, "https://volo.invalid/tor/off"), "tor off");
        command(&dir, "https://volo.invalid/compact/on");
        assert!(!super::uses_tor(&dir), "changing another setting must keep it");
    }

    #[test]
    fn setup_is_shown_once_to_new_users_only() {
        let dir = profile("setup");
        assert!(super::needs_setup(&dir));
        super::save_tabs(&dir, "[]");
        command(&dir, "https://volo.invalid/engine/1");
        command(&dir, "https://volo.invalid/tor/off");
        assert!(super::needs_setup(&dir), "choosing things must not end setup");
        assert_eq!(command(&dir, "https://volo.invalid/setup-done"), "done");
        command(&dir, "https://volo.invalid/compact/on");
        assert!(!super::needs_setup(&dir));

        let old = profile("setup-old");
        super::save_tabs(&old, "[]");
        assert!(!super::needs_setup(&old));
    }

    #[test]
    fn the_tour_leads_new_users_to_setup_and_others_back() {
        let dir = profile("tour");
        assert!(super::needs_setup(&dir));
        assert_eq!(command(&dir, "https://volo.invalid/tour-done"), "settings");
        command(&dir, "https://volo.invalid/setup-done");
        assert_eq!(command(&dir, "https://volo.invalid/tour-done"), "done");
        assert_eq!(command(&dir, "https://volo.invalid/tour"), "tour");
        assert!(super::write_tour(&dir).unwrap().ends_with("tour.html"));
    }

    #[test]
    fn links_for_other_apps_are_told_apart_from_pages() {
        for link in ["tel:+911234567890", "mailto:a@b.c", "geo:0,0?q=pune", "sms:123",
            "intent://maps.google.com/#Intent;scheme=https;end", "market://details?id=a", "whatsapp://send"] {
            assert!(super::for_another_app(link), "{link}");
        }
        for page in ["https://example.com/", "http://a.b", "file:///x", "about:blank", "data:text/html,a",
            "blob:https://a.b/1", "moz-extension://x/y", "not a link"] {
            assert!(!super::for_another_app(page), "{page}");
        }
    }

    #[test]
    fn typed_text_becomes_a_load() {
        let dir = profile("go");
        assert_eq!(command(&dir, "https://volo.invalid/go?q=example.com"), "load https://example.com/");
        assert_eq!(command(&dir, "https://volo.invalid/go?q=red%20apples"), "load https://duckduckgo.com/?q=red+apples");
        assert_eq!(command(&dir, "https://volo.invalid/back"), "back");
        assert_eq!(command(&dir, "https://volo.invalid/close/3"), "close 3");
        assert_eq!(command(&dir, "https://volo.invalid/ext-remove/uBlock0%40raymondhill.net"), "ext-remove uBlock0@raymondhill.net");
    }

    #[test]
    fn only_the_toolbar_host_and_web_targets_are_obeyed() {
        let dir = profile("deny");
        assert_eq!(command(&dir, "https://example.com/back"), "");
        assert_eq!(command(&dir, "https://volo.invalid/go?q=file%3A%2F%2F%2Fetc%2Fhosts"), "typing off");
        assert_eq!(command(&dir, "https://volo.invalid/go?q=%20"), "typing off");
        assert_eq!(command(&dir, "https://volo.invalid/close/x"), "");
    }

    #[test]
    fn page_tools_are_obeyed_and_opened_pdfs_have_a_title() {
        let dir = profile("tools");
        let run = |a: &str| command(&dir, &format!("https://volo.invalid/{a}"));
        assert_eq!(run("find?q=two%20words"), "find two words");
        assert_eq!(run("find"), "");
        assert_eq!(run("find-next"), "find-next");
        assert_eq!(run("open-file"), "open-file");
        assert_eq!(run("privacy-policy"), "privacy-policy");
        assert!(bar_state("file:///x/opened/a.pdf#page=2", false, false, 1, "a.pdf", "").contains("title=a.pdf"));
        assert!(bar_state("file:///x/start.html", false, false, 1, "Start", "").contains("title=&"));
    }

    #[test]
    fn settings_are_kept_and_used() {
        let dir = profile("settings");
        assert_eq!(settings(&dir), (0, true));
        assert_eq!(command(&dir, "https://volo.invalid/engine/1"), "settings");
        assert_eq!(command(&dir, "https://volo.invalid/blocking/off"), "blocking off");
        assert_eq!(command(&dir, "https://volo.invalid/engine/99"), "settings");
        assert_eq!(settings(&dir), (1, false));
        assert_eq!(command(&dir, "https://volo.invalid/go?q=cats"), "load https://www.google.com/search?q=cats");
    }

    #[test]
    fn lookups_are_hidden_unless_turned_off() {
        let dir = profile("hide");
        assert!(hides_lookups(&dir));
        assert_eq!(command(&dir, "https://volo.invalid/hide/off"), "hide off");
        command(&dir, "https://volo.invalid/engine/1");
        assert!(!hides_lookups(&dir), "changing another setting must keep it");
        write_private(&dir).unwrap();
        assert!(std::fs::read_to_string(dir.join("private.html")).unwrap().contains("Sent through Tor"));
        command(&dir, "https://volo.invalid/tor/off");
        write_private(&dir).unwrap();
        let page = std::fs::read_to_string(dir.join("private.html")).unwrap();
        assert!(page.contains("Turned off") && !page.contains("<!--NOTE-->"));
    }

    #[test]
    fn the_error_page_names_the_setting_only_when_it_is_on() {
        let dir = profile("error");
        assert!(error_page(&dir).contains("Hide%20site%20lookups"));
        command(&dir, "https://volo.invalid/hide/off");
        assert!(!error_page(&dir).contains("Hide%20site%20lookups"));
    }

    #[test]
    fn the_small_bar_setting_is_off_until_chosen_and_then_kept() {
        let dir = profile("compact");
        assert!(!keeps_bar_small(&dir));
        assert_eq!(command(&dir, "https://volo.invalid/compact/on"), "compact on");
        command(&dir, "https://volo.invalid/blocking/off");
        assert!(keeps_bar_small(&dir), "changing another setting must keep it");
    }

    #[test]
    fn store_pages_lead_to_the_firefox_add_on_site() {
        fn to(a: &str) -> String { store_redirect(a).unwrap_or_default() }
        let search = "https://addons.mozilla.org/android/search/?q=";
        let id = "ddkjiahejlhfcafbddmgiahcphecmpfh";
        assert_eq!(to(&format!("https://chromewebstore.google.com/detail/ublock-origin-lite/{id}?hl=en")), format!("{search}ublock+origin+lite"));
        assert_eq!(to(&format!("https://chrome.google.com/webstore/detail/dark-reader/{id}")), format!("{search}dark+reader"));
        assert_eq!(to(&format!("https://microsoftedge.microsoft.com/addons/detail/dark-reader/{id}")), format!("{search}dark+reader"));
        assert_eq!(to("https://chromewebstore.google.com/search/ad%20block"), format!("{search}ad+block"));
        assert_eq!(to(&format!("https://chromewebstore.google.com/detail/{id}")), ADDONS);
        assert_eq!(to("https://chromewebstore.google.com/unsupported"), ADDONS);
        assert_eq!(to("https://microsoftedge.microsoft.com/addons"), ADDONS);
        assert_eq!(to("https://chrome.google.com/intl/en/about"), "");
        assert_eq!(to("https://microsoftedge.microsoft.com/insider"), "");
        assert_eq!(to("https://addons.mozilla.org/android/"), "");
        assert_eq!(to("https://chromewebstore.google.com.evil.example/detail/x/y"), "");
    }

    #[test]
    fn tabs_come_back_after_a_restart() {
        let dir = profile("saved");
        assert_eq!(saved_tabs(&dir), "[]");
        save_tabs(&dir, r#"[{"url":"https://a.example/","active":true},{"url":"file:///x/start.html"}]"#);
        let back: serde_json::Value = serde_json::from_str(&saved_tabs(&dir)).unwrap();
        assert_eq!(back[0]["url"], "https://a.example/");
        assert_eq!(back[0]["active"], true);
        assert_eq!(back[1]["url"], "");
        save_tabs(&dir, "{broken");
        assert_eq!(saved_tabs(&dir), "[]");
    }

    #[test]
    fn a_tab_title_cannot_break_out_of_the_page() {
        let dir = profile("tabs");
        write_tabs(&dir, r#"[{"id":1,"title":"</script><b>x","url":"https://a.example/","active":true}]"#).unwrap();
        let html = std::fs::read_to_string(dir.join("tabs.html")).unwrap();
        assert!(!html.contains("</script><b>x"));
    }

    #[test]
    fn start_page_shows_history_and_trackers() {
        let dir = profile("start");
        visited(&dir, "https://a.example/");
        visited(&dir, "https://b.example/");
        visited(&dir, "https://a.example/");
        visited(&dir, "file:///not-kept");
        assert_eq!(history(&dir), ["https://a.example/", "https://b.example/"]);
        tracker_blocked(&dir);
        tracker_blocked(&dir);
        let url = write_start(&dir).unwrap();
        assert!(url.ends_with("/start.html"));
        let html = std::fs::read_to_string(dir.join("start.html")).unwrap();
        assert!(html.contains("\"blocked\":2") && html.contains("--accent"));
        assert!(!html.contains("/*DATA*/null") && !html.contains("/*THEME*/"));
    }

    #[test]
    fn the_artwork_is_in_the_theme() {
        let css = theme();
        assert!(css.contains("--mascot:url(\"data:image/svg+xml"));
        assert!(css.contains("--scene:url(\"data:image/svg+xml"));
    }

    #[test]
    fn the_first_css_rule_is_the_colours() {
        // A stray "*/" inside a comment once swallowed the whole colour rule.
        let mut css = theme();
        while let Some(from) = css.find("/*") {
            let to = from + css[from..].find("*/").unwrap() + 2;
            css.replace_range(from..to, "");
        }
        assert!(css.trim_start().starts_with(":root {"), "{}", &css.trim_start()[..80]);
    }

    #[test]
    fn start_page_hides_its_address() {
        assert_eq!(bar_state("file:///start.html", false, false, 1, "Start", "x"), "url=&back=0&loading=0&tabs=1&title=&icon=");
        assert_eq!(bar_state("https://a.example/", true, true, 2, "A b", ""), "url=https%3A%2F%2Fa.example%2F&back=1&loading=1&tabs=2&title=A+b&icon=");
    }
}

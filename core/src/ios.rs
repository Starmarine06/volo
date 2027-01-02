//! The calls the iOS app makes into the core: one entry point, strings in and a string out.

use std::ffi::{CStr, CString, c_char};
use std::path::Path;

fn dispatch(name: &str, dir: &Path, a: &str, b: &str) -> String {
    let page = |result: std::io::Result<String>| result.unwrap_or_else(|_| "about:blank".into());
    match name {
        "start" => page(crate::write_start(dir)),
        "bar" => page(crate::write_bar(dir)),
        "tour" => page(crate::write_tour(dir)),
        "private" => page(crate::write_private(dir)),
        "tabs" => page(crate::write_tabs(dir, a)),
        "settings" => page(crate::write_settings(dir, a, b)),
        "errorPage" => crate::error_page(dir),
        "command" => crate::command(dir, a),
        "barState" => {
            let s: serde_json::Value = serde_json::from_str(a).unwrap_or_default();
            let text = |key: &str| s[key].as_str().unwrap_or("").to_owned();
            let flag = |key: &str| s[key].as_bool().unwrap_or(false);
            let tabs = s["tabs"].as_u64().unwrap_or(1).max(1) as u32;
            crate::bar_state(&text("url"), flag("back"), flag("loading"), tabs, &text("title"), &text("icon"))
        }
        "reader" => {
            let about: serde_json::Value = serde_json::from_str(a).unwrap_or_default();
            let text = |key: &str| about[key].as_str().unwrap_or("");
            let tab = about["tab"].as_u64().unwrap_or(0) as u32;
            let private = about["private"].as_bool().unwrap_or(false);
            crate::write_reader(dir, tab, Path::new(text("path")), text("name"), private).unwrap_or_default()
        }
        "blocking" => crate::settings(dir).1.to_string(),
        "compact" => crate::keeps_bar_small(dir).to_string(),
        "needsSetup" => crate::needs_setup(dir).to_string(),
        "visited" => {
            crate::visited(dir, a);
            String::new()
        }
        "saveTabs" => {
            crate::save_tabs(dir, a);
            String::new()
        }
        "savedTabs" => crate::saved_tabs(dir),
        _ => String::new(),
    }
}

/// # Safety
/// Every argument must be a NUL-terminated string. The result is released with `volo_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn volo_call(name: *const c_char, dir: *const c_char, a: *const c_char, b: *const c_char) -> *mut c_char {
    let text = |p: *const c_char| unsafe { CStr::from_ptr(p) }.to_str().unwrap_or("");
    let reply = dispatch(text(name), Path::new(text(dir)), text(a), text(b));
    CString::new(reply).unwrap_or_default().into_raw()
}

/// # Safety
/// `value` must come from `volo_call` and be released only once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn volo_free(value: *mut c_char) {
    if !value.is_null() {
        drop(unsafe { CString::from_raw(value) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_from_swift_gets_an_answer_back() {
        let call = |name: &str, a: &str| {
            let c = |s: &str| CString::new(s).unwrap();
            let (name, dir, a, b) = (c(name), c(""), c(a), c(""));
            unsafe {
                let out = volo_call(name.as_ptr(), dir.as_ptr(), a.as_ptr(), b.as_ptr());
                let text = CStr::from_ptr(out).to_str().unwrap().to_owned();
                volo_free(out);
                text
            }
        };
        assert_eq!(call("command", "https://volo.invalid/tabs"), "tabs");
        assert!(call("barState", r#"{"url":"https://a.example/","tabs":2}"#).contains("tabs=2"));
        assert_eq!(call("nonsense", ""), "");
    }
}

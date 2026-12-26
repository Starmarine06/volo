//! One running copy per profile. A second launch hands its address to the running copy and exits.
//! Also registers this program as a browser for the current user.
//!
//! The running copy waits on a named event on a background thread, so it costs nothing while idle.

use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;
use std::ptr::null_mut;
use std::time::{SystemTime, UNIX_EPOCH};

const EVENT_MODIFY_STATE: u32 = 0x0002;
const INFINITE: u32 = 0xFFFF_FFFF;
const WAIT_OBJECT_0: u32 = 0;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const REQUEST_PREFIX: &str = "open-";

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateEventW(attributes: *mut c_void, manual_reset: i32, initial: i32, name: *const u16) -> *mut c_void;
    fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> *mut c_void;
    fn SetEvent(event: *mut c_void) -> i32;
    fn WaitForSingleObject(handle: *mut c_void, millis: u32) -> u32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The event for one profile. A name shared by every profile would wake a copy that is running
/// another profile, so the name carries a hash of the profile folder.
fn event_name(profile: &Path) -> Vec<u16> {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in profile.to_string_lossy().to_lowercase().bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    wide(&format!("Local\\BrowserOpenRequest-{hash:016x}"))
}

/// Passes an address to the running copy and wakes it. Returns false when no copy is listening,
/// in which case the caller should say so and exit.
pub fn hand_over(profile: &Path, address: &str) -> bool {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let path = profile.join(format!("{REQUEST_PREFIX}{stamp}.txt"));
    // The request is written first, so the running copy finds it as soon as it wakes.
    if std::fs::write(&path, address).is_err() {
        return false;
    }
    let name = event_name(profile);
    let event = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, name.as_ptr()) };
    if event.is_null() {
        let _ = std::fs::remove_file(&path);
        return false;
    }
    unsafe {
        SetEvent(event);
        CloseHandle(event);
    }
    true
}

/// Starts the listener. `on_request` runs on a background thread each time a second copy hands over.
pub fn listen(profile: &Path, on_request: impl Fn() + Send + 'static) {
    let name = event_name(profile);
    let event = unsafe { CreateEventW(null_mut(), 0, 0, name.as_ptr()) };
    if event.is_null() {
        return;
    }
    let handle = event as usize;
    std::thread::spawn(move || {
        loop {
            let result = unsafe { WaitForSingleObject(handle as *mut c_void, INFINITE) };
            if result != WAIT_OBJECT_0 {
                break;
            }
            on_request();
        }
    });
}

/// Takes the addresses handed over so far, oldest first. Empty strings mean "just show the window".
pub fn take_requests(profile: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(profile) else { return Vec::new() };
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with(REQUEST_PREFIX) && n.ends_with(".txt"))
        })
        .collect();
    paths.sort();
    paths
        .into_iter()
        .filter_map(|path| {
            let text = std::fs::read_to_string(&path).ok();
            let _ = std::fs::remove_file(&path);
            text
        })
        .collect()
}

/// Adds this program to the current user's list of browsers. Windows does not let a program make
/// itself the default, so Settings is opened for the user to choose it.
pub fn register_default_browser() -> std::io::Result<()> {
    let exe = std::env::current_exe()?;
    let exe = exe.display().to_string();
    let command = format!("\"{exe}\" \"%1\"");
    let icon = format!("\"{exe}\",0");
    // Names are Volo's. The keys the old Browser build wrote are left in place.
    let client = "HKCU\\Software\\Clients\\StartMenuInternet\\Volo";
    let capabilities = format!("{client}\\Capabilities");
    let entries: Vec<(String, Option<&str>, String)> = vec![
        ("HKCU\\Software\\Classes\\VoloURL".into(), None, "Volo URL".into()),
        ("HKCU\\Software\\Classes\\VoloURL".into(), Some("URL Protocol"), String::new()),
        ("HKCU\\Software\\Classes\\VoloURL\\DefaultIcon".into(), None, icon.clone()),
        ("HKCU\\Software\\Classes\\VoloURL\\shell\\open\\command".into(), None, command.clone()),
        ("HKCU\\Software\\Classes\\VoloHTML".into(), None, "Volo HTML document".into()),
        ("HKCU\\Software\\Classes\\VoloHTML\\DefaultIcon".into(), None, icon.clone()),
        ("HKCU\\Software\\Classes\\VoloHTML\\shell\\open\\command".into(), None, command.clone()),
        (client.into(), None, "Volo".into()),
        (format!("{client}\\DefaultIcon"), None, icon),
        (format!("{client}\\shell\\open\\command"), None, exe),
        (capabilities.clone(), Some("ApplicationName"), "Volo".into()),
        (capabilities.clone(), Some("ApplicationDescription"), "Volo for the web".into()),
        (format!("{capabilities}\\URLAssociations"), Some("http"), "VoloURL".into()),
        (format!("{capabilities}\\URLAssociations"), Some("https"), "VoloURL".into()),
        (format!("{capabilities}\\FileAssociations"), Some(".htm"), "VoloHTML".into()),
        (format!("{capabilities}\\FileAssociations"), Some(".html"), "VoloHTML".into()),
        ("HKCU\\Software\\RegisteredApplications".into(), Some("Volo"), format!("{}", capabilities.trim_start_matches("HKCU\\"))),
    ];
    for (key, name, value) in &entries {
        let mut reg = Command::new("reg.exe");
        reg.arg("add").arg(key);
        match name {
            Some(name) => reg.arg("/v").arg(name),
            None => reg.arg("/ve"),
        };
        reg.arg("/d").arg(value).arg("/f").creation_flags(CREATE_NO_WINDOW);
        let status = reg.status()?;
        if !status.success() {
            return Err(std::io::Error::other(format!("reg add failed for {key}")));
        }
    }
    Command::new("explorer.exe").arg("ms-settings:defaultapps").spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_are_taken_once_in_order() {
        let dir = std::env::temp_dir().join(format!("browser-instance-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("open-2.txt"), "second").unwrap();
        std::fs::write(dir.join("open-1.txt"), "first").unwrap();
        std::fs::write(dir.join("unrelated.txt"), "ignored").unwrap();
        assert_eq!(take_requests(&dir), vec!["first".to_string(), "second".to_string()]);
        assert!(take_requests(&dir).is_empty());
        assert!(dir.join("unrelated.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

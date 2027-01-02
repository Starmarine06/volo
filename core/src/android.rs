//! The calls MainActivity makes into the core.

use std::path::PathBuf;

use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jstring};

fn text(env: &mut JNIEnv, value: &JString) -> String {
    env.get_string(value).map(String::from).unwrap_or_default()
}

fn reply(env: &mut JNIEnv, value: &str) -> jstring {
    env.new_string(value).map_or(std::ptr::null_mut(), |s| s.into_raw())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_startPage(mut env: JNIEnv, _: JClass, dir: JString) -> jstring {
    let dir = PathBuf::from(text(&mut env, &dir));
    let url = crate::write_start(&dir).unwrap_or_else(|_| "about:blank".into());
    reply(&mut env, &url)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_barPage(mut env: JNIEnv, _: JClass, dir: JString) -> jstring {
    let dir = PathBuf::from(text(&mut env, &dir));
    let url = crate::write_bar(&dir).unwrap_or_else(|_| "about:blank".into());
    reply(&mut env, &url)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_barState(mut env: JNIEnv, _: JClass, url: JString, back: jboolean, loading: jboolean, tabs: jint, title: JString, icon: JString) -> jstring {
    let url = text(&mut env, &url);
    let title = text(&mut env, &title);
    let icon = text(&mut env, &icon);
    reply(&mut env, &crate::bar_state(&url, back != 0, loading != 0, tabs.max(1) as u32, &title, &icon))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_command(mut env: JNIEnv, _: JClass, dir: JString, address: JString) -> jstring {
    let dir = PathBuf::from(text(&mut env, &dir));
    let address = text(&mut env, &address);
    reply(&mut env, &crate::command(&dir, &address))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_tabsPage(mut env: JNIEnv, _: JClass, dir: JString, tabs: JString) -> jstring {
    let dir = PathBuf::from(text(&mut env, &dir));
    let tabs = text(&mut env, &tabs);
    let url = crate::write_tabs(&dir, &tabs).unwrap_or_else(|_| "about:blank".into());
    reply(&mut env, &url)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_tourPage(mut env: JNIEnv, _: JClass, dir: JString) -> jstring {
    let dir = PathBuf::from(text(&mut env, &dir));
    let page = crate::write_tour(&dir).unwrap_or_else(|_| "about:blank".into());
    reply(&mut env, &page)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_settingsPage(mut env: JNIEnv, _: JClass, dir: JString, extensions: JString, url: JString) -> jstring {
    let dir = PathBuf::from(text(&mut env, &dir));
    let extensions = text(&mut env, &extensions);
    let url = text(&mut env, &url);
    let page = crate::write_settings(&dir, &extensions, &url).unwrap_or_else(|_| "about:blank".into());
    reply(&mut env, &page)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_blocking(mut env: JNIEnv, _: JClass, dir: JString) -> jboolean {
    let dir = PathBuf::from(text(&mut env, &dir));
    crate::settings(&dir).1.into()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_visited(mut env: JNIEnv, _: JClass, dir: JString, url: JString) {
    let dir = PathBuf::from(text(&mut env, &dir));
    let url = text(&mut env, &url);
    crate::visited(&dir, &url);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_trackerBlocked(mut env: JNIEnv, _: JClass, dir: JString) {
    let dir = PathBuf::from(text(&mut env, &dir));
    crate::tracker_blocked(&dir);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_saveTabs(mut env: JNIEnv, _: JClass, dir: JString, tabs: JString) {
    let dir = PathBuf::from(text(&mut env, &dir));
    let tabs = text(&mut env, &tabs);
    crate::save_tabs(&dir, &tabs);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_savedTabs(mut env: JNIEnv, _: JClass, dir: JString) -> jstring {
    let dir = PathBuf::from(text(&mut env, &dir));
    reply(&mut env, &crate::saved_tabs(&dir))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_storeRedirect(mut env: JNIEnv, _: JClass, address: JString) -> jstring {
    let address = text(&mut env, &address);
    reply(&mut env, &crate::store_redirect(&address).unwrap_or_default())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_needsSetup(mut env: JNIEnv, _: JClass, dir: JString) -> jboolean {
    crate::needs_setup(&PathBuf::from(text(&mut env, &dir))) as jboolean
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_usesTor(mut env: JNIEnv, _: JClass, dir: JString) -> jboolean {
    crate::uses_tor(&PathBuf::from(text(&mut env, &dir))) as jboolean
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_torStart(mut env: JNIEnv, _: JClass, dir: JString) -> jint {
    crate::tor::start(&PathBuf::from(text(&mut env, &dir))) as jint
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_torState(_: JNIEnv, _: JClass) -> jint {
    crate::tor::state() as jint
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_forAnotherApp(mut env: JNIEnv, _: JClass, address: JString) -> jboolean {
    crate::for_another_app(&text(&mut env, &address)) as jboolean
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_privatePage(mut env: JNIEnv, _: JClass, dir: JString) -> jstring {
    let dir = PathBuf::from(text(&mut env, &dir));
    let url = crate::write_private(&dir).unwrap_or_else(|_| "about:blank".into());
    reply(&mut env, &url)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_hidesLookups(mut env: JNIEnv, _: JClass, dir: JString) -> jboolean {
    let dir = PathBuf::from(text(&mut env, &dir));
    crate::hides_lookups(&dir).into()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_errorPage(mut env: JNIEnv, _: JClass, dir: JString) -> jstring {
    let dir = PathBuf::from(text(&mut env, &dir));
    reply(&mut env, &crate::error_page(&dir))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_keepsBarSmall(mut env: JNIEnv, _: JClass, dir: JString) -> jboolean {
    let dir = PathBuf::from(text(&mut env, &dir));
    crate::keeps_bar_small(&dir).into()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_starmarine06_volo_MainActivity_readerPage(mut env: JNIEnv, _: JClass, dir: JString, tab: jint, path: JString, name: JString, private: jboolean) -> jstring {
    let dir = PathBuf::from(text(&mut env, &dir));
    let path = PathBuf::from(text(&mut env, &path));
    let name = text(&mut env, &name);
    let url = crate::write_reader(&dir, tab as u32, &path, &name, private != 0).unwrap_or_default();
    reply(&mut env, &url)
}

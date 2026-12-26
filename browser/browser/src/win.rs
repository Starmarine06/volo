//! The few Windows calls we need: native menus, message boxes, file dialog and clipboard.

use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::{null, null_mut};

type Hwnd = isize;

#[repr(C)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct OpenFileName {
    size: u32,
    owner: Hwnd,
    instance: isize,
    filter: *const u16,
    custom_filter: *mut u16,
    max_custom_filter: u32,
    filter_index: u32,
    file: *mut u16,
    max_file: u32,
    file_title: *mut u16,
    max_file_title: u32,
    initial_dir: *const u16,
    title: *const u16,
    flags: u32,
    file_offset: u16,
    file_extension: u16,
    default_extension: *const u16,
    custom_data: isize,
    hook: *const c_void,
    template_name: *const u16,
    reserved: *mut c_void,
    reserved_2: u32,
    flags_ex: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn CreatePopupMenu() -> isize;
    fn AppendMenuW(menu: isize, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(menu: isize, flags: u32, x: i32, y: i32, reserved: i32, hwnd: Hwnd, rect: *const c_void) -> i32;
    fn DestroyMenu(menu: isize) -> i32;
    fn GetCursorPos(point: *mut Point) -> i32;
    fn SetForegroundWindow(hwnd: Hwnd) -> i32;
    fn MessageBoxW(hwnd: Hwnd, text: *const u16, caption: *const u16, flags: u32) -> i32;
    fn OpenClipboard(hwnd: Hwnd) -> i32;
    fn CloseClipboard() -> i32;
    fn EmptyClipboard() -> i32;
    fn GetClipboardData(format: u32) -> *mut c_void;
    fn SetClipboardData(format: u32, memory: *mut c_void) -> *mut c_void;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
    fn GlobalFree(memory: *mut c_void) -> *mut c_void;
    fn GlobalLock(memory: *mut c_void) -> *mut c_void;
    fn GlobalUnlock(memory: *mut c_void) -> i32;
    fn GlobalSize(memory: *mut c_void) -> usize;
}

#[repr(C)]
struct Blob {
    size: u32,
    data: *mut u8,
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHQueryUserNotificationState(state: *mut i32) -> i32;
}

/// True while a full-screen Direct3D application (a game, usually) is in front. Shell reports it
/// without any extra permission. Any error reads as "no".
pub fn game_in_front() -> bool {
    const QUNS_RUNNING_D3D_FULL_SCREEN: i32 = 3;
    let mut state = 0i32;
    // SAFETY: the function writes one i32 into the pointer it is given.
    let result = unsafe { SHQueryUserNotificationState(&mut state) };
    result == 0 && state == QUNS_RUNNING_D3D_FULL_SCREEN
}

#[link(name = "crypt32")]
unsafe extern "system" {
    fn CryptProtectData(input: *const Blob, description: *const u16, entropy: *const Blob,
        reserved: *const c_void, prompt: *const c_void, flags: u32, output: *mut Blob) -> i32;
    fn CryptUnprotectData(input: *const Blob, description: *mut *mut u16, entropy: *const Blob,
        reserved: *const c_void, prompt: *const c_void, flags: u32, output: *mut Blob) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LocalFree(memory: *mut c_void) -> *mut c_void;
}

#[link(name = "comdlg32")]
unsafe extern "system" {
    fn GetOpenFileNameW(info: *mut OpenFileName) -> i32;
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

pub enum MenuItem {
    Item { label: String, enabled: bool, checked: bool },
    Separator,
}

/// Shows a menu at the mouse pointer. Returns the index of the chosen item.
pub fn popup_menu(hwnd: Hwnd, items: &[MenuItem]) -> Option<usize> {
    const STRING: u32 = 0;
    const GRAYED: u32 = 1;
    const CHECKED: u32 = 8;
    const SEPARATOR: u32 = 0x800;
    const RETURN_COMMAND: u32 = 0x100;
    // SAFETY: the menu handle is used only here, and every string outlives its call.
    unsafe {
        let menu = CreatePopupMenu();
        for (index, item) in items.iter().enumerate() {
            match item {
                MenuItem::Item { label, enabled, checked } => {
                    let flags = STRING | if *enabled { 0 } else { GRAYED } | if *checked { CHECKED } else { 0 };
                    // "&" would become a keyboard underline.
                    AppendMenuW(menu, flags, index + 1, wide(&label.replace('&', "&&")).as_ptr());
                }
                MenuItem::Separator => {
                    AppendMenuW(menu, SEPARATOR, 0, null());
                }
            }
        }
        let mut point = Point { x: 0, y: 0 };
        GetCursorPos(&mut point);
        SetForegroundWindow(hwnd);
        let chosen = TrackPopupMenu(menu, RETURN_COMMAND, point.x, point.y, 0, hwnd, null());
        DestroyMenu(menu);
        (chosen > 0).then(|| chosen as usize - 1)
    }
}

pub fn alert(hwnd: Hwnd, title: &str, message: &str) {
    // SAFETY: both strings are zero terminated and live for the call.
    unsafe { MessageBoxW(hwnd, wide(message).as_ptr(), wide(title).as_ptr(), 0x40) };
}

/// OK/Cancel question. Cancel is the default button.
pub fn confirm(hwnd: Hwnd, title: &str, message: &str) -> bool {
    // SAFETY: as above.
    unsafe { MessageBoxW(hwnd, wide(message).as_ptr(), wide(title).as_ptr(), 0x1 | 0x20 | 0x100) == 1 }
}

/// The standard "Open" dialog. `extensions` are like "png"; empty means any file.
pub fn open_files(hwnd: Hwnd, multiple: bool, extensions: &[String]) -> Option<Vec<PathBuf>> {
    let mut filter = Vec::new();
    if !extensions.is_empty() {
        let patterns = extensions.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";");
        filter.extend(wide("Accepted files"));
        filter.extend(wide(&patterns));
    }
    filter.extend(wide("All files"));
    filter.extend(wide("*.*"));
    filter.push(0);
    let mut buffer = vec![0u16; 32 * 1024];
    let mut info: OpenFileName = unsafe { std::mem::zeroed() };
    info.size = size_of::<OpenFileName>() as u32;
    info.owner = hwnd;
    info.filter = filter.as_ptr();
    info.file = buffer.as_mut_ptr();
    info.max_file = buffer.len() as u32;
    // Explorer style, file must exist, keep the working directory.
    info.flags = 0x80000 | 0x1000 | 0x8 | if multiple { 0x200 } else { 0 };
    // SAFETY: every pointer in `info` refers to a live buffer of the stated size.
    if unsafe { GetOpenFileNameW(&mut info) } == 0 {
        return None;
    }
    // Several files come back as folder, name, name, ..., empty.
    let parts: Vec<String> =
        buffer.split(|&c| c == 0).take_while(|p| !p.is_empty()).map(String::from_utf16_lossy).collect();
    match parts.as_slice() {
        [] => None,
        [one] => Some(vec![PathBuf::from(one)]),
        [folder, names @ ..] => Some(names.iter().map(|n| PathBuf::from(folder).join(n)).collect()),
    }
}

/// Encrypts or decrypts with a key Windows ties to this user account.
pub fn protect(data: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    let input = Blob { size: data.len() as u32, data: data.as_ptr().cast_mut() };
    let mut output = Blob { size: 0, data: null_mut() };
    // SAFETY: `input` is only read. On success Windows fills `output`, which we free.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(&input, null(), null(), null(), null(), 1, &mut output)
        } else {
            CryptUnprotectData(&input, null_mut(), null(), null(), null(), 1, &mut output)
        };
        if ok == 0 {
            return None;
        }
        let result = std::slice::from_raw_parts(output.data, output.size as usize).to_vec();
        LocalFree(output.data.cast());
        Some(result)
    }
}

const UNICODE_TEXT: u32 = 13;

pub fn clipboard_text() -> Option<String> {
    // SAFETY: the clipboard stays open while we read the locked block, within its size.
    unsafe {
        if OpenClipboard(0) == 0 {
            return None;
        }
        let memory = GetClipboardData(UNICODE_TEXT);
        let mut text = None;
        if !memory.is_null() {
            let data = GlobalLock(memory) as *const u16;
            if !data.is_null() {
                let all = std::slice::from_raw_parts(data, GlobalSize(memory) / 2);
                let end = all.iter().position(|&c| c == 0).unwrap_or(all.len());
                text = Some(String::from_utf16_lossy(&all[..end]));
                GlobalUnlock(memory);
            }
        }
        CloseClipboard();
        text
    }
}

/// Puts an image on the clipboard as a bitmap. `rgba` is top-down, 4 bytes a pixel.
pub fn set_clipboard_image(hwnd: Hwnd, width: u32, height: u32, rgba: &[u8]) -> bool {
    const CF_DIB: u32 = 8;
    const HEADER: usize = 40;
    let pixels = width as usize * height as usize * 4;
    if rgba.len() != pixels || width == 0 || height == 0 {
        return false;
    }
    // A top-down 32-bit DIB: a negative height says the rows run from the top. Pixels are BGRA.
    let mut data = vec![0u8; HEADER + pixels];
    data[0..4].copy_from_slice(&(HEADER as u32).to_le_bytes());
    data[4..8].copy_from_slice(&(width as i32).to_le_bytes());
    data[8..12].copy_from_slice(&(-(height as i32)).to_le_bytes());
    data[12..14].copy_from_slice(&1u16.to_le_bytes());
    data[14..16].copy_from_slice(&32u16.to_le_bytes());
    for (out, px) in data[HEADER..].chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
        out.copy_from_slice(&[px[2], px[1], px[0], px[3]]);
    }
    // SAFETY: the block is sized for `data`; the clipboard owns it once SetClipboardData succeeds.
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return false;
        }
        EmptyClipboard();
        let memory = GlobalAlloc(0x2, data.len());
        let mut ok = false;
        if !memory.is_null() {
            let target = GlobalLock(memory) as *mut u8;
            if target.is_null() {
                GlobalFree(memory);
            } else {
                std::ptr::copy_nonoverlapping(data.as_ptr(), target, data.len());
                GlobalUnlock(memory);
                ok = !SetClipboardData(CF_DIB, memory).is_null();
                if !ok {
                    GlobalFree(memory);
                }
            }
        }
        CloseClipboard();
        ok
    }
}

#[repr(C)]
#[derive(Default)]
struct SystemTime {
    year: u16,
    month: u16,
    day_of_week: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    milliseconds: u16,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetLocalTime(time: *mut SystemTime);
}

/// Local date and time as (year, month, day, hour, minute, second).
pub fn local_time() -> (u16, u16, u16, u16, u16, u16) {
    let mut time = SystemTime::default();
    // SAFETY: GetLocalTime writes one SYSTEMTIME into the pointer it is given.
    unsafe { GetLocalTime(&mut time) };
    (time.year, time.month, time.day, time.hour, time.minute, time.second)
}

pub fn set_clipboard_text(hwnd: Hwnd, text: &str) {
    let data = wide(text);
    // SAFETY: the block is sized for `data`; the clipboard owns it once SetClipboardData succeeds.
    unsafe {
        if OpenClipboard(hwnd) == 0 {
            return;
        }
        EmptyClipboard();
        let memory = GlobalAlloc(0x2, data.len() * 2);
        if !memory.is_null() {
            let target = GlobalLock(memory) as *mut u16;
            if target == null_mut() {
                GlobalFree(memory);
            } else {
                std::ptr::copy_nonoverlapping(data.as_ptr(), target, data.len());
                GlobalUnlock(memory);
                if SetClipboardData(UNICODE_TEXT, memory).is_null() {
                    GlobalFree(memory);
                }
            }
        }
        CloseClipboard();
    }
}

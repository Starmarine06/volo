//! Downloads. curl does the transfer: it resumes, follows redirects and reports the response
//! headers. The engine's cookies for the address go to it in a jar file, so files behind a
//! sign-in download. A file is written as "<name>.part", marked as from the internet, then
//! renamed. curl runs in a job object, so it ends with the browser.
//!
//! Limits: cookies a server sets during a download are not kept. A server that ignores range
//! requests starts a paused download again from the beginning.

use std::ffi::c_void;
use std::io::{BufRead, BufReader};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use url::Url;

const NO_CONSOLE_WINDOW: u32 = 0x0800_0000;
/// Entries kept in the list. Older finished ones are dropped first.
const LIMIT: usize = 200;
const RUN: u8 = 0;
const PAUSE: u8 = 1;
const CANCEL: u8 = 2;

/// Links ending in these are saved instead of opened.
const FILE_ENDINGS: [&str; 24] = [
    "zip", "exe", "msi", "msix", "7z", "rar", "iso", "img", "dmg", "gz", "xz", "tar", "bz2", "pdf", "docx", "xlsx",
    "pptx", "apk", "deb", "rpm", "jar", "torrent", "epub", "csv",
];
/// Executables and installers. A page may not start one of these without a click.
pub const RUNNABLE_ENDINGS: [&str; 7] = ["exe", "msi", "msix", "apk", "deb", "rpm", "jar"];
/// Links ending in these are pages. Their headers are not checked.
const PAGE_ENDINGS: [&str; 4] = ["html", "htm", "xhtml", "shtml"];
/// Words in a path or query that suggest a file. Only links with one of these get a header check,
/// so ordinary navigation does not pay for an extra request.
const FILE_WORDS: [&str; 26] = [
    "attachment", "archive", "asset", "assets", "bin", "blob", "dl", "download", "downloads", "export", "file",
    "files", "fetch", "get", "install", "installer", "media", "package", "pkg", "release", "releases", "save",
    "setup", "stream", "zip", "raw",
];

// ---- Names ----

/// A safe local name for a URL's last path part.
pub fn file_name(url: &Url) -> String {
    let last = url.path_segments().and_then(|mut s| s.rfind(|p| !p.is_empty())).unwrap_or_default();
    safe_name(&percent_decode(last))
}

/// Characters that hide or reorder text: zero-width marks, bidi overrides and isolates, BOM.
/// Keeps "invoice<RLO>fdp.exe" from showing as "invoiceexe.pdf".
fn is_hidden_char(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

/// Makes any text one safe file name: no folders, control or hidden characters, no reserved
/// Windows names, at most 150 characters.
pub fn safe_name(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .map(|c| if c.is_control() || is_hidden_char(c) || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .collect();
    let clean = clean.trim_matches([' ', '.']);
    let stem = clean.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let reserved = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")));
    let mut name = if clean.is_empty() { "download".to_owned() } else { clean.to_owned() };
    if reserved {
        name.insert(0, '_');
    }
    if name.chars().count() > 150 {
        // Keep the end, where the extension is.
        name = name.chars().skip(name.chars().count() - 150).collect();
    }
    name
}

/// Decodes %XX escapes. A plus sign stays a plus sign, as it is in a path.
fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = (bytes[i] == b'%' && i + 2 < bytes.len())
            .then(|| std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()))
            .flatten();
        match escaped {
            Some(byte) => {
                out.push(byte);
                i += 3;
            }
            None => {
                out.push(bytes[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The file name a Content-Disposition header gives. The UTF-8 form (`filename*`) wins over the
/// plain one, and folders in the name are dropped.
pub fn disposition_name(value: &str) -> Option<String> {
    let mut plain = None;
    let mut extended = None;
    for param in split_params(value).into_iter().skip(1) {
        let Some((key, val)) = param.split_once('=') else { continue };
        let val = val.trim();
        match key.trim().to_ascii_lowercase().as_str() {
            "filename*" => extended = decode_extended(val),
            "filename" => plain = Some(unquote(val)),
            _ => {}
        }
    }
    let raw = extended.or(plain)?;
    let base = raw.rsplit(['/', '\\']).next().unwrap_or_default();
    (!base.trim().is_empty()).then(|| safe_name(base))
}

/// The disposition type ("attachment", "inline") in lower case.
pub fn disposition_type(value: &str) -> String {
    split_params(value).first().map(|t| t.to_ascii_lowercase()).unwrap_or_default()
}

/// Splits on semicolons that are not inside quotes.
fn split_params(value: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    for (i, c) in value.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => {
                parts.push(&value[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&value[start..]);
    parts.into_iter().map(str::trim).collect()
}

fn unquote(value: &str) -> String {
    let v = value.trim();
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        v[1..v.len() - 1].replace("\\\"", "\"").replace("\\\\", "\\")
    } else {
        v.to_owned()
    }
}

/// `UTF-8''%E2%82%AC%20rates.pdf`: charset, language, then percent-encoded text.
fn decode_extended(value: &str) -> Option<String> {
    let mut parts = value.splitn(3, '\'');
    let _charset = parts.next()?;
    let _language = parts.next()?;
    Some(percent_decode(parts.next()?))
}

/// Adds " (1)", " (2)" ... rather than overwrite a file.
pub fn unused_path(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    if !path.exists() {
        return path;
    }
    let (stem, ending) = name.rsplit_once('.').map_or((name, String::new()), |(s, e)| (s, format!(".{e}")));
    (1..).map(|n| dir.join(format!("{stem} ({n}){ending}"))).find(|p| !p.exists()).unwrap_or(path)
}

pub fn is_file_link(url: &Url) -> bool {
    matches!(url.scheme(), "http" | "https")
        && url.path().rsplit_once('.').is_some_and(|(_, e)| FILE_ENDINGS.contains(&e.to_ascii_lowercase().as_str()))
}

pub fn is_runnable(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, e)| RUNNABLE_ENDINGS.contains(&e.to_ascii_lowercase().as_str()))
}

/// True for a link whose address suggests a file that its headers might confirm.
pub fn may_be_file(url: &Url) -> bool {
    if !matches!(url.scheme(), "http" | "https") {
        return false;
    }
    let last = url.path_segments().and_then(|mut s| s.next_back()).unwrap_or_default();
    if last.is_empty() {
        return false;
    }
    if let Some((_, ext)) = last.rsplit_once('.')
        && PAGE_ENDINGS.contains(&ext.to_ascii_lowercase().as_str())
    {
        return false;
    }
    let words = format!("{} {}", url.path(), url.query().unwrap_or_default());
    words.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| FILE_WORDS.contains(&w.to_ascii_lowercase().as_str()))
}

// ---- Response headers ----

/// The parts of a response that decide what to do with it.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Head {
    pub status: u16,
    pub content_type: Option<String>,
    pub disposition: Option<String>,
    /// The full size of the file, when the server says.
    pub length: Option<u64>,
    /// The address the response came from, after redirects.
    pub effective: Option<String>,
}

#[derive(Default)]
struct Block {
    head: Head,
    length: Option<u64>,
    range_total: Option<u64>,
}

/// Reads curl's output: a header block per response (redirects give several), then the final
/// address that the command writes last.
#[derive(Default)]
pub struct HeadParser {
    block: Option<Block>,
    last: Head,
}

impl HeadParser {
    /// Feeds one line. Returns the head when a response's headers end, or when the address arrives.
    pub fn feed(&mut self, line: &str) -> Option<Head> {
        let line = line.trim_end();
        if let Some(url) = line.strip_prefix("EFFECTIVE:") {
            self.last.effective = Some(url.to_owned());
            return Some(self.last.clone());
        }
        if line.starts_with("HTTP/") {
            let status = line.split_whitespace().nth(1).and_then(|s| s.parse().ok()).unwrap_or(0);
            self.block = Some(Block { head: Head { status, ..Head::default() }, ..Block::default() });
            return None;
        }
        if line.is_empty() {
            let mut block = self.block.take()?;
            block.head.length = block.range_total.or(block.length);
            self.last = block.head;
            return Some(self.last.clone());
        }
        let block = self.block.as_mut()?;
        if let Some((name, value)) = line.split_once(':') {
            let value = value.trim();
            match name.trim().to_ascii_lowercase().as_str() {
                "content-type" => block.head.content_type = Some(value.to_owned()),
                "content-disposition" => block.head.disposition = Some(value.to_owned()),
                "content-length" => block.length = value.parse().ok(),
                "content-range" => block.range_total = value.rsplit_once('/').and_then(|(_, total)| total.parse().ok()),
                _ => {}
            }
        }
        None
    }
}

/// Parses a whole block of curl output and returns its last response.
pub fn parse_head(text: &str) -> Head {
    let mut parser = HeadParser::default();
    let mut last = Head::default();
    for line in text.lines() {
        if let Some(head) = parser.feed(line) {
            last = head;
        }
    }
    last
}

/// True when the browser can show this type itself. Unknown types are shown, not saved.
pub fn is_page(content_type: Option<&str>) -> bool {
    let Some(content_type) = content_type else { return true };
    let mime = content_type.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    if mime == "text/csv" {
        return false;
    }
    mime.starts_with("text/")
        || mime.starts_with("image/")
        || mime.starts_with("audio/")
        || mime.starts_with("video/")
        || matches!(
            mime.as_str(),
            "application/xhtml+xml"
                | "application/xml"
                | "application/json"
                | "application/javascript"
                | "application/ecmascript"
                | "application/rss+xml"
                | "application/atom+xml"
        )
}

/// A successful response the browser should save rather than show.
pub fn is_file(head: &Head) -> bool {
    if !(200..300).contains(&head.status) {
        return false;
    }
    if head.disposition.as_deref().is_some_and(|d| disposition_type(d) == "attachment") {
        return true;
    }
    !is_page(head.content_type.as_deref())
}

// ---- Cookies and temporary files ----

/// A cookie the engine holds for an address.
pub struct Jar {
    pub name: String,
    pub value: String,
    pub domain: Option<String>,
    pub path: Option<String>,
    pub secure: bool,
}

/// The cookies in curl's jar format. A cookie with a domain also covers its subdomains.
pub fn jar_text(url: &Url, cookies: &[Jar]) -> String {
    let host = url.host_str().unwrap_or_default();
    let mut text = String::from("# Netscape HTTP Cookie File\n");
    let clean = |s: &str| !s.contains(['\t', '\n', '\r']);
    for cookie in cookies {
        if cookie.name.is_empty() || !clean(&cookie.name) || !clean(&cookie.value) {
            continue;
        }
        let (domain, subdomains) = match cookie.domain.as_deref().map(|d| d.trim_start_matches('.')) {
            Some(domain) if !domain.is_empty() => (domain, true),
            _ => (host, false),
        };
        text.push_str(&format!(
            "{domain}\t{}\t{}\t{}\t0\t{}\t{}\n",
            if subdomains { "TRUE" } else { "FALSE" },
            cookie.path.as_deref().unwrap_or("/"),
            if cookie.secure { "TRUE" } else { "FALSE" },
            cookie.name,
            cookie.value
        ));
    }
    text
}

/// Writes a cookie jar to a temporary file. The caller deletes it after curl has run.
fn write_jar(text: &str) -> Option<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir()
        .join(format!("browser-cookies-{}-{}.txt", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&path, text).ok()?;
    Some(path)
}

fn curl() -> PathBuf {
    Path::new(&std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("System32\\curl.exe")
}

/// An https link may not be sent over plain http, even by a redirect.
fn proto(url: &Url) -> &'static str {
    if url.scheme() == "https" { "=https" } else { "=http,https" }
}

fn add_common(command: &mut Command, referrer: Option<&str>, jar: Option<&Path>) {
    if let Some(referrer) = referrer {
        command.args(["--referer", referrer]);
    }
    if let Some(jar) = jar {
        command.arg("--cookie").arg(jar);
    }
}

// ---- Probe: what a link really is ----

pub struct Probe {
    /// True when the response should be saved, not shown.
    pub file: bool,
    /// The address after redirects.
    pub url: String,
    pub name: String,
}

/// Asks the server what a link is, without downloading it. A HEAD request first; a one-byte
/// range request when the server does not answer HEAD properly.
pub fn probe(url: &Url, referrer: Option<&str>, agent: &str, jar: &str) -> Probe {
    let jar_path = (!jar.is_empty()).then(|| write_jar(jar)).flatten();
    let mut head = capture(url, referrer, agent, jar_path.as_deref(), true);
    let unsure = head.status == 0
        || matches!(head.status, 405 | 501)
        || ((200..300).contains(&head.status) && head.content_type.is_none() && head.disposition.is_none());
    if unsure {
        head = capture(url, referrer, agent, jar_path.as_deref(), false);
    }
    if let Some(path) = &jar_path {
        let _ = std::fs::remove_file(path);
    }
    let effective = head.effective.as_deref().and_then(|u| Url::parse(u).ok()).unwrap_or_else(|| url.clone());
    let name = head.disposition.as_deref().and_then(disposition_name).unwrap_or_else(|| file_name(&effective));
    Probe { file: is_file(&head), url: effective.to_string(), name }
}

fn capture(url: &Url, referrer: Option<&str>, agent: &str, jar: Option<&Path>, head_only: bool) -> Head {
    let mut command = Command::new(curl());
    command
        .args(["--location", "--silent", "--globoff", "--proto", proto(url), "--max-time", "8", "--user-agent"])
        .arg(agent)
        .args(["--dump-header", "-", "--output", "NUL", "--write-out", "\nEFFECTIVE:%{url_effective}\n"]);
    if head_only {
        command.arg("--head");
    } else {
        command.args(["--range", "0-0"]);
    }
    add_common(&mut command, referrer, jar);
    command.arg("--").arg(url.as_str()).stdin(Stdio::null()).stderr(Stdio::null()).creation_flags(NO_CONSOLE_WINDOW);
    match command.output() {
        Ok(output) => parse_head(&String::from_utf8_lossy(&output.stdout)),
        Err(_) => Head::default(),
    }
}

// ---- Transfers ----

/// What the manager sends back to the browser when a worker stops.
pub enum Outcome {
    Done { path: PathBuf, name: String },
    Failed(String),
    /// Paused or cancelled on purpose.
    Stopped,
}

pub struct Ended {
    pub id: u64,
    pub outcome: Outcome,
}

struct Job {
    id: u64,
    url: Url,
    referrer: Option<String>,
    agent: String,
    jar: String,
    part: PathBuf,
    dir: PathBuf,
    name: String,
    resume: bool,
    control: Arc<AtomicU8>,
    head: Arc<Mutex<Head>>,
}

enum Transfer {
    Stopped,
    Exited(Option<i32>),
    Failed(String),
}

fn run(job: &Job) -> Outcome {
    let mut resume = job.resume;
    loop {
        match transfer(job, resume) {
            Transfer::Stopped => {
                if job.control.load(Ordering::SeqCst) == CANCEL {
                    let _ = std::fs::remove_file(&job.part);
                }
                return Outcome::Stopped;
            }
            Transfer::Exited(Some(0)) => return finish(job),
            // The server refused the range, or the file changed: start again from the beginning.
            Transfer::Exited(code) if resume && matches!(code, Some(22 | 33)) => {
                let _ = std::fs::remove_file(&job.part);
                resume = false;
            }
            Transfer::Exited(code) => return Outcome::Failed(curl_error(code)),
            Transfer::Failed(error) => return Outcome::Failed(error),
        }
    }
}

fn transfer(job: &Job, resume: bool) -> Transfer {
    let jar = (!job.jar.is_empty()).then(|| write_jar(&job.jar)).flatten();
    let mut command = Command::new(curl());
    command
        .args(["--location", "--fail", "--silent", "--show-error", "--globoff", "--proto", proto(&job.url)])
        .args(["--proto-redir", proto(&job.url), "--user-agent"])
        .arg(&job.agent)
        .arg("--output")
        .arg(&job.part)
        .args(["--dump-header", "-", "--write-out", "\nEFFECTIVE:%{url_effective}\n"]);
    if resume {
        command.args(["-C", "-"]);
    }
    add_common(&mut command, job.referrer.as_deref(), jar.as_deref());
    command
        .arg("--")
        .arg(job.url.as_str())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(NO_CONSOLE_WINDOW);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            if let Some(path) = &jar {
                let _ = std::fs::remove_file(path);
            }
            return Transfer::Failed(format!("Could not start curl: {error}"));
        }
    };
    assign_to_job(&child);
    let reader = child.stdout.take().map(|out| {
        let head = job.head.clone();
        std::thread::spawn(move || read_head(out, head))
    });
    let mut stopped = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
        if job.control.load(Ordering::SeqCst) != RUN {
            let _ = child.kill();
            let _ = child.wait();
            stopped = true;
            break None;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if let Some(reader) = reader {
        let _ = reader.join();
    }
    if let Some(path) = &jar {
        let _ = std::fs::remove_file(path);
    }
    if stopped {
        return Transfer::Stopped;
    }
    match status {
        Some(status) => Transfer::Exited(status.code()),
        None => Transfer::Failed("Could not run curl".into()),
    }
}

/// Keeps the newest response head in shared state while curl is still writing the file.
fn read_head(out: ChildStdout, head: Arc<Mutex<Head>>) {
    let mut parser = HeadParser::default();
    for line in BufReader::new(out).lines().map_while(Result::ok) {
        if let Some(found) = parser.feed(&line)
            && let Ok(mut slot) = head.lock()
        {
            *slot = found;
        }
    }
}

/// Marks the partial file, then moves it to a free name. Failing to mark it fails the download,
/// so no file ever reaches the user without the mark.
fn finish(job: &Job) -> Outcome {
    let head = job.head.lock().map(|h| h.clone()).unwrap_or_default();
    let name = head.disposition.as_deref().and_then(disposition_name).unwrap_or_else(|| job.name.clone());
    if mark_of_the_web(&job.part, &job.url).is_err() {
        let _ = std::fs::remove_file(&job.part);
        return Outcome::Failed("Could not mark the file as from the internet".into());
    }
    let target = unused_path(&job.dir, &name);
    if std::fs::rename(&job.part, &target).is_err() {
        return Outcome::Failed("Could not save the file".into());
    }
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(name);
    Outcome::Done { path: target, name }
}

/// The "came from the internet" mark, so Windows warns before the file runs.
fn mark_of_the_web(path: &Path, url: &Url) -> std::io::Result<()> {
    let mut mark = path.as_os_str().to_owned();
    mark.push(":Zone.Identifier");
    std::fs::write(mark, format!("[ZoneTransfer]\r\nZoneId=3\r\nHostUrl={url}\r\n"))
}

fn curl_error(code: Option<i32>) -> String {
    match code {
        Some(6) => "Could not find the server".into(),
        Some(7) => "Could not connect to the server".into(),
        Some(28) => "The server stopped responding".into(),
        Some(35 | 60) => "The secure connection failed".into(),
        Some(22) => "The server refused the file".into(),
        Some(23) => "Could not write the file to disk".into(),
        Some(18 | 56) => "The connection was cut off".into(),
        Some(code) => format!("Download failed (curl error {code})"),
        None => "Download failed".into(),
    }
}

// ---- Job object: curl ends with the browser ----

#[repr(C)]
struct BasicLimit {
    per_process_user_time: i64,
    per_job_user_time: i64,
    limit_flags: u32,
    min_working_set: usize,
    max_working_set: usize,
    active_process_limit: u32,
    affinity: usize,
    priority_class: u32,
    scheduling_class: u32,
}

#[repr(C)]
struct IoCounters {
    counts: [u64; 6],
}

#[repr(C)]
struct ExtendedLimit {
    basic: BasicLimit,
    io: IoCounters,
    process_memory: usize,
    job_memory: usize,
    peak_process_memory: usize,
    peak_job_memory: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreateJobObjectW(attributes: *const c_void, name: *const u16) -> *mut c_void;
    fn SetInformationJobObject(job: *mut c_void, class: i32, info: *const c_void, length: u32) -> i32;
    fn AssignProcessToJobObject(job: *mut c_void, process: *mut c_void) -> i32;
}

const JOB_OBJECT_EXTENDED_LIMIT_INFORMATION: i32 = 9;
const JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE: u32 = 0x0000_2000;

/// One job for the whole browser. Its handle lives as long as the process does.
fn job() -> *mut c_void {
    static JOB: OnceLock<usize> = OnceLock::new();
    *JOB.get_or_init(|| {
        // SAFETY: plain Win32 calls with valid, correctly sized structures. A null handle means
        // no job, and downloads still work, just without the kill-on-close guard.
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if !job.is_null() {
                let mut info: ExtendedLimit = std::mem::zeroed();
                info.basic.limit_flags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(
                    job,
                    JOB_OBJECT_EXTENDED_LIMIT_INFORMATION,
                    (&info as *const ExtendedLimit).cast(),
                    std::mem::size_of::<ExtendedLimit>() as u32,
                );
            }
            job as usize
        }
    }) as *mut c_void
}

fn assign_to_job(child: &std::process::Child) {
    let job = job();
    if !job.is_null() {
        // SAFETY: both handles are valid. A failure only means curl is not tied to the browser.
        unsafe {
            AssignProcessToJobObject(job, child.as_raw_handle().cast());
        }
    }
}

// ---- The list ----

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Downloading,
    Paused,
    Done,
    Failed,
    Cancelled,
}

impl State {
    pub fn as_str(self) -> &'static str {
        match self {
            State::Downloading => "downloading",
            State::Paused => "paused",
            State::Done => "done",
            State::Failed => "failed",
            State::Cancelled => "cancelled",
        }
    }
}

/// One entry, as saved between runs. `path` is the partial file until the download is done.
#[derive(Clone, Serialize, Deserialize)]
pub struct Record {
    pub id: u64,
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub referrer: Option<String>,
    pub path: PathBuf,
    pub state: State,
    pub received: u64,
    pub total: Option<u64>,
    pub started: u64,
    #[serde(default)]
    pub error: String,
}

/// A line for the user. `ok` is false for a failure.
pub struct Notice {
    pub ok: bool,
    pub text: String,
}

struct Item {
    rec: Record,
    agent: String,
    jar: String,
    /// Set while a worker runs. The worker reads it to know whether to keep going.
    control: Option<Arc<AtomicU8>>,
    head: Arc<Mutex<Head>>,
    /// A resume was asked while the old worker was still stopping.
    restart: bool,
    speed: f64,
    sample: (u64, Instant),
}

impl Item {
    fn new(rec: Record) -> Self {
        let sample = (rec.received, Instant::now());
        Self {
            rec,
            agent: String::new(),
            jar: String::new(),
            control: None,
            head: Arc::new(Mutex::new(Head::default())),
            restart: false,
            speed: 0.0,
            sample,
        }
    }
}

/// The downloads list, with a worker thread for each transfer that is running.
pub struct Manager {
    items: Vec<Item>,
    next_id: u64,
    tx: Sender<Ended>,
    rx: Receiver<Ended>,
    wake: Arc<dyn Fn() + Send + Sync>,
    dirty: bool,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Manager {
    /// `records` are the saved entries. Anything that was running when the browser stopped is paused.
    pub fn new(records: Vec<Record>, wake: Arc<dyn Fn() + Send + Sync>) -> Self {
        let (tx, rx) = mpsc::channel();
        let items: Vec<Item> = records
            .into_iter()
            .map(|mut rec| {
                if rec.state == State::Downloading {
                    rec.state = State::Paused;
                }
                Item::new(rec)
            })
            .collect();
        let next_id = items.iter().map(|i| i.rec.id).max().unwrap_or(0) + 1;
        Self { items, next_id, tx, rx, wake, dirty: false }
    }

    /// Starts a download into `dir` under `name`, or a similar free name.
    pub fn start(&mut self, url: Url, referrer: Option<String>, name: String, dir: &Path, agent: String, jar: String) -> u64 {
        let _ = std::fs::create_dir_all(dir);
        let part = unused_path(dir, &format!("{name}.part"));
        let _ = std::fs::File::create(&part);
        let id = self.next_id;
        self.next_id += 1;
        let rec = Record {
            id,
            name,
            url: url.to_string(),
            referrer,
            path: part,
            state: State::Downloading,
            received: 0,
            total: None,
            started: now(),
            error: String::new(),
        };
        let mut item = Item::new(rec);
        item.agent = agent;
        item.jar = jar;
        self.items.push(item);
        self.trim();
        self.spawn_id(id);
        self.dirty = true;
        id
    }

    /// Resumes a paused or failed download, or starts a cancelled one again.
    pub fn resume(&mut self, id: u64, agent: String, jar: String) -> bool {
        let Some(index) = self.index_of(id) else { return false };
        let item = &mut self.items[index];
        if !matches!(item.rec.state, State::Paused | State::Failed | State::Cancelled) {
            return false;
        }
        item.agent = agent;
        item.jar = jar;
        item.rec.error.clear();
        if let Some(control) = &item.control {
            // The old worker has not finished stopping. Let it carry on, or start it again when it ends.
            item.restart = true;
            item.rec.state = State::Downloading;
            control.store(RUN, Ordering::SeqCst);
        } else {
            if !item.rec.path.exists()
                && let Some(dir) = item.rec.path.parent().map(Path::to_path_buf)
            {
                item.rec.path = unused_path(&dir, &format!("{}.part", item.rec.name));
            }
            self.spawn(index);
        }
        self.dirty = true;
        true
    }

    pub fn pause(&mut self, id: u64) -> bool {
        let Some(index) = self.index_of(id) else { return false };
        let item = &mut self.items[index];
        let Some(control) = &item.control else { return false };
        if item.rec.state != State::Downloading {
            return false;
        }
        control.store(PAUSE, Ordering::SeqCst);
        item.rec.state = State::Paused;
        item.speed = 0.0;
        self.dirty = true;
        true
    }

    pub fn cancel(&mut self, id: u64) -> bool {
        let Some(index) = self.index_of(id) else { return false };
        let item = &mut self.items[index];
        if matches!(item.rec.state, State::Done | State::Cancelled) {
            return false;
        }
        match &item.control {
            // The worker deletes the partial file as it stops.
            Some(control) => control.store(CANCEL, Ordering::SeqCst),
            None => {
                let _ = std::fs::remove_file(&item.rec.path);
            }
        }
        item.rec.state = State::Cancelled;
        item.rec.received = 0;
        item.speed = 0.0;
        item.restart = false;
        self.dirty = true;
        true
    }

    /// Takes an entry off the list. A file already saved stays where it is.
    pub fn remove(&mut self, id: u64) -> bool {
        let Some(index) = self.index_of(id) else { return false };
        if self.items[index].control.is_some() {
            self.cancel(id);
        }
        self.items.remove(index);
        self.dirty = true;
        true
    }

    pub fn clear_finished(&mut self) {
        self.items.retain(|i| i.control.is_some() || matches!(i.rec.state, State::Downloading | State::Paused));
        self.dirty = true;
    }

    /// Moves what the workers reported into the list, and updates progress and speed.
    pub fn poll(&mut self) -> Vec<Notice> {
        let mut notices = Vec::new();
        while let Ok(ended) = self.rx.try_recv() {
            notices.extend(self.apply(ended));
        }
        let at = Instant::now();
        for item in &mut self.items {
            if item.rec.state != State::Downloading {
                continue;
            }
            if let Ok(meta) = std::fs::metadata(&item.rec.path) {
                item.rec.received = meta.len();
            }
            if let Ok(head) = item.head.lock() {
                if (200..300).contains(&head.status) && head.length.is_some() {
                    item.rec.total = head.length;
                }
                if let Some(name) = head.disposition.as_deref().and_then(disposition_name) {
                    item.rec.name = name;
                }
            }
            let (last, since) = item.sample;
            let elapsed = at.duration_since(since).as_secs_f64();
            if elapsed >= 0.5 {
                let instant = item.rec.received.saturating_sub(last) as f64 / elapsed;
                item.speed = if item.speed == 0.0 { instant } else { item.speed * 0.6 + instant * 0.4 };
                item.sample = (item.rec.received, at);
            }
        }
        notices
    }

    fn apply(&mut self, ended: Ended) -> Option<Notice> {
        let index = self.index_of(ended.id)?;
        let mut restart = false;
        let notice = {
            let item = &mut self.items[index];
            item.control = None;
            item.speed = 0.0;
            match ended.outcome {
                Outcome::Done { path, name } => {
                    let size = std::fs::metadata(&path).map_or(0, |m| m.len());
                    item.rec.state = State::Done;
                    item.rec.path = path;
                    item.rec.name = name.clone();
                    item.rec.received = size;
                    item.rec.total = Some(size);
                    item.rec.error.clear();
                    item.restart = false;
                    Some(Notice { ok: true, text: format!("Downloaded {name}") })
                }
                Outcome::Failed(error) => {
                    item.rec.state = State::Failed;
                    item.rec.error = error;
                    item.restart = false;
                    Some(Notice { ok: false, text: format!("Download failed: {}", item.rec.name) })
                }
                Outcome::Stopped => {
                    restart = std::mem::take(&mut item.restart) && item.rec.state == State::Downloading;
                    None
                }
            }
        };
        if restart {
            self.spawn(index);
        }
        self.dirty = true;
        notice
    }

    /// Pauses everything and waits briefly for the workers to stop, so the list is saved as paused.
    pub fn shutdown(&mut self) {
        for item in &mut self.items {
            if let Some(control) = &item.control {
                control.store(PAUSE, Ordering::SeqCst);
            }
            if item.rec.state == State::Downloading {
                item.rec.state = State::Paused;
            }
            item.speed = 0.0;
            item.restart = false;
        }
        self.dirty = true;
        let deadline = Instant::now() + Duration::from_secs(3);
        while self.items.iter().any(|i| i.control.is_some()) {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                break;
            }
            match self.rx.recv_timeout(left.min(Duration::from_millis(100))) {
                Ok(ended) => {
                    let _ = self.apply(ended);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
    }

    fn spawn_id(&mut self, id: u64) {
        if let Some(index) = self.index_of(id) {
            self.spawn(index);
        }
    }

    fn spawn(&mut self, index: usize) {
        let tx = self.tx.clone();
        let wake = self.wake.clone();
        let item = &mut self.items[index];
        let Ok(url) = Url::parse(&item.rec.url) else {
            item.rec.state = State::Failed;
            item.rec.error = "The address is not valid".into();
            return;
        };
        let control = Arc::new(AtomicU8::new(RUN));
        let head = Arc::new(Mutex::new(Head::default()));
        item.control = Some(control.clone());
        item.head = head.clone();
        item.rec.state = State::Downloading;
        item.rec.error.clear();
        item.speed = 0.0;
        item.restart = false;
        if !item.rec.path.exists() {
            let _ = std::fs::File::create(&item.rec.path);
        }
        let dir = item.rec.path.parent().map(Path::to_path_buf).unwrap_or_default();
        let job = Job {
            id: item.rec.id,
            url,
            referrer: item.rec.referrer.clone(),
            agent: item.agent.clone(),
            jar: item.jar.clone(),
            part: item.rec.path.clone(),
            dir,
            name: item.rec.name.clone(),
            resume: std::fs::metadata(&item.rec.path).is_ok_and(|m| m.len() > 0),
            control,
            head,
        };
        item.sample = (0, Instant::now());
        std::thread::spawn(move || {
            let id = job.id;
            let outcome = run(&job);
            let _ = tx.send(Ended { id, outcome });
            wake();
        });
        self.dirty = true;
    }

    fn index_of(&self, id: u64) -> Option<usize> {
        self.items.iter().position(|i| i.rec.id == id)
    }

    /// Drops the oldest finished entries when the list is full.
    fn trim(&mut self) {
        while self.items.len() > LIMIT {
            match self.items.iter().position(|i| i.control.is_none() && !matches!(i.rec.state, State::Downloading | State::Paused)) {
                Some(index) => {
                    self.items.remove(index);
                }
                None => break,
            }
        }
    }

    pub fn url(&self, id: u64) -> Option<Url> {
        self.index_of(id).and_then(|i| Url::parse(&self.items[i].rec.url).ok())
    }

    pub fn path(&self, id: u64) -> Option<PathBuf> {
        self.index_of(id).map(|i| self.items[i].rec.path.clone())
    }

    /// The saved file, if the download finished and the file is still there.
    pub fn finished_file(&self, id: u64) -> Option<(PathBuf, String)> {
        let item = &self.items[self.index_of(id)?];
        (item.rec.state == State::Done && item.rec.path.exists()).then(|| (item.rec.path.clone(), item.rec.name.clone()))
    }

    pub fn active_count(&self) -> usize {
        self.items.iter().filter(|i| i.rec.state == State::Downloading).count()
    }

    pub fn active(&self) -> bool {
        self.active_count() > 0
    }

    /// Entries newest first, the form the toolbar page reads.
    pub fn snapshot(&self) -> Vec<Value> {
        self.items
            .iter()
            .rev()
            .map(|i| {
                json!({
                    "id": i.rec.id,
                    "name": i.rec.name,
                    "url": i.rec.url,
                    "path": i.rec.path.display().to_string(),
                    "state": i.rec.state.as_str(),
                    "received": i.rec.received,
                    "total": i.rec.total,
                    "speed": i.speed.round(),
                    "started": i.rec.started,
                    "error": i.rec.error,
                })
            })
            .collect()
    }

    pub fn records(&self) -> Vec<Record> {
        self.items.iter().map(|i| i.rec.clone()).collect()
    }

    /// True once after the list changed, so it can be saved.
    pub fn take_dirty(&mut self) -> bool {
        std::mem::take(&mut self.dirty)
    }

    pub fn summary(&self) -> Vec<String> {
        self.items.iter().map(|i| format!("{}:{}", i.rec.name, i.rec.state.as_str())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(url: &str) -> String {
        file_name(&Url::parse(url).unwrap())
    }

    #[test]
    fn names_cannot_escape_the_folder() {
        assert_eq!(name("https://a.test/files/My%20App+v2.zip?x=1"), "My App+v2.zip");
        assert_eq!(name("https://a.test/..%2F..%2Fevil.exe"), "_.._evil.exe");
        assert_eq!(name("https://a.test/CON.zip"), "_CON.zip");
        assert_eq!(name("https://a.test/"), "download");
    }

    #[test]
    fn hidden_characters_cannot_disguise_an_extension() {
        assert_eq!(name("https://a.test/invoice%E2%80%AEfdp.exe"), "invoice_fdp.exe");
        assert_eq!(safe_name("a\u{200B}b\u{FEFF}c"), "a_b_c");
    }

    #[test]
    fn recognises_file_links() {
        assert!(is_file_link(&Url::parse("https://a.test/x.ZIP").unwrap()));
        assert!(!is_file_link(&Url::parse("https://a.test/x.html").unwrap()));
        assert!(!is_file_link(&Url::parse("file:///x.zip").unwrap()));
    }

    #[test]
    fn only_likely_files_get_a_header_check() {
        let check = |u: &str| may_be_file(&Url::parse(u).unwrap());
        assert!(check("https://a.test/download?id=3"));
        assert!(check("https://a.test/files/get"));
        assert!(check("https://a.test/dl.php?f=1"));
        assert!(!check("https://a.test/"));
        assert!(!check("https://a.test/x.html"));
        assert!(!check("https://a.test/profile"));
        assert!(!check("file:///C:/x"));
    }

    #[test]
    fn runnable_types() {
        assert!(is_runnable("setup.EXE"));
        assert!(is_runnable("app.msi"));
        assert!(!is_runnable("photo.jpg"));
    }

    #[test]
    fn disposition_names() {
        assert_eq!(disposition_name(r#"attachment; filename="report 2026.pdf""#).as_deref(), Some("report 2026.pdf"));
        assert_eq!(disposition_name("attachment; filename*=UTF-8''%E2%82%AC%20rates.pdf").as_deref(), Some("€ rates.pdf"));
        assert_eq!(disposition_name(r#"attachment; filename="a.txt"; filename*=UTF-8''b.txt"#).as_deref(), Some("b.txt"));
        assert_eq!(disposition_name(r#"attachment; filename="../../x.exe""#).as_deref(), Some("x.exe"));
        assert_eq!(disposition_name(r#"attachment; filename="a;b.zip""#).as_deref(), Some("a;b.zip"));
        assert_eq!(disposition_name("inline"), None);
        assert_eq!(disposition_type("Attachment; filename=x"), "attachment");
    }

    #[test]
    fn reads_the_last_response_after_redirects() {
        let text = "HTTP/1.1 302 Found\r\nLocation: /x\r\n\r\nHTTP/1.1 206 Partial Content\r\n\
            Content-Length: 10\r\nContent-Range: bytes 10-19/100\r\nContent-Type: application/zip\r\n\r\n\
            EFFECTIVE:https://a.test/x";
        let head = parse_head(text);
        assert_eq!(head.status, 206);
        assert_eq!(head.length, Some(100));
        assert_eq!(head.content_type.as_deref(), Some("application/zip"));
        assert_eq!(head.effective.as_deref(), Some("https://a.test/x"));
    }

    #[test]
    fn attachments_and_binary_types_are_files_pages_are_not() {
        let head = |status, ct: Option<&str>, cd: Option<&str>| Head {
            status,
            content_type: ct.map(str::to_owned),
            disposition: cd.map(str::to_owned),
            ..Head::default()
        };
        assert!(is_file(&head(200, Some("text/html"), Some("attachment; filename=x.html"))));
        assert!(is_file(&head(200, Some("application/octet-stream"), None)));
        assert!(!is_file(&head(200, Some("text/html"), None)));
        assert!(!is_file(&head(404, Some("application/zip"), None)));
        assert!(!is_file(&head(200, None, None)));
    }

    #[test]
    fn jar_lines_follow_netscape_format() {
        let url = Url::parse("https://a.test/x").unwrap();
        let text = jar_text(
            &url,
            &[Jar { name: "sid".into(), value: "1".into(), domain: Some(".a.test".into()), path: None, secure: true }],
        );
        assert!(text.contains("a.test\tTRUE\t/\tTRUE\t0\tsid\t1\n"));
    }

    #[test]
    fn loaded_downloads_are_paused_not_running() {
        let records = vec![Record {
            id: 4,
            name: "a.zip".into(),
            url: "https://a.test/a.zip".into(),
            referrer: None,
            path: PathBuf::from("a.zip.part"),
            state: State::Downloading,
            received: 10,
            total: Some(100),
            started: 0,
            error: String::new(),
        }];
        let mut manager = Manager::new(records, Arc::new(|| {}));
        assert_eq!(manager.summary(), vec!["a.zip:paused".to_string()]);
        assert_eq!(manager.snapshot()[0]["state"], "paused");
        assert!(manager.remove(4));
        assert!(manager.summary().is_empty());
    }
}

//! A small web browser around the patched Servo engine.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod blocker;
mod download;
mod extensions;
mod frame;
mod input;
mod layout;
mod shot;
mod instance;
mod omnibox;
mod store;
mod test;
mod theme;
mod vault;
mod win;

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use euclid::Scale;
use serde_json::{Value, json};
use servo::{
    AllowOrDenyRequest, AuthenticationRequest, ClipboardAction, ClipboardDelegate, ConsoleLogLevel,
    ContextMenuItem, CreateNewWebViewRequest, Cursor, DeviceIntPoint, DeviceIntRect, DeviceIntSize,
    EmbedderControl, EventLoopWaker, InputEvent, JSValue, LoadStatus, MediaSessionEvent, NetworkFailureKind, RgbaImage,
    MediaSessionPlaybackState, NavigationRequest, OffscreenRenderingContext, Opts, PermissionRequest,
    CookieSource, Preferences, PromptDialog, RenderingContext, SelectElement, SelectElementOptionOrOptgroup, Servo,
    ServoBuilder, SimpleDialog, StorageType, StringRequest, Theme, WebResourceLoad,
    UserContentManager, WebResourceResponse, WebView, WebViewBuilder, WebViewDelegate, WindowRenderingContext,
};
use url::Url;
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{ElementState, MouseButton, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key as WinitKey, ModifiersState, NamedKey as WinitNamed};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawWindowHandle};
use winit::window::{CursorIcon, Fullscreen, Window, WindowId, WindowLevel};

use blocker::Blocker;
use store::{SavedTab, Session, Store};

/// The delegate id of the toolbar page. Tabs count up from 1.
const UI: u64 = 0;
const TABS_HEIGHT: f64 = 36.0;
const TOOLBAR_HEIGHT: f64 = 40.0;
const SIDEBAR_WIDTH: f64 = 220.0;

/// Things the engine told us, handled after it returns control so nothing re-enters.
enum Event {
    Url(Url),
    Title(String),
    Load(LoadStatus),
    Status(Option<String>),
    Cursor(Cursor),
    Command(Value),
    Console(String),
    /// A command line a browser page sent. Only the start page's Customise request is acted on.
    PageCommand(String),
    Navigate(NavigationRequest),
    Control(EmbedderControl),
    Create(CreateNewWebViewRequest),
    Permission(PermissionRequest),
    Login(AuthenticationRequest),
    Unload(AllowOrDenyRequest),
    Fullscreen(bool),
    Playing(bool),
    Crashed(String),
    Closed,
    Found(String),
    /// A sign-in form's contents, read because the user asked to save them.
    Credentials(String, String),
    /// A finished screenshot of the page, or the reason it failed.
    Shot(Result<RgbaImage, String>),
    /// The top-level page could not be loaded from the network.
    LoadFailed(NetworkFailureKind, String),
}

struct Shared {
    queue: RefCell<VecDeque<(u64, Event)>>,
    blocker: Blocker,
    block_ads: Cell<bool>,
    window: Rc<Window>,
    /// Tabs whose top page is a local file. Only these may load local files.
    file_pages: RefCell<HashSet<u64>>,
    /// The toolbar page has a new frame, or its layout changed. Only then is the toolbar painted again.
    ui_frame: Cell<bool>,
    /// The start page's file. Only a top-level load of this exact file is allowed.
    home_path: RefCell<String>,
    settings_path: RefCell<String>,
    menu_path: RefCell<String>,
    /// Tab id to the generation of its current view. A tab with no view has no entry.
    live: RefCell<std::collections::HashMap<u64, u64>>,
}

/// The Settings tab's file in the profile folder.
const SETTINGS_FILE: &str = "settings.html";
/// The tools menu's file, and the size of its card in logical pixels.
const MENU_FILE: &str = "menu.html";
const MENU_WIDTH: f64 = 300.0;
const MENU_HEIGHT: f64 = 440.0;
/// The delegate id of the tools menu's view. No tab has this id.
const MENU: u64 = u64::MAX;
/// Commands the tools menu may send. Any other message from it is ignored.
const MENU_COMMANDS: &[&str] = &["tool", "setting", "theme", "panel", "menu", "escape"];
/// Commands the Settings tab may send. Anything else from it is ignored, so it cannot drive the window.
const SETTINGS_COMMANDS: &[&str] = &[
    "setting", "theme", "panel", "layout", "pick_wallpaper", "open_downloads", "clear_history", "clear_data",
    "sleep_exception_add", "sleep_exception_remove",
];

/// A search template the browser will use: a built-in engine, or a web address with %s in it.
fn valid_search_template(template: &str) -> bool {
    if omnibox::SEARCH_ENGINES.iter().any(|(_, known)| *known == template) {
        return true;
    }
    template.len() <= 300
        && template.contains("%s")
        && Url::parse(&template.replace("%s", "query")).is_ok_and(|u| matches!(u.scheme(), "http" | "https"))
}

fn error_title(kind: NetworkFailureKind) -> &'static str {
    match kind {
        NetworkFailureKind::Certificate => "Your connection is not private",
        NetworkFailureKind::Dns | NetworkFailureKind::Connect => "This site can't be reached",
        NetworkFailureKind::Other => "This page could not be loaded",
    }
}

/// Escapes text for an HTML body or a double-quoted attribute.
fn escape_html(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '&' => "&amp;".to_owned(),
            '<' => "&lt;".to_owned(),
            '>' => "&gt;".to_owned(),
            '"' => "&quot;".to_owned(),
            '\'' => "&#39;".to_owned(),
            other => other.to_string(),
        })
        .collect()
}

/// The browser's own error page as a data URL. Only the failed address is shown (as text), and
/// a retry link is offered only for web addresses. Certificate failures get no way past the page.
fn error_page(kind: NetworkFailureKind, url: &str) -> Option<Url> {
    let advice = match kind {
        NetworkFailureKind::Dns => "The address could not be found. Check it for typing mistakes.",
        NetworkFailureKind::Connect => "The server did not answer. It may be down, or a firewall may be blocking it.",
        NetworkFailureKind::Certificate => {
            "The site's security certificate could not be verified, so the connection is not private. Someone may be intercepting it. Try again later."
        }
        NetworkFailureKind::Other => "Something went wrong while loading the page.",
    };
    let title = error_title(kind);
    let retry = Url::parse(url)
        .ok()
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .map(|u| format!(r#"<p><a class="retry" href="{}">Try again</a></p>"#, escape_html(u.as_str())))
        .unwrap_or_default();
    let html = format!(
        "<!DOCTYPE html><meta charset=utf-8><title>{title}</title>\
         <style>body{{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;\
         font-family:Segoe UI,system-ui,sans-serif;background:#14161c;color:#eceef3}}\
         main{{max-width:560px;padding:32px}}h1{{font-size:26px;font-weight:600;margin:0 0 12px}}\
         p{{line-height:1.5;color:#b4bac6}}code{{word-break:break-all;color:#8fb8ff}}\
         a.retry{{display:inline-block;margin-top:8px;padding:8px 16px;border-radius:8px;background:#ffd23f;color:#14161c;text-decoration:none;font-weight:600}}</style>\
         <main><h1>{title}</h1><p>{advice}</p><p><code>{}</code></p>{retry}</main>",
        escape_html(url)
    );
    // Percent-encode everything except plain characters, so the page can be a data URL.
    let mut encoded = String::with_capacity(html.len() * 2);
    for byte in html.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    Url::parse(&format!("data:text/html;charset=utf-8,{encoded}")).ok()
}

/// A local file that is not on this computer: a UNC share or a remote host. Loading one
/// makes Windows send the user's credentials to that server.
fn is_network_file(url: &Url) -> bool {
    url.scheme() == "file" && (url.host_str().is_some_and(|h| !h.is_empty() && h != "localhost") || url.path().starts_with("//"))
}

struct Delegate {
    who: u64,
    /// The view this delegate belongs to. 0 for the toolbar page, which is never replaced.
    view_gen: u64,
    shared: Rc<Shared>,
}

/// A new number for every view built, so events from a replaced view can be told apart.
fn next_view_gen() -> u64 {
    static GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Delegate {
    fn push(&self, event: Event) {
        // A view that was replaced or dropped still has events in flight. Applying them would
        // put its old address or title back on the tab.
        if self.view_gen != 0 && self.shared.live.borrow().get(&self.who) != Some(&self.view_gen) {
            return;
        }
        self.shared.queue.borrow_mut().push_back((self.who, event));
    }
}

impl WebViewDelegate for Delegate {
    fn notify_new_frame_ready(&self, _: WebView) {
        if self.who == UI {
            self.shared.ui_frame.set(true);
        }
        self.shared.window.request_redraw();
    }
    fn notify_load_failed(&self, _: WebView, kind: NetworkFailureKind, url: String) {
        self.push(Event::LoadFailed(kind, url));
    }
    fn notify_url_changed(&self, _: WebView, url: Url) {
        self.push(Event::Url(url));
    }
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        self.push(Event::Title(title.unwrap_or_default()));
    }
    fn notify_load_status_changed(&self, _: WebView, status: LoadStatus) {
        self.push(Event::Load(status));
    }
    fn notify_status_text_changed(&self, _: WebView, status: Option<String>) {
        self.push(Event::Status(status));
    }
    fn notify_cursor_changed(&self, _: WebView, cursor: Cursor) {
        self.push(Event::Cursor(cursor));
    }
    fn notify_fullscreen_state_changed(&self, _: WebView, full: bool) {
        self.push(Event::Fullscreen(full));
    }
    fn notify_media_session_event(&self, _: WebView, event: MediaSessionEvent) {
        if let MediaSessionEvent::PlaybackStateChange(state) = event {
            self.push(Event::Playing(matches!(state, MediaSessionPlaybackState::Playing)));
        }
    }
    fn notify_crashed(&self, _: WebView, reason: String, _: Option<String>) {
        self.push(Event::Crashed(reason));
    }
    fn notify_closed(&self, _: WebView) {
        self.push(Event::Closed);
    }
    fn show_console_message(&self, _: WebView, level: ConsoleLogLevel, message: String) {
        // Only the toolbar page may give orders. Other pages are only heard by the core when
        // they are the start page, and then only for the Customise request.
        match message.strip_prefix('\u{1}') {
            Some(command) if self.who == UI => {
                if let Ok(value) = serde_json::from_str(command) {
                    self.push(Event::Command(value));
                }
            }
            Some(command) => self.push(Event::PageCommand(command.to_owned())),
            None => self.push(Event::Console(format!("{level:?}: {message}"))),
        }
    }
    fn request_navigation(&self, _: WebView, request: NavigationRequest) {
        self.push(Event::Navigate(request));
    }
    fn show_embedder_control(&self, _: WebView, control: EmbedderControl) {
        self.push(Event::Control(control));
    }
    fn request_create_new(&self, _: WebView, request: CreateNewWebViewRequest) {
        self.push(Event::Create(request));
    }
    fn request_permission(&self, _: WebView, request: PermissionRequest) {
        self.push(Event::Permission(request));
    }
    fn request_authentication(&self, _: WebView, request: AuthenticationRequest) {
        self.push(Event::Login(request));
    }
    fn request_unload(&self, _: WebView, request: AllowOrDenyRequest) {
        self.push(Event::Unload(request));
    }
    // Answered straight away: the page is waiting for the file.
    fn load_web_resource(&self, _: WebView, load: WebResourceLoad) {
        if self.who == UI {
            return;
        }
        // A web page never reads local files, and never a network share, even if the
        // engine would otherwise load it.
        let url = load.request.url.clone().into_url();
        // The start page itself, loaded as the top page, is ours. A frame may not load it.
        // The start page and the Settings tab are the browser's own files; every other local file is blocked here.
        let start_page = load.request.is_for_main_frame
            && url.scheme() == "file"
            && (url.path() == *self.shared.home_path.borrow()
                || url.path() == *self.shared.settings_path.borrow()
                || url.path() == *self.shared.menu_path.borrow());
        if url.scheme() == "file" && !start_page && (is_network_file(&url) || !self.shared.file_pages.borrow().contains(&self.who)) {
            load.intercept(WebResourceResponse::new(url)).cancel();
            return;
        }
        if !self.shared.block_ads.get() || load.request.is_for_main_frame {
            return;
        }
        if load.request.url.host_str().is_some_and(|host| self.shared.blocker.blocks(host)) {
            let url = load.request.url.clone().into_url();
            load.intercept(WebResourceResponse::new(url)).cancel();
        }
    }
}

/// Tests use a private clipboard so they never touch what the user has copied.
struct Clipboard(isize, Option<RefCell<String>>);

impl ClipboardDelegate for Clipboard {
    fn clear(&self, _: WebView) {
        self.write("");
    }
    fn get_text(&self, _: WebView, request: StringRequest) {
        let text = match &self.1 {
            Some(private) => Some(private.borrow().clone()),
            None => win::clipboard_text(),
        };
        match text {
            Some(text) => request.success(text),
            None => request.failure("The clipboard has no text.".into()),
        }
    }
    fn set_text(&self, _: WebView, text: String) {
        self.write(&text);
    }
}

impl Clipboard {
    fn write(&self, text: &str) {
        match &self.1 {
            Some(private) => *private.borrow_mut() = text.to_owned(),
            None => win::set_clipboard_text(self.0, text),
        }
    }
}

#[derive(Clone)]
struct Waker(EventLoopProxy<()>);

impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }
    fn wake(&self) {
        // Fails only while the program is closing.
        let _ = self.0.send_event(());
    }
}

struct Tab {
    id: u64,
    /// `None` while the tab is asleep: only its address and title are kept.
    view: Option<WebView>,
    url: String,
    title: String,
    loading: bool,
    playing: bool,
    crashed: bool,
    seen: Instant,
    dialogs: u32,
    /// Files this page has started downloading without a click.
    auto_downloads: u32,
    /// The view has not finished its first load yet. The engine drops a navigation sent now,
    /// so a navigation replaces the view instead.
    fresh: bool,
}

impl Tab {
    fn new(id: u64, url: String, title: String) -> Self {
        Self {
            id,
            view: None,
            url,
            title,
            loading: false,
            playing: false,
            crashed: false,
            seen: Instant::now(),
            dialogs: 0,
            auto_downloads: 0,
            fresh: false,
        }
    }
}

/// Downloads running at once. More than this is refused until one ends.
const MAX_DOWNLOADS: usize = 5;
/// A download this soon after a key press or mouse click counts as the user's.
const CLICK_WINDOW: Duration = Duration::from_secs(2);

/// Most tabs that stay loaded at once. Others sleep, least recently used first.
const MAX_AWAKE: usize = 5;

/// A navigation held while its headers are checked, to see whether it is a file.
struct Held {
    request: NavigationRequest,
    referrer: Option<String>,
    /// The user clicked or typed just before, so the download needs no question.
    clicked: bool,
}

/// A question shown in the toolbar page, waiting for an answer.
enum Ask {
    Prompt(PromptDialog),
    Login(AuthenticationRequest),
}

struct Browser {
    // Views come before the engine so they are dropped first.
    tabs: Vec<Tab>,
    ui: WebView,
    closed: Vec<SavedTab>,
    ask: Option<Ask>,
    shared: Rc<Shared>,
    servo: Servo,
    /// A page finished loading since the last flush, so cookies and login data may have changed.
    flush_due: bool,
    /// When the engine last wrote its cookies, auth cache and HSTS list. None before the first write.
    last_flush: Option<Instant>,
    /// Scripts run in every web page, before the page's own: the media engineer's shims.
    user_scripts: Rc<UserContentManager>,
    window: Rc<Window>,
    hwnd: isize,
    screen: Rc<WindowRenderingContext>,
    page: Rc<OffscreenRenderingContext>,
    chrome: Rc<OffscreenRenderingContext>,
    store: Store,
    vault: vault::Vault,
    clipboard: Rc<Clipboard>,
    agent: String,
    waker: Waker,
    input: input::Input,
    modifiers: ModifiersState,
    active: u64,
    next_id: u64,
    cursor: (f64, f64),
    over_ui: bool,
    /// The tools menu: a small view painted over the page, with its own page (menu.html).
    menu: Option<WebView>,
    menu_ctx: Option<Rc<OffscreenRenderingContext>>,
    menu_open: bool,
    menu_over: bool,
    keys_to_ui: bool,
    ui_ready: bool,
    dirty: bool,
    panel: Option<String>,
    /// Height in CSS pixels of the suggestion list drawn below the toolbar.
    overlay: f64,
    fullscreen: bool,
    /// Drives page frames: Servo's frame callbacks run through this.
    frames: frame::FrameLimiter,
    /// The browser window has keyboard focus.
    focused: bool,
    /// A full-screen game is in front (only checked while the browser is not focused).
    game: bool,
    /// Mini window: a small window that stays on top. Not kept across runs.
    mini: bool,
    /// The size to return to when the mini window is turned off.
    normal_size: Option<PhysicalSize<u32>>,
    finding: bool,
    status: Option<String>,
    note: Option<(String, Instant)>,
    downloads: download::Manager,
    /// Navigations waiting for a header check, by token.
    held: HashMap<u64, Held>,
    probes: (mpsc::Sender<(u64, download::Probe)>, mpsc::Receiver<(u64, download::Probe)>),
    /// Addresses handed over by second launches.
    requests: mpsc::Receiver<String>,
    /// The last key press or mouse click in the window, from the operating system.
    last_input: Instant,
    popups: VecDeque<Instant>,
    last_save: Instant,
    saved_session: String,
    /// The custom wallpaper has been sent for the current image.
    wallpaper_sent: bool,
    /// The origin of the page whose prompt is waiting for an answer.
    ask_origin: String,
    shot: Option<PathBuf>,
    quit: bool,
}

impl Browser {
    fn scale(&self) -> f64 {
        self.window.scale_factor()
    }

    fn view(&self) -> Option<&WebView> {
        self.tabs.iter().find(|t| t.id == self.active).and_then(|t| t.view.as_ref())
    }

    fn tab(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    /// Where the page sits in the window, in device pixels: left, top.
    fn page_origin(&self) -> (u32, u32) {
        if self.fullscreen {
            return (0, 0);
        }
        let (left, top) = if self.store.settings.vertical_tabs {
            (SIDEBAR_WIDTH, TOOLBAR_HEIGHT)
        } else {
            (0.0, TABS_HEIGHT + TOOLBAR_HEIGHT)
        };
        ((left * self.scale()).round() as u32, (top * self.scale()).round() as u32)
    }

    fn page_size(&self) -> PhysicalSize<u32> {
        let window = self.window.inner_size();
        let (left, top) = self.page_origin();
        PhysicalSize::new(window.width.saturating_sub(left).max(1), window.height.saturating_sub(top).max(1))
    }

    fn layout(&mut self) {
        self.shared.ui_frame.set(true);
        let window = self.window.inner_size();
        if window.width == 0 || window.height == 0 {
            return; // Minimised.
        }
        self.screen.resize(window);
        self.ui.resize(window);
        // Every tab shares one surface, so resizing through one of them resizes all.
        let size = self.page_size();
        if let Some(view) = self.view() {
            view.resize(size);
        }
        self.window.request_redraw();
    }

    fn build_view(&self, id: u64, url: Url) -> WebView {
        // The start page follows the window's light or dark setting. Web pages are always light.
        let theme = if self.is_home(url.as_str()) { theme_of(&self.window) } else { Theme::Light };
        let view_gen = next_view_gen();
        self.shared.live.borrow_mut().insert(id, view_gen);
        let view = WebViewBuilder::new(&self.servo, self.page.clone())
            .hidpi_scale_factor(Scale::new(self.scale() as f32))
            .url(url)
            .delegate(Rc::new(Delegate { who: id, view_gen, shared: self.shared.clone() }))
            .clipboard_delegate(self.clipboard.clone())
            .user_content_manager(self.user_scripts.clone())
            .build();
        self.prepare(&view, theme);
        view
    }

    fn prepare(&self, view: &WebView, theme: Theme) {
        // Web pages are told "light". The engine turns unstyled text near-white in dark
        // mode but keeps the background white, which is unreadable.
        view.notify_theme_change(theme);
        view.resize(self.page_size());
    }

    fn open_tab(&mut self, url: Option<Url>, select: bool) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let text = url.as_ref().map(|u| u.to_string()).unwrap_or_default();
        let mut tab = Tab::new(id, text, String::new());
        tab.view = Some(self.build_view(id, url.unwrap_or_else(blank)));
        // Still on its first load, so a navigation sent now must replace the view.
        tab.fresh = true;
        let after = self.tabs.iter().position(|t| t.id == self.active).map_or(self.tabs.len(), |i| i + 1);
        self.tabs.insert(after, tab);
        if select {
            self.select(id);
        } else if let Some(view) = self.tab(id).and_then(|t| t.view.as_ref()) {
            view.hide();
        }
        self.dirty = true;
        id
    }

    fn select(&mut self, id: u64) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else { return };
        if self.finding {
            self.close_find();
        }
        if self.fullscreen
            && let Some(view) = self.view()
        {
            view.exit_fullscreen();
        }
        for tab in &mut self.tabs {
            if tab.id == self.active {
                tab.seen = Instant::now();
            }
            if tab.id != id
                && let Some(view) = &tab.view
            {
                view.hide();
                view.set_focused(false);
            }
        }
        self.active = id;
        if self.tabs[index].view.is_none() {
            let url = Url::parse(&self.tabs[index].url).unwrap_or_else(|_| blank());
            let view = self.build_view(id, url);
            self.tabs[index].view = Some(view);
            self.tabs[index].crashed = false;
            self.tabs[index].fresh = true;
        }
        let size = self.page_size();
        if let Some(view) = &self.tabs[index].view {
            view.show();
            view.resize(size);
        }
        self.panel = None;
        self.overlay = 0.0;
        self.status = None;
        self.focus_page();
        self.dirty = true;
        self.window.request_redraw();
    }

    fn close(&mut self, id: u64) {
        let Some(index) = self.tabs.iter().position(|t| t.id == id) else { return };
        let tab = self.tabs.remove(index);
        if !tab.url.is_empty() {
            self.closed.push(SavedTab { url: tab.url.clone(), title: tab.title.clone() });
            if self.closed.len() > 25 {
                self.closed.remove(0);
            }
        }
        drop(tab);
        if self.tabs.is_empty() {
            // Closing the last tab closes the window, as other browsers do.
            self.quit = true;
        } else if self.active == id {
            let next = self.tabs[index.min(self.tabs.len() - 1)].id;
            self.select(next);
        }
        self.dirty = true;
    }

    fn navigate(&mut self, url: Url) {
        self.panel = None;
        let id = self.active;
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        // A tab with no page yet (starting up, crashed or asleep) gets its view made for the URL.
        // A view still on its first load (its start page or new tab) would drop the navigation,
        // so it is replaced by a view for the target URL.
        if tab.crashed || tab.view.is_none() || tab.fresh {
            self.shared.live.borrow_mut().remove(&id);
            tab.view = None;
            tab.url = url.to_string();
            self.select(id);
        } else if let Some(view) = &tab.view {
            view.load(url);
        }
        self.focus_page();
        self.dirty = true;
    }

    fn focus_page(&mut self) {
        if self.keys_to_ui && self.ui_ready {
            // Otherwise the address bar keeps its cursor and ignores page changes.
            self.run_ui("document.activeElement.blur()");
        }
        self.keys_to_ui = false;
        self.ui.set_focused(false);
        if let Some(view) = self.view() {
            view.set_focused(true);
        }
    }

    fn focus_ui(&mut self) {
        self.keys_to_ui = true;
        if let Some(view) = self.view() {
            view.set_focused(false);
        }
        self.ui.set_focused(true);
    }

    fn run_ui(&self, script: &str) {
        self.ui.evaluate_javascript(script, |result| {
            if let Err(error) = result {
                eprintln!("toolbar script: {error:?}");
            }
        });
    }

    fn notify(&mut self, text: impl Into<String>) {
        self.note = Some((text.into(), Instant::now()));
        self.dirty = true;
    }

    fn set_panel(&mut self, name: Option<&str>) {
        if name == Some("settings") {
            self.open_settings();
            return;
        }
        self.shared.ui_frame.set(true);
        // Leaving a question unanswered cancels it.
        if name != Some("ask") {
            self.ask = None;
        }
        self.panel = name.filter(|n| self.panel.as_deref() != Some(n)).map(str::to_owned);
        self.overlay = 0.0;
        if self.panel.is_some() {
            self.focus_ui();
        } else {
            self.focus_page();
        }
        self.dirty = true;
        self.window.request_redraw();
    }

    fn panel_data(&self, ask: &Value) -> Value {
        let Some(name) = self.panel.as_deref() else { return Value::Null };
        match name {
            "history" => json!({"name": name, "items": self.store.history.iter().rev().take(300).collect::<Vec<_>>()}),
            "bookmarks" => json!({"name": name, "items": self.store.bookmarks}),
            "downloads" => json!({"name": name, "items": self.downloads.snapshot()}),
            // The tabs page reads state.tabs, so it has no items of its own.
            "tabs" => json!({"name": name, "items": []}),
            // The Customise page reads state.theme and state.vertical, so it has no items either.
            "customise" => json!({"name": name, "items": []}),
            // Passwords themselves are never sent to the toolbar page.
            "passwords" => json!({"name": name, "items": self.vault.logins().iter()
                .map(|l| json!({"title": l.user, "url": l.origin})).collect::<Vec<_>>()}),
            "settings" => json!({"name": name, "items": [], "settings": self.store.settings,
                "engines": omnibox::SEARCH_ENGINES}),
            _ => ask.clone(),
        }
    }

    fn question(&self) -> Value {
        match &self.ask {
            Some(Ask::Prompt(dialog)) => json!({"name": "ask", "items": [], "title": format!("{} asks", self.ask_origin),
                "message": dialog.message(), "value": dialog.current_value()}),
            Some(Ask::Login(request)) => json!({"name": "ask", "items": [], "title": "Sign in",
                "message": format!("User name for {}", request.url().host_str().unwrap_or("this site")),
                "password": true}),
            None => Value::Null,
        }
    }

    fn push_state(&mut self) {
        if !self.ui_ready || !std::mem::take(&mut self.dirty) {
            return;
        }
        let tabs: Vec<Value> = self
            .tabs
            .iter()
            .map(|t| {
                let title = if t.crashed { "Page crashed, reload to retry" } else { &t.title };
                json!({"id": t.id, "title": title, "url": t.url, "active": t.id == self.active,
                    "asleep": t.view.is_none(), "audible": t.playing, "loading": t.loading})
            })
            .collect();
        // The wallpaper image goes out once per change and on UI ready, not with every push.
        let wallpaper = if self.wallpaper_sent { None } else { self.wallpaper_src() };
        if wallpaper.is_some() {
            self.wallpaper_sent = true;
        }
        let tab = self.tabs.iter().find(|t| t.id == self.active);
        let view = self.view();
        let url = tab.map(|t| t.url.as_str()).unwrap_or_default();
        let note = self.status.clone().or_else(|| self.note.as_ref().map(|n| n.0.clone()));
        let mut state = json!({
            "tabs": tabs,
            "activeId": self.active,
            "url": if url == "about:blank" || self.is_home(url) || self.is_settings(url) { "" } else { url },
            "downloads": self.downloads.snapshot(),
            "theme": self.store.settings.theme,
            "fullscreen": self.fullscreen,
            "window": {"custom": self.store.settings.custom_window, "maximised": self.window.is_maximized()},
            // Rows the core has not wired yet are marked unavailable, so the card leaves them out.
            "tools": {
                "screenshot": {"visible": true, "region": false, "full": false},
                "record": {"available": false, "recording": false, "since": 0},
                "gameMode": {"available": true, "on": self.store.settings.game_mode},
                "miniWindow": {"available": true, "on": self.mini},
                "muteTab": {"available": false, "muted": false}
            },
            // Stays closed while a full-screen game is in front.
            "flyoutOnDownload": self.store.settings.flyout_on_download && !self.game,
            "canBack": view.is_some_and(WebView::can_go_back),
            "canForward": view.is_some_and(WebView::can_go_forward),
            "loading": tab.is_some_and(|t| t.loading),
            "bookmarked": self.store.is_bookmarked(url),
            "vertical": self.store.settings.vertical_tabs,
            "note": note,
            "panel": self.panel_data(&self.question()),
        });
        if let Some(src) = wallpaper {
            state["wallpaperSrc"] = json!(src);
        }
        self.run_ui(&format!("ui.state({state})"));
        // Each open Settings tab gets the same state, with Settings as its own full-page panel.
        let mut settings_state = state.clone();
        settings_state["panel"] = self.settings_panel();
        for view in self.tabs.iter().filter(|t| self.is_settings(&t.url)).filter_map(|t| t.view.as_ref()) {
            view.evaluate_javascript(format!("window.ui && window.ui.state({settings_state})"), |_| {});
        }
        // The tools menu gets the same state; its page shows only the card.
        if self.menu_open && let Some(menu) = self.menu.as_ref() {
            menu.evaluate_javascript(format!("window.ui && window.ui.state({state})"), |_| {});
        }
        let title = tab.map(|t| t.title.as_str()).filter(|t| !t.is_empty()).unwrap_or("New tab");
        self.window.set_title(&format!("{title} - Volo"));
    }

    // ---- Commands from the toolbar page, shortcuts and menus ----

    fn command(&mut self, command: Value) {
        let name = command["cmd"].as_str().unwrap_or_default();
        let text = |key: &str| command[key].as_str().unwrap_or_default().to_owned();
        self.dirty = true;
        match name {
            "ready" => {
                self.ui_ready = true;
                self.wallpaper_sent = false;
                if self.tabs.iter().any(|t| t.id == self.active && t.url.is_empty()) {
                    self.command(json!({"cmd": "address"}));
                }
            }
            "new_tab" => {
                let url = self.home_page();
                self.open_tab(Some(url), true);
                self.command(json!({"cmd": "address"}));
            }
            "tool" => self.tool(&text("name")),
            "window" => self.window_action(&text("action")),
            "drag_window" => {
                if self.store.settings.custom_window {
                    let _ = self.window.drag_window();
                }
            }
            "close" => self.close(command["id"].as_u64().unwrap_or(self.active)),
            "reopen" => {
                if let Some(tab) = self.closed.pop() {
                    self.open_tab(Url::parse(&tab.url).ok(), true);
                }
            }
            "select" => self.select(command["id"].as_u64().unwrap_or(self.active)),
            "cycle" | "nth" => {
                let count = self.tabs.len() as i64;
                let at = self.tabs.iter().position(|t| t.id == self.active).unwrap_or(0) as i64;
                let number = command["by"].as_i64().unwrap_or(1);
                let index = match name {
                    "cycle" => (at + number).rem_euclid(count.max(1)),
                    _ if number == 9 => count - 1,
                    _ => number - 1,
                };
                if let Some(id) = self.tabs.get(index.max(0) as usize).map(|t| t.id) {
                    self.select(id);
                }
            }
            "navigate" => {
                if let Some(url) = omnibox::resolve(&text("text"), &self.store.settings.search) {
                    if command["new_tab"].as_bool().unwrap_or(false) {
                        self.open_tab(Some(url), true);
                    } else {
                        self.navigate(url);
                    }
                }
            }
            "open" => {
                if let Ok(url) = Url::parse(&text("url")) {
                    self.navigate(url);
                }
            }
            "back" | "forward" => {
                if let Some(view) = self.view() {
                    if name == "back" && view.can_go_back() {
                        view.go_back(1);
                    } else if name == "forward" && view.can_go_forward() {
                        view.go_forward(1);
                    }
                }
            }
            "reload" => {
                let id = self.active;
                if self.tab(id).is_some_and(|t| t.crashed) {
                    self.shared.live.borrow_mut().remove(&id);
                    if let Some(tab) = self.tab(id) {
                        tab.view = None;
                    }
                    self.select(id);
                } else if let Some(view) = self.view() {
                    view.reload();
                }
            }
            // Servo has no "stop loading" call, so ask the page itself.
            "stop" => {
                if let Some(view) = self.view() {
                    view.evaluate_javascript("window.stop()", |_| {});
                }
                let id = self.active;
                if let Some(tab) = self.tab(id) {
                    tab.loading = false;
                }
            }
            "address" => {
                self.panel = None;
                self.focus_ui();
                self.run_ui("ui.focusAddress()");
            }
            "focus_page" => self.focus_page(),
            "overlay" => {
                self.overlay = command["height"].as_f64().unwrap_or(0.0).clamp(0.0, 400.0);
                self.window.request_redraw();
            }
            "suggest" => {
                let items = self.store.suggest(&text("text"), 8);
                self.run_ui(&format!("ui.suggest({})", json!(items)));
            }
            "bookmark" => {
                let tab = self.tabs.iter().find(|t| t.id == self.active).map(|t| (t.url.clone(), t.title.clone()));
                if let Some((url, title)) = tab.filter(|(url, _)| !url.is_empty() && url != "about:blank" && !self.is_home(url)) {
                    self.store.toggle_bookmark(&url, &title);
                }
            }
            "remove_bookmark" => {
                let url = text("url");
                if self.store.is_bookmarked(&url) {
                    self.store.toggle_bookmark(&url, "");
                }
            }
            "panel" => self.set_panel(command["name"].as_str()),
            "theme" => self.set_theme(theme::sanitize(&command["theme"])),
            "pick_wallpaper" => self.pick_wallpaper(),
            "clear_permissions" => self.clear_permissions(),
            "make_default" => {
                if let Err(error) = instance::register_default_browser() {
                    self.notify(format!("Could not register the browser: {error}"));
                }
            }
            "clear_history" => {
                if win::confirm(self.hwnd, "Clear history", "Delete all browsing history?") {
                    self.store.clear_history();
                }
            }
            "clear_data" => {
                if win::confirm(self.hwnd, "Clear site data", "Delete all cookies and site data? You will be signed out everywhere.") {
                    self.clear_site_data();
                }
            }
            "import" => self.import(&text("from")),
            "setting" => self.change_setting(&text("key"), &command["value"]),
            "sleep_exception_add" => {
                if let Some(host) = clean_host(&text("host")) {
                    let list = &mut self.store.settings.sleep_exceptions;
                    if !list.contains(&host) {
                        list.push(host);
                        self.store.save_settings();
                    }
                }
            }
            "sleep_exception_remove" => {
                let host = clean_host(&text("host")).unwrap_or_default();
                self.store.settings.sleep_exceptions.retain(|h| *h != host);
                self.store.save_settings();
            }
            "answer" => self.answer(&command),
            "open_downloads" => {
                let _ = std::process::Command::new("explorer.exe").arg(&self.store.settings.download_dir).spawn();
            }
            "download_pause" => {
                self.downloads.pause(command["id"].as_u64().unwrap_or(0));
            }
            "download_resume" | "download_retry" => self.resume_download(command["id"].as_u64().unwrap_or(0)),
            "download_cancel" => {
                self.downloads.cancel(command["id"].as_u64().unwrap_or(0));
            }
            "download_remove" => {
                self.downloads.remove(command["id"].as_u64().unwrap_or(0));
            }
            "downloads_clear" => self.downloads.clear_finished(),
            "download_open" => self.open_download(command["id"].as_u64().unwrap_or(0)),
            "download_show" => self.show_download(command["id"].as_u64().unwrap_or(0)),
            "home" => {
                let url = self.home_page();
                self.navigate(url);
            }
            "save_login" => self.save_login(),
            "fill_login" => self.fill_login(),
            "remove_login" => {
                let index = command["index"].as_u64().unwrap_or(u64::MAX) as usize;
                self.vault.remove(index);
            }
            "find_open" => {
                self.finding = true;
                self.focus_ui();
                self.run_ui("ui.openFind()");
            }
            "find" => self.find(&text("text"), command["direction"].as_i64().unwrap_or(0)),
            "find_close" => {
                self.close_find();
                self.focus_page();
            }
            "zoom" => self.zoom(command["by"].as_i64().unwrap_or(0)),
            "fullscreen" => {
                let full = !self.fullscreen;
                self.set_fullscreen(full);
            }
            "menu_toggle" => self.toggle_menu(),
            "escape" => {
                if self.menu_open {
                    self.close_menu();
                } else if self.panel.is_some() {
                    self.set_panel(None);
                } else if self.finding {
                    self.close_find();
                    self.focus_page();
                } else if self.fullscreen {
                    if let Some(view) = self.view() {
                        view.exit_fullscreen();
                    }
                    self.set_fullscreen(false);
                }
            }
            "menu" => self.menu(),
            "quit" => self.quit = true,
            other => eprintln!("unknown command {other:?}"),
        }
    }

    fn menu(&mut self) {
        let entries: &[(&str, Option<Value>)] = &[
            ("New tab\tCtrl+T", Some(json!({"cmd": "new_tab"}))),
            ("Reopen closed tab\tCtrl+Shift+T", Some(json!({"cmd": "reopen"}))),
            ("", None),
            ("History\tCtrl+H", Some(json!({"cmd": "panel", "name": "history"}))),
            ("Bookmarks\tCtrl+Shift+O", Some(json!({"cmd": "panel", "name": "bookmarks"}))),
            ("Downloads\tCtrl+J", Some(json!({"cmd": "panel", "name": "downloads"}))),
            ("", None),
            ("Fill password\tCtrl+Shift+L", Some(json!({"cmd": "fill_login"}))),
            ("Save password from this page\tCtrl+Shift+S", Some(json!({"cmd": "save_login"}))),
            ("Saved passwords", Some(json!({"cmd": "panel", "name": "passwords"}))),
            ("", None),
            ("Find in page\tCtrl+F", Some(json!({"cmd": "find_open"}))),
            ("Zoom in\tCtrl++", Some(json!({"cmd": "zoom", "by": 1}))),
            ("Zoom out\tCtrl+-", Some(json!({"cmd": "zoom", "by": -1}))),
            ("Actual size\tCtrl+0", Some(json!({"cmd": "zoom", "by": 0}))),
            ("Full screen\tF11", Some(json!({"cmd": "fullscreen"}))),
            ("", None),
            ("Clear saved permissions", Some(json!({"cmd": "clear_permissions"}))),
            ("Make default browser", Some(json!({"cmd": "make_default"}))),
            ("Settings", Some(json!({"cmd": "panel", "name": "settings"}))),
            ("Exit", Some(json!({"cmd": "quit"}))),
        ];
        let items: Vec<win::MenuItem> = entries
            .iter()
            .map(|(label, command)| match command {
                Some(_) => win::MenuItem::Item { label: (*label).into(), enabled: true, checked: false },
                None => win::MenuItem::Separator,
            })
            .collect();
        if let Some(command) = win::popup_menu(self.hwnd, &items).and_then(|i| entries[i].1.clone()) {
            self.command(command);
        }
    }

    fn change_setting(&mut self, key: &str, value: &Value) {
        let settings = &mut self.store.settings;
        let on = value.as_bool().unwrap_or(false);
        match key {
            "search" => {
                // A built-in engine or a custom http(s) address with %s; anything else is refused.
                if let Some(template) = value.as_str().filter(|t| valid_search_template(t)) {
                    settings.search = template.into();
                }
            }
            "vertical_tabs" => settings.vertical_tabs = on,
            "block_ads" => {
                settings.block_ads = on;
                self.shared.block_ads.set(on);
            }
            "theme" => {
                // The old plain setting: it changes only the mode of the theme object.
                let mut theme = theme::sanitize(&settings.theme);
                let mode = theme::sanitize(value);
                if let Some(mode) = mode.get("mode").cloned() {
                    if theme.is_null() {
                        theme = json!({});
                    }
                    theme["mode"] = mode;
                    settings.theme = theme::sanitize(&theme);
                }
            }
            "flyout_on_download" => settings.flyout_on_download = on,
            "restore_session" => settings.restore_session = on,
            "firefox_identity" => settings.firefox_identity = on,
            "sleep_minutes" => settings.sleep_minutes = value.as_str().and_then(|v| v.parse().ok()).unwrap_or(30),
            "game_mode" => settings.game_mode = on,
            "custom_window" => {
                settings.custom_window = on;
                // The native title bar comes back when this is turned off.
                self.window.set_decorations(!on);
            }
            "frame_rate" => {
                // 0 follows the monitor; anything else is clamped to a sane range.
                let rate = value.as_u64().or_else(|| value.as_str().and_then(|v| v.parse().ok())).unwrap_or(0);
                settings.frame_rate = if rate == 0 { 0 } else { rate.clamp(24, 240) as u32 };
            }
            _ => return,
        }
        self.store.save_settings();
        self.apply_frame_rate();
        if key == "search" {
            // Keeps the start page's engine name and switcher in step with the saved setting.
            let _ = self.home_page();
        }
        self.layout();
    }

    fn import(&mut self, from: &str) {
        let folder = match from {
            "chrome" => "Google\\Chrome",
            "edge" => "Microsoft\\Edge",
            "brave" => "BraveSoftware\\Brave-Browser",
            _ => return,
        };
        let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
        let path = PathBuf::from(local).join(folder).join("User Data\\Default\\Bookmarks");
        match self.store.import_chromium(&path) {
            Ok(count) => win::alert(self.hwnd, "Import", &format!("Added {count} bookmarks.")),
            Err(error) => win::alert(self.hwnd, "Import", &format!("Could not read {}: {error}", path.display())),
        }
    }

    fn clear_site_data(&mut self) {
        let manager = self.servo.site_data_manager();
        manager.clear_cookies(None);
        let kinds = StorageType::Local | StorageType::Session;
        let sites: Vec<String> = manager.site_data(kinds).iter().map(|s| s.name()).collect();
        let sites: Vec<&str> = sites.iter().map(String::as_str).collect();
        manager.clear_site_data(&sites, kinds);
        self.servo.network_manager().clear_cache();
        // IndexedDB is open while the engine runs, so its folder is removed at the next start.
        let _ = std::fs::write(self.store.dir.join("clear-storage-on-start"), "");
        self.store.settings.permissions.clear();
        self.store.settings.zoom.clear();
        self.store.save_settings();
        self.closed.clear();
        self.notify("Cleared cookies, site storage and cache; IndexedDB clears at restart. Permissions, zoom and closed tabs cleared. Open tabs and bookmarks are kept.");
    }

    fn answer(&mut self, command: &Value) {
        let ok = command["ok"].as_bool().unwrap_or(false);
        let value = command["value"].as_str().unwrap_or_default();
        match self.ask.take() {
            Some(Ask::Prompt(mut dialog)) if ok => {
                dialog.set_current_value(value);
                dialog.confirm();
            }
            Some(Ask::Login(request)) if ok => {
                request.authenticate(value.into(), command["password"].as_str().unwrap_or_default().into());
            }
            _ => {}
        }
        self.set_panel(None);
    }

    /// The current page's origin, for matching saved passwords. Web pages only.
    fn origin(&self) -> Option<String> {
        let url = self.view()?.url()?;
        matches!(url.scheme(), "http" | "https").then(|| url.origin().ascii_serialization())
    }

    fn save_login(&mut self) {
        let (Some(view), Some(origin)) = (self.view(), self.origin()) else { return };
        let shared = self.shared.clone();
        let id = self.active;
        let waker = self.waker.clone();
        view.evaluate_javascript(format!("({})()", vault::READ_SCRIPT), move |result| {
            if let Ok(JSValue::String(found)) = result {
                shared.queue.borrow_mut().push_back((id, Event::Credentials(origin, found)));
                waker.wake();
            }
        });
    }

    fn keep_login(&mut self, origin: &str, found: &str) {
        let value: Value = serde_json::from_str(found).unwrap_or_default();
        let password = value["password"].as_str().unwrap_or_default();
        if password.is_empty() {
            self.notify("Type your password on the page first, then save");
            return;
        }
        // Save under the origin the page reports now, and only if it is still the one asked about.
        if value["origin"].as_str() != Some(origin) {
            self.notify("The page changed, so the password was not saved");
            return;
        }
        match self.vault.save(origin, value["user"].as_str().unwrap_or_default(), password) {
            Ok(()) => self.notify("Password saved"),
            Err(error) => self.notify(format!("Could not save the password: {error}")),
        }
    }

    fn fill_login(&mut self) {
        let Some(origin) = self.origin() else { return };
        let logins = self.vault.for_origin(&origin);
        let chosen = match logins.len() {
            0 => {
                self.notify("No saved password for this site");
                return;
            }
            1 => 0,
            _ => {
                let items: Vec<win::MenuItem> = logins
                    .iter()
                    .map(|l| win::MenuItem::Item { label: l.user.clone(), enabled: true, checked: false })
                    .collect();
                let Some(i) = win::popup_menu(self.hwnd, &items) else { return };
                i
            }
        };
        let login = &logins[chosen];
        // The page may have changed while the menu was open.
        if self.origin().as_deref() != Some(origin.as_str()) {
            return;
        }
        if let Some(view) = self.view() {
            let script = format!(
                "({})({}, {}, {})",
                vault::FILL_SCRIPT,
                json!(login.user),
                json!(login.password),
                json!(origin)
            );
            view.evaluate_javascript(script, |_| {});
        }
    }

    fn zoom(&mut self, by: i64) {
        const STEPS: [f32; 14] = [0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0];
        let Some(view) = self.view() else { return };
        let zoom = if by == 0 {
            1.0
        } else {
            let now = view.page_zoom();
            let at = STEPS.iter().position(|&s| s >= now - 0.01).unwrap_or(5) as i64;
            STEPS[(at + by).clamp(0, STEPS.len() as i64 - 1) as usize]
        };
        view.set_page_zoom(zoom);
        let host = view.url().and_then(|u| u.host_str().map(str::to_owned));
        if let Some(host) = host {
            if zoom == 1.0 {
                self.store.settings.zoom.remove(&host);
            } else {
                self.store.settings.zoom.insert(host, zoom);
            }
            self.store.save_settings();
        }
        self.notify(format!("Zoom {:.0}%", zoom * 100.0));
    }

    fn find(&mut self, text: &str, direction: i64) {
        let Some(view) = self.view() else { return };
        let shared = self.shared.clone();
        let id = self.active;
        let waker = self.waker.clone();
        let script = format!("({})({}, {direction})", include_str!("find.js"), json!(text));
        view.evaluate_javascript(script, move |result| {
            if let Ok(JSValue::String(count)) = result {
                shared.queue.borrow_mut().push_back((id, Event::Found(count)));
                waker.wake();
            }
        });
    }

    fn close_find(&mut self) {
        self.finding = false;
        self.find("", 0);
        self.run_ui("ui.closeFind()");
    }

    /// Minimise, maximise or restore, and close, for the browser's own title bar buttons.
    fn window_action(&mut self, action: &str) {
        match action {
            "minimise" => self.window.set_minimized(true),
            "toggle_maximise" => {
                let maximised = self.window.is_maximized();
                self.window.set_maximized(!maximised);
            }
            // The same as the native close button.
            "close" => self.quit = true,
            _ => {}
        }
    }

    /// Asks the engine to write its persistent state now. The write happens in the background.
    fn flush_state(&mut self) {
        self.servo.flush_persistent_state();
        self.flush_due = false;
        self.last_flush = Some(Instant::now());
    }

    /// Runs a command from the toolbar's tools card. Rows that are not wired are never sent.
    fn tool(&mut self, name: &str) {
        match name {
            "shot_visible" => self.shot_visible(),
            "mini_window" => self.set_mini(!self.mini),
            "game_mode" => {
                let on = !self.store.settings.game_mode;
                self.change_setting("game_mode", &json!(on));
            }
            _ => {}
        }
    }

    /// A small window that stays on top. Turning it off restores the size it had before.
    fn set_mini(&mut self, on: bool) {
        if on == self.mini {
            return;
        }
        self.mini = on;
        if on {
            self.normal_size = Some(self.window.inner_size());
            self.window.set_window_level(WindowLevel::AlwaysOnTop);
            let _ = self.window.request_inner_size(winit::dpi::LogicalSize::new(480.0, 270.0));
        } else {
            self.window.set_window_level(WindowLevel::Normal);
            if let Some(size) = self.normal_size.take() {
                let _ = self.window.request_inner_size(size);
            }
        }
        self.dirty = true;
    }

    /// Captures the visible page. The image arrives later through `Event::Shot`.
    fn shot_visible(&mut self) {
        let Some(view) = self.view() else {
            return self.notify("Nothing to capture.");
        };
        let shared = self.shared.clone();
        let who = self.active;
        view.take_screenshot(None, move |result| {
            let result = result.map_err(|error| format!("{error:?}"));
            shared.queue.borrow_mut().push_back((who, Event::Shot(result)));
            shared.window.request_redraw();
        });
    }

    /// Shows the browser's own page in place of a top-level page that could not be loaded. The
    /// page is built here from the failure kind, never from the engine's error markup.
    fn show_error(&mut self, who: u64, kind: NetworkFailureKind, url: &str) {
        let Some(page) = error_page(kind, url) else { return };
        let Some(tab) = self.tabs.iter_mut().find(|t| t.id == who) else { return };
        let Some(view) = &tab.view else { return };
        view.load(page);
        tab.url = url.to_owned();
        tab.title = error_title(kind).to_owned();
        tab.loading = false;
        self.dirty = true;
    }

    /// Saves a finished screenshot as a PNG and puts it on the clipboard.
    fn shot_done(&mut self, result: Result<RgbaImage, String>) {
        let image = match result {
            Ok(image) => image,
            Err(error) => return self.notify(format!("Could not take the screenshot: {error}")),
        };
        let copied = win::set_clipboard_image(self.hwnd(), image.width(), image.height(), image.as_raw());
        match shot::save(&image, &shot::folder()) {
            Ok(path) => {
                let copied = if copied { " and copied" } else { "" };
                self.notify(format!("Screenshot saved{copied}: {}", path.display()));
            }
            Err(error) => self.notify(error),
        }
    }

    fn hwnd(&self) -> isize {
        match self.window.window_handle().map(|handle| handle.as_raw()) {
            Ok(RawWindowHandle::Win32(handle)) => handle.hwnd.get(),
            _ => 0,
        }
    }

    /// Sets how often pages draw. In front: the setting, or the monitor's refresh rate when the
    /// setting is 0. In the background or in game mode: 30 a second. Cheap; safe to call often.
    fn apply_frame_rate(&self) {
        const LOWERED_FPS: u32 = 30;
        let lowered = !self.focused || (self.game && self.store.settings.game_mode);
        let fps = if lowered {
            LOWERED_FPS
        } else if self.store.settings.frame_rate > 0 {
            self.store.settings.frame_rate
        } else {
            let millihertz = self.window.current_monitor().and_then(|m| m.refresh_rate_millihertz());
            millihertz.map_or(60, |mhz| (mhz + 500) / 1000)
        };
        self.frames.set_fps(fps);
    }

    fn set_fullscreen(&mut self, full: bool) {
        self.shared.ui_frame.set(true);
        self.fullscreen = full;
        self.window.set_fullscreen(full.then_some(Fullscreen::Borderless(None)));
        self.layout();
    }

    fn tab_url(&self, who: u64) -> Option<String> {
        self.tabs.iter().find(|t| t.id == who).map(|t| t.url.clone()).filter(|u| !u.is_empty())
    }

    /// True if the user pressed a key or clicked within the last moment.
    fn clicked(&self) -> bool {
        self.last_input.elapsed() < CLICK_WINDOW
    }

    /// True when the link only moves to a fragment of the page already open.
    fn same_page(&self, who: u64, url: &Url) -> bool {
        let Some(mut current) = self.tab_url(who).and_then(|u| Url::parse(&u).ok()) else { return false };
        let mut target = url.clone();
        current.set_fragment(None);
        target.set_fragment(None);
        current == target
    }

    /// Holds a navigation until a background request has read its headers. A file is saved,
    /// a page is shown. Only the user's own clicks skip the question.
    fn hold_navigation(&mut self, who: u64, request: NavigationRequest) {
        let url = request.url.clone();
        let referrer = self.tab_url(who);
        let jar = self.jar_text(&url);
        let agent = self.agent.clone();
        let token = self.next_id;
        self.next_id += 1;
        let (tx, waker) = (self.probes.0.clone(), self.waker.clone());
        let probe_referrer = referrer.clone();
        std::thread::spawn(move || {
            let probe = download::probe(&url, probe_referrer.as_deref(), &agent, &jar);
            let _ = tx.send((token, probe));
            waker.wake();
        });
        let clicked = self.clicked();
        self.held.insert(token, Held { request, referrer, clicked });
    }

    /// A file a page links to. The user's click always works. A page acting alone gets one
    /// quiet download, then must ask. Executables always ask.
    fn page_download(&mut self, who: u64, url: Url, referrer: Option<String>, name: Option<String>, clicked: bool) {
        let name = name.unwrap_or_else(|| download::file_name(&url));
        if self.downloads.active_count() >= MAX_DOWNLOADS {
            self.notify("Too many downloads at once. Wait for one to finish.");
            return;
        }
        if !clicked {
            let earlier = self.tab(who).map_or(0, |t| {
                t.auto_downloads += 1;
                t.auto_downloads - 1
            });
            if earlier > 0 || download::is_runnable(&name) {
                let question = format!("This page wants to download {name}. Allow it?");
                if !win::confirm(self.hwnd, "Download", &question) {
                    return;
                }
            }
        }
        self.start_download(url, referrer, Some(name));
    }

    fn start_download(&mut self, url: Url, referrer: Option<String>, name: Option<String>) {
        let dir = PathBuf::from(&self.store.settings.download_dir);
        let name = name.unwrap_or_else(|| download::file_name(&url));
        let jar = self.jar_text(&url);
        let agent = self.agent.clone();
        self.downloads.start(url, referrer, name.clone(), &dir, agent, jar);
        self.notify(format!("Downloading {name}"));
    }

    /// The cookies the engine holds for an address, in the form curl reads.
    fn jar_text(&self, url: &Url) -> String {
        let cookies: Vec<download::Jar> = self
            .servo
            .site_data_manager()
            .cookies_for_url(url.clone(), CookieSource::HTTP)
            .iter()
            .map(|c| download::Jar {
                name: c.name().to_owned(),
                value: c.value().to_owned(),
                domain: c.domain().map(str::to_owned),
                path: c.path().map(str::to_owned),
                secure: c.secure().unwrap_or(false),
            })
            .collect();
        download::jar_text(url, &cookies)
    }

    fn resume_download(&mut self, id: u64) {
        let Some(url) = self.downloads.url(id) else { return };
        let jar = self.jar_text(&url);
        let agent = self.agent.clone();
        self.downloads.resume(id, agent, jar);
    }

    fn open_download(&mut self, id: u64) {
        let Some((path, name)) = self.downloads.finished_file(id) else { return };
        if download::is_runnable(&name)
            && !win::confirm(self.hwnd, "Open file", &format!("Run {name}? It came from the internet, so only run it if you trust it."))
        {
            return;
        }
        let _ = std::process::Command::new("explorer.exe").arg(&path).spawn();
    }

    fn show_download(&mut self, id: u64) {
        if let Some(path) = self.downloads.path(id) {
            // Explorer needs the path quoted as one argument, which plain arg() would not do for spaces.
            let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", path.display())).spawn();
        }
    }

    /// Answers held navigations whose headers have arrived.
    fn answer_probes(&mut self) {
        while let Ok((token, probe)) = self.probes.1.try_recv() {
            let Some(held) = self.held.remove(&token) else { continue };
            if probe.file {
                held.request.deny();
                if let Ok(url) = Url::parse(&probe.url) {
                    let who = self.active;
                    self.page_download(who, url, held.referrer, Some(probe.name), held.clicked);
                }
            } else {
                held.request.allow();
            }
        }
    }

    /// Where the start page lives. It is rewritten on each use so it shows current bookmarks and history.
    fn home_page(&self) -> Url {
        let engine = omnibox::SEARCH_ENGINES
            .iter()
            .find(|(_, template)| *template == self.store.settings.search)
            .map_or("Custom", |(name, _)| name);
        let mut visits: Vec<&store::Visit> = self.store.history.iter().collect();
        visits.sort_by_key(|v| std::cmp::Reverse((v.count, v.time)));
        let top: Vec<Value> = visits
            .iter()
            .take(12)
            .map(|v| json!({"title": if v.title.is_empty() { &v.url } else { &v.title }, "url": v.url}))
            .collect();
        let bookmarks: Vec<Value> = self
            .store
            .bookmarks
            .iter()
            .take(12)
            .map(|b| json!({"title": if b.title.is_empty() { &b.url } else { &b.title }, "url": b.url}))
            .collect();
        let asleep: Vec<Value> = self
            .tabs
            .iter()
            .filter(|t| t.view.is_none() && !t.url.is_empty() && !self.is_home(&t.url))
            .map(|t| json!({"title": if t.title.is_empty() { &t.url } else { &t.title }, "url": t.url}))
            .collect();
        // "<" is escaped so no page title can close the script tag early.
        let mut data = json!({
            "search": self.store.settings.search,
            "engine": engine,
            "theme": self.store.settings.theme,
            "top": top,
            "bookmarks": bookmarks,
            "asleep": asleep,
            "layout": layout::load(&self.store.dir),
            // The search engine switcher: [name, template] pairs.
            "engines": omnibox::SEARCH_ENGINES.iter().map(|(name, template)| json!([name, template])).collect::<Vec<_>>(),
        });
        if let Some(src) = self.wallpaper_src() {
            data["wallpaperSrc"] = json!(src);
        }
        let data = data.to_string().replace('<', "\\u003c");
        let html = include_str!("home.html").replacen("/*DATA*/null", &data, 1);
        let path = self.store.dir.join("home.html");
        let _ = std::fs::write(&path, html);
        Url::from_file_path(&path).unwrap_or_else(|_| blank())
    }

    fn is_home(&self, url: &str) -> bool {
        Url::parse(url).is_ok_and(|u| u.scheme() == "file" && u.path() == *self.shared.home_path.borrow())
    }

    /// Where the Settings tab lives: the toolbar page with a marker that tells it to show Settings full-page.
    fn settings_page(&self) -> Url {
        let html = include_str!("ui.html").replacen("<head>", "<head><script>window.VOLO_TAB = \"settings\";</script>", 1);
        let path = self.store.dir.join(SETTINGS_FILE);
        let _ = std::fs::write(&path, html);
        Url::from_file_path(&path).unwrap_or_else(|_| blank())
    }

    fn is_settings(&self, url: &str) -> bool {
        Url::parse(url).ok().and_then(|u| u.to_file_path().ok()).is_some_and(|p| p == self.store.dir.join(SETTINGS_FILE))
    }

    /// Selects the open Settings tab, or opens one. Settings is never a panel over another page.
    fn open_settings(&mut self) {
        let existing = self.tabs.iter().find(|t| self.is_settings(&t.url)).map(|t| t.id);
        match existing {
            Some(id) => self.select(id),
            None => {
                let url = self.settings_page();
                self.open_tab(Some(url), true);
            }
        }
    }

    fn settings_panel(&self) -> Value {
        json!({"name": "settings", "items": [], "settings": self.store.settings, "engines": omnibox::SEARCH_ENGINES})
    }

    /// The card's place in the window, in physical pixels: under the toolbar, at the right edge.
    fn menu_rect(&self) -> (i32, i32, u32, u32) {
        let window = self.window.inner_size();
        let scale = self.scale();
        let width = (MENU_WIDTH * scale).round() as u32;
        let height = (MENU_HEIGHT * scale).round() as u32;
        let (_, top) = self.page_origin();
        let x = (window.width as i32 - width as i32 - (8.0 * scale).round() as i32).max(0);
        let y = top as i32 + (4.0 * scale).round() as i32;
        (x, y, width, height)
    }

    fn menu_hit(&self) -> bool {
        if !self.menu_open {
            return false;
        }
        let (x, y, width, height) = self.menu_rect();
        let (cx, cy) = (self.cursor.0, self.cursor.1);
        cx >= f64::from(x) && cy >= f64::from(y) && cx < f64::from(x + width as i32) && cy < f64::from(y + height as i32)
    }

    fn toggle_menu(&mut self) {
        if self.menu_open { self.close_menu() } else { self.open_menu() }
    }

    fn open_menu(&mut self) {
        if self.menu.is_none() {
            let (_, _, width, height) = self.menu_rect();
            let ctx = Rc::new(self.screen.offscreen_context(winit::dpi::PhysicalSize::new(width, height)));
            let ui_source = include_str!("ui.html").replacen("<head>", "<head><script>window.VOLO_TAB = \"menu\";</script>", 1);
            let path = self.store.dir.join(MENU_FILE);
            if std::fs::write(&path, ui_source).is_err() {
                self.notify("The menu could not be opened.".to_owned());
                return;
            }
            let view = WebViewBuilder::new(&self.servo, ctx.clone())
                .hidpi_scale_factor(Scale::new(self.window.scale_factor() as f32))
                .url(Url::from_file_path(&path).unwrap_or_else(|_| blank()))
                .delegate(Rc::new(Delegate { who: MENU, view_gen: 0, shared: self.shared.clone() }))
                .build();
            view.show();
            self.menu = Some(view);
            self.menu_ctx = Some(ctx);
        }
        self.menu_open = true;
        self.dirty = true;
        self.window.request_redraw();
    }

    fn close_menu(&mut self) {
        if !self.menu_open {
            return;
        }
        self.menu_open = false;
        self.menu_over = false;
        self.dirty = true;
        self.window.request_redraw();
    }

    /// A message from the menu's page. Only the commands it needs are run; a tool or a panel closes it.
    fn menu_command(&mut self, text: &str) {
        let Ok(command) = serde_json::from_str::<Value>(text) else { return };
        let name = command["cmd"].as_str().unwrap_or_default();
        if name == "ready" {
            self.dirty = true;
        } else if name == "escape" {
            self.close_menu();
        } else if name == "panel" && command["name"] == "ask" {
            // A question is never opened from the menu.
        } else if MENU_COMMANDS.contains(&name) {
            let closes = matches!(name, "tool" | "panel" | "menu");
            self.command(command);
            if closes {
                self.close_menu();
            }
        }
    }

    /// Stores a theme from the Customise page. `null` resets it and deletes the wallpaper copy.
    fn set_theme(&mut self, theme: Value) {
        if theme.is_null() {
            theme::remove_wallpaper(&self.store.dir);
        }
        self.store.settings.theme = theme;
        self.store.save_settings();
        self.dirty = true;
    }

    /// The custom wallpaper as a data URL, when the theme uses one.
    fn wallpaper_src(&self) -> Option<String> {
        if self.store.settings.theme["wallpaper"]["kind"] != "custom" {
            return None;
        }
        theme::wallpaper_data_url(&self.store.dir)
    }

    /// Opens the picker, then stores a resized copy as the wallpaper. Cancel changes nothing.
    fn pick_wallpaper(&mut self) {
        let extensions = ["png", "jpg", "jpeg", "webp"].map(String::from);
        let Some(paths) = win::open_files(self.hwnd, false, &extensions) else { return };
        let Some(path) = paths.first() else { return };
        let too_big = std::fs::metadata(path).map_or(true, |m| m.len() > theme::MAX_SOURCE_BYTES);
        if too_big {
            self.notify("That image is larger than 8 MB");
            return;
        }
        let Ok(source) = std::fs::read(path) else {
            self.notify("That image could not be read");
            return;
        };
        let encoded = match theme::encode_wallpaper(&source) {
            Ok(encoded) => encoded,
            Err(message) => {
                self.notify(message);
                return;
            }
        };
        if theme::save_wallpaper(&self.store.dir, &encoded).is_err() {
            self.notify("The wallpaper could not be saved");
            return;
        }
        let mut next = theme::sanitize(&self.store.settings.theme);
        if next.is_null() {
            next = json!({});
        }
        let mut wallpaper = next.get("wallpaper").cloned().unwrap_or_else(|| json!({}));
        wallpaper["kind"] = json!("custom");
        next["wallpaper"] = wallpaper;
        self.set_theme(theme::sanitize(&next));
        // The new image is sent with the next state, once.
        self.wallpaper_sent = false;
    }

    // ---- Events from the engine ----

    /// A second launch: open its address in a new tab, then bring the window to the front.
    fn take_requests(&mut self) {
        while let Ok(address) = self.requests.try_recv() {
            if self.window.is_minimized() == Some(true) {
                self.window.set_minimized(false);
            }
            self.window.focus_window();
            if let Some(url) = omnibox::resolve(&address, &self.store.settings.search) {
                self.open_tab(Some(url), true);
            }
        }
    }

    fn pump(&mut self) {
        self.take_requests();
        self.servo.spin_event_loop();
        loop {
            let next = self.shared.queue.borrow_mut().pop_front();
            let Some((who, event)) = next else { break };
            self.handle(who, event);
        }
        self.answer_probes();
        for notice in self.downloads.poll() {
            self.notify(notice.text);
        }
        if self.downloads.take_dirty() {
            self.store.save_downloads(&self.downloads.records());
        }
        // Progress is only drawn while a transfer runs. Idle browsers do no download work.
        if self.downloads.active() {
            self.dirty = true;
        }
        self.push_state();
    }

    fn handle(&mut self, who: u64, event: Event) {
        if who == MENU {
            // The menu page only talks through its messages; its other events are not tab events.
            if let Event::PageCommand(text) = event {
                self.menu_command(&text);
            }
            return;
        }
        match event {
            Event::Command(command) => self.command(command),
            Event::Shot(result) => self.shot_done(result),
            Event::LoadFailed(kind, url) => self.show_error(who, kind, &url),
            Event::PageCommand(text) => {
                // The start page's Customise button. Any other page's message is ignored.
                let from_start_page = who == self.active && self.tab_url(who).is_some_and(|u| self.is_home(&u));
                if from_start_page && let Ok(command) = serde_json::from_str::<Value>(&text) {
                    if command["cmd"] == "panel" && command["name"] == "customise" {
                        self.command(command);
                    } else if command["cmd"] == "search_engine" {
                        // The switcher on the start page. Only a built-in engine or a web address
                        // with %s in it is accepted.
                        if let Some(template) = command["value"].as_str().filter(|t| valid_search_template(t)) {
                            self.store.settings.search = template.to_owned();
                            self.store.save_settings();
                            // Rewrites the start page file, so a restored start page shows the new engine.
                            let _ = self.home_page();
                            self.dirty = true;
                        }
                    } else if command["cmd"] == "layout" {
                        // The widget layout is saved only from the active start page.
                        if let Err(message) = layout::save(&self.store.dir, &command["layout"]) {
                            self.notify(message);
                        }
                    }
                }
                // The Settings tab: its own page only, and only the commands it needs. "ready" asks for its state.
                let from_settings = who == self.active && self.tab_url(who).is_some_and(|u| self.is_settings(&u));
                if from_settings && let Ok(command) = serde_json::from_str::<Value>(&text) {
                    let name = command["cmd"].as_str().unwrap_or_default();
                    if name == "ready" {
                        self.dirty = true;
                    } else if name == "panel" && command["name"] == "ask" {
                        // A question is never opened from the Settings tab.
                    } else if name == "layout" {
                        if let Err(message) = layout::save(&self.store.dir, &command["layout"]) {
                            self.notify(message);
                        }
                    } else if SETTINGS_COMMANDS.contains(&name) {
                        self.command(command);
                    }
                }
            }
            Event::Console(line) => {
                if who == UI {
                    eprintln!("toolbar: {line}");
                } else {
                    test::log(&format!("console {line}"));
                }
            }
            Event::Cursor(cursor) => {
                if (who == UI) == self.over_ui {
                    self.window.set_cursor(cursor_icon(cursor));
                    self.window.set_cursor_visible(cursor != Cursor::None);
                }
            }
            // The browser's own error page is a data URL. The tab keeps the address that failed.
            Event::Url(url) if who != UI && url.scheme() == "data" => {}
            Event::Url(url) if who != UI => {
                if url.scheme() == "file" {
                    self.shared.file_pages.borrow_mut().insert(who);
                } else {
                    self.shared.file_pages.borrow_mut().remove(&who);
                }
                let text = url.to_string();
                let host = url.host_str().map(str::to_owned);
                let zoom = host.and_then(|h| self.store.settings.zoom.get(&h).copied()).unwrap_or(1.0);
                if let Some(tab) = self.tab(who) {
                    tab.url = text.clone();
                    tab.auto_downloads = 0;
                    if let Some(view) = &tab.view
                        && (view.page_zoom() - zoom).abs() > 0.01
                    {
                        view.set_page_zoom(zoom);
                    }
                }
                self.store.visit(&text);
                self.dirty = true;
            }
            Event::Title(title) if who != UI => {
                if let Some(tab) = self.tab(who) {
                    test::log(&format!("title:{title}"));
                    tab.title = title.clone();
                    let url = tab.url.clone();
                    self.store.set_title(&url, &title);
                    self.dirty = true;
                }
            }
            Event::Load(status) if who != UI => {
                if status == LoadStatus::Complete {
                    self.flush_due = true;
                }
                if let Some(tab) = self.tab(who) {
                    tab.loading = status != LoadStatus::Complete;
                    if status == LoadStatus::Complete {
                        tab.fresh = false;
                    }
                    // A new document starts with a fresh dialog allowance. Changing the address with
                    // history.pushState does not, which is the loop this guards against.
                    if status == LoadStatus::Started {
                        tab.dialogs = 0;
                    }
                    if status == LoadStatus::Complete
                        && is_google_search(&tab.url)
                        && let Some(view) = &tab.view
                    {
                        view.evaluate_javascript(include_str!("google.js"), |_| {});
                    }
                    self.dirty = true;
                }
            }
            Event::Status(status) if who == self.active => {
                self.status = status;
                self.dirty = true;
            }
            Event::Playing(playing) => {
                if let Some(tab) = self.tab(who) {
                    tab.playing = playing;
                    self.dirty = true;
                }
            }
            Event::Crashed(reason) => {
                eprintln!("page crashed: {reason}");
                if let Some(tab) = self.tab(who) {
                    tab.crashed = true;
                    tab.loading = false;
                    self.dirty = true;
                }
            }
            Event::Closed => {
                if who != UI {
                    self.close(who);
                }
            }
            Event::Fullscreen(full) if who == self.active => self.set_fullscreen(full),
            Event::Credentials(origin, found) => self.keep_login(&origin, &found),
            Event::Found(count) => self.run_ui(&format!("ui.findCount({})", json!(count))),
            Event::Navigate(request) => {
                if who == UI {
                    // The toolbar page never goes anywhere but itself.
                    if request.url.scheme() == "file" && !self.ui_ready {
                        request.allow();
                    } else {
                        request.deny();
                    }
                } else if is_network_file(&request.url)
                    || (request.url.scheme() == "file" && !self.shared.file_pages.borrow().contains(&who))
                {
                    // A web page cannot open a local file or a network share.
                    request.deny();
                } else if download::is_file_link(&request.url) {
                    let url = request.url.clone();
                    request.deny();
                    let (referrer, clicked) = (self.tab_url(who), self.clicked());
                    self.page_download(who, url, referrer, None, clicked);
                } else if download::may_be_file(&request.url) && !self.same_page(who, &request.url) {
                    self.hold_navigation(who, request);
                } else {
                    request.allow();
                }
            }
            Event::Create(request) => self.open_popup(who, request),
            Event::Control(control) => self.control(who, control),
            Event::Permission(request) => self.permission(who, request),
            Event::Login(request) => {
                if who == self.active {
                    self.ask = Some(Ask::Login(request));
                    self.panel = None;
                    self.set_panel(Some("ask"));
                }
            }
            Event::Unload(request) => request.allow(),
            _ => {}
        }
    }

    fn open_popup(&mut self, opener: u64, request: CreateNewWebViewRequest) {
        // A page opening windows in a loop gets cut off.
        // Only a click or key press the user just made may open a window. A page acting alone is refused.
        let now = Instant::now();
        self.popups.retain(|t| now - *t < Duration::from_secs(10));
        let origin = self.origin_of(opener);
        if opener == UI || !self.clicked() || self.popups.len() >= 5 {
            self.notify(format!("Blocked a pop-up from {origin}"));
            return;
        }
        self.popups.push_back(now);
        let id = self.next_id;
        self.next_id += 1;
        let view_gen = next_view_gen();
        self.shared.live.borrow_mut().insert(id, view_gen);
        let view = request
            .builder(self.page.clone())
            .hidpi_scale_factor(Scale::new(self.scale() as f32))
            .delegate(Rc::new(Delegate { who: id, view_gen, shared: self.shared.clone() }))
            .clipboard_delegate(self.clipboard.clone())
            .user_content_manager(self.user_scripts.clone())
            .build();
        self.prepare(&view, Theme::Light);
        // The address is empty until the page loads, so the title says who opened it.
        let mut tab = Tab::new(id, String::new(), format!("Pop-up from {origin}"));
        tab.view = Some(view);
        tab.fresh = true;
        let after = self.tabs.iter().position(|t| t.id == opener).map_or(self.tabs.len(), |i| i + 1);
        self.tabs.insert(after, tab);
        self.select(id);
    }

    /// The origin of a tab's page, as the user would name it.
    fn origin_of(&self, who: u64) -> String {
        self.tabs
            .iter()
            .find(|t| t.id == who)
            .and_then(|t| Url::parse(&t.url).ok())
            .map(|u| u.origin())
            .filter(|origin| origin.is_tuple())
            .map_or_else(|| "this page".into(), |origin| origin.ascii_serialization())
    }

    fn permission(&mut self, who: u64, request: PermissionRequest) {
        let origin = self.tabs.iter().find(|t| t.id == who).and_then(|t| Url::parse(&t.url).ok()).map(|u| u.origin());
        // A request from a background tab, or from a page with no origin (such as a local file), is
        // refused without being saved: a saved answer would then apply to every later visit.
        let Some(origin) = origin.filter(|o| o.is_tuple()).filter(|_| who == self.active) else {
            request.deny();
            return;
        };
        let origin = origin.ascii_serialization();
        let feature = format!("{:?}", request.feature());
        let key = format!("{origin} {feature}");
        let allowed = match self.store.settings.permissions.get(&key) {
            Some(&allowed) => allowed,
            None => {
                let allowed = win::confirm(self.hwnd, "Permission", &format!("Allow {origin} to use: {feature}?"));
                self.store.settings.permissions.insert(key, allowed);
                self.store.save_settings();
                allowed
            }
        };
        if allowed { request.allow() } else { request.deny() }
    }

    /// Forgets every saved permission answer. Each site asks again.
    fn clear_permissions(&mut self) {
        if win::confirm(self.hwnd, "Permissions", "Forget every saved permission? Sites will ask again.") {
            self.store.settings.permissions.clear();
            self.store.save_settings();
            self.notify("Saved permissions cleared");
        }
    }

    fn control(&mut self, who: u64, control: EmbedderControl) {
        // A background tab cannot put dialogs over what you are doing. Its dialogs are answered with
        // "cancel" so the page does not wait for an answer that never comes.
        if who != self.active && who != UI {
            match control {
                EmbedderControl::SimpleDialog(dialog) => dialog.dismiss(),
                EmbedderControl::FilePicker(picker) => picker.dismiss(),
                EmbedderControl::ContextMenu(menu) => menu.dismiss(),
                _ => {}
            }
            return;
        }
        match control {
            EmbedderControl::ContextMenu(menu) => {
                let link = menu.element_info().link_url.clone();
                let image = menu.element_info().image_url.clone();
                let mut items = Vec::new();
                let mut actions = Vec::new();
                for item in menu.items() {
                    match item {
                        ContextMenuItem::Item { label, action, enabled } => {
                            let label = label.replace("Link in New View", "link in new tab").replace("Image in New View", "image in new tab");
                            items.push(win::MenuItem::Item { label, enabled: *enabled, checked: false });
                            actions.push(Some(*action));
                        }
                        ContextMenuItem::Separator => {
                            items.push(win::MenuItem::Separator);
                            actions.push(None);
                        }
                    }
                }
                let saves: Vec<(&str, Url)> = [("Save link as download", link), ("Save image", image)]
                    .into_iter()
                    .filter_map(|(label, url)| url.filter(|u| matches!(u.scheme(), "http" | "https")).map(|u| (label, u)))
                    .filter(|_| who != UI)
                    .collect();
                if !saves.is_empty() {
                    items.push(win::MenuItem::Separator);
                    for (label, _) in &saves {
                        items.push(win::MenuItem::Item { label: (*label).into(), enabled: true, checked: false });
                    }
                }
                match win::popup_menu(self.hwnd, &items) {
                    Some(i) if i < actions.len() => match actions[i] {
                        Some(action) => menu.select(action),
                        None => menu.dismiss(),
                    },
                    Some(i) => {
                        menu.dismiss();
                        if let Some((_, url)) = saves.get(i - actions.len() - 1) {
                            let referrer = self.tab_url(who);
                            self.start_download(url.clone(), referrer, None);
                        }
                    }
                    None => menu.dismiss(),
                }
            }
            EmbedderControl::SelectElement(select) => self.choose(select),
            EmbedderControl::FilePicker(mut picker) => {
                let extensions: Vec<String> = picker.filter_patterns().iter().map(|p| p.0.clone()).collect();
                if picker.select_directory() {
                    picker.dismiss();
                } else if let Some(paths) = win::open_files(self.hwnd, picker.allow_select_multiple(), &extensions) {
                    picker.select(&paths);
                    picker.submit();
                } else {
                    picker.dismiss();
                }
            }
            EmbedderControl::SimpleDialog(dialog) => {
                // The count resets only when a new page loads (see Event::Load), so a page cannot
                // loop alerts behind a modal box by changing its address.
                let origin = self.origin_of(who);
                let count = self.tab(who).map_or(0, |t| {
                    t.dialogs += 1;
                    t.dialogs
                });
                if count > 3 {
                    dialog.dismiss();
                    if count == 4 {
                        self.notify(format!("Blocked more dialogs from {origin}"));
                    }
                    return;
                }
                match dialog {
                    SimpleDialog::Alert(dialog) => {
                        win::alert(self.hwnd, &format!("{origin} says"), dialog.message());
                        dialog.confirm();
                    }
                    SimpleDialog::Confirm(dialog) => {
                        if win::confirm(self.hwnd, &format!("{origin} asks"), dialog.message()) {
                            dialog.confirm();
                        } else {
                            dialog.dismiss();
                        }
                    }
                    SimpleDialog::Prompt(dialog) => {
                        self.ask_origin = origin;
                        self.ask = Some(Ask::Prompt(dialog));
                        self.panel = None;
                        self.set_panel(Some("ask"));
                    }
                }
            }
            _ => {}
        }
    }

    fn choose(&mut self, mut select: SelectElement) {
        let chosen = select.selected_options();
        let mut items = Vec::new();
        let mut ids = Vec::new();
        for entry in select.options() {
            let (heading, options) = match entry {
                SelectElementOptionOrOptgroup::Option(option) => (None, std::slice::from_ref(option)),
                SelectElementOptionOrOptgroup::Optgroup { label, options } => (Some(label), options.as_slice()),
            };
            if let Some(label) = heading {
                items.push(win::MenuItem::Item { label: label.clone(), enabled: false, checked: false });
                ids.push(None);
            }
            for option in options {
                items.push(win::MenuItem::Item {
                    label: option.label.clone(),
                    enabled: !option.is_disabled,
                    checked: chosen.contains(&option.id),
                });
                ids.push(Some(option.id));
            }
        }
        if let Some(id) = win::popup_menu(self.hwnd, &items).and_then(|i| ids[i]) {
            select.select(vec![id]);
        }
        select.submit();
    }

    // ---- Window input ----

    fn over_page(&self) -> bool {
        let (left, top) = self.page_origin();
        let top = f64::from(top) + self.overlay * self.scale();
        self.panel.is_none() && self.cursor.0 >= f64::from(left) && self.cursor.1 >= top
    }

    fn shortcut(&self, key: &WinitKey, modifiers: ModifiersState) -> Option<Value> {
        let (ctrl, shift, alt) = (modifiers.control_key(), modifiers.shift_key(), modifiers.alt_key());
        let command = |name: &str| Some(json!({ "cmd": name }));
        let panel = |name: &str| Some(json!({"cmd": "panel", "name": name}));
        // AltGr arrives as Ctrl+Alt and types characters on many keyboards.
        if ctrl && alt {
            return None;
        }
        match key {
            WinitKey::Named(named) => match named {
                WinitNamed::Tab if ctrl => Some(json!({"cmd": "cycle", "by": if shift { -1 } else { 1 }})),
                WinitNamed::F4 if ctrl => command("close"),
                WinitNamed::F5 => command("reload"),
                WinitNamed::F6 => command("address"),
                WinitNamed::F11 => command("fullscreen"),
                WinitNamed::Home if alt => command("home"),
                WinitNamed::ArrowLeft if alt => command("back"),
                WinitNamed::ArrowRight if alt => command("forward"),
                WinitNamed::BrowserBack => command("back"),
                WinitNamed::BrowserForward => command("forward"),
                WinitNamed::Escape if self.panel.is_some() || self.fullscreen || (self.finding && !self.keys_to_ui) => {
                    command("escape")
                }
                _ => None,
            },
            WinitKey::Character(c) if ctrl => match c.to_lowercase().as_str() {
                "t" if shift => command("reopen"),
                "t" => command("new_tab"),
                "w" => command("close"),
                "l" if shift => command("fill_login"),
                "s" if shift => command("save_login"),
                "l" => command("address"),
                "r" => command("reload"),
                "d" => command("bookmark"),
                "h" => panel("history"),
                "j" => panel("downloads"),
                "o" if shift => panel("bookmarks"),
                "f" => command("find_open"),
                "+" | "=" => Some(json!({"cmd": "zoom", "by": 1})),
                "-" => Some(json!({"cmd": "zoom", "by": -1})),
                "0" => Some(json!({"cmd": "zoom", "by": 0})),
                digit @ ("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9") => {
                    Some(json!({"cmd": "nth", "by": digit.parse::<i64>().unwrap_or(1)}))
                }
                _ => None,
            },
            WinitKey::Character(c) if alt && c.eq_ignore_ascii_case("d") => command("address"),
            _ => None,
        }
    }

    /// Ctrl+C, X and V become editing actions, which is how the engine reaches the clipboard.
    fn editing_action(&self, key: &WinitKey) -> Option<ClipboardAction> {
        if !self.modifiers.control_key() || self.modifiers.alt_key() {
            return None;
        }
        match key {
            WinitKey::Character(c) => match c.to_lowercase().as_str() {
                "c" => Some(ClipboardAction::Copy),
                "x" => Some(ClipboardAction::Cut),
                "v" => Some(ClipboardAction::Paste),
                _ => None,
            },
            _ => None,
        }
    }

    fn window_event(&mut self, event: WindowEvent) {
        match &event {
            WindowEvent::CloseRequested => {
                self.quit = true;
                return;
            }
            WindowEvent::Resized(_) => {
                // A snap or a double-click on the edge changes maximised state without a command.
                self.dirty = true;
                return self.layout();
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                let scale = Scale::new(*scale_factor as f32);
                self.ui.set_hidpi_scale_factor(scale);
                for view in self.tabs.iter().filter_map(|t| t.view.as_ref()) {
                    view.set_hidpi_scale_factor(scale);
                }
                return self.layout();
            }
            WindowEvent::ThemeChanged(_) => {
                self.ui.notify_theme_change(theme_of(&self.window));
                return;
            }
            WindowEvent::RedrawRequested => return self.draw(),
            WindowEvent::Focused(focused) => {
                self.focused = *focused;
                self.game = false;
                self.apply_frame_rate();
                return;
            }
            // Minimised or covered: the toolbar pauses its spinner and download rings.
            WindowEvent::Occluded(hidden) => {
                if self.ui_ready {
                    self.run_ui(&format!("ui.visible({})", !hidden));
                }
                // A minimised window draws nothing: stop the page's frames until it is back.
                if let Some(view) = self.view() {
                    if *hidden { view.hide() } else { view.show() }
                }
                if !hidden {
                    self.dirty = true;
                }
                return;
            }
            WindowEvent::ModifiersChanged(new) => {
                self.modifiers = new.state();
                // Both views need to know, whichever has the keys.
                self.input.forward(&event, &self.ui);
                return;
            }
            WindowEvent::KeyboardInput { event: key, is_synthetic: false, .. } => {
                if key.state == ElementState::Pressed {
                    self.last_input = Instant::now();
                    if let Some(command) = self.shortcut(&key.logical_key, self.modifiers) {
                        return self.command(command);
                    }
                    if let Some(action) = self.editing_action(&key.logical_key) {
                        let target = if self.keys_to_ui { Some(&self.ui) } else { self.view() };
                        if let Some(view) = target {
                            view.notify_input_event(InputEvent::EditingAction(action));
                        }
                        return;
                    }
                }
            }
            WindowEvent::KeyboardInput { .. } => return,
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = (position.x, position.y);
                let was_over_menu = self.menu_over;
                self.menu_over = self.menu_hit();
                if was_over_menu && !self.menu_over && let Some(menu) = self.menu.as_ref() {
                    self.input.forward(&WindowEvent::CursorLeft { device_id: winit::event::DeviceId::dummy() }, menu);
                }
                let over_ui = !self.over_page();
                if over_ui != self.over_ui {
                    let left = WindowEvent::CursorLeft { device_id: winit::event::DeviceId::dummy() };
                    let old = if self.over_ui { Some(&self.ui) } else { self.view() };
                    if let Some(view) = old {
                        self.input.forward(&left, view);
                    }
                    self.over_ui = over_ui;
                }
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button, .. } => {
                self.last_input = Instant::now();
                // A click outside the card closes it; the click still goes where it was aimed.
                if self.menu_open && !self.menu_hit() {
                    self.close_menu();
                }
                match button {
                    MouseButton::Back => return self.command(json!({"cmd": "back"})),
                    MouseButton::Forward => return self.command(json!({"cmd": "forward"})),
                    _ => {}
                }
                if self.over_ui {
                    self.focus_ui();
                } else {
                    self.focus_page();
                }
            }
            WindowEvent::MouseInput { button: MouseButton::Back | MouseButton::Forward, .. } => return,
            WindowEvent::MouseWheel { delta, .. } if self.modifiers.control_key() => {
                let up = match delta {
                    winit::event::MouseScrollDelta::LineDelta(_, y) => *y > 0.0,
                    winit::event::MouseScrollDelta::PixelDelta(d) => d.y > 0.0,
                };
                return self.command(json!({"cmd": "zoom", "by": if up { 1 } else { -1 }}));
            }
            _ => {}
        }
        let keys = matches!(event, WindowEvent::KeyboardInput { .. });
        // Mouse events over the card go to the menu's page, with its own top left corner as the origin.
        if self.menu_over && !keys && let Some(menu) = self.menu.as_ref() {
            let (x, y, _, _) = self.menu_rect();
            match event {
                WindowEvent::CursorMoved { device_id, position } => {
                    let position = winit::dpi::PhysicalPosition::new(position.x - f64::from(x), position.y - f64::from(y));
                    self.input.forward(&WindowEvent::CursorMoved { device_id, position }, menu);
                }
                other => self.input.forward(&other, menu),
            }
            return;
        }
        let to_ui = if keys { self.keys_to_ui } else { self.over_ui };
        if to_ui {
            self.input.forward(&event, &self.ui);
        } else if let Some(view) = self.view() {
            // The page counts from its own top left corner.
            match event {
                WindowEvent::CursorMoved { device_id, position } => {
                    let (left, top) = self.page_origin();
                    let position = winit::dpi::PhysicalPosition::new(position.x - f64::from(left), position.y - f64::from(top));
                    self.input.forward(&WindowEvent::CursorMoved { device_id, position }, view);
                }
                other => self.input.forward(&other, view),
            }
        }
    }

    fn draw(&mut self) {
        let window = self.window.inner_size();
        if window.width == 0 || window.height == 0 {
            return;
        }
        let (left, top) = self.page_origin();
        let size = self.page_size();
        let show_page = self.panel.is_none();
        let chrome_visible = !self.fullscreen || self.panel.is_some();
        // The toolbar is painted only when its own page has a new frame; a page frame alone does not
        // repaint it.
        if chrome_visible && self.shared.ui_frame.replace(false) {
            self.ui.paint();
        }
        if show_page && let Some(view) = self.view() {
            view.paint();
        }
        if self.menu_open && let Some(menu) = self.menu.as_ref() {
            menu.paint();
        }
        if let Err(error) = self.screen.make_current() {
            eprintln!("cannot draw: {error:?}");
            return;
        }
        self.screen.prepare_for_rendering();
        let gl = self.screen.glow_gl_api();
        // GL counts rows from the bottom of the window.
        let rect = |x: u32, y_from_top: i32, width: u32, height: u32| {
            euclid::default::Rect::new(
                euclid::default::Point2D::new(x as i32, window.height as i32 - y_from_top - height as i32),
                euclid::default::Size2D::new(width as i32, height as i32),
            )
        };
        if chrome_visible && let Some(paint) = self.chrome.render_to_parent_callback() {
            paint(&gl, rect(0, 0, window.width, window.height));
        }
        if show_page && let Some(paint) = self.page.render_to_parent_callback() {
            // The suggestion list pushes the page down rather than resizing it.
            let shift = (self.overlay * self.scale()).round() as i32;
            paint(&gl, rect(left, top as i32 + shift, size.width, size.height));
        }
        // The tools card is painted over the page, in its own small view.
        if self.menu_open && let Some(ctx) = self.menu_ctx.as_ref() && let Some(paint) = ctx.render_to_parent_callback() {
            let (x, y, width, height) = self.menu_rect();
            paint(&gl, rect(x.max(0) as u32, y, width, height));
        }
        if let Some(path) = self.shot.take() {
            let all = DeviceIntRect::from_origin_and_size(
                DeviceIntPoint::new(0, 0),
                DeviceIntSize::new(window.width as i32, window.height as i32),
            );
            match self.screen.read_to_image(all).map(|image| image.save(&path)) {
                Some(Ok(())) => test::log(&format!("shot {}", path.display())),
                other => test::log(&format!("shot failed: {other:?}")),
            }
        }
        self.screen.present();
    }

    // ---- Timed work ----

    fn tick(&mut self) {
        if self.note.as_ref().is_some_and(|n| n.1.elapsed() > Duration::from_secs(4)) {
            self.note = None;
            self.dirty = true;
        }
        if self.last_save.elapsed() < Duration::from_secs(3) {
            return;
        }
        self.last_save = Instant::now();
        self.save();
        // Engine data (cookies, logins, HSTS) is written at most every 30 seconds, and only when a
        // page has finished loading since the last write.
        if self.flush_due && self.last_flush.is_none_or(|at| at.elapsed() >= Duration::from_secs(30)) {
            self.flush_state();
        }
        // Only looked at while the browser is not in front, on this existing timer.
        let game = !self.focused && self.store.settings.game_mode && win::game_in_front();
        if game != self.game {
            self.game = game;
            self.apply_frame_rate();
            self.dirty = true;
        }
        // In game mode background tabs sleep after a minute, whatever the setting says.
        let configured = u64::from(self.store.settings.sleep_minutes);
        let minutes = if self.game && configured > 0 { 1 } else { configured };
        if minutes > 0 {
            let exceptions = self.store.settings.sleep_exceptions.clone();
            for tab in &mut self.tabs {
                if tab.id != self.active
                    && !tab.playing
                    && tab.view.is_some()
                    && tab.seen.elapsed() > Duration::from_secs(minutes * 60)
                    && !is_excepted(&tab.url, &exceptions)
                {
                    self.shared.live.borrow_mut().remove(&tab.id);
                    tab.view = None;
                    tab.loading = false;
                    self.dirty = true;
                }
            }
            // Each awake tab holds its own engine process memory, so only a few stay awake.
            let awake = self.tabs.iter().filter(|t| t.view.is_some()).count();
            if awake > MAX_AWAKE {
                let mut candidates: Vec<(Instant, u64)> = self
                    .tabs
                    .iter()
                    .filter(|t| t.id != self.active && !t.playing && t.view.is_some() && !is_excepted(&t.url, &exceptions))
                    .map(|t| (t.seen, t.id))
                    .collect();
                candidates.sort();
                for (_, id) in candidates.into_iter().take(awake - MAX_AWAKE) {
                    if let Some(tab) = self.tabs.iter_mut().find(|t| t.id == id) {
                        self.shared.live.borrow_mut().remove(&tab.id);
                        tab.view = None;
                        tab.loading = false;
                        self.dirty = true;
                    }
                }
            }
        }
    }

    fn session(&self) -> Session {
        Session {
            tabs: self.tabs.iter().map(|t| SavedTab { url: t.url.clone(), title: t.title.clone() }).collect(),
            active: self.tabs.iter().position(|t| t.id == self.active).unwrap_or(0),
        }
    }

    fn save(&mut self) {
        self.store.save_history();
        let session = self.session();
        let text = json!(session).to_string();
        if text != self.saved_session && !session.tabs.is_empty() {
            self.store.save_session(&session);
            self.saved_session = text;
        }
    }
}

/// A bare host name: lower case, letters, digits, dots and hyphens. No scheme, path or port.
fn clean_host(raw: &str) -> Option<String> {
    let host = raw.trim().to_ascii_lowercase();
    let valid = !host.is_empty()
        && host.len() <= 253
        && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && !host.starts_with(['.', '-']);
    valid.then_some(host)
}

/// True when the address is on one of the listed hosts or a subdomain of one.
fn is_excepted(address: &str, hosts: &[String]) -> bool {
    Url::parse(address).ok().and_then(|u| u.host_str().map(str::to_ascii_lowercase)).is_some_and(|host| {
        hosts.iter().any(|h| host == *h || host.ends_with(&format!(".{h}")))
    })
}

fn is_google_search(address: &str) -> bool {
    Url::parse(address).is_ok_and(|url| {
        url.path() == "/search" && url.host_str().is_some_and(|host| host.starts_with("www.google."))
    })
}

fn blank() -> Url {
    Url::parse("about:blank").expect("constant URL")
}

fn theme_of(window: &Window) -> Theme {
    match window.theme() {
        Some(winit::window::Theme::Dark) => Theme::Dark,
        _ => Theme::Light,
    }
}

fn cursor_icon(cursor: Cursor) -> CursorIcon {
    match cursor {
        Cursor::Pointer => CursorIcon::Pointer,
        Cursor::Text => CursorIcon::Text,
        Cursor::VerticalText => CursorIcon::VerticalText,
        Cursor::Wait => CursorIcon::Wait,
        Cursor::Progress => CursorIcon::Progress,
        Cursor::Help => CursorIcon::Help,
        Cursor::Crosshair => CursorIcon::Crosshair,
        Cursor::Move => CursorIcon::Move,
        Cursor::Grab => CursorIcon::Grab,
        Cursor::Grabbing => CursorIcon::Grabbing,
        Cursor::NotAllowed => CursorIcon::NotAllowed,
        Cursor::ZoomIn => CursorIcon::ZoomIn,
        Cursor::ZoomOut => CursorIcon::ZoomOut,
        Cursor::EwResize | Cursor::ColResize | Cursor::EResize | Cursor::WResize => CursorIcon::EwResize,
        Cursor::NsResize | Cursor::RowResize | Cursor::NResize | Cursor::SResize => CursorIcon::NsResize,
        Cursor::NwseResize | Cursor::NwResize | Cursor::SeResize => CursorIcon::NwseResize,
        Cursor::NeswResize | Cursor::NeResize | Cursor::SwResize => CursorIcon::NeswResize,
        _ => CursorIcon::Default,
    }
}

struct App {
    waker: Waker,
    store: Option<Store>,
    open: Option<Url>,
    browser: Option<Browser>,
    script: test::Script,
    /// Addresses from second launches. Moved into the browser when it starts.
    requests: Option<mpsc::Receiver<String>>,
}

impl App {
    fn start(&mut self, event_loop: &ActiveEventLoop, mut store: Store) -> Browser {
        // Settings from an older version may hold the plain theme string; checked before use.
        store.settings.theme = theme::sanitize(&store.settings.theme);
        let attributes = Window::default_attributes()
            .with_title("Volo")
            .with_inner_size(winit::dpi::LogicalSize::new(1200.0, 800.0))
            .with_min_inner_size(winit::dpi::LogicalSize::new(500.0, 300.0))
            .with_decorations(!store.settings.custom_window);
        let window = Rc::new(event_loop.create_window(attributes).expect("window"));
        let hwnd = match window.window_handle().expect("window handle").as_raw() {
            RawWindowHandle::Win32(handle) => handle.hwnd.get(),
            _ => 0,
        };
        let size = window.inner_size();
        // Frame rate follows the monitor (or the setting) while in front; see `apply_frame_rate`.
        let frames = frame::FrameLimiter::new(60);
        let screen = Rc::new(
            WindowRenderingContext::new_with_refresh_driver(
                event_loop.display_handle().expect("display handle"),
                window.window_handle().expect("window handle"),
                size,
                Rc::new(frames.clone()),
            )
            .expect("rendering context"),
        );
        screen.make_current().expect("make current");
        let page = Rc::new(screen.offscreen_context(size));
        let chrome = Rc::new(screen.offscreen_context(size));

        let engine_dir = store.dir.join("engine");
        let _ = std::fs::create_dir_all(&engine_dir);
        let mut opts = Opts::default();
        opts.config_dir = Some(engine_dir);
        let mut preferences = Preferences::default();
        preferences.dom_indexeddb_enabled = true;
        preferences.dom_intersection_observer_enabled = true;
        preferences.dom_webgl2_enabled = true;
        preferences.dom_fontface_enabled = true;
        preferences.dom_notification_enabled = true;
        preferences.dom_offscreen_canvas_enabled = true;
        preferences.dom_permissions_enabled = true;
        preferences.dom_storage_manager_api_enabled = true;
        preferences.layout_css_columns_enabled = true;
        preferences.layout_css_container_queries_enabled = true;
        // Smaller pools and caches for a browser that runs beside games. Measure before going lower.
        // BROWSER_STOCK_PREFS=1 keeps the engine's own defaults instead, to test whether these
        // settings hide icons on some pages.
        if std::env::var_os("BROWSER_STOCK_PREFS").is_none() {
            preferences.layout_threads = 2;
            preferences.thread_pool_workers_max = 1;
            preferences.thread_pool_fallback_workers = 1;
            preferences.thread_pool_async_runtime_workers_max = 2;
            preferences.thread_pool_canvas_workers = 1;
            preferences.thread_pool_webrender_workers_max = 2;
            preferences.network_http_cache_size = 256;
            preferences.session_history_max_length = 5;
        }
        if store.settings.firefox_identity {
            // "... rv:153.0) Servo/0.9.0 Firefox/153.0" without the middle word.
            preferences.user_agent = preferences
                .user_agent
                .split(' ')
                .filter(|word| !word.starts_with("Servo/"))
                .collect::<Vec<_>>()
                .join(" ");
        }
        let agent = preferences.user_agent.clone();
        // Off in the engine by default. Without it, icons on many sites are solid boxes.
        stylo_static_prefs::set_pref!("layout.css.masking.enabled", true);
        // Also off by default, and common on current sites: :has(), :nth-child(of),
        // @property and system-ui fonts.
        stylo_static_prefs::set_pref!("layout.css.has-selector.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.nth-child-of.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.properties-and-values.enabled", true);
        stylo_static_prefs::set_pref!("layout.css.system-ui.enabled", true);
        let servo = ServoBuilder::default()
            .opts(opts)
            .preferences(preferences)
            .event_loop_waker(Box::new(self.waker.clone()))
            .build();
        // requestIdleCallback for pages: Servo 0.9 has none. Added to every web page before it runs.
        let user_scripts = Rc::new(UserContentManager::new(&servo));
        user_scripts.add_script(Rc::new(include_str!("../../patched/shims/idle-callback.js").into()));

        let shared = Rc::new(Shared {
            live: RefCell::new(std::collections::HashMap::new()),
            queue: RefCell::new(VecDeque::new()),
            blocker: Blocker::load(&store.dir.join("blocklist.txt")),
            block_ads: Cell::new(store.settings.block_ads),
            window: window.clone(),
            file_pages: RefCell::new(HashSet::new()),
            ui_frame: Cell::new(true),
            home_path: RefCell::new(
                Url::from_file_path(store.dir.join("home.html")).map(|u| u.path().to_owned()).unwrap_or_default(),
            ),
            settings_path: RefCell::new(
                Url::from_file_path(store.dir.join(SETTINGS_FILE)).map(|u| u.path().to_owned()).unwrap_or_default(),
            ),
            menu_path: RefCell::new(
                Url::from_file_path(store.dir.join(MENU_FILE)).map(|u| u.path().to_owned()).unwrap_or_default(),
            ),
        });
        let saved_downloads = std::mem::take(&mut store.downloads);
        // Workers call this when they finish. A mutex makes the waker safe to share between threads.
        let downloads_waker = Mutex::new(self.waker.clone());
        let downloads_wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            if let Ok(waker) = downloads_waker.lock() {
                waker.wake();
            }
        });
        let clipboard = Rc::new(Clipboard(hwnd, std::env::var_os("BROWSER_TEST")
            .filter(|_| std::env::var_os("BROWSER_TEST_CLIPBOARD").is_none())
            .map(|_| RefCell::default())));

        // The toolbar page is written to the profile folder and loaded from there.
        let ui_file = store.dir.join("ui.html");
        std::fs::write(&ui_file, include_str!("ui.html")).expect("write ui.html");
        let ui = WebViewBuilder::new(&servo, chrome.clone())
            .hidpi_scale_factor(Scale::new(window.scale_factor() as f32))
            .url(Url::from_file_path(&ui_file).expect("profile path"))
            .delegate(Rc::new(Delegate { who: UI, view_gen: 0, shared: shared.clone() }))
            .clipboard_delegate(clipboard.clone())
            .build();
        ui.notify_theme_change(theme_of(&window));
        ui.show();

        let session = if store.settings.restore_session { store.session() } else { Session::default() };
        let mut browser = Browser {
            user_scripts,
            tabs: Vec::new(),
            ui,
            closed: Vec::new(),
            ask: None,
            shared,
            servo,
            window,
            hwnd,
            screen,
            page,
            chrome,
            vault: vault::Vault::open(&store.dir),
            store,
            clipboard,
            agent,
            waker: self.waker.clone(),
            input: input::Input::default(),
            modifiers: ModifiersState::empty(),
            active: 0,
            next_id: 1,
            cursor: (0.0, 0.0),
            over_ui: false,
            menu: None,
            menu_ctx: None,
            menu_open: false,
            menu_over: false,
            keys_to_ui: false,
            ui_ready: false,
            dirty: true,
            panel: None,
            overlay: 0.0,
            fullscreen: false,
            frames,
            focused: true,
            game: false,
            mini: false,
            normal_size: None,
            flush_due: false,
            last_flush: None,
            finding: false,
            status: None,
            note: None,
            downloads: download::Manager::new(saved_downloads, downloads_wake),
            held: HashMap::new(),
            probes: mpsc::channel(),
            requests: self.requests.take().unwrap_or_else(|| mpsc::channel().1),
            last_input: Instant::now() - CLICK_WINDOW,
            popups: VecDeque::new(),
            last_save: Instant::now(),
            saved_session: String::new(),
            wallpaper_sent: false,
            ask_origin: String::new(),
            shot: None,
            quit: false,
        };
        browser.layout();
        // Restored tabs stay asleep until you click them.
        let active = session.active.min(session.tabs.len().saturating_sub(1));
        for tab in session.tabs {
            let id = browser.next_id;
            browser.next_id += 1;
            browser.tabs.push(Tab::new(id, tab.url, tab.title));
        }
        if browser.vault.locked() {
            // Shown once at start: the saved passwords look empty, but the file is kept untouched.
            browser.notify("Saved passwords could not be read. They are kept on disk and not overwritten.");
        }
        if let Some(url) = self.open.take() {
            browser.open_tab(Some(url), true);
        } else if let Some(id) = browser.tabs.get(active).map(|t| t.id) {
            browser.select(id);
        } else {
            let url = browser.home_page();
            browser.open_tab(Some(url), true);
        }
        // A restored start page reads home.html from disk, so write it from the current settings now.
        let _ = browser.home_page();
        browser
    }

    fn after(&mut self, event_loop: &ActiveEventLoop) {
        let Some(browser) = &mut self.browser else { return };
        browser.pump();
        if browser.quit {
            // Running transfers stop and are saved as paused, so they can be resumed next time.
            browser.downloads.shutdown();
            browser.store.save_downloads(&browser.downloads.records());
            browser.save();
            browser.flush_state();
            // Dropping the browser shuts the engine down, which writes cookies to disk.
            browser.shared.queue.borrow_mut().clear();
            self.browser = None;
            event_loop.exit();
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(store) = self.store.take() {
            self.browser = Some(self.start(event_loop, store));
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, _: ()) {
        self.after(event_loop);
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if let Some(browser) = &mut self.browser {
            browser.window_event(event);
        }
        self.after(event_loop);
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if let Some(browser) = &mut self.browser {
            self.script.run(browser);
            browser.tick();
        }
        self.after(event_loop);
        // A running download redraws its progress four times a second. Idle, the browser sleeps for a second.
        let busy = self.browser.as_ref().is_some_and(|b| b.downloads.active());
        let wait = if self.script.pending() {
            50
        } else if busy {
            250
        } else {
            1000
        };
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(wait)));
    }
}

/// The video downloader needs GLib's TLS module for https. We ship it next to the program.
fn use_bundled_tls_module() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(dir) = exe.parent() else { return };
    // SAFETY: called first thing in main, before any other thread exists.
    unsafe { std::env::set_var("GIO_EXTRA_MODULES", dir.join("gio-modules")) };
}

/// %APPDATA%\Volo. The first run after the rename copies %APPDATA%\Browser into it. The old folder
/// is never deleted. The copy goes to a temporary folder first, so an interrupted copy is retried
/// on the next start instead of leaving a half-filled profile.
fn app_profile() -> PathBuf {
    let base = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_else(|| ".".into()));
    let volo = base.join("Volo");
    let old = base.join("Browser");
    if !volo.exists() && old.exists() {
        let temp = base.join("Volo.copying");
        let _ = std::fs::remove_dir_all(&temp);
        match copy_tree(&old, &temp).and_then(|()| std::fs::rename(&temp, &volo)) {
            Ok(()) => {}
            Err(error) => {
                eprintln!("could not copy the old profile: {error}");
                let _ = std::fs::remove_dir_all(&temp);
            }
        }
    }
    volo
}

fn copy_tree(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

fn main() {
    use_bundled_tls_module();
    let profile = std::env::var_os("BROWSER_PROFILE").map(PathBuf::from).unwrap_or_else(app_profile);
    std::fs::create_dir_all(&profile).expect("profile folder");
    // Two copies writing one profile would lose data, so the first one locks it.
    let _lock = {
        use std::os::windows::fs::OpenOptionsExt;
        match std::fs::OpenOptions::new().create(true).append(true).share_mode(0).open(profile.join("lock")) {
            Ok(file) => file,
            Err(_) => {
                // The running copy opens the address in a new tab and comes to the front.
                let address = std::env::args().nth(1).unwrap_or_default();
                if !instance::hand_over(&profile, &address) {
                    win::alert(0, "Volo", "Volo is already running.");
                }
                return;
            }
        }
    };
    rustls::crypto::aws_lc_rs::default_provider().install_default().expect("crypto provider");
    // "Clear site data" asked for IndexedDB to go. The engine holds it open, so it goes before the engine starts.
    let marker = profile.join("clear-storage-on-start");
    if marker.exists() {
        let _ = std::fs::remove_dir_all(profile.join("engine").join("clientstorage"));
        let _ = std::fs::remove_file(&marker);
    }
    let store = Store::open(profile);
    let open = std::env::args()
        .nth(1)
        .and_then(|text| omnibox::resolve(&text, &store.settings.search));
    let event_loop = EventLoop::new().expect("event loop");
    let waker = Waker(event_loop.create_proxy());
    // Requests from second launches are read on a listener thread, then handed to the window.
    let (requests_tx, requests_rx) = mpsc::channel::<String>();
    let wake = event_loop.create_proxy();
    let dir = store.dir.clone();
    let listen_dir = dir.clone();
    instance::listen(&listen_dir, move || {
        for address in instance::take_requests(&dir) {
            let _ = requests_tx.send(address);
        }
        let _ = wake.send_event(());
    });
    let mut app = App {
        waker,
        store: Some(store),
        open,
        browser: None,
        script: test::Script::from_env(),
        requests: Some(requests_rx),
    };
    event_loop.run_app(&mut app).expect("run");
}

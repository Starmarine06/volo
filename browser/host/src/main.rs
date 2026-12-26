//! A minimal window around the patched engine. Prints title changes so tests can read them.
mod input;

use std::cell::OnceCell;
use std::rc::Rc;

use euclid::Scale;
use servo::{
    ConsoleLogLevel, EventLoopWaker, Preferences, RenderingContext, Servo, ServoBuilder,
    UserContentManager, UserScript, WebView,
    WebViewBuilder, WebViewDelegate, WindowRenderingContext,
};
use url::Url;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use winit::window::{Window, WindowId};

struct State {
    window: Window,
    servo: Servo,
    context: Rc<WindowRenderingContext>,
    webview: OnceCell<WebView>,
    input: input::Input,
}

impl WebViewDelegate for State {
    fn show_console_message(&self, _: WebView, level: ConsoleLogLevel, message: String) {
        println!("console {level:?}: {message}");
    }
    fn notify_new_frame_ready(&self, _: WebView) {
        self.window.request_redraw();
    }
    fn notify_page_title_changed(&self, _: WebView, title: Option<String>) {
        println!("title:{}", title.unwrap_or_default());
    }
}

#[derive(Clone)]
struct Waker(EventLoopProxy<()>);

impl EventLoopWaker for Waker {
    fn clone_box(&self) -> Box<dyn EventLoopWaker> {
        Box::new(self.clone())
    }
    fn wake(&self) {
        // Fails only while the app is shutting down.
        let _ = self.0.send_event(());
    }
}

struct App {
    waker: Waker,
    url: Url,
    state: Option<Rc<State>>,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.state.is_some() {
            return;
        }
        let window = event_loop
            .create_window(Window::default_attributes().with_title("engine-host"))
            .expect("window");
        let context = Rc::new(
            WindowRenderingContext::new(
                event_loop.display_handle().expect("display handle"),
                window.window_handle().expect("window handle"),
                window.inner_size(),
            )
            .expect("rendering context"),
        );
        context.make_current().expect("make current");
        let mut preferences = Preferences::default();
        preferences.dom_indexeddb_enabled = true;
        preferences.dom_intersection_observer_enabled = true;
        preferences.dom_webgl2_enabled = true;
        // The rest of Servo's "experimental" set that ordinary sites expect.
        preferences.dom_async_clipboard_enabled = true;
        preferences.dom_fontface_enabled = true;
        preferences.dom_notification_enabled = true;
        preferences.dom_offscreen_canvas_enabled = true;
        preferences.dom_permissions_enabled = true;
        preferences.dom_storage_manager_api_enabled = true;
        preferences.layout_css_columns_enabled = true;
        preferences.layout_css_container_queries_enabled = true;
        // Some sites only let in browsers they know by name.
        if let Ok(agent) = std::env::var("ENGINE_UA") {
            preferences.user_agent = agent;
        }
        let servo = ServoBuilder::default()
            .preferences(preferences)
            .event_loop_waker(Box::new(self.waker.clone()))
            .build();
        let state = Rc::new(State {
            window,
            servo,
            context,
            webview: OnceCell::new(),
            input: input::Input::default(),
        });
        // Test hook: ENGINE_SCRIPT names a script to run in every page.
        let scripts = Rc::new(UserContentManager::new(&state.servo));
        if let Some(source) = std::env::var_os("ENGINE_SCRIPT").and_then(|path| std::fs::read_to_string(path).ok()) {
            scripts.add_script(Rc::new(UserScript::new(source, None)));
        }
        let webview = WebViewBuilder::new(&state.servo, state.context.clone())
            .user_content_manager(scripts)
            .hidpi_scale_factor(Scale::new(state.window.scale_factor() as f32))
            .url(self.url.clone())
            .delegate(state.clone())
            .build();
        let _ = state.webview.set(webview);
        self.state = Some(state);
    }

    fn user_event(&mut self, _: &ActiveEventLoop, _: ()) {
        if let Some(state) = &self.state {
            state.servo.spin_event_loop();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(state) = &self.state else { return };
        state.servo.spin_event_loop();
        let Some(webview) = state.webview.get() else { return };
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => webview.resize(size),
            WindowEvent::Focused(focused) => webview.set_focused(focused),
            WindowEvent::RedrawRequested => {
                webview.paint();
                state.context.present();
            }
            other => state.input.forward(&other, webview),
        }
    }
}

/// The video downloader needs GLib's TLS module for https. We ship it next to the program.
fn use_bundled_tls_module() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(dir) = exe.parent() else { return };
    // SAFETY: called first thing in main, before any other thread exists.
    unsafe { std::env::set_var("GIO_EXTRA_MODULES", dir.join("gio-modules")) };
}

fn main() {
    use_bundled_tls_module();
    rustls::crypto::aws_lc_rs::default_provider()
        .install_default()
        .expect("crypto provider");
    let url = std::env::args().nth(1).unwrap_or_else(|| "about:blank".into());
    let url = Url::parse(&url).expect("valid URL");
    let event_loop = EventLoop::new().expect("event loop");
    let waker = Waker(event_loop.create_proxy());
    let mut app = App { waker, url, state: None };
    event_loop.run_app(&mut app).expect("run");
}

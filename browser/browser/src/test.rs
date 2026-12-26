//! Scripted self-test. `BROWSER_TEST` names a file of JSON steps, one per line, and
//! `BROWSER_LOG` a file to report to. Neither is set in normal use.

use std::collections::VecDeque;
use std::io::Write;
use std::time::{Duration, Instant};

use serde_json::Value;
use winit::keyboard::ModifiersState;
use servo::{
    Code, DevicePoint, InputEvent, Key, KeyState, KeyboardEvent, Location, Modifiers, MouseButton,
    MouseButtonAction, MouseButtonEvent, MouseMoveEvent, NamedKey,
};

use crate::Browser;

pub fn log(line: &str) {
    let Some(path) = std::env::var_os("BROWSER_LOG") else { return };
    if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

#[derive(Default)]
pub struct Script {
    steps: VecDeque<Value>,
    wake_at: Option<Instant>,
}

impl Script {
    pub fn from_env() -> Self {
        let text = std::env::var_os("BROWSER_TEST").and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
        let steps = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).unwrap_or_else(|e| panic!("bad test step {l}: {e}")))
            .collect();
        Self { steps, wake_at: None }
    }

    pub fn pending(&self) -> bool {
        !self.steps.is_empty()
    }

    /// One step per call, so the engine gets to run in between.
    pub(crate) fn run(&mut self, browser: &mut Browser) {
        if !browser.ui_ready || self.wake_at.is_some_and(|t| Instant::now() < t) {
            return;
        }
        let Some(step) = self.steps.pop_front() else { return };
        let number = |key: &str| step[key].as_f64().unwrap_or(0.0);
        let string = |key: &str| step[key].as_str().unwrap_or_default().to_owned();
        self.wake_at = Some(Instant::now() + Duration::from_millis(100));
        match step["test"].as_str() {
            None => browser.command(step.clone()),
            Some("wait") => self.wake_at = Some(Instant::now() + Duration::from_millis(number("ms") as u64)),
            Some("shot") => {
                browser.shot = Some(string("path").into());
                browser.draw();
            }
            Some("eval") => {
                let target = string("target");
                let view = if target == "ui" { Some(&browser.ui) } else { browser.view() };
                if let Some(view) = view {
                    view.evaluate_javascript(string("js"), move |result| log(&format!("eval {target} {result:?}")));
                }
            }
            // A click at window coordinates in CSS pixels, routed like a real one.
            Some("click") => {
                let scale = browser.scale();
                let (x, y) = (number("x") * scale, number("y") * scale);
                browser.cursor = (x, y);
                // A scripted click is a user's click for the download rules.
                browser.last_input = Instant::now();
                browser.over_ui = !browser.over_page();
                let (left, top) = if browser.over_ui { (0, 0) } else { browser.page_origin() };
                if browser.over_ui {
                    browser.focus_ui();
                } else {
                    browser.focus_page();
                }
                let point = DevicePoint::new(x as f32 - left as f32, y as f32 - top as f32);
                let view = if browser.over_ui { Some(&browser.ui) } else { browser.view() };
                if let Some(view) = view {
                    view.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(point.into())));
                    let button = match step["button"].as_str() {
                        Some("right") => MouseButton::Secondary,
                        Some("middle") => MouseButton::Auxiliary,
                        _ => MouseButton::Primary,
                    };
                    for action in [MouseButtonAction::Down, MouseButtonAction::Up] {
                        let event = MouseButtonEvent::new(action, button, point.into());
                        view.notify_input_event(InputEvent::MouseButton(event));
                    }
                }
            }
            // Typed text, or one named key such as "Enter".
            Some("type") | Some("key") => {
                let ctrl = step["ctrl"].as_bool().unwrap_or(false);
                let keys: Vec<Key> = match step["key"].as_str() {
                    Some(name) => vec![name.parse::<NamedKey>().map_or_else(|_| Key::Character(name.into()), Key::Named)],
                    None => string("text").chars().map(|c| Key::Character(c.to_string())).collect(),
                };
                // Shortcuts and clipboard keys go through the same code as real key presses.
                if let Some(name) = step["key"].as_str() {
                    let shift = step["shift"].as_bool().unwrap_or(false);
                    let mut held = ModifiersState::empty();
                    held.set(ModifiersState::CONTROL, ctrl);
                    held.set(ModifiersState::SHIFT, shift);
                    let key = winit::keyboard::Key::Character(name.into());
                    if let Some(command) = browser.shortcut(&key, held) {
                        return browser.command(command);
                    }
                    browser.modifiers = held;
                    let action = browser.editing_action(&key);
                    browser.modifiers = ModifiersState::empty();
                    if let Some(action) = action {
                        let view = if browser.keys_to_ui { Some(&browser.ui) } else { browser.view() };
                        if let Some(view) = view {
                            view.notify_input_event(InputEvent::EditingAction(action));
                        }
                        return;
                    }
                }
                let view = if browser.keys_to_ui { Some(&browser.ui) } else { browser.view() };
                if let Some(view) = view {
                    let modifiers = if ctrl { Modifiers::CONTROL } else { Modifiers::empty() };
                    for key in keys {
                        // "hold" leaves the key down, for clicking with Ctrl pressed.
                    let states: &[KeyState] = if step["hold"].as_bool().unwrap_or(false) {
                        &[KeyState::Down]
                    } else {
                        &[KeyState::Down, KeyState::Up]
                    };
                    for &state in states {
                            view.notify_input_event(InputEvent::Keyboard(KeyboardEvent::new_without_event(
                                state,
                                key.clone(),
                                Code::Unidentified,
                                Location::Standard,
                                modifiers,
                                false,
                                false,
                            )));
                        }
                    }
                }
            }
            Some("report") => {
                let tabs: Vec<String> = browser
                    .tabs
                    .iter()
                    .map(|t| {
                        let marks = format!(
                            "{}{}",
                            if t.id == browser.active { "*" } else { "" },
                            if t.view.is_none() { "z" } else { "" }
                        );
                        format!("{marks}[{} | {}]", t.title, t.url)
                    })
                    .collect();
                log(&format!("report tabs={} {}", browser.tabs.len(), tabs.join(" ")));
                log(&format!(
                    "report history={} bookmarks={} downloads={:?} panel={:?}",
                    browser.store.history.len(),
                    browser.store.bookmarks.len(),
                    browser.downloads.summary(),
                    browser.panel
                ));
            }
            Some(other) => log(&format!("unknown step {other}")),
        }
    }
}

//! Translates winit window events into Servo input events.

use std::cell::Cell;

use servo::{
    Code, DevicePoint, InputEvent, Key, KeyState, KeyboardEvent, Location, Modifiers,
    MouseButton, MouseButtonAction, MouseButtonEvent, MouseLeftViewportEvent, MouseMoveEvent,
    NamedKey, WebView, WheelDelta, WheelEvent, WheelMode,
};
use winit::event::{ElementState, MouseScrollDelta, WindowEvent};
use winit::keyboard::{Key as WinitKey, KeyLocation, PhysicalKey};

/// Pixels scrolled per wheel notch.
const LINE_PIXELS: f32 = 76.0;

#[derive(Default)]
pub struct Input {
    cursor: Cell<(f32, f32)>,
    modifiers: Cell<Modifiers>,
}

impl Input {
    pub fn forward(&self, event: &WindowEvent, webview: &WebView) {
        let (x, y) = self.cursor.get();
        let point = || DevicePoint::new(x, y).into();
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                let (x, y) = (position.x as f32, position.y as f32);
                self.cursor.set((x, y));
                webview.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(
                    DevicePoint::new(x, y).into(),
                )));
            }
            WindowEvent::CursorLeft { .. } => {
                webview.notify_input_event(InputEvent::MouseLeftViewport(
                    MouseLeftViewportEvent::default(),
                ));
            }
            WindowEvent::MouseInput { state, button, .. } => {
                use winit::event::MouseButton as Winit;
                let button = match button {
                    Winit::Left => MouseButton::Primary,
                    Winit::Middle => MouseButton::Auxiliary,
                    Winit::Right => MouseButton::Secondary,
                    Winit::Back => MouseButton::Back,
                    Winit::Forward => MouseButton::Forward,
                    Winit::Other(n) => MouseButton::Other(*n),
                };
                let action = match state {
                    ElementState::Pressed => MouseButtonAction::Down,
                    ElementState::Released => MouseButtonAction::Up,
                };
                webview.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
                    action,
                    button,
                    point(),
                )));
            }
            WindowEvent::MouseWheel { delta, .. } => {
                // winit is positive when scrolling up; web pages expect the opposite.
                let (dx, dy) = match delta {
                    MouseScrollDelta::LineDelta(dx, dy) => (dx * LINE_PIXELS, dy * LINE_PIXELS),
                    MouseScrollDelta::PixelDelta(d) => (d.x as f32, d.y as f32),
                };
                webview.notify_input_event(InputEvent::Wheel(WheelEvent::new(
                    WheelDelta { x: dx.into(), y: dy.into(), z: 0.0, mode: WheelMode::DeltaPixel },
                    point(),
                    self.modifiers.get(),
                )));
            }
            WindowEvent::ModifiersChanged(new) => {
                let state = new.state();
                let mut modifiers = Modifiers::empty();
                modifiers.set(Modifiers::SHIFT, state.shift_key());
                modifiers.set(Modifiers::CONTROL, state.control_key());
                modifiers.set(Modifiers::ALT, state.alt_key());
                modifiers.set(Modifiers::META, state.super_key());
                self.modifiers.set(modifiers);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                // winit and the web use the same names for keys and key codes.
                let key = match &event.logical_key {
                    WinitKey::Character(c) => Key::Character(c.to_string()),
                    WinitKey::Named(winit::keyboard::NamedKey::Space) => Key::Character(" ".into()),
                    WinitKey::Named(named) => format!("{named:?}")
                        .parse::<NamedKey>()
                        .map_or(Key::Named(NamedKey::Unidentified), Key::Named),
                    _ => Key::Named(NamedKey::Unidentified),
                };
                let code = match event.physical_key {
                    PhysicalKey::Code(code) => format!("{code:?}").parse().unwrap_or(Code::Unidentified),
                    PhysicalKey::Unidentified(_) => Code::Unidentified,
                };
                let location = match event.location {
                    KeyLocation::Standard => Location::Standard,
                    KeyLocation::Left => Location::Left,
                    KeyLocation::Right => Location::Right,
                    KeyLocation::Numpad => Location::Numpad,
                };
                let state = match event.state {
                    ElementState::Pressed => KeyState::Down,
                    ElementState::Released => KeyState::Up,
                };
                webview.notify_input_event(InputEvent::Keyboard(KeyboardEvent::new_without_event(
                    state,
                    key,
                    code,
                    location,
                    self.modifiers.get(),
                    event.repeat,
                    false,
                )));
            }
            _ => {}
        }
    }
}

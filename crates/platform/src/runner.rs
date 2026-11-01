//! The event loop: owns the window and gamepads, translates OS events into
//! [`InputEvent`]s, and calls the [`PlatformApp`] once per frame.

use std::sync::Arc;
use std::time::{Duration, Instant};

use engine_core::math::Vec2;
use serde::{Deserialize, Serialize};
use winit::application::ApplicationHandler;
use winit::dpi::PhysicalSize;
use winit::event::{DeviceEvent, DeviceId, ElementState, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Fullscreen, Window, WindowId};

use crate::input::{GamepadId, InputEvent, InputState, MouseButton};
use crate::labels::GamepadStyle;

/// Window settings. Loaded from config.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct WindowConfig {
    /// Initial client-area size in physical pixels.
    pub width: u32,
    pub height: u32,
    pub resizable: bool,
    /// Frames per second cap while there is no vsync'd renderer. `0` means
    /// uncapped.
    pub frame_limit_hz: f64,
    /// Start in borderless fullscreen on the current monitor.
    pub fullscreen: bool,
    /// Toggles borderless fullscreen. Alt+Enter always does too.
    pub fullscreen_key: KeyCode,
}

impl Default for WindowConfig {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            resizable: true,
            frame_limit_hz: 60.0,
            fullscreen: false,
            fullscreen_key: KeyCode::F11,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum PlatformError {
    #[error("could not create the event loop")]
    EventLoop(#[source] winit::error::EventLoopError),
    #[error("could not create the window")]
    Window(#[source] winit::error::OsError),
}

/// What a [`PlatformApp`] can see and do during a callback.
pub struct Platform<'a> {
    event_loop: &'a ActiveEventLoop,
    window: &'a Arc<Window>,
    input: &'a InputState,
}

impl Platform<'_> {
    /// Current input state. Mouse and wheel deltas cover the current frame.
    pub fn input(&self) -> &InputState {
        self.input
    }

    /// Window client-area size in physical pixels.
    pub fn window_size(&self) -> (u32, u32) {
        let size = self.window.inner_size();
        (size.width, size.height)
    }

    /// A handle to the window for creating a GPU surface. Cheap to clone.
    pub fn window_target(&self) -> WindowTarget {
        WindowTarget(Arc::clone(self.window))
    }

    pub fn set_title(&self, title: &str) {
        self.window.set_title(title);
    }

    /// Captures the mouse for mouse look (hidden, held in the window) or
    /// releases it. Mouse motion keeps arriving as `MouseMotion` either way.
    /// Returns `false` if the platform refused to hold the cursor (it is
    /// still hidden while captured).
    pub fn set_cursor_captured(&self, captured: bool) -> bool {
        use winit::window::CursorGrabMode;
        self.window.set_cursor_visible(!captured);
        if !captured {
            return self.window.set_cursor_grab(CursorGrabMode::None).is_ok();
        }
        // Locked keeps the cursor still (macOS, Wayland); Windows and X11
        // only support Confined.
        self.window
            .set_cursor_grab(CursorGrabMode::Locked)
            .or_else(|_| self.window.set_cursor_grab(CursorGrabMode::Confined))
            .is_ok()
    }

    /// Ends the event loop after the current callback. [`run`] then returns.
    pub fn exit(&self) {
        self.event_loop.exit();
    }

    /// The winit window, for developer tools only (`raw-events` feature).
    #[cfg(feature = "raw-events")]
    pub fn raw_window(&self) -> &Window {
        self.window
    }
}

/// Callbacks from the platform event loop. All have defaults except `frame`.
pub trait PlatformApp {
    /// The window exists and the loop is about to start producing frames.
    fn started(&mut self, _platform: &Platform) {}

    /// One input event. [`Platform::input`] already includes it.
    fn input_event(&mut self, _platform: &Platform, _event: &InputEvent) {}

    /// Every raw window event, before translation (`raw-events` feature, for
    /// developer tools). Return `true` to consume it: a consumed key or
    /// button *press* (or wheel turn) never reaches [`InputEvent`]s;
    /// releases always do, so keys can't get stuck.
    #[cfg(feature = "raw-events")]
    fn raw_window_event(&mut self, _platform: &Platform, _event: &WindowEvent) -> bool {
        false
    }

    /// Produce one frame. Called at the display or frame-limit rate.
    fn frame(&mut self, platform: &Platform);

    fn resized(&mut self, _platform: &Platform, _width: u32, _height: u32) {}

    /// The user asked to close the window. The default exits.
    fn close_requested(&mut self, platform: &Platform) {
        platform.exit();
    }

    /// The loop is shutting down. Last chance to flush state.
    fn exiting(&mut self) {}
}

/// Opens a window and runs the event loop until the app exits.
pub fn run<A: PlatformApp>(
    title: &str,
    config: &WindowConfig,
    app: A,
) -> Result<(), PlatformError> {
    let event_loop = EventLoop::new().map_err(PlatformError::EventLoop)?;
    let gilrs = match gilrs::Gilrs::new() {
        Ok(g) => {
            for (id, pad) in g.gamepads() {
                tracing::info!(id = usize::from(id), name = pad.name(), "gamepad found");
            }
            Some(g)
        }
        Err(e) => {
            tracing::warn!("gamepad support unavailable: {e}");
            None
        }
    };
    let frame_interval =
        (config.frame_limit_hz > 0.0).then(|| Duration::from_secs_f64(1.0 / config.frame_limit_hz));

    let mut runner = Runner {
        app,
        title: title.to_owned(),
        config: config.clone(),
        window: None,
        input: InputState::default(),
        gilrs,
        known_pads: Vec::new(),
        frame_interval,
        next_frame: Instant::now(),
        error: None,
    };
    event_loop
        .run_app(&mut runner)
        .map_err(PlatformError::EventLoop)?;
    match runner.error {
        Some(e) => Err(e),
        None => Ok(()),
    }
}

struct Runner<A> {
    app: A,
    title: String,
    config: WindowConfig,
    window: Option<Arc<Window>>,
    input: InputState,
    gilrs: Option<gilrs::Gilrs>,
    /// Gamepads already announced with a `GamepadConnected` (and style).
    known_pads: Vec<GamepadId>,
    frame_interval: Option<Duration>,
    next_frame: Instant,
    error: Option<PlatformError>,
}

impl<A: PlatformApp> Runner<A> {
    fn dispatch_input(&mut self, event_loop: &ActiveEventLoop, event: InputEvent) {
        self.input.apply(&event);
        let Some(window) = self.window.as_ref() else {
            return;
        };
        if is_fullscreen_toggle(&event, &self.input, self.config.fullscreen_key) {
            set_fullscreen(window, window.fullscreen().is_none());
        }
        let platform = Platform {
            event_loop,
            window,
            input: &self.input,
        };
        self.app.input_event(&platform, &event);
    }

    fn poll_gamepads(&mut self, event_loop: &ActiveEventLoop) {
        let Some(gilrs) = self.gilrs.as_mut() else {
            return;
        };
        // Collect first: `dispatch_input` needs `&mut self`.
        let mut events = Vec::new();
        while let Some(gilrs::Event { id: pad, event, .. }) = gilrs.next_event() {
            let id = GamepadId(usize::from(pad));
            // Announce each pad once, with its button labels (pads already
            // plugged in at startup may not send `Connected` first).
            let disconnected = matches!(event, gilrs::EventType::Disconnected);
            if disconnected {
                self.known_pads.retain(|p| *p != id);
            } else if !self.known_pads.contains(&id) {
                self.known_pads.push(id);
                let style = GamepadStyle::from_vendor(gilrs.gamepad(pad).vendor_id());
                tracing::info!(name = gilrs.gamepad(pad).name(), ?style, "gamepad");
                events.push(InputEvent::GamepadConnected { id, style });
            }
            let translated = match event {
                gilrs::EventType::ButtonPressed(button, _) => Some(InputEvent::GamepadButton {
                    id,
                    button,
                    pressed: true,
                }),
                gilrs::EventType::ButtonReleased(button, _) => Some(InputEvent::GamepadButton {
                    id,
                    button,
                    pressed: false,
                }),
                gilrs::EventType::AxisChanged(axis, value, _) => {
                    Some(InputEvent::GamepadAxis { id, axis, value })
                }
                gilrs::EventType::Connected => None, // announced above
                gilrs::EventType::Disconnected => Some(InputEvent::GamepadDisconnected { id }),
                _ => None,
            };
            events.extend(translated);
        }
        for event in events {
            self.dispatch_input(event_loop, event);
        }
    }
}

impl<A: PlatformApp> ApplicationHandler for Runner<A> {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attributes = Window::default_attributes()
            .with_title(self.title.clone())
            .with_inner_size(PhysicalSize::new(self.config.width, self.config.height))
            .with_resizable(self.config.resizable)
            .with_fullscreen(
                self.config
                    .fullscreen
                    .then_some(Fullscreen::Borderless(None)),
            );
        let window = match event_loop.create_window(attributes) {
            Ok(w) => Arc::new(w),
            Err(e) => {
                self.error = Some(PlatformError::Window(e));
                event_loop.exit();
                return;
            }
        };
        let size = window.inner_size();
        tracing::info!(width = size.width, height = size.height, "window opened");
        let window = self.window.insert(window);
        let platform = Platform {
            event_loop,
            window,
            input: &self.input,
        };
        self.app.started(&platform);
        self.next_frame = Instant::now();
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        #[cfg(feature = "raw-events")]
        let consumed = match self.window.as_ref() {
            Some(window) => {
                let platform = Platform {
                    event_loop,
                    window,
                    input: &self.input,
                };
                self.app.raw_window_event(&platform, &event)
            }
            None => false,
        };
        #[cfg(not(feature = "raw-events"))]
        let consumed = false;

        let input = match event {
            WindowEvent::CloseRequested => {
                if let Some(window) = self.window.as_ref() {
                    let platform = Platform {
                        event_loop,
                        window,
                        input: &self.input,
                    };
                    self.app.close_requested(&platform);
                }
                None
            }
            WindowEvent::Resized(size) => {
                if let Some(window) = self.window.as_ref() {
                    let platform = Platform {
                        event_loop,
                        window,
                        input: &self.input,
                    };
                    self.app.resized(&platform, size.width, size.height);
                }
                None
            }
            WindowEvent::RedrawRequested => {
                if let Some(window) = self.window.as_ref() {
                    let platform = Platform {
                        event_loop,
                        window,
                        input: &self.input,
                    };
                    self.app.frame(&platform);
                }
                self.input.end_frame();
                None
            }
            WindowEvent::Focused(focused) => Some(InputEvent::Focus { focused }),
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => match event.physical_key {
                PhysicalKey::Code(code) => Some(InputEvent::Key {
                    code,
                    pressed: event.state == ElementState::Pressed,
                    repeat: event.repeat,
                }),
                PhysicalKey::Unidentified(_) => None,
            },
            WindowEvent::MouseInput { state, button, .. } => Some(InputEvent::MouseButton {
                button: translate_mouse_button(button),
                pressed: state == ElementState::Pressed,
            }),
            WindowEvent::MouseWheel { delta, .. } => Some(InputEvent::MouseWheel {
                delta: match delta {
                    MouseScrollDelta::LineDelta(x, y) => Vec2::new(x, y),
                    // Touchpads report pixels. Treat roughly 40 px as one line.
                    MouseScrollDelta::PixelDelta(p) => Vec2::new(p.x as f32, p.y as f32) / 40.0,
                },
            }),
            _ => None,
        };
        if let Some(input) = input
            && !(consumed && is_press(&input))
        {
            self.dispatch_input(event_loop, input);
        }
    }

    fn device_event(&mut self, event_loop: &ActiveEventLoop, _id: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta: (x, y) } = event {
            let delta = Vec2::new(x as f32, y as f32);
            self.dispatch_input(event_loop, InputEvent::MouseMotion { delta });
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.poll_gamepads(event_loop);
        let Some(window) = self.window.as_ref() else {
            return;
        };
        match self.frame_interval {
            None => {
                event_loop.set_control_flow(ControlFlow::Poll);
                window.request_redraw();
            }
            Some(interval) => {
                let now = Instant::now();
                if now >= self.next_frame {
                    // Schedule from the target time, not from `now`, so the
                    // average rate holds; resync if we fell far behind.
                    self.next_frame += interval;
                    if self.next_frame < now {
                        self.next_frame = now + interval;
                    }
                    window.request_redraw();
                }
                event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
            }
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.app.exiting();
        tracing::info!("event loop exiting");
    }
}

/// Borderless fullscreen on the window's current monitor, or back to a
/// window (D-092).
fn set_fullscreen(window: &Window, fullscreen: bool) {
    window.set_fullscreen(fullscreen.then_some(Fullscreen::Borderless(None)));
    tracing::info!(fullscreen, "window mode changed");
}

/// The fullscreen key, or Alt+Enter, pressed (not a key repeat).
fn is_fullscreen_toggle(event: &InputEvent, input: &InputState, key: KeyCode) -> bool {
    let InputEvent::Key {
        code,
        pressed: true,
        repeat: false,
    } = *event
    else {
        return false;
    };
    let alt = input.key_down(KeyCode::AltLeft) || input.key_down(KeyCode::AltRight);
    code == key || (alt && matches!(code, KeyCode::Enter | KeyCode::NumpadEnter))
}

/// Whether an event starts something (a press or a wheel turn) rather than
/// ending it. Only these may be swallowed by a developer tool.
fn is_press(event: &InputEvent) -> bool {
    match event {
        InputEvent::Key { pressed, .. } | InputEvent::MouseButton { pressed, .. } => *pressed,
        InputEvent::MouseWheel { .. } => true,
        _ => false,
    }
}

fn translate_mouse_button(button: winit::event::MouseButton) -> MouseButton {
    use winit::event::MouseButton as W;
    match button {
        W::Left => MouseButton::Left,
        W::Right => MouseButton::Right,
        W::Middle => MouseButton::Middle,
        W::Back => MouseButton::Back,
        W::Forward => MouseButton::Forward,
        W::Other(n) => MouseButton::Other(n),
    }
}

/// A shareable handle to the game window, for creating a GPU surface. It
/// implements the `raw-window-handle` traits (version 0.6, which `wgpu`
/// accepts), so higher layers never name `winit` types.
#[derive(Clone)]
pub struct WindowTarget(Arc<Window>);

impl winit::raw_window_handle::HasWindowHandle for WindowTarget {
    fn window_handle(
        &self,
    ) -> Result<winit::raw_window_handle::WindowHandle<'_>, winit::raw_window_handle::HandleError>
    {
        self.0.window_handle()
    }
}

impl winit::raw_window_handle::HasDisplayHandle for WindowTarget {
    fn display_handle(
        &self,
    ) -> Result<winit::raw_window_handle::DisplayHandle<'_>, winit::raw_window_handle::HandleError>
    {
        self.0.display_handle()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: KeyCode, repeat: bool) -> InputEvent {
        InputEvent::Key {
            code,
            pressed: true,
            repeat,
        }
    }

    #[test]
    fn fullscreen_key_and_alt_enter_toggle() {
        let mut input = InputState::default();
        let toggles = |event, input: &InputState| is_fullscreen_toggle(&event, input, KeyCode::F11);
        assert!(toggles(key(KeyCode::F11, false), &input));
        assert!(!toggles(key(KeyCode::F11, true), &input));
        assert!(!toggles(key(KeyCode::Enter, false), &input));
        input.apply(&key(KeyCode::AltLeft, false));
        assert!(toggles(key(KeyCode::Enter, false), &input));
    }
}

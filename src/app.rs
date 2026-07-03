use std::rc::Rc;

use image::RgbaImage;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::ActiveEventLoop,
    keyboard::{Key, NamedKey},
    window::{Fullscreen, Window, WindowAttributes, WindowId},
};

use crate::capture::Capturer;
use crate::modes::ZoomMode;
use crate::mouse::MouseTracker;
use crate::renderer::Renderer;

/// Main application state. Manages the fullscreen overlay and zoom logic.
pub struct App {
    mode: ZoomMode,
    window: Option<Rc<Window>>,
    renderer: Option<Renderer>,
    capturer: Option<Capturer>,
    mouse_tracker: Option<MouseTracker>,
    screen_capture: Option<RgbaImage>,
    mouse_x: i32,
    mouse_y: i32,
    screen_w: u32,
    screen_h: u32,
    needs_recapture: bool,
    target_zoom: f32,
    camera_pos: [f32; 2],
    camera_vel: [f32; 2],
    is_dragging: bool,
    last_mouse_pos: [f32; 2],
    is_live: bool,
    live_rx: Option<std::sync::mpsc::Receiver<image::RgbaImage>>,
}

impl App {
    pub fn new(mode: ZoomMode, is_live: bool) -> Self {
        let target_zoom = mode.zoom();
        Self {
            mode,
            window: None,
            renderer: None,
            capturer: None,
            mouse_tracker: None,
            screen_capture: None,
            mouse_x: 0,
            mouse_y: 0,
            screen_w: 0,
            screen_h: 0,
            needs_recapture: false,
            target_zoom,
            camera_pos: [0.0, 0.0],
            camera_vel: [0.0, 0.0],
            is_dragging: false,
            last_mouse_pos: [0.0, 0.0],
            is_live,
            live_rx: None,
        }
    }

    /// Take a fresh screen capture (before we show our overlay).
    fn refresh_capture(&mut self) {
        if let Some(capturer) = &self.capturer {
            match capturer.capture_full() {
                Ok(img) => {
                    self.screen_capture = Some(img);
                    self.needs_recapture = false;
                }
                Err(e) => {
                    eprintln!("Capture error: {e}");
                }
            }
        }
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        // Initialize mouse tracker and capturer BEFORE creating the window
        // so we can capture the screen without our overlay in the way
        if self.mouse_tracker.is_none() {
            match MouseTracker::new() {
                Ok(tracker) => {
                    if let Ok((x, y)) = tracker.position() {
                        self.mouse_x = x;
                        self.mouse_y = y;
                        self.camera_pos = [x as f32, y as f32];
                    }
                    self.mouse_tracker = Some(tracker);
                }
                Err(e) => {
                    eprintln!("Failed to init mouse tracker: {e}");
                }
            }
        }

        if self.capturer.is_none() {
            match Capturer::new() {
                Ok(capturer) => {
                    let (w, h) = capturer.dimensions();
                    self.screen_w = w;
                    self.screen_h = h;
                    self.capturer = Some(capturer);

                    if self.is_live {
                        let (tx, rx) = std::sync::mpsc::sync_channel(1);
                        self.live_rx = Some(rx);
                        std::thread::spawn(move || {
                            if let Ok(monitors) = xcap::Monitor::all() {
                                if let Some(monitor) = monitors
                                    .into_iter()
                                    .find(|m| m.is_primary().unwrap_or(false))
                                    .or_else(|| {
                                        xcap::Monitor::all().ok().and_then(|mut ms| ms.pop())
                                    })
                                {
                                    loop {
                                        if let Ok(img) = monitor.capture_image() {
                                            // Send if empty, otherwise drop (prevents backlog)
                                            let _ = tx.try_send(img);
                                        }
                                        std::thread::sleep(std::time::Duration::from_millis(16));
                                        // ~60fps poll rate
                                    }
                                }
                            }
                        });
                    }
                }
                Err(e) => {
                    eprintln!("Failed to init capturer: {e}");
                    event_loop.exit();
                    return;
                }
            }
        }

        // Take initial screen capture BEFORE showing the overlay
        self.refresh_capture();

        // Create fullscreen borderless window
        if self.window.is_none() {
            let attrs = WindowAttributes::default()
                .with_fullscreen(Some(Fullscreen::Borderless(None)))
                .with_decorations(false)
                .with_title("zoomer");

            match event_loop.create_window(attrs) {
                Ok(window) => {
                    let window = Rc::new(window);

                    // Init renderer
                    match Renderer::new(window.clone()) {
                        Ok(mut renderer) => {
                            renderer.resize(self.screen_w, self.screen_h);
                            self.renderer = Some(renderer);
                        }
                        Err(e) => {
                            eprintln!("Failed to init renderer: {e}");
                            event_loop.exit();
                            return;
                        }
                    }

                    self.window = Some(window);
                }
                Err(e) => {
                    eprintln!("Failed to create window: {e}");
                    event_loop.exit();
                }
            }
        }
    }

    fn window_event(
        &mut self,
        event_loop: &ActiveEventLoop,
        _window_id: WindowId,
        event: WindowEvent,
    ) {
        match event {
            WindowEvent::CloseRequested => {
                event_loop.exit();
            }

            WindowEvent::Resized(PhysicalSize { width, height }) => {
                if let Some(renderer) = &mut self.renderer {
                    renderer.resize(width, height);
                }
            }

            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if state == ElementState::Pressed {
                    self.is_dragging = true;
                    self.last_mouse_pos = [self.mouse_x as f32, self.mouse_y as f32];
                    self.camera_vel = [0.0, 0.0];
                } else {
                    self.is_dragging = false;
                }
            }

            WindowEvent::CursorMoved { position, .. } => {
                let new_x = position.x as f32;
                let new_y = position.y as f32;
                if self.is_dragging && matches!(self.mode, ZoomMode::Pan { .. }) {
                    let dx = new_x - self.last_mouse_pos[0];
                    let dy = new_y - self.last_mouse_pos[1];
                    self.camera_pos[0] -= dx;
                    self.camera_pos[1] -= dy;
                    // Simple velocity tracking
                    self.camera_vel[0] = -dx * 60.0;
                    self.camera_vel[1] = -dy * 60.0;
                }
                self.last_mouse_pos = [new_x, new_y];
                self.mouse_x = new_x as i32;
                self.mouse_y = new_y as i32;
            }

            WindowEvent::RedrawRequested => {
                // Re-capture if needed (e.g., user pressed R)
                if self.needs_recapture {
                    // Briefly hide the window so we capture the real screen
                    if let Some(window) = &self.window {
                        window.set_visible(false);
                    }
                    self.refresh_capture();
                    if let Some(window) = &self.window {
                        window.set_visible(true);
                    }
                }

                // If live mode is on, pull the latest frame from the background thread
                let mut new_frame_received = false;
                if let Some(rx) = &self.live_rx {
                    // Drain the channel to always get the most recent frame
                    while let Ok(new_frame) = rx.try_recv() {
                        self.screen_capture = Some(new_frame);
                        new_frame_received = true;
                    }
                }

                if new_frame_received {
                    if let (Some(renderer), Some(source)) =
                        (&mut self.renderer, &self.screen_capture)
                    {
                        renderer.update_texture_data(source);
                    }
                }

                // Smooth Zooming Interpolation
                let current_zoom = self.mode.zoom();
                if (current_zoom - self.target_zoom).abs() > 0.001 {
                    let mut new_zoom = current_zoom + (self.target_zoom - current_zoom) * 0.15; // Smooth spring effect
                    if (new_zoom - self.target_zoom).abs() < 0.001 {
                        new_zoom = self.target_zoom;
                    }
                    self.mode.set_zoom(new_zoom);
                }

                // Apply momentum physics for Pan mode
                if matches!(self.mode, ZoomMode::Pan { .. }) {
                    if !self.is_dragging {
                        let dt = 1.0 / 60.0;
                        self.camera_pos[0] += self.camera_vel[0] * dt;
                        self.camera_pos[1] += self.camera_vel[1] * dt;

                        let friction = 5.0;
                        self.camera_vel[0] -= self.camera_vel[0] * friction * dt;
                        self.camera_vel[1] -= self.camera_vel[1] * friction * dt;
                    }
                }

                // Render the frame
                let (render_x, render_y) = if matches!(self.mode, ZoomMode::Pan { .. }) {
                    (self.camera_pos[0] as i32, self.camera_pos[1] as i32)
                } else {
                    (self.mouse_x, self.mouse_y)
                };

                match (&mut self.renderer, &self.screen_capture) {
                    (Some(renderer), Some(source)) => {
                        if let Err(e) = renderer.render(source, &self.mode, render_x, render_y) {
                            eprintln!("Render error: {e}");
                        }
                    }
                    (None, None) => todo!(),
                    (None, Some(_)) => todo!(),
                    (Some(_), None) => todo!(),
                }

                // Request continuous redraws for smooth tracking
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }

            WindowEvent::MouseWheel { delta, .. } => {
                let scroll = match delta {
                    MouseScrollDelta::LineDelta(_, y) => y,
                    MouseScrollDelta::PixelDelta(pos) => (pos.y / 40.0) as f32,
                };
                let factor = 1.05_f32.powf(scroll);
                self.target_zoom = (self.target_zoom * factor).clamp(0.1, 20.0);
            }

            WindowEvent::KeyboardInput { event, .. } => {
                if event.state != ElementState::Pressed {
                    return;
                }

                match &event.logical_key {
                    Key::Named(NamedKey::Escape) => {
                        event_loop.exit();
                    }
                    Key::Character(c) => match c.as_str() {
                        "q" | "Q" => {
                            event_loop.exit();
                        }
                        "+" | "=" => {
                            self.target_zoom = (self.target_zoom * 1.05).clamp(0.1, 20.0);
                        }
                        "-" | "_" => {
                            self.target_zoom = (self.target_zoom / 1.05).clamp(0.1, 20.0);
                        }
                        "r" | "R" => {
                            self.needs_recapture = true;
                        }
                        _ => {}
                    },
                    _ => {}
                }
            }

            _ => {}
        }
    }
}

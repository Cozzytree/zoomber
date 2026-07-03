/// Defines the zoom mode and its configuration, parsed from CLI args.
#[derive(Debug, Clone)]
pub enum ZoomMode {
    /// Zoom the entire screen. Mouse movement pans the view.
    /// If radius is set, shows a circular zoomed lens instead of full-screen zoom.
    Screen {
        zoom: f32,
        radius: Option<u32>,
        border_color: Option<u32>,
        overlay: bool,
    },
    /// Circular magnifying lens following the mouse cursor.
    Cursor {
        radius: u32,
        zoom: f32,
        border_color: Option<u32>,
        overlay: bool,
    },
    /// Circular magnifying lens at fixed coordinates.
    Region {
        x: i32,
        y: i32,
        radius: u32,
        zoom: f32,
        border_color: Option<u32>,
        overlay: bool,
    },
    /// Full-screen zoom with spotlight around cursor.
    /// Outside the circle dims proportionally to zoom level.
    Focus {
        zoom: f32,
        base_radius: u32,
        min_radius: u32,
        max_radius: u32,
        border_color: Option<u32>,
    },
    /// Map-style panning with momentum
    Pan {
        zoom: f32,
    },
}

impl ZoomMode {
    pub fn zoom(&self) -> f32 {
        match self {
            ZoomMode::Screen { zoom, .. } => *zoom,
            ZoomMode::Cursor { zoom, .. } => *zoom,
            ZoomMode::Region { zoom, .. } => *zoom,
            ZoomMode::Focus { zoom, .. } => *zoom,
            ZoomMode::Pan { zoom } => *zoom,
        }
    }

    pub fn set_zoom(&mut self, new_zoom: f32) {
        let clamped = new_zoom.clamp(0.1, 20.0);
        match self {
            ZoomMode::Screen { zoom, .. } => *zoom = clamped,
            ZoomMode::Cursor { zoom, .. } => *zoom = clamped,
            ZoomMode::Region { zoom, .. } => *zoom = clamped,
            ZoomMode::Focus { zoom, .. } => *zoom = clamped,
            ZoomMode::Pan { zoom } => *zoom = clamped,
        }
    }

    pub fn adjust_zoom(&mut self, steps: f32) {
        let current = self.zoom();
        // Multiplicative zoom: each step multiplies by 1.05 (~5% per tick).
        // Positive steps zoom in, negative steps zoom out.
        let factor = 1.05_f32.powf(steps);
        self.set_zoom(current * factor);
    }
}

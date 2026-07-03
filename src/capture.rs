use image::RgbaImage;
use xcap::Monitor;

/// Screen capturer using xcap. Captures the primary monitor.
pub struct Capturer {
    monitor: Monitor,
}

impl Capturer {
    pub fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let monitors = Monitor::all()?;
        let monitor = monitors
            .into_iter()
            .find(|m| m.is_primary().unwrap_or(false))
            .or_else(|| Monitor::all().ok()?.into_iter().next())
            .ok_or("No monitors found")?;
        Ok(Self { monitor })
    }

    /// Returns the monitor dimensions (width, height).
    pub fn dimensions(&self) -> (u32, u32) {
        (
            self.monitor.width().unwrap_or(1920),
            self.monitor.height().unwrap_or(1080),
        )
    }

    /// Capture the full screen as an RGBA image.
    pub fn capture_full(&self) -> Result<RgbaImage, Box<dyn std::error::Error>> {
        let img = self.monitor.capture_image()?;
        Ok(img)
    }

    /// Capture the full screen, then crop a region centered at (cx, cy) with the given size.
    /// Clamps to screen edges.
    pub fn capture_region(
        &self,
        cx: i32,
        cy: i32,
        region_w: u32,
        region_h: u32,
    ) -> Result<RgbaImage, Box<dyn std::error::Error>> {
        let full = self.capture_full()?;
        let (sw, sh) = self.dimensions();

        // Compute top-left of the region, clamped to screen bounds
        let half_w = region_w as i32 / 2;
        let half_h = region_h as i32 / 2;

        let x = (cx - half_w).max(0).min(sw as i32 - region_w as i32) as u32;
        let y = (cy - half_h).max(0).min(sh as i32 - region_h as i32) as u32;

        // Clamp dimensions to not exceed image bounds
        let w = region_w.min(sw - x);
        let h = region_h.min(sh - y);

        let cropped = image::imageops::crop_imm(&full, x, y, w, h).to_image();
        Ok(cropped)
    }
}

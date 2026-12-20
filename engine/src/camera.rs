//! Camera: pan, zoom-to-cursor, fit_view and World <-> Screen math.
//!
//! Screen coordinates are CSS pixels relative to the canvas' top-left corner.
//! `screen = world * zoom + offset`.

use crate::state::Pt;

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
    pub min_zoom: f32,
    pub max_zoom: f32,
    /// Viewport size in CSS pixels.
    pub width: f32,
    pub height: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Camera { x: 0.0, y: 0.0, zoom: 1.0, min_zoom: 0.1, max_zoom: 4.0, width: 1.0, height: 1.0 }
    }
}

impl Camera {
    pub fn screen_to_world(&self, sx: f32, sy: f32) -> Pt {
        ((sx - self.x) / self.zoom, (sy - self.y) / self.zoom)
    }

    pub fn world_to_screen(&self, wx: f32, wy: f32) -> Pt {
        (wx * self.zoom + self.x, wy * self.zoom + self.y)
    }

    /// The visible world rectangle `(x0, y0, x1, y1)`.
    pub fn world_viewport(&self) -> (f32, f32, f32, f32) {
        let (x0, y0) = self.screen_to_world(0.0, 0.0);
        let (x1, y1) = self.screen_to_world(self.width, self.height);
        (x0, y0, x1, y1)
    }

    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        self.x += dx;
        self.y += dy;
    }

    /// Sets the zoom so the world point under `(sx, sy)` stays put.
    pub fn zoom_at(&mut self, sx: f32, sy: f32, new_zoom: f32) {
        let z = new_zoom.clamp(self.min_zoom, self.max_zoom);
        let (wx, wy) = self.screen_to_world(sx, sy);
        self.zoom = z;
        self.x = sx - wx * z;
        self.y = sy - wy * z;
    }

    pub fn zoom_centered(&mut self, new_zoom: f32) {
        self.zoom_at(self.width * 0.5, self.height * 0.5, new_zoom);
    }

    /// Centers `bounds` in the viewport, scaled to fit with `padding` CSS pixels
    /// on every side. Never zooms in past 1:1 (a tiny diagram stays readable
    /// at its natural size rather than ballooning).
    pub fn fit(&mut self, bounds: (f32, f32, f32, f32), padding: f32) {
        let bw = (bounds.2 - bounds.0).max(1.0);
        let bh = (bounds.3 - bounds.1).max(1.0);
        let aw = (self.width - padding * 2.0).max(1.0);
        let ah = (self.height - padding * 2.0).max(1.0);
        let z = (aw / bw).min(ah / bh).min(1.0).clamp(self.min_zoom, self.max_zoom);
        self.zoom = z;
        let cx = (bounds.0 + bounds.2) * 0.5;
        let cy = (bounds.1 + bounds.3) * 0.5;
        self.x = self.width * 0.5 - cx * z;
        self.y = self.height * 0.5 - cy * z;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_keeps_cursor_point_fixed() {
        let mut c = Camera { width: 800.0, height: 600.0, ..Default::default() };
        c.pan_by(37.0, -12.0);
        let before = c.screen_to_world(200.0, 150.0);
        c.zoom_at(200.0, 150.0, 2.5);
        let after = c.screen_to_world(200.0, 150.0);
        assert!((before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 1e-3);
    }

    #[test]
    fn fit_centers_bounds() {
        let mut c = Camera { width: 800.0, height: 600.0, ..Default::default() };
        c.fit((1000.0, 1000.0, 3000.0, 2000.0), 24.0);
        let (sx, sy) = c.world_to_screen(2000.0, 1500.0);
        assert!((sx - 400.0).abs() < 1e-2 && (sy - 300.0).abs() < 1e-2);
        let (x0, _) = c.world_to_screen(1000.0, 1000.0);
        assert!(x0 >= 23.9);
    }
}

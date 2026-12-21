//! Zero-copy render list: a flat `Vec<f32>` of draw commands that JS reads in
//! place through `new Float32Array(memory.buffer, ptr, len)`.
//!
//! Every command starts with its opcode; the operand count per opcode is fixed
//! (except `POLY`, which carries its point count). All geometry is in world
//! units; `TRANSFORM` tells JS how to map world -> CSS pixels. Text cannot live
//! in a float buffer, so `TEXT` references an index into a side string table.
//!
//! Keep in sync with `web/src/lib/canvas/protocol.ts`.

pub const OP_TRANSFORM: f32 = 1.0; // zoom, cam_x, cam_y
pub const OP_GRID: f32 = 2.0; // spacing, kind(1 lines, 2 dots), rgb, alpha
pub const OP_STYLE: f32 = 3.0; // stroke_rgb, stroke_a, fill_rgb, fill_a, width, dash_on, dash_off, opacity, rough, seed
pub const OP_RECT: f32 = 4.0; // x, y, w, h, radius
pub const OP_DIAMOND: f32 = 5.0; // x, y, w, h, radius
pub const OP_ELLIPSE: f32 = 6.0; // x, y, w, h
pub const OP_POLY: f32 = 7.0; // n, flags(1 closed, 2 smooth), x0, y0, ...
pub const OP_CUBIC: f32 = 8.0; // x0, y0, c1x, c1y, c2x, c2y, x1, y1
pub const OP_ARROWHEAD: f32 = 9.0; // tip_x, tip_y, angle, size, filled(0 open wings, 1 solid triangle)
pub const OP_TEXT: f32 = 10.0; // string_idx, x, y, w, h, font_size, align(0 top-left, 1 centered, 2 centered+halo)
pub const OP_CIRCLE: f32 = 11.0; // cx, cy, r
pub const OP_IMAGE: f32 = 12.0; // string_idx (ImageFile id), x, y, w, h, radius
pub const OP_ICON: f32 = 13.0; // string_idx (ImageFile id of an SVG), x, y, w, h — tinted with the stroke colour
/// cx, cy, angle: the following ops are rotated by `angle` radians about
/// (cx, cy) until the next `ROTATE` (angle 0 restores the plain camera).
pub const OP_ROTATE: f32 = 14.0;

pub const POLY_CLOSED: f32 = 1.0;
pub const POLY_SMOOTH: f32 = 2.0;

#[derive(Default)]
pub struct RenderList {
    pub buf: Vec<f32>,
    pub strings: Vec<String>,
}

/// A resolved style, written once and reused by the following shape ops.
#[derive(Clone, Copy, Debug)]
pub struct Style {
    pub stroke: u32,
    pub fill: u32,
    pub width: f32,
    pub dash: (f32, f32),
    pub opacity: f32,
    pub rough: f32,
    pub seed: f32,
}

impl Style {
    pub fn overlay(stroke: u32, fill: u32, width: f32) -> Style {
        Style { stroke, fill, width, dash: (0.0, 0.0), opacity: 1.0, rough: 0.0, seed: 0.0 }
    }
}

/// `0xRRGGBBAA` -> (rgb as an exactly-representable f32, alpha 0..1).
fn split_color(c: u32) -> (f32, f32) {
    ((c >> 8) as f32, (c & 0xff) as f32 / 255.0)
}

/// Dash pattern (on, off) in world units for a stroke style and width.
pub fn dash_for(style: u8, width: f32) -> (f32, f32) {
    match style {
        crate::state::STROKE_DASHED => (width * 4.0 + 4.0, width * 3.0 + 4.0),
        crate::state::STROKE_DOTTED => (0.0, width * 2.5 + 2.0),
        _ => (0.0, 0.0),
    }
}

impl RenderList {
    pub fn clear(&mut self) {
        self.buf.clear();
        self.strings.clear();
    }

    pub fn transform(&mut self, zoom: f32, x: f32, y: f32) {
        self.buf.extend_from_slice(&[OP_TRANSFORM, zoom, x, y]);
    }

    pub fn grid(&mut self, spacing: f32, kind: f32, color: u32) {
        let (rgb, a) = split_color(color);
        self.buf.extend_from_slice(&[OP_GRID, spacing, kind, rgb, a]);
    }

    pub fn style(&mut self, s: &Style) {
        let (srgb, sa) = split_color(s.stroke);
        let (frgb, fa) = split_color(s.fill);
        self.buf.extend_from_slice(&[
            OP_STYLE, srgb, sa, frgb, fa, s.width, s.dash.0, s.dash.1, s.opacity, s.rough, s.seed,
        ]);
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32) {
        self.buf.extend_from_slice(&[OP_RECT, x, y, w, h, radius]);
    }

    pub fn diamond(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32) {
        self.buf.extend_from_slice(&[OP_DIAMOND, x, y, w, h, radius]);
    }

    pub fn ellipse(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.buf.extend_from_slice(&[OP_ELLIPSE, x, y, w, h]);
    }

    pub fn poly(&mut self, pts: &[(f32, f32)], flags: f32) {
        self.buf.extend_from_slice(&[OP_POLY, pts.len() as f32, flags]);
        for p in pts {
            self.buf.push(p.0);
            self.buf.push(p.1);
        }
    }

    pub fn cubic(&mut self, c: &[(f32, f32); 4]) {
        self.buf.extend_from_slice(&[
            OP_CUBIC, c[0].0, c[0].1, c[1].0, c[1].1, c[2].0, c[2].1, c[3].0, c[3].1,
        ]);
    }

    /// `filled`: a closed triangle painted in the stroke colour instead of two open wings.
    pub fn arrowhead(&mut self, tip: (f32, f32), angle: f32, size: f32, filled: bool) {
        self.buf.extend_from_slice(&[OP_ARROWHEAD, tip.0, tip.1, angle, size, filled as u8 as f32]);
    }

    #[allow(clippy::too_many_arguments)]
    /// `mode`: 0 text node, 1 shape label, 2 edge label, 3 text node wrapped
    /// at `w`. `halign`: 0 left, 1 centre, 2 right (ignored for edge labels).
    /// The text is filled with the current style's *stroke* colour.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, s: &str, x: f32, y: f32, w: f32, h: f32, font_size: f32, mode: f32, halign: f32) {
        let idx = self.strings.len() as f32;
        self.strings.push(s.to_string());
        self.buf.extend_from_slice(&[OP_TEXT, idx, x, y, w, h, font_size, mode, halign]);
    }

    /// A picture stretched over the box, clipped to `radius` corners. The
    /// string table carries the `ImageFile` id; JS resolves it to pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn image(&mut self, file_id: &str, x: f32, y: f32, w: f32, h: f32, radius: f32) {
        let idx = self.strings.len() as f32;
        self.strings.push(file_id.to_string());
        self.buf.extend_from_slice(&[OP_IMAGE, idx, x, y, w, h, radius]);
    }

    /// An SVG icon stretched over the box; JS replaces its `currentColor`
    /// with the current style's stroke colour.
    pub fn icon(&mut self, file_id: &str, x: f32, y: f32, w: f32, h: f32) {
        let idx = self.strings.len() as f32;
        self.strings.push(file_id.to_string());
        self.buf.extend_from_slice(&[OP_ICON, idx, x, y, w, h]);
    }

    pub fn rotate(&mut self, cx: f32, cy: f32, angle: f32) {
        self.buf.extend_from_slice(&[OP_ROTATE, cx, cy, angle]);
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32) {
        self.buf.extend_from_slice(&[OP_CIRCLE, cx, cy, r]);
    }
}

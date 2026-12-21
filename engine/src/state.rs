//! Scene graph: nodes (shapes), edges (connectors), normalized anchors and
//! derived edge geometry.
//!
//! Nodes and edges share one id space (ids start at 1; `0` means "none"), so a
//! selection, a hover target or a history delta can name either with a bare id.

use crate::shapes;
use colbin::Colbin;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub type Pt = (f32, f32);

/// The eight canonical anchor slots, in normalized bounding-box space.
pub const ANCHORS_8: [(f32, f32); 8] = [
    (0.0, 0.0), // Top-Left
    (0.5, 0.0), // Top-Center
    (1.0, 0.0), // Top-Right
    (1.0, 0.5), // Right-Center
    (1.0, 1.0), // Bottom-Right
    (0.5, 1.0), // Bottom-Center
    (0.0, 1.0), // Bottom-Left
    (0.0, 0.5), // Left-Center
];

/// Anchor slot index of the shape's centre: binding there makes the endpoint
/// *dynamic* (stored as `(0.5, 0.5)`), so it attaches to whichever of the 8
/// outline slots gives the best path at the moment.
pub const ANCHOR_CENTER: usize = 8;
/// Number of anchor slots a connectable shape exposes (8 outline + centre).
pub const ANCHOR_SLOTS: usize = 9;

/// True when a normalized binding is the dynamic centre anchor.
pub fn is_dynamic(nx: f32, ny: f32) -> bool {
    (nx - 0.5).abs() < 1e-4 && (ny - 0.5).abs() < 1e-4
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeKind {
    Rect = 0,
    Diamond = 1,
    Ellipse = 2,
    Text = 3,
    Freedraw = 4,
    /// A raster picture; `Node::image` names its `ImageFile`.
    Image = 5,
    /// A monochrome SVG icon (`Node::image` names its `ImageFile`), drawn in
    /// the stroke colour; the label is a caption below it.
    Icon = 6,
    /// A grid of text cells (`Node::cells`, `col_widths`, `row_heights`).
    Table = 7,
    /// A preset outline from the shape library (`Node::shape`, see `shapes`).
    Polygon = 8,
}

impl NodeKind {
    pub fn from_u8(v: u8) -> NodeKind {
        match v {
            1 => NodeKind::Diamond,
            2 => NodeKind::Ellipse,
            3 => NodeKind::Text,
            4 => NodeKind::Freedraw,
            5 => NodeKind::Image,
            6 => NodeKind::Icon,
            7 => NodeKind::Table,
            8 => NodeKind::Polygon,
            _ => NodeKind::Rect,
        }
    }
    /// Shapes that expose the 8 anchors and accept arrow bindings.
    pub fn connectable(self) -> bool {
        matches!(
            self,
            NodeKind::Rect
                | NodeKind::Diamond
                | NodeKind::Ellipse
                | NodeKind::Image
                | NodeKind::Icon
                | NodeKind::Table
                | NodeKind::Polygon
        )
    }
    /// Shapes whose background colour can be set.
    pub fn fillable(self) -> bool {
        matches!(
            self,
            NodeKind::Rect | NodeKind::Diamond | NodeKind::Ellipse | NodeKind::Text | NodeKind::Table | NodeKind::Polygon
        )
    }
    /// Shapes that show an `ImageFile` (saved with the document).
    pub fn uses_file(self) -> bool {
        matches!(self, NodeKind::Image | NodeKind::Icon)
    }
}

/// Line height of rendered text, × font size (`LINE_HEIGHT` in protocol.ts).
pub const LINE_HEIGHT: f32 = 1.25;
/// Gap between an icon and its caption.
pub const ICON_LABEL_GAP: f32 = 6.0;
/// How far an icon's caption box reaches past the icon on each side.
pub const ICON_LABEL_OVERHANG: f32 = 40.0;
/// Smallest column width / row height a table divider can be dragged to.
pub const TABLE_MIN_CELL: f32 = 12.0;

/// `n + 1` grid lines from `start` to `start + len`, split by `fractions`.
fn grid_lines(start: f32, len: f32, fractions: &[f32]) -> Vec<f32> {
    let mut lines = Vec::with_capacity(fractions.len() + 1);
    let mut at = start;
    lines.push(at);
    for f in fractions {
        at += f * len;
        lines.push(at);
    }
    // The last line is exactly the far edge, whatever the rounding.
    if let Some(last) = lines.last_mut() {
        *last = start + len;
    }
    lines
}

/// The encoded bytes of a picture (PNG, JPEG, WebP or GIF). Stored once per
/// document and shared by every image node showing it; `id` is a hash of
/// `data`, so pasting the same picture twice stores it once.
#[derive(Colbin, Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct ImageFile {
    #[cb(1)]
    pub id: String,
    /// MIME type, e.g. `image/png`.
    #[cb(2)]
    pub mime: String,
    /// Base64 in JSON, a raw blob in colbin.
    #[cb(3)]
    #[serde(with = "crate::codec::serde_base64")]
    pub data: Vec<u8>,
}

impl ImageFile {
    /// Content id: FNV-1a 64 of the bytes, as 16 hex digits.
    pub fn content_id(data: &[u8]) -> String {
        let mut h: u64 = 0xcbf29ce484222325;
        for b in data {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        format!("{h:016x}")
    }
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeKind {
    Arrow = 0,
    Line = 1,
    /// Filled triangular arrowhead.
    Triangle = 2,
}

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Routing {
    Straight = 0,
    Curved = 1,
    Orthogonal = 2,
}

impl Routing {
    pub fn from_u8(v: u8) -> Routing {
        match v {
            1 => Routing::Curved,
            2 => Routing::Orthogonal,
            _ => Routing::Straight,
        }
    }
}

/// Stroke style codes shared with the JS renderer.
pub const STROKE_SOLID: u8 = 0;
pub const STROKE_DASHED: u8 = 1;
pub const STROKE_DOTTED: u8 = 2;

/// Padding between a text node's text and its background, × font size.
pub const TEXT_BG_PAD: f32 = 0.3;

/// A shape. This struct is also the persisted record: field ids are pinned so
/// the colbin wire stays stable as the struct evolves.
#[derive(Colbin, Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Node {
    #[cb(1)]
    pub id: u32,
    #[cb(2)]
    pub kind: u8,
    #[cb(3)]
    pub x: f32,
    #[cb(4)]
    pub y: f32,
    #[cb(5)]
    pub w: f32,
    #[cb(6)]
    pub h: f32,
    /// 0xRRGGBBAA
    #[cb(7)]
    pub stroke_color: u32,
    /// 0xRRGGBBAA (alpha 0 = transparent)
    #[cb(8)]
    pub fill_color: u32,
    #[cb(9)]
    pub stroke_width: f32,
    #[cb(10)]
    pub stroke_style: u8,
    /// 0 clean, 1 sketchy, 2 rough
    #[cb(11)]
    pub sloppiness: u8,
    #[cb(12)]
    pub rounded: bool,
    /// 0..=1
    #[cb(13)]
    pub opacity: f32,
    #[cb(14)]
    pub z_index: i32,
    #[cb(15)]
    pub label: String,
    #[cb(16)]
    pub font_size: f32,
    /// Freedraw only: interleaved x,y normalized to the bbox, scaled to 0..=65535.
    #[cb(17)]
    pub points: Vec<u16>,
    /// Text only: the user fixed the box width, so the text word-wraps at `w`
    /// instead of the box growing to fit the longest line.
    #[cb(18)]
    pub wrap: bool,
    /// Text only: user-set minimum box height (0 = fit the content). The box
    /// still grows past it as the text gets longer.
    #[cb(19)]
    pub min_h: f32,
    /// Image only: id of the `ImageFile` it shows.
    #[cb(20)]
    pub image: String,
    /// 0xRRGGBBAA of the label / text. 0 = legacy document: the text takes
    /// `stroke_color` (see `text_rgba`).
    #[cb(21)]
    pub text_color: u32,
    /// `TEXT_ALIGN_*`; 0 = the kind's default (left for text, centre for shapes).
    #[cb(22)]
    pub text_align: u8,
    /// Table only: cell texts, row by row (`rows × cols` entries).
    #[cb(23)]
    pub cells: Vec<String>,
    /// Table only: column widths as fractions of `w` (they add up to 1).
    #[cb(24)]
    pub col_widths: Vec<f32>,
    /// Table only: row heights as fractions of `h` (they add up to 1).
    #[cb(25)]
    pub row_heights: Vec<f32>,
    /// Clockwise rotation in radians about the box centre. `x, y, w, h` and
    /// every other geometry field describe the unrotated box.
    #[cb(26)]
    pub angle: f32,
    /// Polygon only: which preset outline it draws (`shapes::*`).
    #[cb(27)]
    pub shape: u8,
}

/// Rotates `p` by `angle` radians (clockwise on screen) about `c`.
pub fn rotate_about(p: Pt, c: Pt, angle: f32) -> Pt {
    if angle == 0.0 {
        return p;
    }
    let (s, co) = angle.sin_cos();
    let (dx, dy) = (p.0 - c.0, p.1 - c.1);
    (c.0 + dx * co - dy * s, c.1 + dx * s + dy * co)
}

/// Axis-aligned bounds of box `b` (`x0, y0, x1, y1`) rotated by `angle` about `c`.
pub fn rotated_bounds(b: (f32, f32, f32, f32), c: Pt, angle: f32) -> (f32, f32, f32, f32) {
    if angle == 0.0 {
        return b;
    }
    let mut out = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in [(b.0, b.1), (b.2, b.1), (b.2, b.3), (b.0, b.3)] {
        let q = rotate_about(p, c, angle);
        out = (out.0.min(q.0), out.1.min(q.1), out.2.max(q.0), out.3.max(q.1));
    }
    out
}

/// Horizontal text alignment codes (`Node::text_align`, render list `halign` is
/// these minus one).
pub const TEXT_ALIGN_DEFAULT: u8 = 0;
pub const TEXT_ALIGN_LEFT: u8 = 1;
pub const TEXT_ALIGN_CENTER: u8 = 2;
pub const TEXT_ALIGN_RIGHT: u8 = 3;

impl Node {
    pub fn kind(&self) -> NodeKind {
        NodeKind::from_u8(self.kind)
    }
    /// The unrotated box `(x0, y0, x1, y1)`, in the node's local frame.
    pub fn local_bbox(&self) -> (f32, f32, f32, f32) {
        (self.x, self.y, self.x + self.w, self.y + self.h)
    }
    /// Axis-aligned world bounds of the (possibly rotated) box.
    pub fn bbox(&self) -> (f32, f32, f32, f32) {
        rotated_bounds(self.local_bbox(), self.center(), self.angle)
    }
    pub fn center(&self) -> Pt {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
    /// Local (unrotated) frame -> world.
    pub fn to_world(&self, p: Pt) -> Pt {
        rotate_about(p, self.center(), self.angle)
    }
    /// World -> local (unrotated) frame.
    pub fn to_local(&self, p: Pt) -> Pt {
        rotate_about(p, self.center(), -self.angle)
    }
    /// Local point at normalized box position `(nx, ny)`.
    pub fn local_point(&self, nx: f32, ny: f32) -> Pt {
        (self.x + self.w * nx, self.y + self.h * ny)
    }
    pub fn world_point(&self, nx: f32, ny: f32) -> Pt {
        self.to_world(self.local_point(nx, ny))
    }
    /// A world direction for a local one (rotation only).
    pub fn dir_to_world(&self, d: Pt) -> Pt {
        rotate_about(d, (0.0, 0.0), self.angle)
    }

    /// Normalized position of anchor slot `idx`, projected onto the outline for
    /// non-rectangular shapes (a diamond's or ellipse's bbox corner is not on
    /// the shape, so the corner slots slide inward along the diagonal).
    pub fn anchor_norm(&self, idx: usize) -> (f32, f32) {
        if idx == ANCHOR_CENTER {
            return (0.5, 0.5);
        }
        let (ax, ay) = ANCHORS_8[idx];
        if self.kind() == NodeKind::Polygon {
            return shapes::anchor(self.shape, (ax, ay));
        }
        let corner = ax != 0.5 && ay != 0.5;
        if !corner {
            return (ax, ay);
        }
        let t = match self.kind() {
            NodeKind::Diamond => 0.5,
            NodeKind::Ellipse => std::f32::consts::FRAC_1_SQRT_2,
            _ => 1.0,
        };
        (0.5 + (ax - 0.5) * t, 0.5 + (ay - 0.5) * t)
    }

    pub fn anchor_world(&self, idx: usize) -> Pt {
        let (nx, ny) = self.anchor_norm(idx);
        self.outline_point(nx, ny)
    }

    /// Colour of the label / text.
    pub fn text_rgba(&self) -> u32 {
        if self.text_color != 0 { self.text_color } else { self.stroke_color }
    }

    /// Resolved alignment: `TEXT_ALIGN_LEFT`, `_CENTER` or `_RIGHT`.
    pub fn text_halign(&self) -> u8 {
        match self.text_align {
            TEXT_ALIGN_LEFT | TEXT_ALIGN_CENTER | TEXT_ALIGN_RIGHT => self.text_align,
            _ if matches!(self.kind(), NodeKind::Text | NodeKind::Table) => TEXT_ALIGN_LEFT,
            _ => TEXT_ALIGN_CENTER,
        }
    }

    /// Text only: whether the stroke draws a border around the text box. Legacy
    /// text (`text_color == 0`) used the stroke as its text colour, so no.
    pub fn text_border(&self) -> bool {
        self.kind() == NodeKind::Text && self.text_color != 0 && self.stroke_color & 0xff != 0 && self.stroke_width > 0.0
    }

    /// Text only: the background/border box (`x, y, w, h, radius`), padded out
    /// from the text box by `TEXT_BG_PAD` × font size; `None` when it has
    /// neither. Mirrored by the edit overlay in `TextOverlay.svelte`.
    pub fn text_background(&self) -> Option<(f32, f32, f32, f32, f32)> {
        let p = self.text_bg_pad();
        if p == 0.0 {
            return None;
        }
        let (w, h) = (self.w + 2.0 * p, self.h + 2.0 * p);
        let r = if self.rounded { (w.min(h) * 0.25).min(32.0) } else { 0.0 };
        Some((self.x - p, self.y - p, w, h, r))
    }

    /// How far a text node's background/border reaches past its bbox (0 if none).
    pub fn text_bg_pad(&self) -> f32 {
        let boxed = self.kind() == NodeKind::Text && (self.fill_color & 0xff != 0 || self.text_border());
        if boxed { self.font_size * TEXT_BG_PAD } else { 0.0 }
    }

    /// Icon only: where its caption goes (`x, y, w`), centred below the icon
    /// and wider than it. Mirrored by the edit overlay (mode 2).
    pub fn icon_caption_origin(&self) -> (f32, f32, f32) {
        (self.x - ICON_LABEL_OVERHANG, self.y + self.h + ICON_LABEL_GAP, self.w + 2.0 * ICON_LABEL_OVERHANG)
    }

    /// Icon only: the caption's box `(x, y, w, h)`, `None` without a caption.
    /// The height is an estimate (Rust cannot measure text): enough for
    /// bounds, culling and hit-testing.
    pub fn icon_label_box(&self) -> Option<(f32, f32, f32, f32)> {
        if self.kind() != NodeKind::Icon || self.label.is_empty() {
            return None;
        }
        let (x, y, w) = self.icon_caption_origin();
        let fs = self.font_size.max(1.0);
        let per_line = (w / (fs * 0.55)).max(1.0);
        let lines: f32 = self.label.split('\n').map(|l| (l.chars().count() as f32 / per_line).ceil().max(1.0)).sum();
        Some((x, y, w, lines * fs * LINE_HEIGHT))
    }

    /// Bounding box of everything the node paints (an icon's caption included).
    pub fn visual_bbox(&self) -> (f32, f32, f32, f32) {
        let (x0, y0, x1, y1) = self.local_bbox();
        let p = self.text_bg_pad();
        let b = (x0 - p, y0 - p, x1 + p, y1 + p);
        let b = match self.icon_label_box() {
            Some((x, y, w, h)) => (b.0.min(x), b.1.min(y), b.2.max(x + w), b.3.max(y + h)),
            None => b,
        };
        rotated_bounds(b, self.center(), self.angle)
    }

    // ----- tables -----

    /// `(rows, cols)` of a table.
    pub fn table_dims(&self) -> (usize, usize) {
        (self.row_heights.len(), self.col_widths.len())
    }

    /// World x of each column line, left edge to right edge (`cols + 1`).
    pub fn table_col_lines(&self) -> Vec<f32> {
        grid_lines(self.x, self.w, &self.col_widths)
    }

    /// World y of each row line, top edge to bottom edge (`rows + 1`).
    pub fn table_row_lines(&self) -> Vec<f32> {
        grid_lines(self.y, self.h, &self.row_heights)
    }

    /// Box `(x, y, w, h)` of cell `idx` (row-major).
    pub fn table_cell_rect(&self, idx: usize) -> Option<(f32, f32, f32, f32)> {
        let (rows, cols) = self.table_dims();
        if cols == 0 || idx >= rows * cols {
            return None;
        }
        let (r, c) = (idx / cols, idx % cols);
        let (xs, ys) = (self.table_col_lines(), self.table_row_lines());
        Some((xs[c], ys[r], xs[c + 1] - xs[c], ys[r + 1] - ys[r]))
    }

    /// Index of the cell under world point `p`, if any.
    pub fn table_cell_at(&self, p: Pt) -> Option<usize> {
        let p = self.to_local(p);
        let (xs, ys) = (self.table_col_lines(), self.table_row_lines());
        let c = xs.windows(2).position(|s| p.0 >= s[0] && p.0 <= s[1])?;
        let r = ys.windows(2).position(|s| p.1 >= s[0] && p.1 <= s[1])?;
        Some(r * self.col_widths.len() + c)
    }

    /// Text of cell `idx` ("" past the end of a malformed table).
    pub fn table_cell(&self, idx: usize) -> &str {
        self.cells.get(idx).map(String::as_str).unwrap_or("")
    }

    /// Appends a column (`col`) or a row the size of an average one; the
    /// table grows so existing cells keep their size.
    pub fn table_add_line(&mut self, col: bool) {
        let at = if col { self.col_widths.len() } else { self.row_heights.len() };
        self.table_insert_line(col, at);
    }

    /// Inserts an empty column (`col`) or row, the size of an average one,
    /// before line `at` (clamped; `at == count` appends). The table grows so
    /// existing cells keep their size.
    pub fn table_insert_line(&mut self, col: bool, at: usize) {
        let (rows, cols) = self.table_dims();
        let (fractions, len) = if col { (&mut self.col_widths, &mut self.w) } else { (&mut self.row_heights, &mut self.h) };
        let at = at.min(fractions.len());
        let added = *len / fractions.len().max(1) as f32;
        let grown = *len + added;
        for f in fractions.iter_mut() {
            *f *= *len / grown;
        }
        fractions.insert(at, added / grown);
        *len = grown;
        let mut cells = std::mem::take(&mut self.cells);
        cells.resize(rows * cols, String::new());
        self.cells = if col {
            let at = at.min(cols);
            cells
                .chunks(cols.max(1))
                .flat_map(|row| row[..at].iter().cloned().chain([String::new()]).chain(row[at..].iter().cloned()))
                .collect()
        } else {
            let split = at.min(rows) * cols;
            let tail = cells.split_off(split);
            cells.into_iter().chain(std::iter::repeat_n(String::new(), cols)).chain(tail).collect()
        };
    }

    /// Removes the last column (`col`) or row and shrinks the table by its
    /// size. A table keeps at least one of each.
    pub fn table_remove_line(&mut self, col: bool) {
        let at = if col { self.col_widths.len() } else { self.row_heights.len() };
        self.table_remove_line_at(col, at.saturating_sub(1));
    }

    /// Removes column (`col`) or row `at` and shrinks the table by its size.
    /// A table keeps at least one of each; an out-of-range `at` is ignored.
    pub fn table_remove_line_at(&mut self, col: bool, at: usize) {
        let (rows, cols) = self.table_dims();
        let count = if col { cols } else { rows };
        if count <= 1 || at >= count {
            return;
        }
        let (fractions, len) = if col { (&mut self.col_widths, &mut self.w) } else { (&mut self.row_heights, &mut self.h) };
        let removed = fractions.remove(at);
        let shrunk = (*len * (1.0 - removed)).max(1.0);
        let rest: f32 = fractions.iter().sum::<f32>().max(1e-6);
        for f in fractions.iter_mut() {
            *f /= rest;
        }
        *len = shrunk;
        let mut cells = std::mem::take(&mut self.cells);
        cells.resize(rows * cols, String::new());
        self.cells = if col {
            cells.chunks(cols).flat_map(|row| row[..at].iter().chain(&row[at + 1..]).cloned()).collect()
        } else {
            cells.drain(at * cols..(at + 1) * cols);
            cells
        };
    }

    /// Corner radius of a rounded rectangle (0 for every other shape).
    /// Excalidraw's adaptive radius: 25% of the short side, capped at 32.
    pub fn corner_radius(&self) -> f32 {
        if self.rounded && matches!(self.kind(), NodeKind::Rect | NodeKind::Image) { (self.w.min(self.h) * 0.25).min(32.0) } else { 0.0 }
    }

    /// World position of a bound point `(nx, ny)`, pulled onto the arc when
    /// it falls in a rounded rectangle's corner (a bbox corner is outside the
    /// drawn shape). Resolved at read time, so bindings stay normalized and
    /// keep hugging the arc as the shape is resized.
    pub fn outline_point(&self, nx: f32, ny: f32) -> Pt {
        self.to_world(self.local_outline_point(nx, ny))
    }

    /// `outline_point` in the local (unrotated) frame.
    fn local_outline_point(&self, nx: f32, ny: f32) -> Pt {
        let p = self.local_point(nx, ny);
        let r = self.corner_radius();
        if r <= 0.0 {
            return p;
        }
        let cx = if nx < 0.5 { self.x + r } else { self.x + self.w - r };
        let cy = if ny < 0.5 { self.y + r } else { self.y + self.h - r };
        let (dx, dy) = (p.0 - cx, p.1 - cy);
        let in_corner = (if nx < 0.5 { dx < 0.0 } else { dx > 0.0 }) && (if ny < 0.5 { dy < 0.0 } else { dy > 0.0 });
        let d = dx.hypot(dy);
        if !in_corner || d < 1e-6 {
            return p;
        }
        (cx + dx / d * r, cy + dy / d * r)
    }

    /// Approximate signed distance from world point `p` to the shape outline:
    /// negative inside, positive outside. Exact for rects and diamonds, a
    /// first-order estimate for ellipses (accurate near the outline).
    pub fn outline_distance(&self, p: Pt) -> f32 {
        let p = self.to_local(p);
        let (cx, cy) = self.center();
        let a = (self.w * 0.5).max(0.5);
        let b = (self.h * 0.5).max(0.5);
        let (dx, dy) = ((p.0 - cx).abs(), (p.1 - cy).abs());
        match self.kind() {
            NodeKind::Diamond => (dx / a + dy / b - 1.0) / (1.0 / (a * a) + 1.0 / (b * b)).sqrt(),
            NodeKind::Polygon => {
                let pts = self.polygon_local_points();
                let d = shapes::outline_dist(p, &pts);
                if shapes::inside(p, &pts) { -d } else { d }
            }
            NodeKind::Ellipse => {
                let g = (dx / (a * a)).hypot(dy / (b * b));
                if g < 1e-6 {
                    return -a.min(b);
                }
                let r = (dx / a).hypot(dy / b);
                (r - 1.0) * r / g
            }
            _ => {
                let (ox, oy) = (dx - a, dy - b);
                if ox > 0.0 || oy > 0.0 { ox.max(0.0).hypot(oy.max(0.0)) } else { ox.max(oy) }
            }
        }
    }

    /// Precise point-in-shape test (world units, `pad` grows the shape).
    pub fn contains(&self, p: Pt, pad: f32) -> bool {
        let p = self.to_local(p);
        // An icon's caption is part of it: clicking the text selects the icon.
        if let Some((x, y, w, h)) = self.icon_label_box()
            && p.0 >= x - pad && p.0 <= x + w + pad && p.1 >= y - pad && p.1 <= y + h + pad {
            return true;
        }
        let pad = pad + self.text_bg_pad();
        let (x0, y0, x1, y1) = self.local_bbox();
        if p.0 < x0 - pad || p.0 > x1 + pad || p.1 < y0 - pad || p.1 > y1 + pad {
            return false;
        }
        let (cx, cy) = self.center();
        let hw = (self.w * 0.5).max(0.5) + pad;
        let hh = (self.h * 0.5).max(0.5) + pad;
        let dx = (p.0 - cx) / hw;
        let dy = (p.1 - cy) / hh;
        match self.kind() {
            NodeKind::Diamond => dx.abs() + dy.abs() <= 1.0,
            NodeKind::Ellipse => dx * dx + dy * dy <= 1.0,
            NodeKind::Polygon => {
                let pts = self.polygon_local_points();
                shapes::inside(p, &pts) || (pad > 0.0 && shapes::outline_dist(p, &pts) <= pad)
            }
            NodeKind::Freedraw => {
                // Hit the stroke, not the bbox.
                let pts = self.freedraw_local_points();
                let tol = pad + self.stroke_width;
                pts.windows(2).any(|s| dist_to_segment(p, s[0], s[1]) <= tol)
                    || (pts.len() == 1 && dist(p, pts[0]) <= tol)
            }
            _ => true,
        }
    }

    /// Polygon only: its outline in the local (unrotated) frame.
    pub fn polygon_local_points(&self) -> Vec<Pt> {
        shapes::outline(self.shape).into_iter().map(|(nx, ny)| self.local_point(nx, ny)).collect()
    }

    /// Polygon only: its detail strokes (e.g. a cylinder's rim) in the local frame.
    pub fn polygon_local_details(&self) -> Vec<Vec<Pt>> {
        if self.kind() != NodeKind::Polygon {
            return Vec::new();
        }
        shapes::details(self.shape)
            .into_iter()
            .map(|s| s.into_iter().map(|(nx, ny)| self.local_point(nx, ny)).collect())
            .collect()
    }

    /// Box `(x, y, w, h)` a shape's label is laid out in (local frame): the
    /// whole box, or for a library shape the part of it inside the outline.
    pub fn label_rect(&self) -> (f32, f32, f32, f32) {
        if self.kind() != NodeKind::Polygon {
            return (self.x, self.y, self.w, self.h);
        }
        let (x0, y0, x1, y1) = shapes::label_box(self.shape);
        let (a, b) = (self.local_point(x0, y0), self.local_point(x1, y1));
        (a.0, a.1, b.0 - a.0, b.1 - a.1)
    }

    /// A freehand stroke's points in the local (unrotated) frame.
    pub fn freedraw_local_points(&self) -> Vec<Pt> {
        self.points
            .as_chunks::<2>().0.iter()
            .map(|c| {
                self.local_point(c[0] as f32 / 65535.0, c[1] as f32 / 65535.0)
            })
            .collect()
    }

    /// How far world point `p` is inside the drawn shape (positive inside,
    /// ≤ 0 outside). Unlike `outline_distance` it follows a rounded
    /// rectangle's arcs, so a path leaving a rounded corner is not mistaken
    /// for one cutting through.
    fn inside_depth(&self, p: Pt) -> f32 {
        let r = self.corner_radius();
        if r <= 0.0 {
            return -self.outline_distance(p);
        }
        let p = self.to_local(p);
        let (cx, cy) = self.center();
        let qx = (p.0 - cx).abs() - (self.w * 0.5 - r);
        let qy = (p.1 - cy).abs() - (self.h * 0.5 - r);
        let outside = qx.max(0.0).hypot(qy.max(0.0));
        -(outside + qx.max(qy).min(0.0) - r)
    }

    /// Index of the anchor slot closest to `p` (the centre slot included).
    pub fn nearest_anchor(&self, p: Pt) -> usize {
        (0..ANCHOR_SLOTS)
            .min_by(|&a, &b| {
                dist(p, self.anchor_world(a)).total_cmp(&dist(p, self.anchor_world(b)))
            })
            .unwrap_or(0)
    }
}

/// A connector. Bound endpoints are stored as normalized anchors on their node
/// (`*_node_id != 0`); the absolute `*_x/*_y` are kept in sync for export and
/// are the source of truth only for unbound endpoints.
#[derive(Colbin, Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Edge {
    #[cb(1)]
    pub id: u32,
    #[cb(2)]
    pub kind: u8,
    #[cb(3)]
    pub start_x: f32,
    #[cb(4)]
    pub start_y: f32,
    #[cb(5)]
    pub end_x: f32,
    #[cb(6)]
    pub end_y: f32,
    #[cb(7)]
    pub start_node_id: u32,
    #[cb(8)]
    pub start_nx: f32,
    #[cb(9)]
    pub start_ny: f32,
    #[cb(10)]
    pub end_node_id: u32,
    #[cb(11)]
    pub end_nx: f32,
    #[cb(12)]
    pub end_ny: f32,
    #[cb(13)]
    pub routing: u8,
    #[cb(14)]
    pub stroke_color: u32,
    #[cb(15)]
    pub stroke_width: f32,
    #[cb(16)]
    pub stroke_style: u8,
    #[cb(17)]
    pub label: String,
    #[cb(18)]
    pub sloppiness: u8,
    #[cb(19)]
    pub opacity: f32,
    #[cb(20)]
    pub z_index: i32,
    #[cb(21)]
    pub font_size: f32,
    /// 0xRRGGBBAA of the label; 0 = legacy: the label takes `stroke_color`.
    #[cb(22)]
    pub text_color: u32,
}

impl Edge {
    pub fn text_rgba(&self) -> u32 {
        if self.text_color != 0 { self.text_color } else { self.stroke_color }
    }
    pub fn kind(&self) -> EdgeKind {
        match self.kind {
            1 => EdgeKind::Line,
            2 => EdgeKind::Triangle,
            _ => EdgeKind::Arrow,
        }
    }
    pub fn routing(&self) -> Routing {
        Routing::from_u8(self.routing)
    }
}

/// An edge's resolved path in world space.
#[derive(Clone, Debug)]
pub enum EdgePath {
    Poly(Vec<Pt>),
    Cubic([Pt; 4]),
}

impl EdgePath {
    pub fn bbox(&self) -> (f32, f32, f32, f32) {
        let pts: &[Pt] = match self {
            EdgePath::Poly(p) => p,
            EdgePath::Cubic(c) => c,
        };
        let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in pts {
            b.0 = b.0.min(p.0);
            b.1 = b.1.min(p.1);
            b.2 = b.2.max(p.0);
            b.3 = b.3.max(p.1);
        }
        b
    }

    pub fn distance(&self, p: Pt) -> f32 {
        match self {
            EdgePath::Poly(pts) => pts
                .windows(2)
                .map(|s| dist_to_segment(p, s[0], s[1]))
                .fold(f32::MAX, f32::min),
            EdgePath::Cubic(c) => {
                use kurbo::ParamCurveNearest;
                let k = |q: Pt| kurbo::Point::new(q.0 as f64, q.1 as f64);
                let bez = kurbo::CubicBez::new(k(c[0]), k(c[1]), k(c[2]), k(c[3]));
                bez.nearest(k(p), 0.1).distance_sq.sqrt() as f32
            }
        }
    }

    /// Point halfway along the path (by parameter for curves, by length for polylines).
    pub fn midpoint(&self) -> Pt {
        match self {
            EdgePath::Cubic(c) => {
                let t = 0.5f32;
                let mt = 1.0 - t;
                let a = mt * mt * mt;
                let b = 3.0 * mt * mt * t;
                let cc = 3.0 * mt * t * t;
                let d = t * t * t;
                (
                    a * c[0].0 + b * c[1].0 + cc * c[2].0 + d * c[3].0,
                    a * c[0].1 + b * c[1].1 + cc * c[2].1 + d * c[3].1,
                )
            }
            EdgePath::Poly(pts) => {
                let total: f32 = pts.windows(2).map(|s| dist(s[0], s[1])).sum();
                let mut remaining = total * 0.5;
                for s in pts.windows(2) {
                    let l = dist(s[0], s[1]);
                    if l >= remaining && l > 0.0 {
                        let t = remaining / l;
                        return (s[0].0 + (s[1].0 - s[0].0) * t, s[0].1 + (s[1].1 - s[0].1) * t);
                    }
                    remaining -= l;
                }
                pts.first().copied().unwrap_or((0.0, 0.0))
            }
        }
    }

    /// Angle (radians) of the path's direction as it arrives at its end.
    pub fn end_angle(&self) -> f32 {
        let (a, b) = match self {
            EdgePath::Cubic(c) => {
                if dist(c[2], c[3]) > 0.01 { (c[2], c[3]) } else { (c[0], c[3]) }
            }
            EdgePath::Poly(p) => {
                let n = p.len();
                if n < 2 {
                    return 0.0;
                }
                (p[n - 2], p[n - 1])
            }
        };
        (b.1 - a.1).atan2(b.0 - a.0)
    }
}

pub fn dist(a: Pt, b: Pt) -> f32 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

pub fn dist_to_segment(p: Pt, a: Pt, b: Pt) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len2 = dx * dx + dy * dy;
    if len2 <= f32::EPSILON {
        return dist(p, a);
    }
    let t = (((p.0 - a.0) * dx + (p.1 - a.1) * dy) / len2).clamp(0.0, 1.0);
    dist(p, (a.0 + dx * t, a.1 + dy * t))
}

/// The scene: every node and edge, keyed by id.
#[derive(Default, Clone)]
pub struct Scene {
    pub nodes: HashMap<u32, Node>,
    pub edges: HashMap<u32, Edge>,
    pub next_id: u32,
    /// Picture bytes by `ImageFile::id`. Outside undo history: a file is
    /// immutable and kept even when no node shows it any more (an undo may
    /// bring the node back); only the referenced ones are saved.
    pub files: HashMap<String, ImageFile>,
}

/// Outward direction for an endpoint: from a bound anchor it points away from
/// the shape's centre (snapped to an axis for edge-midpoint slots); unbound it
/// points toward `toward`.
fn endpoint_dir(node: Option<&Node>, nx: f32, ny: f32, at: Pt, toward: Pt) -> Pt {
    if let Some(n) = node {
        let (dx, dy) = (nx - 0.5, ny - 0.5);
        if dx.abs() > 0.01 || dy.abs() > 0.01 {
            let (dx, dy) = (dx * n.w.max(1.0), dy * n.h.max(1.0));
            let l = (dx * dx + dy * dy).sqrt();
            return n.dir_to_world((dx / l, dy / l));
        }
    }
    let (dx, dy) = (toward.0 - at.0, toward.1 - at.1);
    let l = (dx * dx + dy * dy).sqrt();
    if l < 1e-3 { (1.0, 0.0) } else { (dx / l, dy / l) }
}

/// Snaps a direction to its dominant axis.
fn axis(d: Pt, fallback_delta: Pt) -> Pt {
    let (x, y) = if (d.0.abs() - d.1.abs()).abs() < 0.05 { fallback_delta } else { d };
    if x.abs() >= y.abs() { (x.signum(), 0.0) } else { (0.0, y.signum()) }
}

impl Scene {
    pub fn alloc_id(&mut self) -> u32 {
        self.next_id = self.next_id.max(1);
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    pub fn max_z(&self) -> i32 {
        self.nodes
            .values()
            .map(|n| n.z_index)
            .chain(self.edges.values().map(|e| e.z_index))
            .max()
            .unwrap_or(0)
    }

    pub fn exists(&self, id: u32) -> bool {
        self.nodes.contains_key(&id) || self.edges.contains_key(&id)
    }

    pub fn z_of(&self, id: u32) -> i32 {
        self.nodes
            .get(&id)
            .map(|n| n.z_index)
            .or_else(|| self.edges.get(&id).map(|e| e.z_index))
            .unwrap_or(0)
    }

    fn bound_node(&self, id: u32) -> Option<&Node> {
        if id == 0 { None } else { self.nodes.get(&id) }
    }

    /// Normalized anchors the edge actually attaches to (start, end). A
    /// dynamic (centre) binding is resolved to whichever outline slot yields
    /// the cheapest path; see `path_cost`.
    pub fn edge_anchors(&self, e: &Edge) -> ((f32, f32), (f32, f32)) {
        let fixed = ((e.start_nx, e.start_ny), (e.end_nx, e.end_ny));
        let sn = self.bound_node(e.start_node_id);
        let tn = self.bound_node(e.end_node_id);
        let s_dyn = sn.is_some() && is_dynamic(e.start_nx, e.start_ny);
        let t_dyn = tn.is_some() && is_dynamic(e.end_nx, e.end_ny);
        if !s_dyn && !t_dyn {
            return fixed;
        }
        // What each end aims at: the other shape's centre when that end is
        // dynamic too, else its fixed anchor or free point.
        let aim = |n: Option<&Node>, dynamic: bool, (nx, ny): (f32, f32), free: Pt| match n {
            Some(n) if dynamic => n.center(),
            Some(n) => n.outline_point(nx, ny),
            None => free,
        };
        let s_aim = aim(sn, s_dyn, fixed.0, (e.start_x, e.start_y));
        let t_aim = aim(tn, t_dyn, fixed.1, (e.end_x, e.end_y));
        let ss = candidate_slots(sn, s_dyn, fixed.0, t_aim, e.routing());
        let ts = candidate_slots(tn, t_dyn, fixed.1, s_aim, e.routing());
        let shapes: Vec<&Node> = sn.iter().chain(tn.iter()).copied().collect();

        let mut best = (f32::MAX, fixed);
        for &a in &ss {
            for &b in &ts {
                let path = path_between(e, sn, a, tn, b);
                let c = path_cost(&path, &shapes);
                if c < best.0 - 0.01 {
                    best = (c, (a, b));
                }
            }
        }
        best.1
    }

    /// Resolved absolute endpoints of an edge (bound endpoints follow their node).
    pub fn edge_endpoints(&self, e: &Edge) -> (Pt, Pt) {
        let (a, b) = self.edge_anchors(e);
        let start = match self.bound_node(e.start_node_id) {
            Some(n) => n.outline_point(a.0, a.1),
            None => (e.start_x, e.start_y),
        };
        let end = match self.bound_node(e.end_node_id) {
            Some(n) => n.outline_point(b.0, b.1),
            None => (e.end_x, e.end_y),
        };
        (start, end)
    }

    /// Recomputes the cached absolute endpoints of every edge from its bindings.
    pub fn sync_edges(&mut self) {
        let updates: Vec<(u32, Pt, Pt)> = self
            .edges
            .values()
            .filter(|e| e.start_node_id != 0 || e.end_node_id != 0)
            .map(|e| {
                let (s, t) = self.edge_endpoints(e);
                (e.id, s, t)
            })
            .collect();
        for (id, s, t) in updates {
            if let Some(e) = self.edges.get_mut(&id) {
                (e.start_x, e.start_y, e.end_x, e.end_y) = (s.0, s.1, t.0, t.1);
            }
        }
    }

    pub fn edge_path(&self, e: &Edge) -> EdgePath {
        let (a, b) = self.edge_anchors(e);
        path_between(e, self.bound_node(e.start_node_id), a, self.bound_node(e.end_node_id), b)
    }

    /// Union of all item bounding boxes, or `None` for an empty scene.
    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        let mut b: Option<(f32, f32, f32, f32)> = None;
        let mut add = |x0: f32, y0: f32, x1: f32, y1: f32| {
            b = Some(match b {
                None => (x0, y0, x1, y1),
                Some(c) => (c.0.min(x0), c.1.min(y0), c.2.max(x1), c.3.max(y1)),
            });
        };
        for n in self.nodes.values() {
            let (x0, y0, x1, y1) = n.visual_bbox();
            add(x0, y0, x1, y1);
        }
        for e in self.edges.values() {
            let (x0, y0, x1, y1) = self.edge_path(e).bbox();
            add(x0, y0, x1, y1);
        }
        b
    }
}

/// Path of `e` with its ends attached at the given normalized anchors.
fn path_between(e: &Edge, sn: Option<&Node>, a: (f32, f32), tn: Option<&Node>, b: (f32, f32)) -> EdgePath {
    let s = sn.map_or((e.start_x, e.start_y), |n| n.outline_point(a.0, a.1));
    let t = tn.map_or((e.end_x, e.end_y), |n| n.outline_point(b.0, b.1));
    let obstacles: Vec<Rect> = sn.iter().chain(tn.iter()).map(|n| n.bbox()).collect();
    route(e.routing(), s, t, endpoint_dir(sn, a.0, a.1, s, t), endpoint_dir(tn, b.0, b.1, t, s), &obstacles)
}

/// Anchors an endpoint may use: the outline slots for a dynamic end (only
/// those facing `aim` when any do, which prunes most pairs up front), else
/// just its fixed anchor. Orthogonal routes only use the side midpoints: a
/// right-angle path leaving a corner sideways reads as a glitch.
fn candidate_slots(n: Option<&Node>, dynamic: bool, fixed: (f32, f32), aim: Pt, routing: Routing) -> Vec<(f32, f32)> {
    let Some(n) = n.filter(|_| dynamic) else { return vec![fixed] };
    let sides_only = routing == Routing::Orthogonal;
    let all: Vec<(f32, f32)> = (0..8).filter(|i| !sides_only || i % 2 == 1).map(|i| n.anchor_norm(i)).collect();
    let facing: Vec<(f32, f32)> = all
        .iter()
        .copied()
        .filter(|&(nx, ny)| {
            let p = n.outline_point(nx, ny);
            let d = endpoint_dir(Some(n), nx, ny, p, aim);
            (aim.0 - p.0) * d.0 + (aim.1 - p.1) * d.1 > 0.0
        })
        .collect();
    if facing.is_empty() { all } else { facing }
}

/// Extra cost per world unit a segment runs diagonally (`min(|dx|, |dy|)`),
/// so axis-aligned connections win over slightly shorter slanted ones.
const COST_DIAGONAL: f32 = 0.75;
/// Cost of each corner of a polyline path.
const COST_BEND: f32 = ORTHO_MARGIN;
/// Cost per world unit of path running inside one of the connected shapes.
const COST_INSIDE: f32 = 50.0;

/// How good a candidate path looks: shorter, straighter (horizontal or
/// vertical), fewer corners and never over the shapes it connects.
fn path_cost(path: &EdgePath, shapes: &[&Node]) -> f32 {
    let (pts, bends): (Vec<Pt>, usize) = match path {
        EdgePath::Poly(p) => (p.clone(), p.len().saturating_sub(2)),
        EdgePath::Cubic(c) => ((0..=16).map(|i| cubic_at(c, i as f32 / 16.0)).collect(), 0),
    };
    let mut cost = bends as f32 * COST_BEND;
    for w in pts.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dy) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
        let len = dx.hypot(dy);
        cost += len + dx.min(dy) * COST_DIAGONAL;
        // Sample the segment to measure how much of it lies inside a shape.
        let steps = (len / 4.0).ceil().max(1.0) as usize;
        let step = len / steps as f32;
        for i in 0..steps {
            let t = (i as f32 + 0.5) / steps as f32;
            let q = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            if shapes.iter().any(|n| n.inside_depth(q) > 1.5) {
                cost += step * COST_INSIDE;
            }
        }
    }
    cost
}

fn cubic_at(c: &[Pt; 4], t: f32) -> Pt {
    let u = 1.0 - t;
    let (a, b, cc, d) = (u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t);
    (
        a * c[0].0 + b * c[1].0 + cc * c[2].0 + d * c[3].0,
        a * c[0].1 + b * c[1].1 + cc * c[2].1 + d * c[3].1,
    )
}

/// Axis-aligned box `(x0, y0, x1, y1)`.
pub type Rect = (f32, f32, f32, f32);

/// Clearance kept between an orthogonal edge and the shapes it connects.
const ORTHO_MARGIN: f32 = 20.0;

/// Builds an edge path for the given routing. `ds`/`dt` are the outward
/// directions at the start and end; `obstacles` are the boxes of the shapes the
/// edge connects, which orthogonal routes steer around.
pub fn route(routing: Routing, s: Pt, t: Pt, ds: Pt, dt: Pt, obstacles: &[Rect]) -> EdgePath {
    match routing {
        Routing::Straight => EdgePath::Poly(vec![s, t]),
        Routing::Curved => {
            let k = (dist(s, t) * 0.4).max(30.0);
            EdgePath::Cubic([
                s,
                (s.0 + ds.0 * k, s.1 + ds.1 * k),
                (t.0 + dt.0 * k, t.1 + dt.1 * k),
                t,
            ])
        }
        Routing::Orthogonal => {
            let m = ORTHO_MARGIN;
            let ds = axis(ds, (t.0 - s.0, t.1 - s.1));
            let dt = axis(dt, (s.0 - t.0, s.1 - t.1));
            let p1 = (s.0 + ds.0 * m, s.1 + ds.1 * m);
            let p3 = (t.0 + dt.0 * m, t.1 + dt.1 * m);
            if let Some(pts) = ortho_detour(s, t, ds, dt, obstacles) {
                return EdgePath::Poly(pts);
            }
            let mut pts = vec![s, p1];
            if ds.0 != 0.0 {
                // Leave horizontally.
                if dt.0 != 0.0 {
                    let mx = (p1.0 + p3.0) * 0.5;
                    pts.push((mx, p1.1));
                    pts.push((mx, p3.1));
                } else {
                    pts.push((p3.0, p1.1));
                }
            } else if dt.1 != 0.0 {
                let my = (p1.1 + p3.1) * 0.5;
                pts.push((p1.0, my));
                pts.push((p3.0, my));
            } else {
                pts.push((p1.0, p3.1));
            }
            pts.push(p3);
            pts.push(t);
            EdgePath::Poly(simplify_collinear(pts))
        }
    }
}

/// Finds the cheapest orthogonal route from `s` to `t` that leaves along `ds`,
/// arrives along `-dt` and never cuts through an obstacle (inflated by the
/// margin). Returns the full point list, or `None` when there are no obstacles
/// or no candidate clears them (the caller then falls back to the plain elbow).
fn ortho_detour(s: Pt, t: Pt, ds: Pt, dt: Pt, obstacles: &[Rect]) -> Option<Vec<Pt>> {
    if obstacles.is_empty() {
        return None;
    }
    let m = ORTHO_MARGIN;
    let p1 = clear_stub(s, ds, obstacles);
    let p3 = clear_stub(t, dt, obstacles);

    // Order matters: on equal cost the earliest candidate wins, so centred
    // channels (between the stubs, or in the gap between two shapes) go first.
    let mut xs = vec![(p1.0 + p3.0) * 0.5];
    let mut ys = vec![(p1.1 + p3.1) * 0.5];
    for a in obstacles {
        for b in obstacles {
            if a.2 < b.0 {
                xs.push((a.2 + b.0) * 0.5);
            }
            if a.3 < b.1 {
                ys.push((a.3 + b.1) * 0.5);
            }
        }
    }
    xs.extend([p1.0, p3.0]);
    ys.extend([p1.1, p3.1]);
    for &(x0, y0, x1, y1) in obstacles {
        xs.extend([x0 - m, x1 + m]);
        ys.extend([y0 - m, y1 + m]);
    }

    let mut candidates: Vec<Vec<Pt>> = vec![vec![]];
    for &x in &xs {
        candidates.push(vec![(x, p1.1), (x, p3.1)]);
    }
    for &y in &ys {
        candidates.push(vec![(p1.0, y), (p3.0, y)]);
    }
    candidates.push(vec![(p1.0, p3.1)]);
    candidates.push(vec![(p3.0, p1.1)]);
    for &x in &xs {
        for &y in &ys {
            candidates.push(vec![(p1.0, y), (x, y), (x, p3.1)]);
            candidates.push(vec![(x, p1.1), (x, y), (p3.0, y)]);
        }
    }

    let mut best: Option<(f32, Vec<Pt>)> = None;
    for mid in candidates {
        let mut core = vec![p1];
        core.extend(mid);
        core.push(p3);
        let core = simplify_collinear(core);
        if !detour_is_valid(&core, ds, dt, obstacles) {
            continue;
        }
        let mut pts = vec![s];
        pts.extend(core);
        pts.push(t);
        let pts = simplify_collinear(pts);
        let len: f32 = pts.windows(2).map(|w| (w[1].0 - w[0].0).abs() + (w[1].1 - w[0].1).abs()).sum();
        // Each extra corner costs as much as a short detour, so the router
        // prefers simple elbows when they are available.
        let cost = len + pts.len().saturating_sub(2) as f32 * m;
        if best.as_ref().is_none_or(|(c, _)| cost < *c - 0.01) {
            best = Some((cost, pts));
        }
    }
    best.map(|(_, pts)| pts)
}

/// First routing point outside the endpoint's own shape: `m` past the anchor,
/// pushed further along `d` when the anchor sits inside the shape's box (e.g.
/// on a rounded corner).
fn clear_stub(p: Pt, d: Pt, obstacles: &[Rect]) -> Pt {
    let m = ORTHO_MARGIN;
    let mut q = (p.0 + d.0 * m, p.1 + d.1 * m);
    for &(x0, y0, x1, y1) in obstacles {
        let owns = p.0 >= x0 - 1.0 && p.0 <= x1 + 1.0 && p.1 >= y0 - 1.0 && p.1 <= y1 + 1.0;
        if !owns {
            continue;
        }
        if d.0 > 0.0 {
            q.0 = q.0.max(x1 + m);
        } else if d.0 < 0.0 {
            q.0 = q.0.min(x0 - m);
        } else if d.1 > 0.0 {
            q.1 = q.1.max(y1 + m);
        } else if d.1 < 0.0 {
            q.1 = q.1.min(y0 - m);
        }
    }
    q
}

/// `core` runs from the start stub to the end stub. It must be axis-aligned,
/// must not double back over either stub and must stay clear of every obstacle.
fn detour_is_valid(core: &[Pt], ds: Pt, dt: Pt, obstacles: &[Rect]) -> bool {
    let n = core.len();
    if n >= 2 {
        let (a, b) = (core[0], core[1]);
        if (b.0 - a.0) * ds.0 + (b.1 - a.1) * ds.1 < -0.01 {
            return false;
        }
        let (a, b) = (core[n - 2], core[n - 1]);
        if (b.0 - a.0) * dt.0 + (b.1 - a.1) * dt.1 > 0.01 {
            return false;
        }
    }
    let pad = ORTHO_MARGIN - 0.5;
    core.windows(2).all(|w| {
        let (a, b) = (w[0], w[1]);
        if (a.0 - b.0).abs() > 0.01 && (a.1 - b.1).abs() > 0.01 {
            return false;
        }
        let (sx0, sx1) = (a.0.min(b.0), a.0.max(b.0));
        let (sy0, sy1) = (a.1.min(b.1), a.1.max(b.1));
        !obstacles.iter().any(|&(x0, y0, x1, y1)| {
            sx1 > x0 - pad && sx0 < x1 + pad && sy1 > y0 - pad && sy0 < y1 + pad
        })
    })
}

fn simplify_collinear(pts: Vec<Pt>) -> Vec<Pt> {
    let mut out: Vec<Pt> = Vec::with_capacity(pts.len());
    for p in pts {
        if let Some(&last) = out.last()
            && dist(last, p) < 0.01 {
                continue;
            }
        if out.len() >= 2 {
            let a = out[out.len() - 2];
            let b = out[out.len() - 1];
            let cross = (b.0 - a.0) * (p.1 - b.1) - (b.1 - a.1) * (p.0 - b.0);
            let dot = (b.0 - a.0) * (p.0 - b.0) + (b.1 - a.1) * (p.1 - b.1);
            if cross.abs() < 0.01 && dot >= 0.0 {
                out.pop();
            }
        }
        out.push(p);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(rounded: bool) -> Node {
        Node { id: 1, kind: NodeKind::Rect as u8, x: 0.0, y: 0.0, w: 200.0, h: 100.0, rounded, ..Default::default() }
    }

    /// 2×3 table with cells "a".."f", 300×100.
    fn table() -> Node {
        Node {
            id: 1,
            kind: NodeKind::Table as u8,
            w: 300.0,
            h: 100.0,
            cells: ["a", "b", "c", "d", "e", "f"].map(String::from).to_vec(),
            col_widths: vec![1.0 / 3.0; 3],
            row_heights: vec![0.5; 2],
            ..Default::default()
        }
    }

    #[test]
    fn table_removes_a_middle_column_and_row() {
        let mut t = table();
        t.table_remove_line_at(true, 1);
        assert_eq!(t.table_dims(), (2, 2));
        assert_eq!(t.cells, ["a", "c", "d", "f"]);
        assert!((t.w - 200.0).abs() < 1e-3);
        t.table_remove_line_at(false, 0);
        assert_eq!(t.cells, ["d", "f"]);
        assert!((t.h - 50.0).abs() < 1e-3);
        // The last row stays; out-of-range indices are ignored.
        t.table_remove_line_at(false, 0);
        t.table_remove_line_at(true, 5);
        assert_eq!(t.cells, ["d", "f"]);
    }

    #[test]
    fn table_inserts_a_column_and_row_in_place() {
        let mut t = table();
        t.table_insert_line(true, 1);
        assert_eq!(t.table_dims(), (2, 4));
        assert_eq!(t.cells, ["a", "", "b", "c", "d", "", "e", "f"]);
        assert!((t.w - 400.0).abs() < 1e-3);
        t.table_insert_line(false, 0);
        assert_eq!(t.table_dims(), (3, 4));
        assert_eq!(&t.cells[..4], ["", "", "", ""]);
        assert_eq!(&t.cells[4..], ["a", "", "b", "c", "d", "", "e", "f"]);
        let sum: f32 = t.col_widths.iter().sum();
        assert!((sum - 1.0).abs() < 1e-4);
    }

    #[test]
    fn rounded_corner_anchors_sit_on_the_arc() {
        let n = rect(true);
        let r = n.corner_radius();
        assert_eq!(r, 25.0);
        let k = r * std::f32::consts::FRAC_1_SQRT_2;
        let near = |a: Pt, b: Pt| (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3;
        // Corner slots: TL, TR, BR, BL.
        let (l, t, rr, b) = (r, r, 200.0 - r, 100.0 - r); // arc centres
        assert!(near(n.anchor_world(0), (l - k, t - k)));
        assert!(near(n.anchor_world(2), (rr + k, t - k)));
        assert!(near(n.anchor_world(4), (rr + k, b + k)));
        assert!(near(n.anchor_world(6), (l - k, b + k)));
        // Side midpoints are untouched.
        assert!(near(n.anchor_world(1), (100.0, 0.0)));
        assert!(near(n.anchor_world(3), (200.0, 50.0)));
        // An edge bound to the bbox corner resolves onto the arc too.
        let mut s = Scene::default();
        s.nodes.insert(1, n);
        let e = Edge { end_node_id: 1, end_nx: 1.0, end_ny: 1.0, ..Default::default() };
        assert!(near(s.edge_endpoints(&e).1, (rr + k, b + k)));
    }

    fn poly(p: EdgePath) -> Vec<Pt> {
        match p {
            EdgePath::Poly(v) => v,
            _ => panic!("expected a polyline"),
        }
    }

    fn crosses(path: &[Pt], (x0, y0, x1, y1): Rect) -> bool {
        path.windows(2).any(|w| {
            let (sx0, sx1) = (w[0].0.min(w[1].0), w[0].0.max(w[1].0));
            let (sy0, sy1) = (w[0].1.min(w[1].1), w[0].1.max(w[1].1));
            sx1 > x0 && sx0 < x1 && sy1 > y0 && sy0 < y1
        })
    }

    #[test]
    fn ortho_top_anchor_goes_over_its_own_shape() {
        // Source leaves from the top middle, target is entered from its left
        // side and sits lower-right: the route must go up, over and down,
        // never through the source box.
        let a: Rect = (0.0, 0.0, 200.0, 100.0);
        let b: Rect = (300.0, 50.0, 500.0, 150.0);
        let pts = poly(route(Routing::Orthogonal, (100.0, 0.0), (300.0, 100.0), (0.0, -1.0), (-1.0, 0.0), &[a, b]));
        assert!(!crosses(&pts, a), "{pts:?}");
        assert!(!crosses(&pts, b), "{pts:?}");
        assert_eq!(pts, vec![(100.0, 0.0), (100.0, -20.0), (250.0, -20.0), (250.0, 100.0), (300.0, 100.0)]);
    }

    #[test]
    fn ortho_facing_sides_keep_the_simple_elbow() {
        let a: Rect = (0.0, 0.0, 200.0, 100.0);
        let b: Rect = (300.0, 50.0, 500.0, 150.0);
        let pts = poly(route(Routing::Orthogonal, (200.0, 50.0), (300.0, 100.0), (1.0, 0.0), (-1.0, 0.0), &[a, b]));
        assert_eq!(pts, vec![(200.0, 50.0), (250.0, 50.0), (250.0, 100.0), (300.0, 100.0)]);
    }

    #[test]
    fn ortho_back_facing_sides_wrap_around() {
        // Source exits right, target (to the left) is entered from its left.
        let a: Rect = (300.0, 0.0, 500.0, 100.0);
        let b: Rect = (0.0, 200.0, 200.0, 300.0);
        let pts = poly(route(Routing::Orthogonal, (500.0, 50.0), (0.0, 250.0), (1.0, 0.0), (-1.0, 0.0), &[a, b]));
        assert!(!crosses(&pts, a), "{pts:?}");
        assert!(!crosses(&pts, b), "{pts:?}");
        assert!(pts[1].0 > 500.0 && pts[pts.len() - 2].0 < 0.0, "{pts:?}");
    }

    fn scene_with(a: Rect, b: Rect) -> Scene {
        let mut s = Scene::default();
        for (id, r) in [(1, a), (2, b)] {
            let n = Node { id, x: r.0, y: r.1, w: r.2 - r.0, h: r.3 - r.1, rounded: true, ..Default::default() };
            s.nodes.insert(id, n);
        }
        s
    }

    fn dynamic_edge(routing: Routing) -> Edge {
        Edge {
            start_node_id: 1,
            start_nx: 0.5,
            start_ny: 0.5,
            end_node_id: 2,
            end_nx: 0.5,
            end_ny: 0.5,
            routing: routing as u8,
            ..Default::default()
        }
    }

    #[test]
    fn dynamic_ends_pick_facing_side_midpoints() {
        // Side by side: right-middle of A to left-middle of B.
        let s = scene_with((0.0, 0.0, 200.0, 100.0), (400.0, 20.0, 600.0, 120.0));
        let e = dynamic_edge(Routing::Straight);
        assert_eq!(s.edge_anchors(&e), ((1.0, 0.5), (0.0, 0.5)));
        // Stacked: bottom-middle of A to top-middle of B.
        let s = scene_with((0.0, 0.0, 200.0, 100.0), (30.0, 300.0, 230.0, 400.0));
        assert_eq!(s.edge_anchors(&e), ((0.5, 1.0), (0.5, 0.0)));
    }

    #[test]
    fn dynamic_orthogonal_matches_the_screenshot_layout() {
        // The two shapes from the bug report: A low-left, B high-right with
        // their vertical spans overlapping.
        let s = scene_with((100.0, 195.0, 505.0, 400.0), (800.0, 100.0, 1190.0, 305.0));
        let e = dynamic_edge(Routing::Orthogonal);
        assert_eq!(s.edge_anchors(&e), ((1.0, 0.5), (0.0, 0.5)));
        let pts = poly(s.edge_path(&e));
        for n in s.nodes.values() {
            let (x0, y0, x1, y1) = n.bbox();
            assert!(!crosses(&pts, (x0 + 1.0, y0 + 1.0, x1 - 1.0, y1 - 1.0)), "{pts:?}");
        }
        assert_eq!(pts.len(), 4, "a single Z: {pts:?}");
    }

    #[test]
    fn dynamic_end_follows_a_fixed_or_free_other_end() {
        let s = scene_with((0.0, 0.0, 200.0, 100.0), (400.0, 20.0, 600.0, 120.0));
        // Free end far below A: A attaches at its bottom.
        let e = Edge { start_node_id: 1, start_nx: 0.5, start_ny: 0.5, end_x: 100.0, end_y: 500.0, ..Default::default() };
        assert_eq!(s.edge_anchors(&e).0, (0.5, 1.0));
        assert_eq!(s.edge_endpoints(&e).0, (100.0, 100.0));
        // Fixed end on B's top: dynamic A still leaves from its right side.
        let e = Edge { end_node_id: 2, end_nx: 0.5, end_ny: 0.0, ..dynamic_edge(Routing::Orthogonal) };
        assert_eq!(s.edge_anchors(&e).1, (0.5, 0.0));
        assert_eq!(s.edge_anchors(&e).0, (1.0, 0.5));
    }

    #[test]
    fn square_corners_stay_on_the_bbox() {
        let n = rect(false);
        assert_eq!(n.corner_radius(), 0.0);
        assert_eq!(n.anchor_world(4), (200.0, 100.0));
    }
}

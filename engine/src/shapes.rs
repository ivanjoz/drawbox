//! Preset outlines of `NodeKind::Polygon` nodes (the "Shapes" library):
//! triangles, polygons, a star, flowchart symbols and block arrows.
//!
//! Every preset is described in normalized box space (`0..=1` on both axes),
//! so it stretches with the node: the closed `outline` (curved presets are
//! sampled into many points), optional open `details` strokes drawn on top
//! (a cylinder's rim), the `label` box that keeps text inside the shape, and
//! the size a click drops it at.

use crate::state::{Pt, dist_to_segment};
use std::f32::consts::{PI, TAU};

pub const TRIANGLE: u8 = 0;
pub const RIGHT_TRIANGLE: u8 = 1;
pub const PENTAGON: u8 = 2;
pub const HEXAGON: u8 = 3;
pub const OCTAGON: u8 = 4;
pub const STAR: u8 = 5;
pub const CROSS: u8 = 6;
/// Flowchart input/output.
pub const PARALLELOGRAM: u8 = 7;
/// Flowchart manual operation.
pub const TRAPEZOID: u8 = 8;
/// Database / stored data.
pub const CYLINDER: u8 = 9;
pub const DOCUMENT: u8 = 10;
/// Speech bubble with a tail at the bottom left.
pub const CALLOUT: u8 = 11;
pub const CHEVRON: u8 = 12;
/// A process step pointing right (a "home plate").
pub const STEP: u8 = 13;
pub const ARROW_RIGHT: u8 = 14;
pub const ARROW_LEFT: u8 = 15;
pub const ARROW_UP: u8 = 16;
pub const ARROW_DOWN: u8 = 17;
pub const ARROW_BOTH: u8 = 18;
/// Number of presets; unknown codes draw as a triangle.
pub const COUNT: u8 = 19;

/// Normalized box `(x0, y0, x1, y1)`.
type Box = (f32, f32, f32, f32);

/// Height of a cylinder's elliptical caps, as a fraction of the box.
const CAP: f32 = 0.15;
/// Points per half-ellipse / wave when sampling curved presets.
const CURVE_STEPS: usize = 16;

/// Points of a regular `n`-gon (a star when `inner` is set: every other point
/// at that fraction of the radius), one vertex at the top, scaled to fill the
/// unit box.
fn regular(n: usize, inner: Option<f32>) -> Vec<Pt> {
    let count = if inner.is_some() { n * 2 } else { n };
    let pts: Vec<Pt> = (0..count)
        .map(|k| {
            let a = -PI / 2.0 + k as f32 * TAU / count as f32;
            let r = if k % 2 == 1 { inner.unwrap_or(1.0) } else { 1.0 };
            (r * a.cos(), r * a.sin())
        })
        .collect();
    fit(pts)
}

/// Scales `pts` to span exactly the unit box.
fn fit(pts: Vec<Pt>) -> Vec<Pt> {
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in &pts {
        (x0, y0, x1, y1) = (x0.min(p.0), y0.min(p.1), x1.max(p.0), y1.max(p.1));
    }
    let (w, h) = ((x1 - x0).max(1e-6), (y1 - y0).max(1e-6));
    pts.into_iter().map(|p| ((p.0 - x0) / w, (p.1 - y0) / h)).collect()
}

/// Half of an ellipse centred on `(0.5, cy)` with radii `(0.5, CAP)`, from
/// angle `a0` to `a1` (0 = right, π/2 = bottom).
fn arc(cy: f32, a0: f32, a1: f32) -> impl Iterator<Item = Pt> {
    (0..=CURVE_STEPS).map(move |i| {
        let a = a0 + (a1 - a0) * i as f32 / CURVE_STEPS as f32;
        (0.5 + 0.5 * a.cos(), cy + CAP * a.sin())
    })
}

/// The right-pointing block arrow; the other directions are mirrored or
/// transposed copies of it.
const ARROW: [Pt; 7] = [(0.0, 0.25), (0.6, 0.25), (0.6, 0.0), (1.0, 0.5), (0.6, 1.0), (0.6, 0.75), (0.0, 0.75)];
const ARROW_LABEL: Box = (0.0, 0.25, 0.72, 0.75);

/// Maps a right-arrow point to the arrow pointing in `shape`'s direction.
fn orient(shape: u8, p: Pt) -> Pt {
    match shape {
        ARROW_LEFT => (1.0 - p.0, p.1),
        ARROW_DOWN => (p.1, p.0),
        ARROW_UP => (p.1, 1.0 - p.0),
        _ => p,
    }
}

fn orient_box(shape: u8, b: Box) -> Box {
    let (a, c) = (orient(shape, (b.0, b.1)), orient(shape, (b.2, b.3)));
    (a.0.min(c.0), a.1.min(c.1), a.0.max(c.0), a.1.max(c.1))
}

/// Closed outline of preset `shape`, in normalized box space.
pub fn outline(shape: u8) -> Vec<Pt> {
    match shape {
        RIGHT_TRIANGLE => vec![(0.0, 0.0), (1.0, 1.0), (0.0, 1.0)],
        PENTAGON => regular(5, None),
        HEXAGON => vec![(0.25, 0.0), (0.75, 0.0), (1.0, 0.5), (0.75, 1.0), (0.25, 1.0), (0.0, 0.5)],
        OCTAGON => {
            let c = 1.0 - std::f32::consts::FRAC_1_SQRT_2;
            let d = 1.0 - c;
            vec![(c, 0.0), (d, 0.0), (1.0, c), (1.0, d), (d, 1.0), (c, 1.0), (0.0, d), (0.0, c)]
        }
        STAR => regular(5, Some(0.4)),
        CROSS => {
            let (a, b) = (1.0 / 3.0, 2.0 / 3.0);
            vec![
                (a, 0.0), (b, 0.0), (b, a), (1.0, a), (1.0, b), (b, b),
                (b, 1.0), (a, 1.0), (a, b), (0.0, b), (0.0, a), (a, a),
            ]
        }
        PARALLELOGRAM => vec![(0.2, 0.0), (1.0, 0.0), (0.8, 1.0), (0.0, 1.0)],
        TRAPEZOID => vec![(0.0, 0.0), (1.0, 0.0), (0.8, 1.0), (0.2, 1.0)],
        CYLINDER => {
            // Top cap over the top (left → right), down the right side, bottom
            // cap under the bottom (right → left); closing runs up the left.
            arc(CAP, PI, TAU).chain(arc(1.0 - CAP, 0.0, PI)).collect()
        }
        DOCUMENT => {
            // Wavy bottom edge: one sine period, dipping on the left.
            let mut pts = vec![(0.0, 0.0), (1.0, 0.0)];
            pts.extend((0..=CURVE_STEPS * 2).map(|i| {
                let x = 1.0 - i as f32 / (CURVE_STEPS * 2) as f32;
                (x, 0.88 + 0.1 * (TAU * x).sin())
            }));
            pts
        }
        CALLOUT => vec![(0.0, 0.0), (1.0, 0.0), (1.0, 0.75), (0.45, 0.75), (0.2, 1.0), (0.25, 0.75), (0.0, 0.75)],
        CHEVRON => vec![(0.0, 0.0), (0.75, 0.0), (1.0, 0.5), (0.75, 1.0), (0.0, 1.0), (0.25, 0.5)],
        STEP => vec![(0.0, 0.0), (0.75, 0.0), (1.0, 0.5), (0.75, 1.0), (0.0, 1.0)],
        ARROW_RIGHT | ARROW_LEFT | ARROW_UP | ARROW_DOWN => ARROW.iter().map(|&p| orient(shape, p)).collect(),
        ARROW_BOTH => vec![
            (0.0, 0.5), (0.25, 0.0), (0.25, 0.25), (0.75, 0.25), (0.75, 0.0),
            (1.0, 0.5), (0.75, 1.0), (0.75, 0.75), (0.25, 0.75), (0.25, 1.0),
        ],
        _ => vec![(0.5, 0.0), (1.0, 1.0), (0.0, 1.0)],
    }
}

/// Open strokes drawn over the outline (none for most presets).
pub fn details(shape: u8) -> Vec<Vec<Pt>> {
    match shape {
        // The front half of the top cap.
        CYLINDER => vec![arc(CAP, PI, 0.0).collect()],
        _ => Vec::new(),
    }
}

/// Where the label goes, in normalized box space: the roomiest box inside
/// the shape (the renderer also pads it horizontally).
pub fn label_box(shape: u8) -> Box {
    match shape {
        RIGHT_TRIANGLE => (0.0, 0.45, 0.6, 1.0),
        PENTAGON => (0.15, 0.3, 0.85, 0.95),
        HEXAGON => (0.15, 0.0, 0.85, 1.0),
        OCTAGON => (0.08, 0.08, 0.92, 0.92),
        STAR => (0.28, 0.36, 0.72, 0.78),
        CROSS => (0.0, 1.0 / 3.0, 1.0, 2.0 / 3.0),
        PARALLELOGRAM | TRAPEZOID => (0.15, 0.0, 0.85, 1.0),
        CYLINDER => (0.0, 2.0 * CAP, 1.0, 1.0 - CAP),
        DOCUMENT => (0.0, 0.0, 1.0, 0.8),
        CALLOUT => (0.0, 0.0, 1.0, 0.75),
        CHEVRON => (0.22, 0.0, 0.82, 1.0),
        STEP => (0.0, 0.0, 0.85, 1.0),
        ARROW_RIGHT | ARROW_LEFT | ARROW_UP | ARROW_DOWN => orient_box(shape, ARROW_LABEL),
        ARROW_BOTH => (0.15, 0.25, 0.85, 0.75),
        _ => (0.2, 0.45, 0.8, 1.0),
    }
}

/// Size (world units) of a preset dropped with a click.
pub fn default_size(shape: u8) -> (f32, f32) {
    match shape {
        PENTAGON | OCTAGON | STAR | CROSS => (120.0, 120.0),
        HEXAGON => (140.0, 120.0),
        CYLINDER => (120.0, 140.0),
        PARALLELOGRAM | TRAPEZOID | DOCUMENT | CALLOUT => (160.0, 90.0),
        CHEVRON | STEP => (160.0, 80.0),
        ARROW_RIGHT | ARROW_LEFT | ARROW_BOTH => (160.0, 80.0),
        ARROW_UP | ARROW_DOWN => (80.0, 160.0),
        _ => (140.0, 120.0),
    }
}

/// Point well inside preset `shape` that anchors are cast from: the box
/// centre, except where that lies on the outline (a right triangle's
/// hypotenuse runs through it).
fn origin(shape: u8) -> Pt {
    if shape == RIGHT_TRIANGLE { (1.0 / 3.0, 2.0 / 3.0) } else { (0.5, 0.5) }
}

/// Where the ray from inside the shape toward normalized point `toward`
/// leaves the outline (its farthest crossing), so every anchor slot sits on
/// the drawn shape. Ray casting commutes with the box's scaling, so the
/// result holds for any width and height.
pub fn anchor(shape: u8, toward: Pt) -> Pt {
    let o = origin(shape);
    let d = (toward.0 - o.0, toward.1 - o.1);
    let pts = outline(shape);
    let mut best: Option<f32> = None;
    for k in 0..pts.len() {
        let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
        let e = (b.0 - a.0, b.1 - a.1);
        let denom = d.0 * e.1 - d.1 * e.0;
        if denom.abs() < 1e-9 {
            continue;
        }
        let w = (a.0 - o.0, a.1 - o.1);
        let t = (w.0 * e.1 - w.1 * e.0) / denom;
        let s = (w.0 * d.1 - w.1 * d.0) / denom;
        if t > 1e-6 && (-1e-6..=1.0 + 1e-6).contains(&s) && best.is_none_or(|b| t > b) {
            best = Some(t);
        }
    }
    match best {
        Some(t) => (o.0 + d.0 * t, o.1 + d.1 * t),
        None => toward,
    }
}

/// Even-odd point-in-polygon test.
pub fn inside(p: Pt, pts: &[Pt]) -> bool {
    let mut odd = false;
    let mut j = pts.len().wrapping_sub(1);
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[j]);
        if (a.1 > p.1) != (b.1 > p.1) && p.0 < (b.0 - a.0) * (p.1 - a.1) / (b.1 - a.1) + a.0 {
            odd = !odd;
        }
        j = i;
    }
    odd
}

/// Distance from `p` to the closed outline `pts`.
pub fn outline_dist(p: Pt, pts: &[Pt]) -> f32 {
    (0..pts.len())
        .map(|k| dist_to_segment(p, pts[k], pts[(k + 1) % pts.len()]))
        .fold(f32::MAX, f32::min)
}

/// SVG path data of preset `shape` drawn in a `w`×`h` box (outline, then any
/// detail strokes), for the shape library's previews.
pub fn svg_path(shape: u8, w: f32, h: f32) -> String {
    let mut d = String::new();
    let mut poly = |pts: &[Pt], close: bool| {
        for (k, p) in pts.iter().enumerate() {
            d.push_str(&format!("{}{:.2} {:.2}", if k == 0 { 'M' } else { 'L' }, p.0 * w, p.1 * h));
        }
        if close {
            d.push('Z');
        }
    };
    poly(&outline(shape), true);
    for s in details(shape) {
        poly(&s, false);
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outlines_fill_the_unit_box() {
        for shape in 0..COUNT {
            let pts = outline(shape);
            assert!(pts.len() >= 3, "{shape}");
            let span = |f: fn(&Pt) -> f32| {
                let v: Vec<f32> = pts.iter().map(f).collect();
                (v.iter().cloned().fold(f32::MAX, f32::min), v.iter().cloned().fold(f32::MIN, f32::max))
            };
            let (x0, x1) = span(|p| p.0);
            let (y0, y1) = span(|p| p.1);
            assert!(x0 >= -1e-4 && y0 >= -1e-4 && x1 <= 1.0 + 1e-4 && y1 <= 1.0 + 1e-4, "{shape}");
            // Anchors are cast from a point strictly inside the preset.
            assert!(inside(origin(shape), &pts) && outline_dist(origin(shape), &pts) > 0.1, "{shape}");
        }
    }

    #[test]
    fn anchors_sit_on_the_outline() {
        for shape in 0..COUNT {
            let pts = outline(shape);
            for t in crate::state::ANCHORS_8 {
                let a = anchor(shape, t);
                assert!(outline_dist(a, &pts) < 1e-3, "{shape} {t:?} -> {a:?}");
            }
        }
        // The triangle's left-centre slot slides onto its left side.
        let a = anchor(TRIANGLE, (0.0, 0.5));
        assert!((a.0 - 0.25).abs() < 1e-4 && (a.1 - 0.5).abs() < 1e-4);
    }

    #[test]
    fn labels_stay_inside_the_box() {
        for shape in 0..COUNT {
            let (x0, y0, x1, y1) = label_box(shape);
            assert!(x0 >= 0.0 && y0 >= 0.0 && x1 <= 1.0 && y1 <= 1.0 && x0 < x1 && y0 < y1, "{shape}");
        }
    }
}

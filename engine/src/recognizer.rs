//! Draw-to-Shape: snaps a rough freehand stroke to a clean shape.
//!
//! Port of Excalidraw's moment-based recognizer ("Draw to shape", PR #9313,
//! `packages/element/src/convertToShape.ts`). Instead of hard-coded geometric
//! rules, the stroke is reduced to a handful of features that don't depend on
//! where or how big it was drawn, and matched against prototypes:
//!
//! 1. Resample to evenly spaced points (pointer speed would otherwise bias
//!    every statistic towards where the user drew slowly).
//! 2. Open vs. closed: endpoint gap over the stroke's own *path length*. An
//!    overtraced or slightly unclosed outline still has a small gap relative
//!    to its perimeter.
//! 3. Closed strokes: nearest prototype in a (hull fill, corner turn share,
//!    kurtosis product) space; too far from all of them -> stays freehand.
//! 4. Open strokes: a line or arrow only if straight (PCA elongation and
//!    deviation from the start->tip chord); an arrowhead skews the point
//!    distribution along the major axis, which tells arrow from line.
//!
//! Rectangle vs. diamond is deliberately not rotation invariant: a rectangle
//! drawn at 45 degrees is a diamond.

use crate::state::{Pt, dist, dist_to_segment};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recognized {
    /// No good match: keep the stroke as freehand.
    None,
    Rect { x: f32, y: f32, w: f32, h: f32 },
    Diamond { x: f32, y: f32, w: f32, h: f32 },
    Ellipse { x: f32, y: f32, w: f32, h: f32 },
    /// A straight open stroke with an arrowhead.
    Arrow { start: Pt, end: Pt },
    /// A straight open stroke without an arrowhead.
    Line { start: Pt, end: Pt },
}

/// Number of points every stroke is resampled to before feature extraction.
const RESAMPLE_N: usize = 64;

/// Minimum on-screen size (px) of the stroke's larger bbox side; below this it
/// reads as an accidental scribble.
const RECOGNITION_MIN_SCREEN_SIZE: f32 = 25.0;

/// Endpoints farther apart than this fraction of the path length -> open.
const CLOSED_GAP_MAX_RATIO: f32 = 0.15;

/// Maximum PCA elongation (minor / major variance) for a straight stroke.
const LINEAR_MAX_ELONGATION: f32 = 0.25;

/// Points within this fraction of the start->tip distance around the tip are
/// treated as the arrowhead and exempt from the straightness check.
const ARROWHEAD_ZONE_RATIO: f32 = 0.5;

/// Maximum distance (fraction of the chord) a shaft point may stray from the
/// start->tip chord. Rejects elbows, arcs and sawtooths.
const LINEAR_MAX_SHAFT_DEVIATION: f32 = 0.15;

/// Minimum |skew| along the major axis for a straight stroke to be an arrow.
const ARROW_MIN_SKEW: f32 = 0.3;

/// Straight strokes shorter than this (world units) become lines, not arrows.
const ARROW_MIN_LENGTH: f32 = 60.0;

/// Maximum feature-space distance to a prototype (in tolerance units).
const CLOSED_SHAPE_MAX_DISTANCE: f32 = 1.5;

/// Half-width, in resampled points, of the window used to measure turning.
const TURN_WINDOW: usize = 3;

struct Prototype {
    shape: u8,
    hull_fill: f32,
    corner_turn_share: f32,
    kurtosis_product: f32,
}

const RECT: u8 = 0;
const DIAMOND: u8 = 1;
const ELLIPSE: u8 = 2;

const PROTOTYPES: [Prototype; 3] = [
    Prototype { shape: RECT, hull_fill: 1.0, corner_turn_share: 0.95, kurtosis_product: 1.83 },
    Prototype { shape: DIAMOND, hull_fill: 0.5, corner_turn_share: 0.95, kurtosis_product: 3.24 },
    Prototype {
        shape: ELLIPSE,
        hull_fill: std::f32::consts::FRAC_PI_4,
        corner_turn_share: 0.55,
        kurtosis_product: 2.25,
    },
];

const HULL_FILL_TOLERANCE: f32 = 0.2;
const CORNER_TURN_SHARE_TOLERANCE: f32 = 0.2;
const KURTOSIS_PRODUCT_TOLERANCE: f32 = 0.7;

// =============================================================================
// Geometry helpers
// =============================================================================

fn bbox(points: &[Pt]) -> (f32, f32, f32, f32) {
    let mut b = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in points {
        b.0 = b.0.min(p.0);
        b.1 = b.1.min(p.1);
        b.2 = b.2.max(p.0);
        b.3 = b.3.max(p.1);
    }
    b
}

fn path_length(points: &[Pt]) -> f32 {
    points.windows(2).map(|w| dist(w[0], w[1])).sum()
}

/// Resamples a polyline to exactly `n` points evenly spaced along its length.
fn resample(points: &[Pt], n: usize) -> Vec<Pt> {
    let total = path_length(points);
    let last = points[points.len() - 1];
    if total <= f32::EPSILON || n < 2 {
        return vec![points[0]; n.max(1)];
    }
    let step = total / (n - 1) as f32;
    let mut out = Vec::with_capacity(n);
    out.push(points[0]);
    let mut carried = 0.0;
    for w in points.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        let mut seg = dist(a, b);
        while carried + seg >= step && out.len() < n - 1 {
            let t = (step - carried) / seg;
            let p = (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
            out.push(p);
            seg -= step - carried;
            a = p;
            carried = 0.0;
        }
        carried += seg;
    }
    while out.len() < n {
        out.push(last);
    }
    out
}

fn cross(o: Pt, a: Pt, b: Pt) -> f32 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}

/// Area of the convex hull (Andrew's monotone chain).
fn hull_area(points: &[Pt]) -> f32 {
    let mut pts = points.to_vec();
    pts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    pts.dedup();
    if pts.len() < 3 {
        return 0.0;
    }
    let mut hull: Vec<Pt> = Vec::with_capacity(pts.len() * 2);
    for pass in 0..2 {
        let start = hull.len();
        let ordered: Vec<Pt> = if pass == 0 { pts.clone() } else { pts.iter().rev().copied().collect() };
        for p in ordered {
            while hull.len() >= start + 2 && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0 {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    let n = hull.len();
    let mut a = 0.0;
    for i in 0..n {
        let (p, q) = (hull[i], hull[(i + 1) % n]);
        a += p.0 * q.1 - q.0 * p.1;
    }
    (a * 0.5).abs()
}

/// The `order`-th standardized moment (0 for a zero-variance sample).
fn standardized_moment(values: &[f32], order: i32) -> f32 {
    let n = values.len() as f32;
    let mean = values.iter().sum::<f32>() / n;
    let (mut var, mut moment) = (0.0, 0.0);
    for v in values {
        let d = v - mean;
        var += d * d;
        moment += d.powi(order);
    }
    var /= n;
    moment /= n;
    let sigma = var.sqrt();
    if sigma > f32::EPSILON { moment / sigma.powi(order) } else { 0.0 }
}

/// PCA of the point cloud: (elongation, skewness along the major axis).
fn principal_features(pts: &[Pt]) -> (f32, f32) {
    let n = pts.len() as f32;
    let cx = pts.iter().map(|p| p.0).sum::<f32>() / n;
    let cy = pts.iter().map(|p| p.1).sum::<f32>() / n;
    let (mut m20, mut m02, mut m11) = (0.0, 0.0, 0.0);
    for p in pts {
        let (dx, dy) = (p.0 - cx, p.1 - cy);
        m20 += dx * dx;
        m02 += dy * dy;
        m11 += dx * dy;
    }
    (m20, m02, m11) = (m20 / n, m02 / n, m11 / n);
    let trace = m20 + m02;
    let diff = (m20 - m02).hypot(2.0 * m11);
    let major_var = (trace + diff) * 0.5;
    let minor_var = (trace - diff) * 0.5;
    let major = if m11.abs() > f32::EPSILON {
        let (vx, vy) = (major_var - m02, m11);
        let l = vx.hypot(vy);
        (vx / l, vy / l)
    } else if m20 >= m02 {
        (1.0, 0.0)
    } else {
        (0.0, 1.0)
    };
    let elongation = if major_var > 0.0 { minor_var / major_var } else { 1.0 };
    let u: Vec<f32> = pts.iter().map(|p| (p.0 - cx) * major.0 + (p.1 - cy) * major.1).collect();
    (elongation, standardized_moment(&u, 3).abs())
}

/// How far the stroke strays from the chord between its start and its
/// farthest point ("tip"), as a fraction of the chord; the arrowhead zone
/// around the tip is exempt.
fn shaft_deviation_ratio(pts: &[Pt]) -> f32 {
    let start = pts[0];
    let tip = *pts.iter().max_by(|a, b| dist(start, **a).total_cmp(&dist(start, **b))).unwrap();
    let tip_dist = dist(start, tip);
    if tip_dist == 0.0 {
        return 0.0;
    }
    pts.iter()
        .filter(|p| dist(**p, tip) > ARROWHEAD_ZONE_RATIO * tip_dist)
        .map(|p| dist_to_segment(*p, start, tip))
        .fold(0.0, f32::max)
        / tip_dist
}

/// Turn angle at every resampled point, between the chords `TURN_WINDOW`
/// points away. Deliberately not wrapped around: closure artifacts
/// (overshooting / undershooting the start) would fabricate a corner.
fn windowed_turns(pts: &[Pt]) -> Vec<f32> {
    (TURN_WINDOW..pts.len().saturating_sub(TURN_WINDOW))
        .map(|i| {
            let (a, b, c) = (pts[i - TURN_WINDOW], pts[i], pts[i + TURN_WINDOW]);
            let (v1x, v1y) = (b.0 - a.0, b.1 - a.1);
            let (v2x, v2y) = (c.0 - b.0, c.1 - b.1);
            (v1x * v2y - v1y * v2x).atan2(v1x * v2x + v1y * v2y).abs()
        })
        .collect()
}

/// Share of the total turning concentrated in the 4 strongest corners: ~1 for
/// any quadrilateral (however slanted or tapered), ~0.5 for an ellipse.
fn corner_turn_share(pts: &[Pt]) -> f32 {
    let turns = windowed_turns(pts);
    let total: f32 = turns.iter().sum();
    if total == 0.0 {
        return 0.0;
    }
    let mut taken = vec![false; turns.len()];
    let mut top4 = 0.0;
    for _ in 0..4 {
        let peak = (0..turns.len()).filter(|&i| !taken[i] && turns[i] > 0.0).max_by(|&a, &b| turns[a].total_cmp(&turns[b]));
        let Some(peak) = peak else { break };
        let lo = peak.saturating_sub(TURN_WINDOW);
        let hi = (peak + TURN_WINDOW).min(turns.len() - 1);
        for i in lo..=hi {
            if !taken[i] {
                top4 += turns[i];
                taken[i] = true;
            }
        }
    }
    top4 / total
}

// =============================================================================
// Classification
// =============================================================================

struct Features {
    gap_ratio: f32,
    elongation: f32,
    major_skew: f32,
    hull_fill: f32,
    corner_turn_share: f32,
    kurtosis_product: f32,
    shaft_deviation: f32,
}

fn extract_features(points: &[Pt]) -> Features {
    let pts = resample(points, RESAMPLE_N);
    let len = path_length(&pts);
    let gap = dist(pts[0], pts[pts.len() - 1]);
    let (elongation, major_skew) = principal_features(&pts);
    let (x0, y0, x1, y1) = bbox(&pts);
    let box_area = (x1 - x0) * (y1 - y0);
    let xs: Vec<f32> = pts.iter().map(|p| p.0).collect();
    let ys: Vec<f32> = pts.iter().map(|p| p.1).collect();
    Features {
        gap_ratio: if len > 0.0 { gap / len } else { 0.0 },
        elongation,
        major_skew,
        hull_fill: if box_area > 0.0 { hull_area(&pts) / box_area } else { 0.0 },
        corner_turn_share: corner_turn_share(&pts),
        kurtosis_product: standardized_moment(&xs, 4) * standardized_moment(&ys, 4),
        shaft_deviation: shaft_deviation_ratio(&pts),
    }
}

/// Nearest prototype, or `None` when even the nearest is too far away.
fn classify_closed(f: &Features) -> Option<u8> {
    PROTOTYPES
        .iter()
        .map(|p| {
            let d = ((f.hull_fill - p.hull_fill) / HULL_FILL_TOLERANCE)
                .hypot((f.corner_turn_share - p.corner_turn_share) / CORNER_TURN_SHARE_TOLERANCE)
                .hypot((f.kurtosis_product - p.kurtosis_product) / KURTOSIS_PRODUCT_TOLERANCE);
            (p.shape, d)
        })
        .filter(|(_, d)| *d < CLOSED_SHAPE_MAX_DISTANCE)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(s, _)| s)
}

/// The arrow tip: the input point farthest from the start. The last input
/// point is usually an arrowhead barb, not the tip, and a barb is always
/// closer to the start than the tip unless it is longer than the shaft.
///
/// (Excalidraw picks the bbox corner/edge-midpoint farthest from the start and
/// snaps to the nearest input point; for a horizontal arrow that lands on a
/// barb, since the bbox corners beside the tip are farther than the tip.)
fn arrow_endpoint(points: &[Pt], start: Pt) -> Pt {
    *points.iter().max_by(|a, b| dist(start, **a).total_cmp(&dist(start, **b))).unwrap()
}

/// Classifies a freehand stroke (world coordinates) drawn at `zoom`.
pub fn recognize(points: &[Pt], zoom: f32) -> Recognized {
    if points.len() < 3 {
        return Recognized::None;
    }
    let (x0, y0, x1, y1) = bbox(points);
    let (w, h) = (x1 - x0, y1 - y0);
    if w.max(h) * zoom < RECOGNITION_MIN_SCREEN_SIZE {
        return Recognized::None;
    }

    let f = extract_features(points);
    if f.gap_ratio <= CLOSED_GAP_MAX_RATIO {
        return match classify_closed(&f) {
            Some(RECT) => Recognized::Rect { x: x0, y: y0, w, h },
            Some(DIAMOND) => Recognized::Diamond { x: x0, y: y0, w, h },
            Some(_) => Recognized::Ellipse { x: x0, y: y0, w, h },
            None => Recognized::None,
        };
    }

    if f.elongation > LINEAR_MAX_ELONGATION || f.shaft_deviation > LINEAR_MAX_SHAFT_DEVIATION {
        return Recognized::None;
    }
    let start = points[0];
    if f.major_skew >= ARROW_MIN_SKEW {
        let end = arrow_endpoint(points, start);
        if dist(start, end) >= ARROW_MIN_LENGTH {
            return Recognized::Arrow { start, end };
        }
        return Recognized::Line { start, end };
    }
    Recognized::Line { start, end: points[points.len() - 1] }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jitter(pts: Vec<Pt>) -> Vec<Pt> {
        // Deterministic wobble so the classifier sees a "hand-drawn" stroke.
        pts.into_iter()
            .enumerate()
            .map(|(i, (x, y))| {
                let j = ((i as f32 * 12.9898).sin() * 43758.547).fract() * 3.0;
                (x + j, y - j)
            })
            .collect()
    }

    fn sample_segment(a: Pt, b: Pt, n: usize, out: &mut Vec<Pt>) {
        for i in 0..n {
            let t = i as f32 / n as f32;
            out.push((a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t));
        }
    }

    /// Open polyline through `vertices`, hand-drawn.
    fn polyline(vertices: &[Pt]) -> Vec<Pt> {
        let mut out = Vec::new();
        for w in vertices.windows(2) {
            sample_segment(w[0], w[1], 20, &mut out);
        }
        out.push(vertices[vertices.len() - 1]);
        jitter(out)
    }

    fn polygon(vertices: &[Pt]) -> Vec<Pt> {
        let mut v = vertices.to_vec();
        v.push(vertices[0]);
        polyline(&v)
    }

    fn ellipse(turns: f32) -> Vec<Pt> {
        let n = (80.0 * turns) as usize;
        let pts = (0..=n)
            .map(|i| {
                let a = i as f32 / 80.0 * std::f32::consts::TAU;
                (100.0 + 100.0 * a.cos(), 60.0 + 60.0 * a.sin())
            })
            .collect();
        jitter(pts)
    }

    fn rec(pts: &[Pt]) -> Recognized {
        recognize(pts, 1.0)
    }

    #[test]
    fn recognizes_rectangle() {
        let pts = polygon(&[(0.0, 0.0), (200.0, 0.0), (200.0, 100.0), (0.0, 100.0)]);
        assert!(matches!(rec(&pts), Recognized::Rect { .. }), "{:?}", rec(&pts));
    }

    #[test]
    fn recognizes_overtraced_slanted_rectangle() {
        // The reported stroke: starts mid-way down the left side, slanted right
        // side, a hook near the bottom-left corner, and closes by running back
        // over the left side (endpoints ~100px apart).
        let pts = polyline(&[
            (254.0, 190.0),
            (252.0, 118.0),
            (555.0, 130.0),
            (518.0, 272.0),
            (300.0, 275.0),
            (285.0, 265.0),
            (265.0, 270.0),
            (255.0, 276.0),
            (254.0, 175.0),
            (253.0, 95.0),
        ]);
        assert!(matches!(rec(&pts), Recognized::Rect { .. }), "{:?}", rec(&pts));
    }

    #[test]
    fn recognizes_rectangle_with_gap() {
        let pts = polyline(&[(0.0, 40.0), (0.0, 0.0), (300.0, 0.0), (300.0, 150.0), (0.0, 150.0), (0.0, 100.0)]);
        assert!(matches!(rec(&pts), Recognized::Rect { .. }), "{:?}", rec(&pts));
    }

    #[test]
    fn recognizes_diamond() {
        let pts = polygon(&[(100.0, 0.0), (200.0, 60.0), (100.0, 120.0), (0.0, 60.0)]);
        assert!(matches!(rec(&pts), Recognized::Diamond { .. }), "{:?}", rec(&pts));
    }

    #[test]
    fn recognizes_ellipse() {
        assert!(matches!(rec(&ellipse(1.0)), Recognized::Ellipse { .. }), "{:?}", rec(&ellipse(1.0)));
    }

    #[test]
    fn recognizes_overshot_ellipse() {
        assert!(matches!(rec(&ellipse(1.1)), Recognized::Ellipse { .. }), "{:?}", rec(&ellipse(1.1)));
    }

    #[test]
    fn straight_stroke_is_a_line() {
        let mut pts = Vec::new();
        sample_segment((0.0, 0.0), (300.0, 40.0), 30, &mut pts);
        assert!(matches!(rec(&jitter(pts)), Recognized::Line { .. }));
    }

    #[test]
    fn stroke_with_arrowhead_is_an_arrow_ending_at_the_tip() {
        // Shaft to (300, 0), then the two barbs of the head.
        let pts = polyline(&[(0.0, 0.0), (300.0, 0.0), (270.0, -25.0), (300.0, 0.0), (270.0, 25.0)]);
        match rec(&pts) {
            Recognized::Arrow { end, .. } => assert!(dist(end, (300.0, 0.0)) < 15.0, "{end:?}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn u_shape_stays_freehand() {
        let pts = polyline(&[(0.0, 0.0), (0.0, 150.0), (300.0, 150.0), (300.0, 0.0)]);
        assert_eq!(rec(&pts), Recognized::None);
    }

    #[test]
    fn elbow_stays_freehand() {
        let pts = polyline(&[(0.0, 0.0), (200.0, 0.0), (200.0, 120.0)]);
        assert_eq!(rec(&pts), Recognized::None);
    }

    #[test]
    fn tiny_stroke_is_ignored() {
        let pts = polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]);
        assert_eq!(rec(&pts), Recognized::None);
    }

    #[test]
    fn resample_is_even() {
        let pts = resample(&[(0.0, 0.0), (10.0, 0.0), (100.0, 0.0)], 11);
        assert_eq!(pts.len(), 11);
        for w in pts.windows(2) {
            assert!((dist(w[0], w[1]) - 10.0).abs() < 0.01);
        }
    }
}

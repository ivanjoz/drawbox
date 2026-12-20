//! Draw-to-Shape: Ramer-Douglas-Peucker simplification plus a geometric
//! classifier that snaps a rough freehand stroke to a clean flowchart shape.

use crate::state::{Pt, dist, dist_to_segment};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Recognized {
    /// Too small or degenerate to be anything.
    None,
    Rect { x: f32, y: f32, w: f32, h: f32 },
    Diamond { x: f32, y: f32, w: f32, h: f32 },
    Ellipse { x: f32, y: f32, w: f32, h: f32 },
    /// An open stroke: becomes an arrow from `start` to `end`.
    Arrow { start: Pt, end: Pt },
}

/// Ramer-Douglas-Peucker polyline simplification.
pub fn rdp(points: &[Pt], epsilon: f32) -> Vec<Pt> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0usize, points.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let mut max_d = 0.0;
        let mut idx = a;
        for i in a + 1..b {
            let d = dist_to_segment(points[i], points[a], points[b]);
            if d > max_d {
                max_d = d;
                idx = i;
            }
        }
        if max_d > epsilon && idx != a {
            keep[idx] = true;
            stack.push((a, idx));
            stack.push((idx, b));
        }
    }
    points.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| *p).collect()
}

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

fn polygon_area(points: &[Pt]) -> f32 {
    let n = points.len();
    let mut a = 0.0;
    for i in 0..n {
        let (p, q) = (points[i], points[(i + 1) % n]);
        a += p.0 * q.1 - q.0 * p.1;
    }
    (a * 0.5).abs()
}

/// Classifies a freehand stroke (world coordinates).
pub fn recognize(points: &[Pt]) -> Recognized {
    if points.len() < 2 {
        return Recognized::None;
    }
    let (x0, y0, x1, y1) = bbox(points);
    let (w, h) = (x1 - x0, y1 - y0);
    let diag = (w * w + h * h).sqrt();
    if diag < 8.0 {
        return Recognized::None;
    }
    let start = points[0];
    let end = points[points.len() - 1];
    let closed = dist(start, end) < diag * 0.25;

    if !closed {
        return Recognized::Arrow { start, end };
    }
    // A closed stroke that is a thin sliver is still a line drawn back on itself.
    if w.min(h) < diag * 0.08 {
        return Recognized::Arrow { start, end: if dist(start, end) > 1.0 { end } else { points[points.len() / 2] } };
    }

    // Area ratio against the bbox: rectangle ~1.0, ellipse ~pi/4, diamond ~0.5.
    let ratio = polygon_area(points) / (w * h).max(1.0);

    // Corners after simplification: where do they sit relative to the bbox?
    let simplified = rdp(points, diag * 0.06);
    let mut corners: Vec<Pt> = simplified.clone();
    if corners.len() > 1 && dist(corners[0], corners[corners.len() - 1]) < diag * 0.1 {
        corners.pop();
    }
    let tol = diag * 0.15;
    let bbox_corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    let bbox_mids = [((x0 + x1) * 0.5, y0), (x1, (y0 + y1) * 0.5), ((x0 + x1) * 0.5, y1), (x0, (y0 + y1) * 0.5)];
    let hits = |targets: &[Pt; 4]| {
        targets.iter().filter(|t| corners.iter().any(|c| dist(*c, **t) < tol)).count()
    };
    let near_corners = hits(&bbox_corners);
    let near_mids = hits(&bbox_mids);
    let few_corners = corners.len() <= 6;

    let shape = if few_corners && near_corners >= 3 && ratio > 0.75 {
        0
    } else if few_corners && near_mids >= 3 && ratio < 0.72 {
        1
    } else if ratio > 0.88 {
        0
    } else if ratio < 0.64 {
        1
    } else {
        2
    };
    match shape {
        0 => Recognized::Rect { x: x0, y: y0, w, h },
        1 => Recognized::Diamond { x: x0, y: y0, w, h },
        _ => Recognized::Ellipse { x: x0, y: y0, w, h },
    }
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

    fn polygon(vertices: &[Pt]) -> Vec<Pt> {
        let mut out = Vec::new();
        for i in 0..vertices.len() {
            sample_segment(vertices[i], vertices[(i + 1) % vertices.len()], 20, &mut out);
        }
        out.push(vertices[0]);
        jitter(out)
    }

    #[test]
    fn recognizes_rectangle() {
        let pts = polygon(&[(0.0, 0.0), (200.0, 0.0), (200.0, 100.0), (0.0, 100.0)]);
        assert!(matches!(recognize(&pts), Recognized::Rect { .. }));
    }

    #[test]
    fn recognizes_diamond() {
        let pts = polygon(&[(100.0, 0.0), (200.0, 60.0), (100.0, 120.0), (0.0, 60.0)]);
        assert!(matches!(recognize(&pts), Recognized::Diamond { .. }));
    }

    #[test]
    fn recognizes_ellipse() {
        let pts: Vec<Pt> = (0..=80)
            .map(|i| {
                let a = i as f32 / 80.0 * std::f32::consts::TAU;
                (100.0 + 100.0 * a.cos(), 60.0 + 60.0 * a.sin())
            })
            .collect();
        assert!(matches!(recognize(&jitter(pts)), Recognized::Ellipse { .. }));
    }

    #[test]
    fn recognizes_open_stroke_as_arrow() {
        let mut pts = Vec::new();
        sample_segment((0.0, 0.0), (300.0, 40.0), 30, &mut pts);
        assert!(matches!(recognize(&jitter(pts)), Recognized::Arrow { .. }));
    }

    #[test]
    fn rdp_reduces_straight_line() {
        let mut pts = Vec::new();
        sample_segment((0.0, 0.0), (100.0, 0.0), 50, &mut pts);
        pts.push((100.0, 0.0));
        assert_eq!(rdp(&pts, 1.0).len(), 2);
    }
}

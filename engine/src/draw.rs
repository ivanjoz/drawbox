//! Builds the two render lists from engine state: `static` (grid, committed
//! shapes, edges, labels — culled to the viewport through the R-Tree) and
//! `interactive` (hover, anchors, selection, handles, previews, strokes).

use crate::interaction::{
    HANDLE_OUTSET, Interaction, ROTATE_HANDLE_RADIUS, Tool, handle_positions, preview_edge, rotate_handle_position,
};
use crate::render_list::{POLY_CLOSED, POLY_SMOOTH, RenderList, Style, dash_for};
use crate::state::{ANCHOR_SLOTS, Edge, EdgeKind, EdgePath, Node, NodeKind};
use crate::{ACCENT, Engine};

const WHITE: u32 = 0xffffffff;
const ACCENT_FILL: u32 = 0x6965db1f;
/// Hover halo: a wide, translucent blue-violet band straddling the outline
/// (a lighter cousin of the selection accent).
const HOVER_HALO: u32 = 0x7b6cf652;
const HOVER_HALO_WIDTH: f32 = 12.0;
const ERASE: u32 = 0xe03131ff;

fn node_style(n: &Node, faded: bool) -> Style {
    Style {
        stroke: n.stroke_color,
        fill: n.fill_color,
        width: n.stroke_width,
        dash: dash_for(n.stroke_style, n.stroke_width),
        opacity: n.opacity * if faded { 0.25 } else { 1.0 },
        rough: n.sloppiness as f32,
        seed: n.id as f32,
    }
}

/// Style for a node's text: the renderer fills text with the stroke colour.
fn text_style(n: &Node, faded: bool) -> Style {
    Style { stroke: n.text_rgba(), ..node_style(n, faded) }
}

/// Render-list `halign` (0 left, 1 centre, 2 right) of a node's text.
fn halign(n: &Node) -> f32 {
    (n.text_halign() - 1) as f32
}

fn edge_style(e: &Edge, faded: bool) -> Style {
    Style {
        stroke: e.stroke_color,
        fill: 0,
        width: e.stroke_width,
        dash: dash_for(e.stroke_style, e.stroke_width),
        opacity: e.opacity * if faded { 0.25 } else { 1.0 },
        rough: e.sloppiness as f32,
        seed: e.id as f32,
    }
}

/// Emits a node's outline geometry (no style, no label).
fn node_shape(list: &mut RenderList, n: &Node) {
    match n.kind() {
        NodeKind::Rect | NodeKind::Image => list.rect(n.x, n.y, n.w, n.h, n.corner_radius()),
        NodeKind::Icon | NodeKind::Table => list.rect(n.x, n.y, n.w, n.h, 0.0),
        // Obtuse diamond corners flatten quickly under arcTo, so keep the radius small.
        NodeKind::Diamond => list.diamond(n.x, n.y, n.w, n.h, if n.rounded { (n.w.min(n.h) * 0.05).min(8.0) } else { 0.0 }),
        NodeKind::Ellipse => list.ellipse(n.x, n.y, n.w, n.h),
        NodeKind::Text => list.rect(n.x, n.y, n.w, n.h, 0.0),
        NodeKind::Freedraw => list.poly(&n.freedraw_local_points(), POLY_SMOOTH),
        NodeKind::Polygon => list.poly(&n.polygon_local_points(), POLY_CLOSED),
    }
}

/// Starts drawing in `n`'s rotated frame; pair with `end_rotation`.
fn begin_rotation(list: &mut RenderList, n: &Node) -> bool {
    if n.angle == 0.0 {
        return false;
    }
    let (cx, cy) = n.center();
    list.rotate(cx, cy, n.angle);
    true
}

fn end_rotation(list: &mut RenderList, rotated: bool) {
    if rotated {
        list.rotate(0.0, 0.0, 0.0);
    }
}

/// `node_shape`, rotated with the node.
fn node_outline(list: &mut RenderList, n: &Node) {
    let r = begin_rotation(list, n);
    node_shape(list, n);
    end_rotation(list, r);
}

fn edge_shape(list: &mut RenderList, path: &EdgePath, e: &Edge) {
    match path {
        EdgePath::Poly(pts) => list.poly(pts, 0.0),
        EdgePath::Cubic(c) => list.cubic(c),
    }
    let kind = e.kind();
    if kind != EdgeKind::Line {
        let (tip, angle) = match path {
            EdgePath::Poly(p) => (*p.last().unwrap_or(&(0.0, 0.0)), path.end_angle()),
            EdgePath::Cubic(c) => (c[3], path.end_angle()),
        };
        list.arrowhead(tip, angle, 10.0 + e.stroke_width * 2.0, kind == EdgeKind::Triangle);
    }
}

/// Alpha of the header row's tint (the stroke colour, very light).
const TABLE_HEADER_ALPHA: u32 = 0x14;

/// A table: background, a tinted header row, the grid, then the cell texts
/// (except `skip`, the cell being edited).
fn draw_table(list: &mut RenderList, n: &Node, faded: bool, skip: Option<usize>) {
    let style = node_style(n, faded);
    let (xs, ys) = (n.table_col_lines(), n.table_row_lines());
    // Fills stay clean even when the grid is sketchy.
    let fill_only = |fill: u32| Style { stroke: 0, fill, rough: 0.0, ..style };
    if n.fill_color & 0xff != 0 {
        list.style(&fill_only(n.fill_color));
        list.rect(n.x, n.y, n.w, n.h, 0.0);
    }
    if ys.len() > 2 {
        list.style(&fill_only((n.stroke_color & 0xffffff00) | TABLE_HEADER_ALPHA));
        list.rect(n.x, n.y, n.w, ys[1] - n.y, 0.0);
    }
    list.style(&Style { fill: 0, ..style });
    list.rect(n.x, n.y, n.w, n.h, 0.0);
    // Inner lines only: the outline above draws the outer ones.
    for &x in xs.iter().skip(1).take(xs.len().saturating_sub(2)) {
        list.poly(&[(x, n.y), (x, n.y + n.h)], 0.0);
    }
    for &y in ys.iter().skip(1).take(ys.len().saturating_sub(2)) {
        list.poly(&[(n.x, y), (n.x + n.w, y)], 0.0);
    }
    list.style(&text_style(n, faded));
    let (rows, cols) = n.table_dims();
    for idx in 0..rows * cols {
        let text = n.table_cell(idx);
        if text.is_empty() || skip == Some(idx) {
            continue;
        }
        let (r, c) = (idx / cols, idx % cols);
        list.text(text, xs[c], ys[r], xs[c + 1] - xs[c], ys[r + 1] - ys[r], n.font_size, 1.0, halign(n));
    }
}

/// A committed node in its local (unrotated) frame. `editing`: its text is
/// being edited (the overlay draws it; for a table only `editing_cell`).
fn draw_node(list: &mut RenderList, n: &Node, faded: bool, editing: bool, editing_cell: Option<usize>) {
    match n.kind() {
        NodeKind::Text => {
            // While editing, the overlay draws the text and its box.
            if editing {
                return;
            }
            if let Some((x, y, w, h, r)) = n.text_background() {
                let mut bg = node_style(n, faded);
                if !n.text_border() {
                    (bg.stroke, bg.rough) = (0, 0.0);
                }
                list.style(&bg);
                list.rect(x, y, w, h, r);
            }
            list.style(&text_style(n, faded));
            // mode 3: word-wrapped at the box width.
            list.text(&n.label, n.x, n.y, n.w, n.h, n.font_size, if n.wrap { 3.0 } else { 0.0 }, halign(n));
        }
        NodeKind::Image => {
            // Only the opacity of the style applies to a picture.
            list.style(&node_style(n, faded));
            list.image(&n.image, n.x, n.y, n.w, n.h, n.corner_radius());
        }
        NodeKind::Icon => {
            list.style(&node_style(n, faded));
            list.icon(&n.image, n.x, n.y, n.w, n.h);
            if !n.label.is_empty() && !editing {
                let (x, y, w) = n.icon_caption_origin();
                list.style(&text_style(n, faded));
                // mode 3: wrapped at `w`, top-anchored, centred.
                list.text(&n.label, x, y, w, 0.0, n.font_size, 3.0, 1.0);
            }
        }
        NodeKind::Table => draw_table(list, n, faded, if editing { editing_cell } else { None }),
        _ => {
            list.style(&node_style(n, faded));
            node_shape(list, n);
            // Open strokes (a cylinder's rim) on top of the fill.
            for d in n.polygon_local_details() {
                list.poly(&d, 0.0);
            }
            if !n.label.is_empty() && !editing {
                let (x, y, w, h) = n.label_rect();
                list.style(&text_style(n, faded));
                list.text(&n.label, x, y, w, h, n.font_size, 1.0, halign(n));
            }
        }
    }
}

impl Engine {
    pub(crate) fn draw_static(&mut self, list: &mut RenderList) {
        list.clear();
        let cam = self.camera;
        list.transform(cam.zoom, cam.x, cam.y);
        if self.grid != 0 {
            let mut spacing = 20.0;
            while spacing * cam.zoom < 10.0 {
                spacing *= 5.0;
            }
            let color = if self.grid == 1 { 0x00000012 } else { 0x00000030 };
            list.grid(spacing, self.grid as f32, color);
        }

        let (x0, y0, x1, y1) = cam.world_viewport();
        let ids: Vec<(u32, bool)> = self.index().query_rect(x0, y0, x1, y1).map(|i| (i.id, i.is_edge)).collect();
        let mut visible: Vec<(i32, u32, bool)> =
            ids.into_iter().map(|(id, is_edge)| (self.scene.z_of(id), id, is_edge)).collect();
        visible.sort_unstable();

        let editing = self.text_edit.as_ref().map(|t| t.id).unwrap_or(0);
        let editing_cell = self.text_edit.as_ref().and_then(|t| t.cell);
        for (_, id, is_edge) in visible {
            let faded = self.eraser_marks.contains(&id);
            if is_edge {
                let Some(e) = self.scene.edges.get(&id) else { continue };
                let path = self.scene.edge_path(e);
                list.style(&edge_style(e, faded));
                edge_shape(list, &path, e);
                if !e.label.is_empty() && editing != id {
                    let m = path.midpoint();
                    list.style(&Style { stroke: e.text_rgba(), ..edge_style(e, faded) });
                    list.text(&e.label, m.0, m.1, 0.0, 0.0, e.font_size, 2.0, 1.0);
                }
            } else {
                let Some(n) = self.scene.nodes.get(&id) else { continue };
                let rotated = begin_rotation(list, n);
                draw_node(list, n, faded, editing == id, editing_cell);
                end_rotation(list, rotated);
            }
        }
    }

    pub(crate) fn draw_interactive(&mut self, list: &mut RenderList) {
        list.clear();
        let cam = self.camera;
        let z = cam.zoom;
        list.transform(z, cam.x, cam.y);
        let px = 1.0 / z;

        // Hover halo (only for items that are not already selected): a soft
        // sky-blue glow along the outline, signalling it is clickable.
        // Not while dragging a connection: the target's anchors and snap ring
        // already say where it will attach.
        let halo = !matches!(
            self.state,
            Interaction::Drawing { .. } | Interaction::Connecting { .. } | Interaction::EndpointDrag { .. }
        );
        if halo && self.hovered != 0 && !self.selection.contains(&self.hovered) {
            if let Some(n) = self.scene.nodes.get(&self.hovered) {
                list.style(&Style::overlay(HOVER_HALO, 0, n.stroke_width + HOVER_HALO_WIDTH * px));
                node_outline(list, n);
            } else if let Some(e) = self.scene.edges.get(&self.hovered) {
                list.style(&Style::overlay(0x6965db66, 0, e.stroke_width + 4.0 * px));
                edge_shape(list, &self.scene.edge_path(e), e);
            }
        }

        if !self.viewer {
            self.draw_selection(list, px);
            self.draw_anchors(list, px);
        }

        match &self.state {
            Interaction::Marquee { start, cur, .. } => {
                list.style(&Style::overlay(ACCENT, ACCENT_FILL, px));
                let (x, y) = (start.0.min(cur.0), start.1.min(cur.1));
                list.rect(x, y, (cur.0 - start.0).abs(), (cur.1 - start.1).abs(), 0.0);
            }
            Interaction::Connecting { source, start, cur, target, line } => {
                let e = preview_edge(self, *source, *start, *cur, *target, *line);
                let path = self.scene.edge_path(&e);
                let mut s = edge_style(&e, false);
                s.opacity = 0.7;
                s.rough = 0.0;
                list.style(&s);
                edge_shape(list, &path, &e);
                if let Some((id, idx)) = target
                    && let Some(n) = self.scene.nodes.get(id) {
                        let a = n.anchor_world(*idx);
                        list.style(&Style::overlay(ACCENT, 0x6965db33, 1.5 * px));
                        list.circle(a.0, a.1, 11.0 * px);
                    }
            }
            Interaction::EndpointDrag { target: Some((id, idx)), .. } => {
                if let Some(n) = self.scene.nodes.get(id) {
                    let a = n.anchor_world(*idx);
                    list.style(&Style::overlay(ACCENT, 0x6965db33, 1.5 * px));
                    list.circle(a.0, a.1, 11.0 * px);
                }
            }
            Interaction::Drawing { points, .. } => {
                let d = self.defaults;
                // Draw-to-shape strokes are a translucent guide; freehand
                // shows the stroke exactly as it will be kept.
                let shape_mode = self.tool == Tool::Shape;
                list.style(&Style {
                    stroke: if shape_mode { (d.stroke_color & 0xffffff00) | 0x99 } else { d.stroke_color },
                    fill: 0,
                    width: d.stroke_width,
                    dash: (0.0, 0.0),
                    opacity: d.opacity,
                    rough: 0.0,
                    seed: 0.0,
                });
                list.poly(points, POLY_SMOOTH);
            }
            Interaction::Erasing => {
                list.style(&Style::overlay(ERASE, 0, 1.5 * px));
                for id in &self.eraser_marks {
                    if let Some(n) = self.scene.nodes.get(id) {
                        node_outline(list, n);
                    }
                }
            }
            _ => {}
        }
    }

    fn draw_selection(&self, list: &mut RenderList, px: f32) {
        // While a label is being edited the HTML overlay is the only box shown.
        if self.selection.is_empty() || self.text_edit.is_some() {
            return;
        }
        let mut bounds = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut grow = |b: (f32, f32, f32, f32)| {
            bounds = (bounds.0.min(b.0), bounds.1.min(b.1), bounds.2.max(b.2), bounds.3.max(b.3));
        };
        for id in &self.selection {
            if let Some(n) = self.scene.nodes.get(id) {
                grow(n.bbox());
                if self.selection.len() > 1 {
                    list.style(&Style::overlay(ACCENT, 0, px));
                    node_outline(list, n);
                }
            } else if let Some(e) = self.scene.edges.get(id) {
                let path = self.scene.edge_path(e);
                grow(path.bbox());
                list.style(&Style::overlay(0x6965db55, 0, e.stroke_width + 4.0 * px));
                edge_shape(list, &path, e);
            }
        }

        let single_node = if self.selection.len() == 1 {
            self.selection.iter().next().and_then(|id| self.scene.nodes.get(id))
        } else {
            None
        };
        let single_edge = if self.selection.len() == 1 {
            self.selection.iter().next().and_then(|id| self.scene.edges.get(id))
        } else {
            None
        };

        if let Some(e) = single_edge {
            let (s, t) = self.scene.edge_endpoints(e);
            list.style(&Style::overlay(ACCENT, WHITE, 1.5 * px));
            list.circle(s.0, s.1, 5.0 * px);
            list.circle(t.0, t.1, 5.0 * px);
            return;
        }

        // Connect mode: no resize box, just an outline (anchors drawn later).
        if let Some(n) = single_node
            && n.id == self.connect_mode_node() {
            list.style(&Style::overlay(ACCENT, 0, 1.5 * px));
            node_outline(list, n);
            return;
        }

        let o = (HANDLE_OUTSET - 2.0) * px;
        let mut dashed = Style::overlay(ACCENT, 0, px);
        dashed.dash = (4.0 * px, 3.0 * px);
        list.style(&dashed);
        // A single node's box turns with it; a group gets its world bounds.
        let rotated = single_node.is_some_and(|n| begin_rotation(list, n));
        if let Some(n) = single_node {
            bounds = n.local_bbox();
        }
        list.rect(bounds.0 - o, bounds.1 - o, bounds.2 - bounds.0 + 2.0 * o, bounds.3 - bounds.1 + 2.0 * o, 0.0);

        if let Some(n) = single_node
            && n.id == self.resize_mode_node() {
            let zoom = 1.0 / px;
            // Rotation handle: a stem up from the top of the box to a knob.
            let knob = rotate_handle_position(n, zoom);
            let r = ROTATE_HANDLE_RADIUS * px;
            list.style(&Style::overlay(ACCENT, 0, px));
            list.poly(&[(knob.0, bounds.1 - o), (knob.0, knob.1 + r)], 0.0);
            list.style(&Style::overlay(ACCENT, WHITE, 1.5 * px));
            list.circle(knob.0, knob.1, r);
            // Corner resize handles.
            let size = 8.0 * px;
            for h in handle_positions(n.x, n.y, n.w, n.h, zoom) {
                list.rect(h.0 - size * 0.5, h.1 - size * 0.5, size, size, 2.0 * px);
            }
        }
        end_rotation(list, rotated);
    }

    fn draw_anchors(&self, list: &mut RenderList, px: f32) {
        // Hovered shape: only with the Arrow/Line tools, or as the drop target
        // while dragging a connection.
        let (hover, pinned_visible) = match self.state {
            Interaction::Idle => (self.hover_anchors(), true),
            Interaction::Connecting { .. } | Interaction::EndpointDrag { .. } => (true, true),
            _ => (false, false),
        };
        if hover {
            self.draw_node_anchors(list, px, self.hovered);
        }
        // The selected shape in connect mode always shows its anchors.
        let pinned = self.connect_mode_node();
        if pinned_visible && pinned != 0 && !(hover && pinned == self.hovered) {
            self.draw_node_anchors(list, px, pinned);
        }
    }

    fn draw_node_anchors(&self, list: &mut RenderList, px: f32, id: u32) {
        let Some(n) = self.scene.nodes.get(&id) else { return };
        if !n.kind().connectable() {
            return;
        }
        list.style(&Style::overlay(ACCENT, WHITE, 1.5 * px));
        for idx in 0..ANCHOR_SLOTS {
            let a = n.anchor_world(idx);
            if self.hovered_anchor == Some((n.id, idx)) {
                continue;
            }
            list.circle(a.0, a.1, 4.0 * px);
        }
        if let Some((hid, idx)) = self.hovered_anchor
            && hid == n.id {
                let a = n.anchor_world(idx);
                list.style(&Style::overlay(ACCENT, ACCENT, 1.5 * px));
                list.circle(a.0, a.1, 6.0 * px);
            }
    }
}

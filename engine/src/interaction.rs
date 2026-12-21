//! Pointer state machine: Idle, Panning, Marquee, Moving, Resizing, Creating,
//! Connecting (drag-to-connect with magnetic anchor snapping), EndpointDrag,
//! Drawing (freehand / draw-to-shape), TableDivider and Erasing.

use crate::recognizer::{Recognized, recognize};
use crate::state::{ANCHOR_CENTER, ANCHOR_SLOTS, ANCHORS_8, Edge, Node, NodeKind, Pt, TABLE_MIN_CELL, dist, rotate_about};
use crate::{
    DIRTY_CAMERA, DIRTY_CURSOR, DIRTY_INTERACTIVE, DIRTY_STATIC, DIRTY_TEXT_EDIT, DIRTY_TOOL, Engine,
    TABLE_CELL_H, TABLE_CELL_W, TextEdit,
};

#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select = 0,
    Hand = 1,
    Rect = 2,
    Diamond = 3,
    Ellipse = 4,
    Arrow = 5,
    Line = 6,
    /// Keeps the stroke as drawn (a `Freedraw` node).
    Freehand = 7,
    Text = 8,
    Eraser = 9,
    /// Draw-to-shape: the stroke snaps to a rectangle, diamond, ellipse or arrow.
    Shape = 10,
    /// The UI shows the icon library; the canvas itself ignores presses.
    Icon = 11,
    /// Drag on the canvas to draw a table of `Engine::table_dims`.
    Table = 12,
    /// The UI shows the shape library; dragging on the canvas draws
    /// `Engine::polygon_shape`, a click drops it at its default size.
    Polygon = 13,
}

impl Tool {
    pub fn from_u8(v: u8) -> Tool {
        match v {
            1 => Tool::Hand,
            2 => Tool::Rect,
            3 => Tool::Diamond,
            4 => Tool::Ellipse,
            5 => Tool::Arrow,
            6 => Tool::Line,
            7 => Tool::Freehand,
            8 => Tool::Text,
            9 => Tool::Eraser,
            10 => Tool::Shape,
            11 => Tool::Icon,
            12 => Tool::Table,
            13 => Tool::Polygon,
            _ => Tool::Select,
        }
    }
    /// Tools that track the hovered shape (outline, plus its anchors when
    /// `Engine::hover_anchors`).
    pub fn tracks_hover(self) -> bool {
        matches!(self, Tool::Select | Tool::Arrow | Tool::Line)
    }
}

pub type AnchorRef = (u32, usize);

#[derive(Clone, Debug)]
pub enum Interaction {
    Idle,
    /// Camera drag (or, in a non-pannable viewer, a click candidate).
    Panning { start: Pt, last: Pt, moved: bool },
    Marquee { start: Pt, cur: Pt, additive: bool, base: Vec<u32> },
    /// `toggle`: the selected shape whose border was pressed; a release
    /// without a drag switches its resize/connect mode instead of moving it.
    Moving { last: Pt, start: Pt, toggle: u32 },
    /// `orig_text`: the text node's (font_size, min_h), scaled with the box.
    Resizing { id: u32, handle: usize, orig: (f32, f32, f32, f32), orig_text: (f32, f32), start: Pt },
    /// Turning node `id` about `center` with the rotation handle: `orig` is
    /// its angle on press, `grab` the pointer's angle around the centre then.
    Rotating { id: u32, center: Pt, orig: f32, grab: f32, start: Pt },
    Creating { id: u32, start: Pt },
    Connecting { source: Option<AnchorRef>, start: Pt, cur: Pt, target: Option<AnchorRef>, line: bool },
    EndpointDrag { edge: u32, is_start: bool, target: Option<AnchorRef> },
    /// A pen stroke. While Ctrl is held, `anchor` is the index of the point
    /// where it was pressed: everything after it is replaced by one straight
    /// segment to the cursor; releasing Ctrl resumes freehand from there.
    Drawing { points: Vec<Pt>, anchor: Option<usize> },
    /// Dragging the grid line between column/row `line - 1` and `line` of a
    /// table; `orig` holds the fractions as they were on press.
    TableDivider { id: u32, col: bool, line: usize, orig: Vec<f32> },
    Erasing,
}

// Screen-pixel tolerances, divided by zoom to get world units.
const HIT_PAD: f32 = 6.0;
const ANCHOR_HIT: f32 = 9.0;
const SNAP_RADIUS: f32 = 20.0;
const HANDLE_HIT: f32 = 7.0;
pub const HANDLE_OUTSET: f32 = 8.0;
/// Distance from the top of the selection box to the rotation knob (screen px).
const ROTATE_HANDLE_GAP: f32 = 22.0;
pub const ROTATE_HANDLE_RADIUS: f32 = 5.0;
/// Shift-rotation snaps to multiples of this (15°).
const ROTATE_SNAP: f32 = std::f32::consts::PI / 12.0;
/// Resize handles: the four box corners, as `ANCHORS_8` indices.
const HANDLE_SLOTS: [usize; 4] = [0, 2, 4, 6];
/// Clicking within this distance of the selected shape's outline (either
/// side) toggles resize/connect mode; deeper inside, a double-click edits the
/// label.
const BORDER_BAND: f32 = 10.0;
/// Pointer travel (screen px) below which a press-release counts as a click.
const CLICK_SLOP: f32 = 4.0;

impl Engine {
    /// Whether hovering any shape reveals (and arms) its connector anchors:
    /// only for the Arrow/Line tools. Under Select, hover just tints the
    /// shape; anchors belong to the selected shape in connect mode.
    pub(crate) fn hover_anchors(&self) -> bool {
        matches!(self.tool, Tool::Arrow | Tool::Line)
    }

    fn single_selected_node(&self) -> u32 {
        single_selected(self).filter(|id| self.scene.nodes.contains_key(id)).unwrap_or(0)
    }

    /// The single selected node if it can take connections (text and
    /// freehand cannot, so the resize/connect toggle never applies to them).
    fn single_selected_connectable(&self) -> Option<u32> {
        self.scene.nodes.get(&self.single_selected_node()).filter(|n| n.kind().connectable()).map(|n| n.id)
    }

    /// The single selected node when the Select tool is in connect mode: it
    /// shows its anchors (even unhovered) and no resize handles.
    pub(crate) fn connect_mode_node(&self) -> u32 {
        if self.tool == Tool::Select && self.connect_mode { self.single_selected_connectable().unwrap_or(0) } else { 0 }
    }

    /// The single selected node showing resize handles: connectable shapes
    /// only in resize mode, non-connectable ones (text, freehand) always.
    pub(crate) fn resize_mode_node(&self) -> u32 {
        if self.tool != Tool::Select {
            return 0;
        }
        if self.connect_mode && self.single_selected_connectable().is_some() { 0 } else { self.single_selected_node() }
    }
}

pub fn tool_cursor(tool: Tool) -> u8 {
    match tool {
        Tool::Select | Tool::Icon => 0,
        Tool::Hand => 2,
        Tool::Text => 10,
        Tool::Eraser => 11,
        _ => 4,
    }
}

/// `CURSORS[12]` in protocol.ts: the rotation handle.
const CURSOR_ROTATE: u8 = 12;

fn set_cursor(e: &mut Engine, c: u8) {
    if e.cursor != c {
        e.cursor = c;
        e.dirty |= DIRTY_CURSOR;
    }
}

// ----- hit testing -----

/// Topmost item (node or edge) under `p`, 0 if none.
pub fn hit_item(e: &mut Engine, p: Pt, pad: f32) -> u32 {
    let candidates: Vec<(u32, bool)> = e.index().query_point(p.0, p.1, pad).map(|i| (i.id, i.is_edge)).collect();
    let mut best: Option<(i32, u32)> = None;
    for (id, is_edge) in candidates {
        let hit = if is_edge {
            e.scene.edges.get(&id).is_some_and(|edge| {
                let path = e.scene.edge_path(edge);
                path.distance(p) <= pad + edge.stroke_width * 0.5 + 2.0 || label_hit(e, edge, &path, p)
            })
        } else {
            e.scene.nodes.get(&id).is_some_and(|n| n.contains(p, pad))
        };
        if hit {
            let z = e.scene.z_of(id);
            if best.is_none_or(|b| (z, id) > b) {
                best = Some((z, id));
            }
        }
    }
    best.map(|b| b.1).unwrap_or(0)
}

fn label_hit(_e: &Engine, edge: &Edge, path: &crate::state::EdgePath, p: Pt) -> bool {
    if edge.label.is_empty() {
        return false;
    }
    let m = path.midpoint();
    let hw = edge.label.chars().count() as f32 * edge.font_size * 0.3;
    (p.0 - m.0).abs() <= hw && (p.1 - m.1).abs() <= edge.font_size * 0.7
}

/// Topmost connectable node containing `p` (other than `exclude`).
fn connectable_at(e: &mut Engine, p: Pt, pad: f32, exclude: u32) -> Option<u32> {
    let ids: Vec<u32> = e.index().query_point(p.0, p.1, pad).filter(|i| !i.is_edge).map(|i| i.id).collect();
    ids.into_iter()
        .filter(|id| *id != exclude)
        .filter_map(|id| e.scene.nodes.get(&id))
        .filter(|n| n.kind().connectable() && n.contains(p, pad))
        .max_by_key(|n| (n.z_index, n.id))
        .map(|n| n.id)
}

/// Closest anchor within `radius` of `p` on any connectable node.
fn anchor_near(e: &mut Engine, p: Pt, radius: f32, exclude: u32) -> Option<AnchorRef> {
    let ids: Vec<u32> = e.index().query_point(p.0, p.1, radius).filter(|i| !i.is_edge).map(|i| i.id).collect();
    let mut best: Option<(f32, AnchorRef)> = None;
    for id in ids {
        if id == exclude {
            continue;
        }
        let Some(n) = e.scene.nodes.get(&id) else { continue };
        if !n.kind().connectable() {
            continue;
        }
        for idx in 0..ANCHOR_SLOTS {
            let d = dist(p, n.anchor_world(idx));
            if d <= radius && best.is_none_or(|b| d < b.0) {
                best = Some((d, (id, idx)));
            }
        }
    }
    best.map(|b| b.1)
}

/// Anchors the pointer can grab right now: any shape's for Arrow/Line, else
/// only the selected shape's when the Select tool is in connect mode.
fn armed_anchor(e: &mut Engine, p: Pt) -> Option<AnchorRef> {
    let r = ANCHOR_HIT / e.camera.zoom;
    if e.hover_anchors() {
        return anchor_near(e, p, r, 0);
    }
    let n = e.scene.nodes.get(&e.connect_mode_node()).filter(|n| n.kind().connectable())?;
    (0..ANCHOR_SLOTS)
        .map(|idx| (dist(p, n.anchor_world(idx)), idx))
        .filter(|(d, _)| *d <= r)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, idx)| (n.id, idx))
}

/// Magnetic snap: an anchor within the snap radius, else the nearest anchor of
/// a connectable shape the pointer is inside.
fn snap_target(e: &mut Engine, p: Pt, exclude: u32) -> Option<AnchorRef> {
    let z = e.camera.zoom;
    if let Some(a) = anchor_near(e, p, SNAP_RADIUS / z, exclude) {
        return Some(a);
    }
    let id = connectable_at(e, p, 0.0, exclude)?;
    let idx = e.scene.nodes[&id].nearest_anchor(p);
    Some((id, idx))
}

fn single_selected(e: &Engine) -> Option<u32> {
    if e.selection.len() == 1 { e.selection.iter().next().copied() } else { None }
}

/// Corner resize handle centres (in `HANDLE_SLOTS` order) of a node's local
/// (unrotated) box, pushed `HANDLE_OUTSET` px outside it.
pub fn handle_positions(x: f32, y: f32, w: f32, h: f32, zoom: f32) -> [Pt; 4] {
    let o = HANDLE_OUTSET / zoom;
    HANDLE_SLOTS.map(|i| {
        let (ax, ay) = ANCHORS_8[i];
        (x + w * ax + (ax - 0.5).signum() * o, y + h * ay + (ay - 0.5).signum() * o)
    })
}

/// Centre of a node's rotation knob, in its local (unrotated) frame: above
/// the middle of the top edge.
pub fn rotate_handle_position(n: &Node, zoom: f32) -> Pt {
    (n.x + n.w * 0.5, n.y - (HANDLE_OUTSET - 2.0 + ROTATE_HANDLE_GAP) / zoom)
}

/// The corner handle under `p`: `(node, ANCHORS_8 index)`.
fn resize_handle_at(e: &Engine, p: Pt) -> Option<(u32, usize)> {
    let id = e.resize_mode_node();
    let n = e.scene.nodes.get(&id)?;
    let p = n.to_local(p);
    let hs = handle_positions(n.x, n.y, n.w, n.h, e.camera.zoom);
    let r = HANDLE_HIT / e.camera.zoom;
    (0..4).find(|i| dist(p, hs[*i]) <= r).map(|i| (id, HANDLE_SLOTS[i]))
}

/// The node whose rotation knob is under `p`.
fn rotate_handle_at(e: &Engine, p: Pt) -> Option<u32> {
    let n = e.scene.nodes.get(&e.resize_mode_node())?;
    let z = e.camera.zoom;
    let r = (ROTATE_HANDLE_RADIUS + 4.0) / z;
    (dist(n.to_local(p), rotate_handle_position(n, z)) <= r).then_some(n.id)
}

/// Angle of `p` around `c`.
fn angle_around(c: Pt, p: Pt) -> f32 {
    (p.1 - c.1).atan2(p.0 - c.0)
}

/// Wraps an angle into (-π, π].
fn normalize_angle(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    let a = a.rem_euclid(TAU);
    if a > PI { a - TAU } else { a }
}

fn endpoint_handle_at(e: &Engine, p: Pt) -> Option<(u32, bool)> {
    let id = single_selected(e)?;
    let edge = e.scene.edges.get(&id)?;
    let (s, t) = e.scene.edge_endpoints(edge);
    let r = HANDLE_HIT / e.camera.zoom;
    if dist(p, t) <= r {
        Some((id, false))
    } else if dist(p, s) <= r {
        Some((id, true))
    } else {
        None
    }
}

/// An inner grid line of the single selected table near `p`: `(id, is
/// column line, line index)`.
fn table_divider_at(e: &Engine, p: Pt) -> Option<(u32, bool, usize)> {
    if e.tool != Tool::Select {
        return None;
    }
    let n = e.scene.nodes.get(&single_selected(e)?).filter(|n| n.kind() == NodeKind::Table)?;
    let p = n.to_local(p);
    let tol = HIT_PAD / e.camera.zoom;
    let inside_x = p.0 >= n.x && p.0 <= n.x + n.w;
    let inside_y = p.1 >= n.y && p.1 <= n.y + n.h;
    let near = |lines: Vec<f32>, v: f32| {
        let inner = lines.len().saturating_sub(1);
        (1..inner).find(|&i| (lines[i] - v).abs() <= tol)
    };
    if inside_y && let Some(i) = near(n.table_col_lines(), p.0) {
        return Some((n.id, true, i));
    }
    if inside_x && let Some(i) = near(n.table_row_lines(), p.1) {
        return Some((n.id, false, i));
    }
    None
}

/// Moves table line `line` to `at`, between its neighbours.
fn drag_table_divider(e: &mut Engine, id: u32, col: bool, line: usize, orig: &[f32], at: f32) {
    let Some(n) = e.scene.nodes.get(&id) else { return };
    let (start, len) = if col { (n.x, n.w) } else { (n.y, n.h) };
    if line == 0 || line >= orig.len() || len <= 0.0 {
        return;
    }
    // Lines as they were on press (the box does not move while dragging).
    let before: f32 = orig[..line - 1].iter().sum::<f32>() * len + start;
    let after = before + (orig[line - 1] + orig[line]) * len;
    let min = TABLE_MIN_CELL.min((after - before) * 0.5);
    let at = at.clamp(before + min, after - min);
    let mut fractions = orig.to_vec();
    fractions[line - 1] = (at - before) / len;
    fractions[line] = (after - at) / len;
    if let Some(n) = e.node_mut(id) {
        if col { n.col_widths = fractions } else { n.row_heights = fractions }
    }
}

/// Resize cursor for corner `handle` (`ANCHORS_8` index) of a node turned by
/// `angle`: the double arrow closest to the handle's on-screen diagonal.
fn resize_cursor(handle: usize, angle: f32) -> u8 {
    let (ax, ay) = ANCHORS_8[handle];
    let dir = angle_around((0.0, 0.0), (ax - 0.5, ay - 0.5)) + angle;
    // Octant of the direction, folded onto a half turn (opposite = same cursor).
    let step = ((dir / std::f32::consts::FRAC_PI_4).round() as i32).rem_euclid(4);
    match step {
        0 => 9, // ew
        1 => 6, // nwse
        2 => 8, // ns
        _ => 7, // nesw
    }
}

// ----- mutations used by gestures -----

/// Translates selected nodes and edges. A selected edge whose bound node is
/// not moving with it is detached at that end.
pub fn translate_selection(e: &mut Engine, dx: f32, dy: f32) {
    for id in e.selection.clone() {
        if let Some(n) = e.node_mut(id) {
            n.x += dx;
            n.y += dy;
        }
    }
    for id in e.selection.clone() {
        let Some(edge) = e.scene.edges.get(&id) else { continue };
        let (s, t) = e.scene.edge_endpoints(edge);
        let (sn, tn) = (edge.start_node_id, edge.end_node_id);
        let start_follows = sn != 0 && e.selection.contains(&sn);
        let end_follows = tn != 0 && e.selection.contains(&tn);
        if let Some(edge) = e.edge_mut(id) {
            if !start_follows {
                (edge.start_node_id, edge.start_x, edge.start_y) = (0, s.0 + dx, s.1 + dy);
            }
            if !end_follows {
                (edge.end_node_id, edge.end_x, edge.end_y) = (0, t.0 + dx, t.1 + dy);
            }
        }
    }
}

fn bind_start(e: &Engine, edge: &mut Edge, a: Option<AnchorRef>, free: Pt) {
    match a.and_then(|(id, idx)| e.scene.nodes.get(&id).map(|n| (n, idx))) {
        Some((n, idx)) => {
            let (nx, ny) = n.anchor_norm(idx);
            let w = n.outline_point(nx, ny);
            (edge.start_node_id, edge.start_nx, edge.start_ny, edge.start_x, edge.start_y) = (n.id, nx, ny, w.0, w.1);
        }
        None => (edge.start_node_id, edge.start_x, edge.start_y) = (0, free.0, free.1),
    }
}

fn bind_end(e: &Engine, edge: &mut Edge, a: Option<AnchorRef>, free: Pt) {
    match a.and_then(|(id, idx)| e.scene.nodes.get(&id).map(|n| (n, idx))) {
        Some((n, idx)) => {
            let (nx, ny) = n.anchor_norm(idx);
            let w = n.outline_point(nx, ny);
            (edge.end_node_id, edge.end_nx, edge.end_ny, edge.end_x, edge.end_y) = (n.id, nx, ny, w.0, w.1);
        }
        None => (edge.end_node_id, edge.end_x, edge.end_y) = (0, free.0, free.1),
    }
}

/// The edge a `Connecting` gesture would create (used for the live preview too).
pub fn preview_edge(e: &Engine, source: Option<AnchorRef>, start: Pt, cur: Pt, target: Option<AnchorRef>, line: bool) -> Edge {
    let d = e.defaults;
    let mut edge = Edge {
        kind: line as u8,
        routing: d.routing,
        stroke_color: d.stroke_color,
        stroke_width: d.stroke_width,
        stroke_style: d.stroke_style,
        sloppiness: d.sloppiness,
        opacity: d.opacity,
        font_size: (d.font_size * 0.8).max(10.0),
        ..Default::default()
    };
    bind_start(e, &mut edge, source, start);
    bind_end(e, &mut edge, target, cur);
    edge
}

fn select_only(e: &mut Engine, id: u32) {
    e.selection.clear();
    e.selection.insert(id);
    e.mark_selection();
}

fn finish_with_select_tool(e: &mut Engine) {
    if e.tool != Tool::Select {
        e.tool = Tool::Select;
        e.dirty |= DIRTY_TOOL;
        set_cursor(e, 0);
    }
}

fn update_hover(e: &mut Engine, p: Pt) {
    let z = e.camera.zoom;
    let mut hovered = 0;
    let mut anchor = None;
    let mut cursor = tool_cursor(e.tool);

    if e.viewer {
        if e.viewer_interactive {
            let id = hit_item(e, p, HIT_PAD / z);
            if e.scene.nodes.contains_key(&id) {
                hovered = id;
            }
        }
        cursor = if hovered != 0 { 1 } else if e.viewer_pannable { 2 } else { 0 };
    } else if e.tool.tracks_hover() || e.tool == Tool::Eraser {
        // A selected edge's endpoint handle grabs the edge, not the shape
        // underneath, so that shape must not light up.
        let mut grabbed_edge = None;
        if e.tool == Tool::Select {
            if rotate_handle_at(e, p).is_some() {
                cursor = CURSOR_ROTATE;
            } else if let Some((id, h)) = resize_handle_at(e, p) {
                cursor = resize_cursor(h, e.scene.nodes[&id].angle);
            } else if let Some((edge, _)) = endpoint_handle_at(e, p) {
                cursor = 4;
                grabbed_edge = Some(edge);
            } else if let Some((_, col, _)) = table_divider_at(e, p) {
                cursor = if col { 9 } else { 8 };
            }
        }
        anchor = armed_anchor(e, p);
        hovered = grabbed_edge.unwrap_or_else(|| hit_item(e, p, HIT_PAD / z));
        if let Some((nid, _)) = anchor {
            // Keep the anchors visible while the pointer sits just outside the shape.
            if hovered == 0 || !e.scene.nodes.contains_key(&hovered) {
                hovered = nid;
            }
        } else if e.hover_anchors() && hovered == 0 {
            hovered = connectable_at(e, p, ANCHOR_HIT / z, 0).unwrap_or(0);
        }
        if e.tool == Tool::Select && cursor == 0 {
            cursor = if anchor.is_some() { 4 } else if hovered != 0 { 5 } else { 0 };
        } else if anchor.is_some() && e.tool != Tool::Eraser {
            cursor = 4;
        }
    }
    if hovered != e.hovered || anchor != e.hovered_anchor {
        e.hovered = hovered;
        e.hovered_anchor = anchor;
        e.mark_overlay();
    }
    set_cursor(e, cursor);
}

fn request_text_edit(e: &mut Engine, id: u32, is_edge: bool, world: Pt, click: Option<Pt>) {
    let text = if id == 0 { String::new() } else { e.node_label(id) };
    e.text_edit = Some(TextEdit { id, is_edge, world, text, click, cell: None });
    e.dirty |= DIRTY_TEXT_EDIT | DIRTY_STATIC;
}

/// Opens an edit on cell `cell` of table `id`; false if there is no such cell.
pub(crate) fn request_cell_edit(e: &mut Engine, id: u32, cell: usize, click: Option<Pt>) -> bool {
    let Some(n) = e.scene.nodes.get(&id).filter(|n| n.kind() == NodeKind::Table) else { return false };
    let Some((x, y, w, h)) = n.table_cell_rect(cell) else { return false };
    let text = n.table_cell(cell).to_string();
    select_only(e, id);
    e.text_edit = Some(TextEdit { id, is_edge: false, world: (x + w * 0.5, y + h * 0.5), text, click, cell: Some(cell) });
    e.dirty |= DIRTY_TEXT_EDIT | DIRTY_STATIC;
    true
}

/// Nodes whose label can be edited (freehand strokes and pictures have none).
fn has_label(kind: NodeKind) -> bool {
    !matches!(kind, NodeKind::Freedraw | NodeKind::Image)
}

fn edit_target_at(e: &mut Engine, p: Pt) -> bool {
    let id = hit_item(e, p, HIT_PAD / e.camera.zoom);
    if let Some(edge) = e.scene.edges.get(&id) {
        let mid = e.scene.edge_path(edge).midpoint();
        select_only(e, id);
        request_text_edit(e, id, true, mid, Some(p));
        return true;
    }
    if let Some(n) = e.scene.nodes.get(&id)
        && n.kind() == NodeKind::Table {
            return n.table_cell_at(p).is_some_and(|cell| request_cell_edit(e, id, cell, Some(p)));
        }
    if let Some(n) = e.scene.nodes.get(&id)
        && has_label(n.kind()) {
            let c = n.center();
            select_only(e, id);
            request_text_edit(e, id, false, c, Some(p));
            return true;
        }
    false
}

// ----- event handlers -----

/// Right-click at `(sx, sy)`: selects the item under the pointer (keeping the
/// selection when it is already part of it; clearing it over empty canvas)
/// and returns `(id, cell)` — id 0 for empty canvas, `cell` the row-major
/// index of the table cell under the pointer, if any.
pub fn context_target(e: &mut Engine, sx: f32, sy: f32) -> (u32, Option<usize>) {
    if e.viewer {
        return (0, None);
    }
    e.cancel_interaction();
    let p = e.camera.screen_to_world(sx, sy);
    let id = hit_item(e, p, HIT_PAD / e.camera.zoom);
    if id == 0 {
        if !e.selection.is_empty() {
            e.selection.clear();
            e.mark_selection();
        }
        return (0, None);
    }
    if !e.selection.contains(&id) {
        select_only(e, id);
    }
    let cell = e.scene.nodes.get(&id).filter(|n| n.kind() == NodeKind::Table).and_then(|n| n.table_cell_at(p));
    (id, cell)
}

pub fn pointer_down(e: &mut Engine, sx: f32, sy: f32, button: u8, shift: bool, pan: bool) {
    let p = e.camera.screen_to_world(sx, sy);
    let z = e.camera.zoom;
    if !matches!(e.state, Interaction::Idle) {
        e.cancel_interaction();
    }

    if e.viewer {
        if button == 0 || button == 1 {
            update_hover(e, p);
            e.state = Interaction::Panning { start: (sx, sy), last: (sx, sy), moved: false };
            if e.viewer_pannable {
                set_cursor(e, 3);
            }
        }
        return;
    }

    if button == 1 || pan || e.tool == Tool::Hand {
        e.state = Interaction::Panning { start: (sx, sy), last: (sx, sy), moved: false };
        set_cursor(e, 3);
        return;
    }
    if button != 0 {
        return;
    }

    match e.tool {
        Tool::Hand => {}
        Tool::Select => {
            if let Some(id) = rotate_handle_at(e, p) {
                let n = &e.scene.nodes[&id];
                let center = n.center();
                e.state = Interaction::Rotating { id, center, orig: n.angle, grab: angle_around(center, p), start: p };
                e.tx_begin();
                set_cursor(e, CURSOR_ROTATE);
                return;
            }
            if let Some((id, handle)) = resize_handle_at(e, p) {
                let n = &e.scene.nodes[&id];
                e.state = Interaction::Resizing { id, handle, orig: (n.x, n.y, n.w, n.h), orig_text: (n.font_size, n.min_h), start: p };
                e.tx_begin();
                return;
            }
            if let Some((edge, is_start)) = endpoint_handle_at(e, p) {
                e.state = Interaction::EndpointDrag { edge, is_start, target: None };
                e.tx_begin();
                return;
            }
            if let Some(a) = armed_anchor(e, p) {
                let start = e.scene.nodes[&a.0].anchor_world(a.1);
                e.state = Interaction::Connecting { source: Some(a), start, cur: p, target: None, line: false };
                e.mark_overlay();
                return;
            }
            if let Some((id, col, line)) = table_divider_at(e, p) {
                let n = &e.scene.nodes[&id];
                let orig = if col { n.col_widths.clone() } else { n.row_heights.clone() };
                e.state = Interaction::TableDivider { id, col, line, orig };
                e.tx_begin();
                set_cursor(e, if col { 9 } else { 8 });
                return;
            }
            // Pressing the border of the (single) selected shape: a drag moves
            // it, a plain click toggles resize/connect mode (see pointer_up).
            if !shift
                && let Some(s) = e.single_selected_connectable()
                && border_node_at(e, p, BORDER_BAND / z) == Some(s) {
                    e.state = Interaction::Moving { last: p, start: p, toggle: s };
                    e.tx_begin();
                    set_cursor(e, 5);
                    return;
                }
            let id = hit_item(e, p, HIT_PAD / z);
            if id != 0 {
                if shift {
                    if !e.selection.remove(&id) {
                        e.selection.insert(id);
                    }
                    e.mark_selection();
                    if !e.selection.contains(&id) {
                        return;
                    }
                } else if !e.selection.contains(&id) {
                    select_only(e, id);
                }
                e.state = Interaction::Moving { last: p, start: p, toggle: 0 };
                e.tx_begin();
                set_cursor(e, 5);
            } else {
                let base: Vec<u32> = if shift { e.selection.iter().copied().collect() } else { Vec::new() };
                if !shift && !e.selection.is_empty() {
                    e.selection.clear();
                    e.mark_selection();
                }
                e.state = Interaction::Marquee { start: p, cur: p, additive: shift, base };
            }
        }
        Tool::Rect | Tool::Diamond | Tool::Ellipse => {
            let kind = match e.tool {
                Tool::Diamond => NodeKind::Diamond,
                Tool::Ellipse => NodeKind::Ellipse,
                _ => NodeKind::Rect,
            };
            e.tx_begin();
            let node = e.new_node(kind, p.0, p.1, 0.0, 0.0);
            let id = node.id;
            e.insert_node(node);
            select_only(e, id);
            e.state = Interaction::Creating { id, start: p };
        }
        Tool::Arrow | Tool::Line => {
            let source = anchor_near(e, p, ANCHOR_HIT / z, 0).or_else(|| {
                let id = connectable_at(e, p, 0.0, 0)?;
                Some((id, e.scene.nodes[&id].nearest_anchor(p)))
            });
            let start = source.map(|(id, idx)| e.scene.nodes[&id].anchor_world(idx)).unwrap_or(p);
            e.state = Interaction::Connecting { source, start, cur: p, target: None, line: e.tool == Tool::Line };
            e.mark_overlay();
        }
        Tool::Table | Tool::Polygon => {
            e.tx_begin();
            let mut node = if e.tool == Tool::Table {
                let (rows, cols) = e.table_dims;
                e.new_table(rows, cols, p.0, p.1, 0.0, 0.0)
            } else {
                e.new_polygon(e.polygon_shape, p.0, p.1)
            };
            (node.w, node.h) = (0.0, 0.0);
            let id = node.id;
            e.insert_node(node);
            select_only(e, id);
            e.state = Interaction::Creating { id, start: p };
        }
        Tool::Freehand | Tool::Shape => {
            e.state = Interaction::Drawing { points: vec![p], anchor: None };
            e.mark_overlay();
        }
        // Icons are added from the library panel (click or drag & drop).
        Tool::Icon => {}
        Tool::Text => {
            let id = hit_item(e, p, HIT_PAD / z);
            let editable = e.scene.nodes.get(&id).is_some_and(|n| has_label(n.kind()))
                || e.scene.edges.contains_key(&id);
            if !(editable && edit_target_at(e, p)) {
                e.selection.clear();
                e.mark_selection();
                request_text_edit(e, 0, false, p, None);
            }
            finish_with_select_tool(e);
        }
        Tool::Eraser => {
            e.state = Interaction::Erasing;
            erase_at(e, p);
        }
    }
}

fn erase_at(e: &mut Engine, p: Pt) {
    let id = hit_item(e, p, HIT_PAD / e.camera.zoom);
    if id != 0 && e.eraser_marks.insert(id) {
        e.dirty |= DIRTY_STATIC;
    }
}

pub fn pointer_move(e: &mut Engine, sx: f32, sy: f32, shift: bool, straight: bool) {
    let p = e.camera.screen_to_world(sx, sy);
    let z = e.camera.zoom;
    let mut state = std::mem::replace(&mut e.state, Interaction::Idle);
    match &mut state {
        Interaction::Idle => update_hover(e, p),
        Interaction::Panning { start, last, moved } => {
            if dist(*start, (sx, sy)) > 4.0 {
                *moved = true;
            }
            if !e.viewer || e.viewer_pannable {
                e.camera.pan_by(sx - last.0, sy - last.1);
                e.dirty |= DIRTY_STATIC | DIRTY_INTERACTIVE | DIRTY_CAMERA;
            }
            *last = (sx, sy);
        }
        Interaction::Marquee { start, cur, additive, base } => {
            *cur = p;
            let (x0, y0) = (start.0.min(p.0), start.1.min(p.1));
            let (x1, y1) = (start.0.max(p.0), start.1.max(p.1));
            let inside: Vec<u32> = e
                .index()
                .query_rect(x0, y0, x1, y1)
                .filter(|i| i.min[0] >= x0 && i.min[1] >= y0 && i.max[0] <= x1 && i.max[1] <= y1)
                .map(|i| i.id)
                .collect();
            let mut sel: std::collections::BTreeSet<u32> = inside.into_iter().collect();
            if *additive {
                sel.extend(base.iter().copied());
            }
            if sel != e.selection {
                e.selection = sel;
                e.mark_selection();
            }
            e.mark_overlay();
        }
        Interaction::Moving { last, start, toggle } => {
            // A border press holds still until it is clearly a drag, so a
            // toggle click never nudges the shape.
            if *toggle != 0 && dist(*start, p) * z >= CLICK_SLOP {
                *toggle = 0;
            }
            let (dx, dy) = (p.0 - last.0, p.1 - last.1);
            if *toggle == 0 && (dx != 0.0 || dy != 0.0) {
                translate_selection(e, dx, dy);
                *last = p;
            }
        }
        Interaction::Resizing { id, handle, orig, orig_text, .. } => {
            resize_node(e, *id, *handle, *orig, *orig_text, p, shift);
        }
        Interaction::Rotating { id, center, orig, grab, .. } => {
            let mut a = *orig + angle_around(*center, p) - *grab;
            if shift {
                a = (a / ROTATE_SNAP).round() * ROTATE_SNAP;
            }
            let a = normalize_angle(a);
            // Exactly 0 keeps an unrotated node on the fast path.
            let a = if a.abs() < 1e-4 { 0.0 } else { a };
            if let Some(n) = e.node_mut(*id) {
                n.angle = a;
            }
        }
        Interaction::Creating { id, start } => {
            let (mut w, mut h) = ((p.0 - start.0).abs(), (p.1 - start.1).abs());
            if shift {
                w = w.max(h);
                h = w;
            }
            let x = if p.0 < start.0 { start.0 - w } else { start.0 };
            let y = if p.1 < start.1 { start.1 - h } else { start.1 };
            if let Some(n) = e.node_mut(*id) {
                (n.x, n.y, n.w, n.h) = (x, y, w, h);
            }
        }
        Interaction::Connecting { source, cur, target, .. } => {
            *cur = p;
            let exclude = source.map(|s| s.0).unwrap_or(0);
            *target = snap_target(e, p, exclude);
            e.hovered = target.map(|t| t.0).unwrap_or(0);
            e.hovered_anchor = *target;
            e.mark_overlay();
        }
        Interaction::EndpointDrag { edge, is_start, target } => {
            let other = e.scene.edges.get(edge).map(|ed| if *is_start { ed.end_node_id } else { ed.start_node_id }).unwrap_or(0);
            *target = snap_target(e, p, other);
            let t = *target;
            if let Some(mut ed) = e.scene.edges.get(edge).cloned() {
                if *is_start { bind_start(e, &mut ed, t, p) } else { bind_end(e, &mut ed, t, p) }
                if let Some(slot) = e.edge_mut(*edge) {
                    *slot = ed;
                }
            }
            e.hovered = t.map(|t| t.0).unwrap_or(0);
            e.hovered_anchor = t;
        }
        Interaction::Drawing { points, anchor } => {
            if straight {
                let a = *anchor.get_or_insert(points.len() - 1);
                points.truncate(a + 1);
                if dist(points[a], p) > 1.5 / z {
                    points.push(p);
                }
                e.mark_overlay();
            } else if anchor.take().is_some() || points.last().is_none_or(|l| dist(*l, p) > 1.5 / z) {
                points.push(p);
                e.mark_overlay();
            }
        }
        Interaction::TableDivider { id, col, line, orig } => {
            drag_table_divider(e, *id, *col, *line, orig, if *col { p.0 } else { p.1 });
        }
        Interaction::Erasing => erase_at(e, p),
    }
    e.state = state;
}

fn resize_node(e: &mut Engine, id: u32, handle: usize, orig: (f32, f32, f32, f32), orig_text: (f32, f32), p: Pt, shift: bool) {
    let (ox, oy, ow, oh) = orig;
    // Work in the original box's unrotated frame.
    let angle = e.scene.nodes.get(&id).map_or(0.0, |n| n.angle);
    let orig_center = (ox + ow * 0.5, oy + oh * 0.5);
    let p = rotate_about(p, orig_center, -angle);
    let (ax, ay) = ANCHORS_8[handle];
    let (mut l, mut t, mut r, mut b) = (ox, oy, ox + ow, oy + oh);
    if ax == 0.0 { l = p.0 } else if ax == 1.0 { r = p.0 }
    if ay == 0.0 { t = p.1 } else if ay == 1.0 { b = p.1 }
    let kind = e.scene.nodes.get(&id).map(|n| n.kind());
    let is_text = kind == Some(NodeKind::Text);
    // Pictures and icons keep their aspect ratio unless Shift frees it; other
    // shapes are free unless Shift locks it.
    let fixed_aspect = matches!(kind, Some(NodeKind::Image | NodeKind::Icon));
    let keep_aspect = is_text || (shift != fixed_aspect);
    let (x, y, w, h, scale);
    if keep_aspect {
        let s = if ax == 0.5 {
            (b - t).abs() / oh.max(1.0)
        } else if ay == 0.5 {
            (r - l).abs() / ow.max(1.0)
        } else {
            ((r - l).abs() / ow.max(1.0)).max((b - t).abs() / oh.max(1.0))
        }
        .max(0.05);
        w = ow * s;
        h = oh * s;
        x = if ax == 0.0 { ox + ow - w } else if ax == 1.0 { ox } else { ox + (ow - w) * 0.5 };
        y = if ay == 0.0 { oy + oh - h } else if ay == 1.0 { oy } else { oy + (oh - h) * 0.5 };
        scale = s;
    } else {
        x = l.min(r);
        y = t.min(b);
        w = (r - l).abs().max(1.0);
        h = (b - t).abs().max(1.0);
        scale = 1.0;
    }
    // The new box turns about its own centre: place that centre where the
    // original rotation puts it, so the opposite corner stays put on screen.
    let c = rotate_about((x + w * 0.5, y + h * 0.5), orig_center, angle);
    let (x, y) = (c.0 - w * 0.5, c.1 - h * 0.5);
    if let Some(n) = e.node_mut(id) {
        (n.x, n.y, n.w, n.h) = (x, y, w, h);
        if is_text {
            n.font_size = (orig_text.0 * scale).max(4.0);
            n.min_h = orig_text.1 * scale;
        }
    }
}

pub fn pointer_up(e: &mut Engine, sx: f32, sy: f32) {
    let p = e.camera.screen_to_world(sx, sy);
    let state = std::mem::replace(&mut e.state, Interaction::Idle);
    match state {
        Interaction::Idle => {}
        Interaction::Panning { moved, .. } => {
            if e.viewer && !moved && e.viewer_interactive {
                let id = hit_item(e, p, HIT_PAD / e.camera.zoom);
                if e.scene.nodes.contains_key(&id) {
                    e.set_clicked(id);
                }
            }
        }
        Interaction::Marquee { .. } => e.mark_overlay(),
        // A click (no drag) on the selected shape's border or on one of its
        // resize handles flips the global resize/connect mode.
        Interaction::Moving { toggle, .. } if toggle != 0 => {
            e.tx_commit(None);
            e.set_connect_mode(!e.connect_mode);
        }
        Interaction::Resizing { start, id, .. } if dist(start, p) * e.camera.zoom < CLICK_SLOP => {
            e.tx_rollback();
            if e.scene.nodes.get(&id).is_some_and(|n| n.kind().connectable()) {
                e.set_connect_mode(true);
            } else {
                e.mark_overlay();
            }
        }
        // A click on the knob without turning it changes nothing.
        Interaction::Rotating { start, .. } if dist(start, p) * e.camera.zoom < CLICK_SLOP => {
            e.tx_rollback();
            e.mark_overlay();
        }
        Interaction::Moving { .. }
        | Interaction::Resizing { .. }
        | Interaction::Rotating { .. }
        | Interaction::EndpointDrag { .. }
        | Interaction::TableDivider { .. } => {
            e.tx_commit(None);
            e.hovered_anchor = None;
            e.mark_scene();
        }
        Interaction::Creating { id, start } => {
            let tiny = e.scene.nodes.get(&id).is_some_and(|n| n.w * e.camera.zoom < 4.0 && n.h * e.camera.zoom < 4.0);
            if tiny {
                // A click without a drag drops a default-sized shape centred there.
                let n = &e.scene.nodes[&id];
                let (rows, cols) = n.table_dims();
                let (w, h) = match n.kind() {
                    NodeKind::Diamond => (140.0, 100.0),
                    NodeKind::Ellipse => (140.0, 80.0),
                    NodeKind::Table => (cols as f32 * TABLE_CELL_W, rows as f32 * TABLE_CELL_H),
                    NodeKind::Polygon => crate::shapes::default_size(n.shape),
                    _ => (160.0, 80.0),
                };
                if let Some(n) = e.node_mut(id) {
                    (n.x, n.y, n.w, n.h) = (start.0 - w * 0.5, start.1 - h * 0.5, w, h);
                }
            }
            e.tx_commit(None);
            select_only(e, id);
            finish_with_select_tool(e);
        }
        Interaction::Connecting { source, start, cur, target, line } => {
            let long_enough = dist(start, cur) * e.camera.zoom > 8.0;
            let distinct = target.is_some() && target.map(|t| t.0) != source.map(|s| s.0);
            if long_enough || distinct {
                e.tx_begin();
                let mut edge = preview_edge(e, source, start, cur, target, line);
                let template = e.new_edge(line);
                edge.id = template.id;
                edge.z_index = template.z_index;
                let id = edge.id;
                e.insert_edge(edge);
                e.tx_commit(None);
                select_only(e, id);
                finish_with_select_tool(e);
            } else if let Some((nid, idx)) = source
                && e.tool == Tool::Select {
                    // A click on an anchor: on the selected shape it is the
                    // toggle back to resize mode (except the centre one, which
                    // sits where a double-click edits the label), otherwise it
                    // selects.
                    if e.single_selected_node() != nid {
                        select_only(e, nid);
                    } else if idx != ANCHOR_CENTER {
                        e.set_connect_mode(false);
                    }
                }
            e.hovered = 0;
            e.hovered_anchor = None;
            e.mark_overlay();
        }
        Interaction::Drawing { points, .. } => {
            let to_shape = e.tool == Tool::Shape;
            finish_drawing(e, points, to_shape);
        }
        Interaction::Erasing => {
            let marks: Vec<u32> = std::mem::take(&mut e.eraser_marks).into_iter().collect();
            if !marks.is_empty() {
                e.tx_begin();
                for id in marks {
                    e.remove_item(id);
                }
                e.tx_commit(None);
            }
            e.mark_scene();
        }
    }
    if matches!(e.state, Interaction::Idle) {
        update_hover(e, p);
    }
}

/// Ends a stroke: `to_shape` snaps it to a clean shape, line or arrow
/// (draw-to-shape); otherwise, or when nothing matches, it is kept as drawn.
fn finish_drawing(e: &mut Engine, points: Vec<Pt>, to_shape: bool) {
    e.mark_overlay();
    if points.len() < 2 {
        return;
    }
    e.tx_begin();
    let rec = if to_shape { recognize(&points, e.camera.zoom) } else { Recognized::None };
    let node = match rec {
        Recognized::Rect { x, y, w, h } => Some((NodeKind::Rect, x, y, w, h)),
        Recognized::Diamond { x, y, w, h } => Some((NodeKind::Diamond, x, y, w, h)),
        Recognized::Ellipse { x, y, w, h } => Some((NodeKind::Ellipse, x, y, w, h)),
        _ => None,
    };
    let edge = match rec {
        Recognized::Arrow { start, end } => Some((start, end, false)),
        Recognized::Line { start, end } => Some((start, end, true)),
        _ => None,
    };
    if let Some((kind, x, y, w, h)) = node {
        let n = e.new_node(kind, x, y, w, h);
        let id = n.id;
        e.insert_node(n);
        select_only(e, id);
    } else if let Some((start, end, line)) = edge {
        let source = snap_target(e, start, 0);
        let target = snap_target(e, end, source.map(|s| s.0).unwrap_or(0));
        let start = source.map(|(id, i)| e.scene.nodes[&id].anchor_world(i)).unwrap_or(start);
        let mut edge = preview_edge(e, source, start, end, target, line);
        let template = e.new_edge(line);
        edge.id = template.id;
        edge.z_index = template.z_index;
        let id = edge.id;
        e.insert_edge(edge);
        select_only(e, id);
    } else {
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for p in &points {
            (x0, y0, x1, y1) = (x0.min(p.0), y0.min(p.1), x1.max(p.0), y1.max(p.1));
        }
        let (w, h) = ((x1 - x0).max(1.0), (y1 - y0).max(1.0));
        let mut n = e.new_node(NodeKind::Freedraw, x0, y0, w, h);
        n.points = points
            .iter()
            .flat_map(|p| {
                [((p.0 - x0) / w * 65535.0).round() as u16, ((p.1 - y0) / h * 65535.0).round() as u16]
            })
            .collect();
        e.insert_node(n);
    }
    e.tx_commit(None);
}

pub fn double_click(e: &mut Engine, sx: f32, sy: f32) {
    if e.viewer || !matches!(e.state, Interaction::Idle) {
        return;
    }
    if !matches!(e.tool, Tool::Select | Tool::Text) {
        return;
    }
    let p = e.camera.screen_to_world(sx, sy);
    // On a shape's border the two clicks already toggled the mode; only the
    // inner area edits the label.
    if e.tool == Tool::Select && !edge_label_at(e, p) && border_node_at(e, p, BORDER_BAND / e.camera.zoom).is_some() {
        return;
    }
    if !edit_target_at(e, p) {
        e.selection.clear();
        e.mark_selection();
        request_text_edit(e, 0, false, p, None);
    }
}

/// True when `p` is on the label of the topmost edge there.
fn edge_label_at(e: &mut Engine, p: Pt) -> bool {
    let id = hit_item(e, p, HIT_PAD / e.camera.zoom);
    e.scene.edges.get(&id).is_some_and(|edge| label_hit(e, edge, &e.scene.edge_path(edge), p))
}

/// The topmost shape whose body or border band contains `p`, if `p` is in
/// its border band (within `band` of the outline, inside or out) and the
/// shape is connectable. The inner part of the band shrinks on small shapes
/// so their centre always stays available for label editing.
fn border_node_at(e: &mut Engine, p: Pt, band: f32) -> Option<u32> {
    let ids: Vec<u32> = e.index().query_point(p.0, p.1, band).filter(|i| !i.is_edge).map(|i| i.id).collect();
    let mut best: Option<((i32, u32), bool)> = None;
    for id in ids {
        let Some(n) = e.scene.nodes.get(&id) else { continue };
        if n.kind() == NodeKind::Freedraw {
            continue;
        }
        let s = n.outline_distance(p);
        if s > band {
            continue;
        }
        let inner = band.min(0.25 * n.w.min(n.h));
        let on_border = s >= -inner && n.kind().connectable();
        let key = (n.z_index, n.id);
        if best.is_none_or(|b| key > b.0) {
            best = Some((key, on_border));
        }
    }
    best.filter(|b| b.1).map(|b| b.0.1)
}

pub fn wheel(e: &mut Engine, sx: f32, sy: f32, dx: f32, dy: f32, zoom_gesture: bool) -> bool {
    let zoom = if e.viewer { e.viewer_zoomable } else { zoom_gesture };
    if zoom {
        let factor = (-dy.clamp(-60.0, 60.0) * 0.004).exp();
        let z = e.camera.zoom * factor;
        e.camera.zoom_at(sx, sy, z);
    } else if !e.viewer {
        e.camera.pan_by(-dx, -dy);
    } else {
        return false;
    }
    e.dirty |= DIRTY_STATIC | DIRTY_INTERACTIVE | DIRTY_CAMERA;
    true
}

#[cfg(test)]
mod tests {
    use crate::Engine;

    fn engine() -> Engine {
        let mut e = Engine::new();
        e.set_viewport(1000.0, 800.0);
        e
    }

    fn drag(e: &mut Engine, from: (f32, f32), to: (f32, f32)) {
        e.pointer_down(from.0, from.1, 0, false, false);
        for i in 1..=5 {
            let t = i as f32 / 5.0;
            e.pointer_move(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t, false, false);
        }
        e.pointer_up(to.0, to.1);
    }

    #[test]
    fn create_connect_move_undo() {
        let mut e = engine();
        e.set_tool(2);
        drag(&mut e, (100.0, 100.0), (260.0, 180.0));
        e.set_tool(2);
        drag(&mut e, (500.0, 100.0), (660.0, 180.0));
        assert_eq!(e.scene.nodes.len(), 2);
        assert_eq!(e.tool(), 0, "returns to select after creating");

        // Drag from the right-centre anchor of A to the left-centre anchor of B.
        // (Select A, switch to connect mode: A's anchors become grabbable.)
        e.pointer_down(180.0, 140.0, 0, false, false);
        e.pointer_up(180.0, 140.0);
        e.set_connect_mode(true);
        e.pointer_move(260.0, 140.0, false, false);
        assert!(e.hovered_anchor.is_some());
        drag(&mut e, (260.0, 140.0), (502.0, 142.0));
        assert_eq!(e.scene.edges.len(), 1);
        let edge = e.scene.edges.values().next().unwrap().clone();
        assert_ne!(edge.start_node_id, 0);
        assert_ne!(edge.end_node_id, 0);
        assert_eq!((edge.end_nx, edge.end_ny), (0.0, 0.5));

        // Move node B; the bound edge follows.
        e.clear_selection();
        drag(&mut e, (580.0, 140.0), (580.0, 340.0));
        let (_, end) = e.scene.edge_endpoints(&e.scene.edges[&edge.id]);
        assert!((end.1 - 340.0).abs() < 1.0, "end follows: {end:?}");

        e.undo();
        let (_, end) = e.scene.edge_endpoints(&e.scene.edges[&edge.id]);
        assert!((end.1 - 140.0).abs() < 1.0);
        e.redo();
        let (_, end) = e.scene.edge_endpoints(&e.scene.edges[&edge.id]);
        assert!((end.1 - 340.0).abs() < 1.0);

        // Round-trip through colbin keeps the binding.
        let b64 = e.export_colbin_base64();
        let mut v = Engine::new_viewer(true, true, true);
        v.import_colbin_base64(&b64).unwrap();
        assert_eq!(v.scene.edges[&edge.id], e.scene.edges[&edge.id]);
        assert_eq!(v.scene.nodes.len(), 2);
    }

    fn click(e: &mut Engine, x: f32, y: f32) {
        e.pointer_down(x, y, 0, false, false);
        e.pointer_up(x, y);
    }

    #[test]
    fn centre_anchor_makes_a_dynamic_connection() {
        let mut e = engine();
        e.set_tool(2);
        drag(&mut e, (100.0, 100.0), (260.0, 180.0));
        e.set_tool(2);
        drag(&mut e, (500.0, 300.0), (660.0, 380.0));
        let a = e.scene.nodes.values().find(|n| n.x < 200.0).unwrap().id;
        click(&mut e, 180.0, 140.0);
        e.set_connect_mode(true);

        // A plain click on the centre anchor neither toggles the mode nor
        // connects, so a double-click there can still edit the label.
        click(&mut e, 180.0, 140.0);
        assert_eq!(e.connect_mode_node(), a);
        assert!(e.scene.edges.is_empty());

        // Centre of A to centre of B: both ends dynamic.
        drag(&mut e, (180.0, 140.0), (580.0, 340.0));
        let edge = e.scene.edges.values().next().unwrap().clone();
        assert_eq!((edge.start_nx, edge.start_ny, edge.end_nx, edge.end_ny), (0.5, 0.5, 0.5, 0.5));
        // The resolved ends land on outline anchors, not on the centres.
        let (s, t) = e.scene.edge_endpoints(&edge);
        let on_anchor = |id: u32, p: (f32, f32)| (0..8).any(|i| crate::state::dist(e.scene.nodes[&id].anchor_world(i), p) < 0.01);
        assert!(on_anchor(a, s), "{s:?}");
        assert!(on_anchor(edge.end_node_id, t), "{t:?}");

        // Moving B above A flips the chosen sides.
        e.clear_selection();
        drag(&mut e, (580.0, 340.0), (180.0, -160.0));
        let (s, _) = e.scene.edge_endpoints(&e.scene.edges[&edge.id]);
        assert!((s.0 - 180.0).abs() < 1.0 && (s.1 - 100.0).abs() < 1.0, "leaves from A's top: {s:?}");
    }

    #[test]
    fn border_click_toggles_connect_mode() {
        let mut e = engine();
        e.set_tool(2);
        drag(&mut e, (100.0, 100.0), (260.0, 180.0));
        let id = *e.selection.iter().next().unwrap();
        let rect = |e: &Engine| { let n = &e.scene.nodes[&id]; (n.x, n.y, n.w, n.h) };
        let before = rect(&e);
        // Default resize mode: the anchors are hidden and inert.
        assert_eq!(e.resize_mode_node(), id);
        e.pointer_move(260.0, 140.0, false, false);
        assert!(e.hovered_anchor.is_none());

        // Click just inside the right edge -> connect mode, shape untouched.
        click(&mut e, 254.0, 120.0);
        assert_eq!(e.connect_mode_node(), id);
        assert_eq!(e.resize_mode_node(), 0);
        assert_eq!(rect(&e), before);
        e.pointer_move(260.0, 140.0, false, false);
        assert_eq!(e.hovered_anchor, Some((id, 3)));

        // Clicking an anchor (no drag) goes back to resize mode.
        click(&mut e, 260.0, 140.0);
        assert_eq!(e.resize_mode_node(), id);
        assert!(e.scene.edges.is_empty());

        // Clicking a (corner) resize handle (no drag) toggles too.
        click(&mut e, 268.0, 188.0);
        assert_eq!(e.connect_mode_node(), id);
        assert_eq!(rect(&e), before);

        // Just outside the top edge toggles back.
        click(&mut e, 180.0, 95.0);
        assert_eq!(e.resize_mode_node(), id);

        // Dragging from the border moves the shape without toggling.
        drag(&mut e, (180.0, 102.0), (180.0, 152.0));
        assert_eq!(e.resize_mode_node(), id);
        assert!((rect(&e).1 - (before.1 + 50.0)).abs() < 0.01);

        // A click in the centre does not toggle.
        click(&mut e, 180.0, 190.0);
        assert_eq!(e.resize_mode_node(), id);

        // The mode is global: it survives deselecting and applies to other
        // shapes when they get selected. Hover never arms anchors (it only
        // tints the shape), in either mode.
        e.set_tool(2);
        drag(&mut e, (500.0, 100.0), (660.0, 180.0));
        let other = *e.selection.iter().next().unwrap();
        assert_eq!(e.resize_mode_node(), other);
        e.pointer_move(260.0, 190.0, false, false);
        assert!(e.hovered_anchor.is_none(), "resize mode: no anchors on hover");
        assert_eq!(e.hovered, id);
        click(&mut e, 580.0, 103.0); // toggle on the other shape's border
        assert_eq!(e.connect_mode_node(), other);
        e.cancel();
        assert!(e.selection.is_empty());
        e.pointer_move(260.0, 190.0, false, false);
        assert!(e.hovered_anchor.is_none(), "connect mode: still no anchors on hover");
        assert_eq!(e.hovered, id);
        click(&mut e, 180.0, 190.0); // select the first shape again
        assert_eq!(e.connect_mode_node(), id);
        e.pointer_move(260.0, 190.0, false, false);
        assert_eq!(e.hovered_anchor, Some((id, 3)), "selected in connect mode: anchors armed");

        // A double-click in the centre edits the label.
        e.double_click(180.0, 190.0);
        assert!(e.text_edit.as_ref().is_some_and(|t| t.id == id));
    }

    #[test]
    fn rotate_handle_turns_the_shape_and_resize_follows_it() {
        let mut e = engine();
        e.set_tool(2);
        drag(&mut e, (100.0, 100.0), (260.0, 180.0));
        let id = *e.selection.iter().next().unwrap();
        let near = |a: (f32, f32), b: (f32, f32)| (a.0 - b.0).abs() < 0.5 && (a.1 - b.1).abs() < 0.5;

        // The knob sits above the top edge; Shift-dragging it to the right
        // of the centre snaps to a quarter turn.
        let knob = super::rotate_handle_position(&e.scene.nodes[&id], 1.0);
        e.pointer_move(knob.0, knob.1, false, false);
        assert_eq!(e.cursor(), super::CURSOR_ROTATE);
        e.pointer_down(knob.0, knob.1, 0, true, false);
        e.pointer_move(230.0, 120.0, true, false);
        e.pointer_move(250.0, 142.0, true, false);
        e.pointer_up(250.0, 142.0);
        let n = e.scene.nodes[&id].clone();
        assert!((n.angle - std::f32::consts::FRAC_PI_2).abs() < 1e-4, "{}", n.angle);
        assert_eq!((n.x, n.y, n.w, n.h), (100.0, 100.0, 160.0, 80.0), "the box itself is unchanged");

        // Hit-testing, bounds and anchors follow the rotation.
        assert!(n.contains((180.0, 215.0), 0.0) && !n.contains((250.0, 140.0), 0.0));
        let b = n.bbox();
        assert!(near((b.0, b.1), (140.0, 60.0)) && near((b.2, b.3), (220.0, 220.0)), "{b:?}");
        assert!(near(n.anchor_world(3), (180.0, 220.0)), "right-centre now points down");

        // Dragging the (rotated) bottom-right handle keeps the top-left
        // corner where it is on screen.
        let tl = n.world_point(0.0, 0.0);
        let corner = n.to_world((260.0 + super::HANDLE_OUTSET, 180.0 + super::HANDLE_OUTSET));
        drag(&mut e, corner, (corner.0, corner.1 + 40.0));
        // (The edge snaps to the pointer, `HANDLE_OUTSET` past the old corner.)
        let m = &e.scene.nodes[&id];
        let o = super::HANDLE_OUTSET;
        assert!((m.w - (200.0 + o)).abs() < 0.5 && (m.h - (80.0 + o)).abs() < 0.5, "{} x {}", m.w, m.h);
        assert!(near(m.world_point(0.0, 0.0), tl), "{:?} vs {tl:?}", m.world_point(0.0, 0.0));

        // Undo restores the angle; the angle round-trips through colbin.
        e.undo();
        e.undo();
        assert_eq!(e.scene.nodes[&id].angle, 0.0);
        e.redo();
        let b64 = e.export_colbin_base64();
        let mut v = Engine::new_viewer(false, false, false);
        v.import_colbin_base64(&b64).unwrap();
        assert_eq!(v.scene.nodes[&id], e.scene.nodes[&id]);
    }

    #[test]
    fn text_always_shows_resize_handles() {
        let mut e = engine();
        let mut n = e.new_node(crate::NodeKind::Text, 100.0, 100.0, 200.0, 40.0);
        n.label = "Hola".into();
        n.font_size = 20.0;
        let id = n.id;
        e.insert_node(n);
        // Connect mode left on by another shape must not hide text handles.
        e.set_connect_mode(true);
        click(&mut e, 200.0, 120.0);
        assert_eq!(e.resize_mode_node(), id);
        assert_eq!(e.connect_mode_node(), 0);

        // Clicks on the border or on a handle never toggle text into connect mode.
        click(&mut e, 104.0, 120.0);
        assert_eq!(e.resize_mode_node(), id);
        e.set_connect_mode(false);
        click(&mut e, 308.0, 148.0);
        assert_eq!(e.resize_mode_node(), id);
        assert!(!e.connect_mode);

        // Dragging the bottom-right handle scales the box and the font
        // uniformly (by the larger axis: 68 / 40 = 1.7).
        drag(&mut e, (308.0, 148.0), (408.0, 168.0));
        let n = &e.scene.nodes[&id];
        assert!((n.w - 340.0).abs() < 0.5 && (n.font_size - 34.0).abs() < 0.5, "{} {}", n.w, n.font_size);
    }

    #[test]
    fn text_box_width_and_min_height_persist() {
        let mut e = engine();
        e.set_tool(8); // Text
        click(&mut e, 100.0, 100.0);
        assert!(e.text_edit_active());
        let g = e.text_edit_geometry();
        assert_eq!(g[8..10], [0.0, 0.0], "new text: auto width, no min height");
        assert!(g[10].is_nan() && g[11].is_nan(), "new text: no click point");
        e.commit_text("Hola mundo", 200.0, 60.0, true, 60.0);
        let id = *e.selection.iter().next().unwrap();
        let n = &e.scene.nodes[&id];
        assert!(n.wrap && n.min_h == 60.0 && n.w == 200.0);

        // Re-editing reports the box back to the overlay.
        let (cx, cy) = e.scene.nodes[&id].center();
        e.double_click(cx, cy);
        assert!(e.text_edit_active());
        // The click point comes back too (screen == world at zoom 1, no pan),
        // so the caret can go where the user clicked.
        assert_eq!(e.text_edit_geometry()[8..12], [1.0, 60.0, cx, cy]);
        e.commit_text("Hola", 200.0, 60.0, true, 60.0);

        // Corner scaling scales the minimum height with the font.
        let n = e.scene.nodes[&id].clone();
        let corner = (n.x + n.w + super::HANDLE_OUTSET, n.y + n.h + super::HANDLE_OUTSET);
        drag(&mut e, corner, (corner.0 + 100.0, corner.1 + 30.0));
        let n = &e.scene.nodes[&id];
        assert!(n.h > 60.0 && (n.min_h - n.h).abs() < 0.01, "{} {}", n.min_h, n.h);

        // Round-trips through colbin.
        let b64 = e.export_colbin_base64();
        let mut v = Engine::new_viewer(true, true, true);
        v.import_colbin_base64(&b64).unwrap();
        assert_eq!(v.scene.nodes[&id], e.scene.nodes[&id]);
    }

    #[test]
    fn text_background_and_rounded_edges() {
        let mut e = engine();
        let mut n = e.new_node(crate::NodeKind::Text, 100.0, 100.0, 200.0, 40.0);
        n.label = "Hola".into();
        n.font_size = 20.0;
        let id = n.id;
        e.insert_node(n);
        assert!(e.scene.nodes[&id].text_background().is_none(), "new text is transparent");
        click(&mut e, 200.0, 120.0);

        e.set_fill_color(0xffec99ff);
        e.set_rounded(true);
        let (x, y, w, h, r) = e.scene.nodes[&id].text_background().unwrap();
        assert_eq!((x, y, w, h), (94.0, 94.0, 212.0, 52.0), "padded by 0.3 × font size");
        assert!(r > 0.0);
        let g = e.text_edit_geometry();
        assert!(g.is_empty());
        e.double_click(200.0, 120.0);
        assert_eq!(e.text_edit_geometry()[12..15], [(0xffec99ff_u32 >> 8) as f32, 1.0, 1.0]);
        e.cancel_text_edit();

        // The padding is part of the shape: clicking it selects the text.
        e.clear_selection();
        click(&mut e, 97.0, 97.0);
        assert!(e.selection.contains(&id));
    }

    #[test]
    fn text_color_alignment_and_border() {
        use crate::state::{TEXT_ALIGN_CENTER, TEXT_ALIGN_LEFT, TEXT_ALIGN_RIGHT};
        let mut e = engine();
        let text = e.new_node(crate::NodeKind::Text, 100.0, 100.0, 200.0, 40.0);
        let rect = e.new_node(crate::NodeKind::Rect, 400.0, 100.0, 200.0, 100.0);
        let (t, r) = (text.id, rect.id);
        e.insert_node(text);
        e.insert_node(rect);
        // New text: no border, dark text, left; shapes centre their labels.
        let n = &e.scene.nodes[&t];
        assert!(!n.text_border() && n.text_background().is_none());
        assert_eq!((n.text_rgba(), n.text_halign()), (0x1e1e1eff, TEXT_ALIGN_LEFT));
        assert_eq!(e.scene.nodes[&r].text_halign(), TEXT_ALIGN_CENTER);

        // A stroke on a text node is a border around its box.
        click(&mut e, 200.0, 120.0);
        e.set_stroke_color(0x1971c2ff);
        e.set_text_color(0xe03131ff);
        e.set_text_align(TEXT_ALIGN_RIGHT);
        let n = &e.scene.nodes[&t];
        assert!(n.text_border() && n.text_background().is_some());
        assert_eq!((n.text_rgba(), n.text_halign()), (0xe03131ff, TEXT_ALIGN_RIGHT));
        e.double_click(200.0, 120.0);
        let g = e.text_edit_geometry();
        assert_eq!((g[6], g[15], g[16]), ((0xe03131_u32) as f32, 2.0, (0x1971c2_u32) as f32));
        e.cancel_text_edit();

        // A transparent stroke keeps a legacy shape's label colour.
        let legacy = e.scene.nodes[&r].clone();
        e.scene.nodes.insert(r, crate::state::Node { text_color: 0, stroke_color: 0x2f9e44ff, ..legacy });
        e.clear_selection();
        click(&mut e, 500.0, 150.0);
        e.set_stroke_color(0);
        let n = &e.scene.nodes[&r];
        assert_eq!((n.stroke_color, n.text_rgba()), (0, 0x2f9e44ff));

        // Legacy text (stroke = text colour) does not grow a border when its
        // text colour is set.
        let legacy = e.scene.nodes[&t].clone();
        e.scene.nodes.insert(t, crate::state::Node { text_color: 0, stroke_color: 0xe03131ff, ..legacy });
        assert!(!e.scene.nodes[&t].text_border());
        e.clear_selection();
        click(&mut e, 200.0, 120.0);
        e.set_text_color(0x1e1e1eff);
        let n = &e.scene.nodes[&t];
        assert!(!n.text_border());
        assert_eq!(n.text_rgba(), 0x1e1e1eff);
    }

    #[test]
    fn dark_fill_switches_text_to_white() {
        let mut e = engine();
        let rect = e.new_node(crate::NodeKind::Rect, 400.0, 100.0, 200.0, 100.0);
        let r = rect.id;
        e.insert_node(rect);
        click(&mut e, 500.0, 150.0);
        let text = |e: &crate::Engine| e.scene.nodes[&r].text_rgba();

        // Light fill: dark text stays.
        e.set_fill_color(0xffc9c9ff);
        assert_eq!(text(&e), 0x1e1e1eff);
        // Dark shades (pink 4 and 5) take white text; yellow 4 stays dark.
        e.set_fill_color(0xe64980ff);
        assert_eq!(text(&e), 0xffffffff);
        e.set_fill_color(0xc2255cff);
        assert_eq!(text(&e), 0xffffffff);
        e.set_fill_color(0xfab005ff);
        assert_eq!(text(&e), 0x1e1e1eff);
        // A custom light text on a dark fill is kept; back to transparent fill
        // (white canvas) it turns dark again.
        e.set_fill_color(0x6741d9ff);
        e.set_text_color(0xffec99ff);
        e.set_fill_color(0x1971c2ff);
        assert_eq!(text(&e), 0xffec99ff);
        e.set_fill_color(0);
        assert_eq!(text(&e), 0x1e1e1eff);
        // Undo restores fill and text together (consecutive fills coalesce).
        e.undo();
        assert_eq!((e.scene.nodes[&r].fill_color, text(&e)), (0x6741d9ff, 0xffec99ff));
    }

    #[test]
    fn pasted_image_keeps_aspect_and_roundtrips() {
        let mut e = engine();
        let bytes = [0xff_u8, 0xd8, 0xff, 1, 2, 3];
        e.set_tool(2);
        let id = e.add_image(&bytes, "image/jpeg", 200.0, 100.0, 500.0, 400.0);
        assert_eq!(e.tool(), 0, "pasting returns to the select tool");
        assert_eq!(e.selection.iter().copied().collect::<Vec<_>>(), vec![id]);
        let n = e.scene.nodes[&id].clone();
        assert_eq!((n.x, n.y, n.w, n.h), (400.0, 350.0, 200.0, 100.0), "centred on the paste point");
        assert!(n.kind().connectable() && !n.rounded);

        // Same bytes again: a second node, one stored file.
        let id2 = e.add_image(&bytes, "image/jpeg", 50.0, 50.0, 100.0, 100.0);
        assert_eq!(e.scene.files.len(), 1);
        assert_eq!(e.scene.nodes[&id2].image, n.image);
        e.undo();
        assert!(!e.scene.nodes.contains_key(&id2));

        // Dragging the bottom-right handle keeps the 2:1 ratio...
        click(&mut e, 500.0, 400.0);
        let corner = (600.0 + super::HANDLE_OUTSET, 450.0 + super::HANDLE_OUTSET);
        drag(&mut e, corner, (corner.0 + 200.0, corner.1 + 10.0));
        let m = &e.scene.nodes[&id];
        assert!((m.w / m.h - 2.0).abs() < 1e-3, "{} x {}", m.w, m.h);
        // ...and Shift frees it.
        let corner = (m.x + m.w + super::HANDLE_OUTSET, m.y + m.h + super::HANDLE_OUTSET);
        e.pointer_down(corner.0, corner.1, 0, true, false);
        e.pointer_move(corner.0, corner.1 + 100.0, true, false);
        e.pointer_up(corner.0, corner.1 + 100.0);
        let m = &e.scene.nodes[&id];
        assert!((m.w / m.h - 2.0).abs() > 0.1, "{} x {}", m.w, m.h);

        // Double-click on a picture never opens a label edit for it.
        e.double_click(500.0, 420.0);
        assert!(e.text_edit.as_ref().is_none_or(|t| t.id != id));
        e.cancel_text_edit();

        let b64 = e.export_colbin_base64();
        let mut v = Engine::new_viewer(false, false, false);
        v.import_colbin_base64(&b64).unwrap();
        assert_eq!(v.image_ids(), vec![n.image.clone()]);
        assert_eq!(v.image_data(&n.image), bytes);
        assert_eq!(v.image_mime(&n.image), "image/jpeg");
        v.set_viewport(1000.0, 800.0);
        v.build_static();
        assert!(v.static_strings().contains(&n.image));
    }

    /// A rough closed rectangle stroke from (100, 100) to (300, 200).
    fn rect_stroke() -> Vec<(f32, f32)> {
        (0..=40)
            .map(|i| {
                let t = i as f32 / 10.0;
                match i / 10 {
                    0 => (100.0 + 200.0 * t, 100.0),
                    1 => (300.0, 100.0 + 100.0 * (t - 1.0)),
                    2 => (300.0 - 200.0 * (t - 2.0), 200.0),
                    _ => (100.0, 200.0 - 100.0 * (t - 3.0)),
                }
            })
            .collect()
    }

    fn stroke(e: &mut Engine, pts: &[(f32, f32)]) {
        e.pointer_down(pts[0].0, pts[0].1, 0, false, false);
        for p in &pts[1..] {
            e.pointer_move(p.0, p.1, false, false);
        }
        let last = pts[pts.len() - 1];
        e.pointer_up(last.0, last.1);
    }

    #[test]
    fn freehand_keeps_the_stroke_and_shape_tool_snaps_it() {
        use crate::NodeKind;
        let mut e = engine();
        e.set_tool(super::Tool::Freehand as u8);
        stroke(&mut e, &rect_stroke());
        assert_eq!(e.scene.nodes.len(), 1);
        assert_eq!(e.scene.nodes.values().next().unwrap().kind(), NodeKind::Freedraw);

        let mut e = engine();
        e.set_tool(super::Tool::Shape as u8);
        stroke(&mut e, &rect_stroke());
        assert_eq!(e.scene.nodes.len(), 1);
        assert_eq!(e.scene.nodes.values().next().unwrap().kind(), NodeKind::Rect);
        assert_eq!(e.tool(), super::Tool::Shape as u8, "stays on the tool for the next stroke");
    }

    #[test]
    fn ctrl_turns_the_pen_into_a_straight_segment_then_resumes_freehand() {
        use super::Interaction;
        use crate::state::dist;
        let mut e = engine();
        e.set_tool(super::Tool::Freehand as u8);
        e.pointer_down(100.0, 100.0, 0, false, false);
        e.pointer_move(110.0, 105.0, false, false);
        e.pointer_move(120.0, 100.0, false, false);
        // Ctrl held: the wiggle after (120, 100) collapses to one segment.
        for (x, y) in [(150.0, 140.0), (180.0, 90.0), (220.0, 160.0)] {
            e.pointer_move(x, y, false, true);
        }
        let Interaction::Drawing { points, .. } = &e.state else { panic!("not drawing") };
        assert_eq!(points.len(), 4);
        let a = e.camera.screen_to_world(120.0, 100.0);
        let b = e.camera.screen_to_world(220.0, 160.0);
        assert!(dist(points[2], a) < 1e-3 && dist(points[3], b) < 1e-3);
        // Released: freehand continues from the segment's end.
        e.pointer_move(230.0, 170.0, false, false);
        e.pointer_move(240.0, 165.0, false, false);
        let Interaction::Drawing { points, .. } = &e.state else { panic!("not drawing") };
        assert_eq!(points.len(), 6);
        assert!(dist(points[3], b) < 1e-3, "the straight segment is kept");
        e.pointer_up(240.0, 165.0);
        assert_eq!(e.scene.nodes.len(), 1);
    }

    #[test]
    fn table_tool_picker_cells_and_dividers() {
        use crate::NodeKind;
        let mut e = engine();
        // From the picker: 2 rows × 3 columns centred on (500, 400).
        let id = e.add_table(2, 3, 500.0, 400.0);
        assert_eq!(e.tool(), 0);
        let n = e.scene.nodes[&id].clone();
        assert_eq!(n.kind(), NodeKind::Table);
        assert_eq!((n.table_dims(), n.cells.len()), ((2, 3), 6));
        assert_eq!((n.x, n.y, n.w, n.h), (320.0, 360.0, 360.0, 80.0));

        // Double-click the middle cell of the second row and type.
        e.double_click(500.0, 420.0);
        assert_eq!(e.text_edit.as_ref().and_then(|t| t.cell), Some(4));
        let g = e.text_edit_geometry();
        assert_eq!((g[0], g[1], g[2], g[3], g[19]), (440.0, 400.0, 120.0, 40.0, 4.0));
        e.commit_text("Hola", 0.0, 0.0, false, 0.0);
        assert_eq!(e.scene.nodes[&id].cells[4], "Hola");
        // Tab-style navigation to another cell.
        assert!(e.edit_cell(id, 5));
        e.commit_text("Mundo", 0.0, 0.0, false, 0.0);
        assert_eq!(e.scene.nodes[&id].cells[5], "Mundo");

        // Columns and rows keep their content when the table grows/shrinks.
        e.table_add_column();
        let n = e.scene.nodes[&id].clone();
        assert_eq!((n.table_dims(), n.w), ((2, 4), 480.0));
        assert_eq!((n.cells[5].as_str(), n.cells[6].as_str(), n.cells[7].as_str()), ("Hola", "Mundo", ""));
        e.table_add_row();
        e.table_remove_column();
        let n = e.scene.nodes[&id].clone();
        assert_eq!(n.table_dims(), (3, 3));
        assert_eq!(n.cells, ["", "", "", "", "Hola", "Mundo", "", "", ""]);
        assert!((n.w - 360.0).abs() < 0.01 && (n.h - 120.0).abs() < 0.01, "{} x {}", n.w, n.h);
        e.undo();
        assert_eq!(e.scene.nodes[&id].table_dims(), (3, 4));

        // Dragging the first column line widens the first column.
        let n = e.scene.nodes[&id].clone();
        let line = n.table_col_lines()[1];
        e.pointer_move(line, n.y + 10.0, false, false);
        assert_eq!(e.cursor(), 9, "column divider cursor");
        drag(&mut e, (line, n.y + 10.0), (line + 60.0, n.y + 10.0));
        let m = e.scene.nodes[&id].clone();
        assert!((m.table_col_lines()[1] - (line + 60.0)).abs() < 0.01);
        assert_eq!((m.x, m.w), (n.x, n.w), "the table itself does not move");
        assert!((m.col_widths.iter().sum::<f32>() - 1.0).abs() < 1e-4);

        // The Table tool draws one on the canvas with the picked size.
        e.set_table_dims(4, 2);
        e.set_tool(super::Tool::Table as u8);
        click(&mut e, 100.0, 100.0);
        let t = e.scene.nodes.values().find(|n| n.id != id).unwrap();
        assert_eq!((t.table_dims(), t.w, t.h), ((4, 2), 240.0, 160.0));

        // Round-trips through colbin.
        let b64 = e.export_colbin_base64();
        let mut v = Engine::new_viewer(false, false, false);
        v.import_colbin_base64(&b64).unwrap();
        assert_eq!(v.scene.nodes[&id], e.scene.nodes[&id]);
    }

    #[test]
    fn library_shapes_draw_hit_label_and_connect() {
        use crate::{NodeKind, shapes};
        let mut e = engine();
        // Dragging with the Polygon tool draws the picked preset.
        e.set_polygon_shape(shapes::ARROW_RIGHT);
        e.set_tool(super::Tool::Polygon as u8);
        drag(&mut e, (100.0, 100.0), (300.0, 200.0));
        assert_eq!(e.tool(), 0, "returns to select after creating");
        let n = e.scene.nodes.values().next().unwrap().clone();
        assert_eq!((n.kind(), n.shape), (NodeKind::Polygon, shapes::ARROW_RIGHT));
        assert!(n.kind().connectable() && n.kind().fillable());

        // Hit-testing follows the outline, not the box: the notch above the
        // shaft is empty.
        assert!(n.contains(n.local_point(0.3, 0.5), 0.0));
        assert!(!n.contains(n.local_point(0.1, 0.1), 0.0));
        assert!(n.outline_distance(n.local_point(0.3, 0.5)) < 0.0);
        assert!(n.outline_distance(n.local_point(0.1, 0.1)) > 0.0);

        // Anchors sit on the outline: the top-centre one on the shaft.
        let top = n.anchor_world(1);
        assert!((top.1 - n.local_point(0.5, 0.25).1).abs() < 1e-3);

        // The label is laid out on the shaft, not over the arrowhead's wings.
        let (lx, ly, lw, lh) = n.label_rect();
        assert!(lx >= n.x && ly > n.y && lx + lw < n.x + n.w && ly + lh < n.y + n.h);

        // An arrow dragged onto it binds.
        let c = e.camera.world_to_screen(n.center().0, n.center().1);
        e.set_tool(super::Tool::Arrow as u8);
        drag(&mut e, (c.0 - 300.0, c.1), c);
        let edge = e.scene.edges.values().next().unwrap();
        assert_eq!(edge.end_node_id, n.id);

        // A click drops the preset at its default size; colbin keeps it.
        e.set_polygon_shape(shapes::STAR);
        e.set_tool(super::Tool::Polygon as u8);
        click(&mut e, 600.0, 500.0);
        let star = e.scene.nodes.values().find(|m| m.shape == shapes::STAR).unwrap().clone();
        assert_eq!((star.w, star.h), shapes::default_size(shapes::STAR));
        let mut v = Engine::new_viewer(false, false, false);
        v.import_colbin_base64(&e.export_colbin_base64()).unwrap();
        assert_eq!(v.scene.nodes[&star.id], star);
    }

    #[test]
    fn icons_take_the_stroke_colour_and_carry_a_caption() {
        use crate::NodeKind;
        let mut e = engine();
        let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path stroke="currentColor" d="M0 0h24"/></svg>"#;
        let id = e.add_icon(svg, 64.0, 64.0, 500.0, 400.0);
        let n = e.scene.nodes[&id].clone();
        assert_eq!((n.kind(), n.x, n.y), (NodeKind::Icon, 468.0, 368.0));
        assert!(n.kind().connectable());
        assert_eq!(e.scene.files[&n.image].mime, "image/svg+xml");
        e.set_stroke_color(0xe03131ff);
        assert_eq!(e.icon_refs(), vec![format!("{}|{}", n.image, 0xe03131)]);

        // Double-click edits the caption, which hangs below the icon.
        e.double_click(500.0, 400.0);
        let g = e.text_edit_geometry();
        assert_eq!((g[0], g[1], g[2], g[5]), (428.0, 438.0, 144.0, 2.0));
        e.commit_text("Usuario", 0.0, 0.0, false, 0.0);
        // The caption is part of the icon: bounds, hit-testing.
        assert!(e.scene.bounds().unwrap().3 > 438.0);
        e.clear_selection();
        click(&mut e, 500.0, 445.0);
        assert!(e.selection.contains(&id));

        // Resizing keeps the aspect ratio, like pictures.
        let corner = (532.0 + super::HANDLE_OUTSET, 432.0 + super::HANDLE_OUTSET);
        drag(&mut e, corner, (corner.0 + 64.0, corner.1 + 10.0));
        let m = &e.scene.nodes[&id];
        assert!((m.w - m.h).abs() < 1e-3 && m.w > 100.0, "{} x {}", m.w, m.h);

        // The SVG file is saved with the document.
        let b64 = e.export_colbin_base64();
        let mut v = Engine::new_viewer(false, false, false);
        v.import_colbin_base64(&b64).unwrap();
        assert_eq!(v.image_data(&n.image), svg.as_bytes());
        assert_eq!(v.scene.nodes[&id].label, "Usuario");
    }

    #[test]
    fn viewer_click_reports_node() {
        let mut e = engine();
        e.set_tool(3);
        drag(&mut e, (100.0, 100.0), (240.0, 200.0));
        let b = e.export_colbin();
        let mut v = Engine::new_viewer(true, false, false);
        v.set_viewport(1000.0, 800.0);
        v.import_colbin(&b).unwrap();
        v.take_dirty();
        v.pointer_down(170.0, 150.0, 0, false, false);
        v.pointer_up(170.0, 150.0);
        assert_ne!(v.take_dirty() & crate::DIRTY_CLICK, 0);
        assert_ne!(v.clicked_node(), 0);
        v.build_static();
        assert!(v.static_len() > 10);
    }

    #[test]
    fn pinch_zooms_about_the_fingers_and_cancels_the_gesture() {
        let mut e = engine();
        // A finger starts drawing a box, then a second finger lands: nothing is drawn.
        e.set_tool(2);
        e.pointer_down(100.0, 100.0, 0, false, false);
        e.pointer_move(180.0, 160.0, false, false);
        e.cancel_gesture();
        e.pointer_up(180.0, 160.0);
        assert_eq!(e.item_count(), 0);
        assert!(!e.can_undo());

        // Spreading the fingers 2× about (400, 300) keeps that world point under them.
        let before = e.camera.screen_to_world(400.0, 300.0);
        e.pinch(400.0, 300.0, 0.0, 0.0, 2.0);
        assert!((e.zoom() - 2.0).abs() < 1e-4);
        let after = e.camera.screen_to_world(400.0, 300.0);
        assert!((before.0 - after.0).abs() < 1e-3 && (before.1 - after.1).abs() < 1e-3);

        // Moving the midpoint pans by the same amount.
        let x = e.camera_x();
        e.pinch(450.0, 300.0, 50.0, 0.0, 1.0);
        assert!((e.camera_x() - x - 50.0).abs() < 1e-3);

        // A viewer that may neither pan nor zoom ignores pinches.
        let mut v = Engine::new_viewer(true, false, false);
        v.set_viewport(1000.0, 800.0);
        v.pinch(400.0, 300.0, 30.0, 30.0, 2.0);
        assert_eq!(v.zoom(), 1.0);
        assert_eq!(v.camera_x(), 0.0);
    }
}

//! Pointer state machine: Idle, Panning, Marquee, Moving, Resizing, Creating,
//! Connecting (drag-to-connect with magnetic anchor snapping), EndpointDrag,
//! Drawing (freehand / draw-to-shape) and Erasing.

use crate::recognizer::{Recognized, recognize};
use crate::state::{ANCHOR_CENTER, ANCHOR_SLOTS, ANCHORS_8, Edge, NodeKind, Pt, dist};
use crate::{
    DIRTY_CAMERA, DIRTY_CURSOR, DIRTY_INTERACTIVE, DIRTY_STATIC, DIRTY_TEXT_EDIT, DIRTY_TOOL, Engine,
    TextEdit,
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
    Freehand = 7,
    Text = 8,
    Eraser = 9,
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
    Creating { id: u32, start: Pt },
    Connecting { source: Option<AnchorRef>, start: Pt, cur: Pt, target: Option<AnchorRef>, line: bool },
    EndpointDrag { edge: u32, is_start: bool, target: Option<AnchorRef> },
    Drawing { points: Vec<Pt> },
    Erasing,
}

// Screen-pixel tolerances, divided by zoom to get world units.
const HIT_PAD: f32 = 6.0;
const ANCHOR_HIT: f32 = 9.0;
const SNAP_RADIUS: f32 = 20.0;
const HANDLE_HIT: f32 = 7.0;
pub const HANDLE_OUTSET: f32 = 8.0;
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
        Tool::Select => 0,
        Tool::Hand => 2,
        Tool::Text => 10,
        Tool::Eraser => 11,
        _ => 4,
    }
}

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

/// Resize handle centres for a node, pushed `HANDLE_OUTSET` px outside its bbox.
pub fn handle_positions(x: f32, y: f32, w: f32, h: f32, zoom: f32) -> [Pt; 8] {
    let o = HANDLE_OUTSET / zoom;
    let mut out = [(0.0, 0.0); 8];
    for (i, (ax, ay)) in ANCHORS_8.iter().enumerate() {
        let ox = (ax - 0.5).signum() * if *ax == 0.5 { 0.0 } else { o };
        let oy = (ay - 0.5).signum() * if *ay == 0.5 { 0.0 } else { o };
        out[i] = (x + w * ax + ox, y + h * ay + oy);
    }
    out
}

/// Handles a node exposes (text keeps its aspect, so only corners).
pub fn handle_mask(kind: NodeKind) -> [bool; 8] {
    if kind == NodeKind::Text {
        [true, false, true, false, true, false, true, false]
    } else {
        [true; 8]
    }
}

fn resize_handle_at(e: &Engine, p: Pt) -> Option<(u32, usize)> {
    let id = e.resize_mode_node();
    let n = e.scene.nodes.get(&id)?;
    let hs = handle_positions(n.x, n.y, n.w, n.h, e.camera.zoom);
    let mask = handle_mask(n.kind());
    let r = HANDLE_HIT / e.camera.zoom;
    (0..8).filter(|i| mask[*i]).find(|i| dist(p, hs[*i]) <= r).map(|i| (id, i))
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

fn resize_cursor(handle: usize) -> u8 {
    match handle {
        0 | 4 => 6,
        2 | 6 => 7,
        1 | 5 => 8,
        _ => 9,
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
            if let Some((_, h)) = resize_handle_at(e, p) {
                cursor = resize_cursor(h);
            } else if let Some((edge, _)) = endpoint_handle_at(e, p) {
                cursor = 4;
                grabbed_edge = Some(edge);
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
    e.text_edit = Some(TextEdit { id, is_edge, world, text, click });
    e.dirty |= DIRTY_TEXT_EDIT | DIRTY_STATIC;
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
        && has_label(n.kind()) {
            let c = n.center();
            select_only(e, id);
            request_text_edit(e, id, false, c, Some(p));
            return true;
        }
    false
}

// ----- event handlers -----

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
        Tool::Freehand => {
            e.state = Interaction::Drawing { points: vec![p] };
            e.mark_overlay();
        }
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

pub fn pointer_move(e: &mut Engine, sx: f32, sy: f32, shift: bool) {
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
        Interaction::Drawing { points } => {
            if points.last().is_none_or(|l| dist(*l, p) > 1.5 / z) {
                points.push(p);
                e.mark_overlay();
            }
        }
        Interaction::Erasing => erase_at(e, p),
    }
    e.state = state;
}

fn resize_node(e: &mut Engine, id: u32, handle: usize, orig: (f32, f32, f32, f32), orig_text: (f32, f32), p: Pt, shift: bool) {
    let (ox, oy, ow, oh) = orig;
    let (ax, ay) = ANCHORS_8[handle];
    let (mut l, mut t, mut r, mut b) = (ox, oy, ox + ow, oy + oh);
    if ax == 0.0 { l = p.0 } else if ax == 1.0 { r = p.0 }
    if ay == 0.0 { t = p.1 } else if ay == 1.0 { b = p.1 }
    let kind = e.scene.nodes.get(&id).map(|n| n.kind());
    let is_text = kind == Some(NodeKind::Text);
    // Pictures keep their aspect ratio unless Shift frees it; other shapes
    // are free unless Shift locks it.
    let keep_aspect = is_text || (shift != (kind == Some(NodeKind::Image)));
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
        Interaction::Moving { .. } | Interaction::Resizing { .. } | Interaction::EndpointDrag { .. } => {
            e.tx_commit(None);
            e.hovered_anchor = None;
            e.mark_scene();
        }
        Interaction::Creating { id, start } => {
            let tiny = e.scene.nodes.get(&id).is_some_and(|n| n.w * e.camera.zoom < 4.0 && n.h * e.camera.zoom < 4.0);
            if tiny {
                // A click without a drag drops a default-sized shape centred there.
                let kind = e.scene.nodes[&id].kind();
                let (w, h) = match kind {
                    NodeKind::Diamond => (140.0, 100.0),
                    NodeKind::Ellipse => (140.0, 80.0),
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
        Interaction::Drawing { points } => finish_drawing(e, points),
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

fn finish_drawing(e: &mut Engine, points: Vec<Pt>) {
    e.mark_overlay();
    if points.len() < 2 {
        return;
    }
    e.tx_begin();
    if e.auto_shape {
        let shape = |kind| match kind {
            Recognized::Rect { x, y, w, h } => Some((NodeKind::Rect, x, y, w, h)),
            Recognized::Diamond { x, y, w, h } => Some((NodeKind::Diamond, x, y, w, h)),
            Recognized::Ellipse { x, y, w, h } => Some((NodeKind::Ellipse, x, y, w, h)),
            _ => None,
        };
        let rec = recognize(&points);
        if let Some((kind, x, y, w, h)) = shape(rec) {
            let n = e.new_node(kind, x, y, w, h);
            let id = n.id;
            e.insert_node(n);
            select_only(e, id);
        } else if let Recognized::Arrow { start, end } = rec {
            let source = snap_target(e, start, 0);
            let target = snap_target(e, end, source.map(|s| s.0).unwrap_or(0));
            let start = source.map(|(id, i)| e.scene.nodes[&id].anchor_world(i)).unwrap_or(start);
            let mut edge = preview_edge(e, source, start, end, target, false);
            let template = e.new_edge(false);
            edge.id = template.id;
            edge.z_index = template.z_index;
            let id = edge.id;
            e.insert_edge(edge);
            select_only(e, id);
        }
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
            e.pointer_move(from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t, false);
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
        e.pointer_move(260.0, 140.0, false);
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
        e.pointer_move(260.0, 140.0, false);
        assert!(e.hovered_anchor.is_none());

        // Click just inside the right edge -> connect mode, shape untouched.
        click(&mut e, 254.0, 120.0);
        assert_eq!(e.connect_mode_node(), id);
        assert_eq!(e.resize_mode_node(), 0);
        assert_eq!(rect(&e), before);
        e.pointer_move(260.0, 140.0, false);
        assert_eq!(e.hovered_anchor, Some((id, 3)));

        // Clicking an anchor (no drag) goes back to resize mode.
        click(&mut e, 260.0, 140.0);
        assert_eq!(e.resize_mode_node(), id);
        assert!(e.scene.edges.is_empty());

        // Clicking a resize handle (no drag) toggles too.
        click(&mut e, 268.0, 140.0);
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
        e.pointer_move(260.0, 190.0, false);
        assert!(e.hovered_anchor.is_none(), "resize mode: no anchors on hover");
        assert_eq!(e.hovered, id);
        click(&mut e, 580.0, 103.0); // toggle on the other shape's border
        assert_eq!(e.connect_mode_node(), other);
        e.cancel();
        assert!(e.selection.is_empty());
        e.pointer_move(260.0, 190.0, false);
        assert!(e.hovered_anchor.is_none(), "connect mode: still no anchors on hover");
        assert_eq!(e.hovered, id);
        click(&mut e, 180.0, 190.0); // select the first shape again
        assert_eq!(e.connect_mode_node(), id);
        e.pointer_move(260.0, 190.0, false);
        assert_eq!(e.hovered_anchor, Some((id, 3)), "selected in connect mode: anchors armed");

        // A double-click in the centre edits the label.
        e.double_click(180.0, 190.0);
        assert!(e.text_edit.as_ref().is_some_and(|t| t.id == id));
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
        e.pointer_move(corner.0, corner.1 + 100.0, true);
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

    #[test]
    fn draw_to_shape_creates_rect() {
        let mut e = engine();
        e.set_tool(7);
        let pts: Vec<(f32, f32)> = (0..=40)
            .map(|i| {
                let t = i as f32 / 10.0;
                match i / 10 {
                    0 => (100.0 + 200.0 * t, 100.0),
                    1 => (300.0, 100.0 + 100.0 * (t - 1.0)),
                    2 => (300.0 - 200.0 * (t - 2.0), 200.0),
                    _ => (100.0, 200.0 - 100.0 * (t - 3.0)),
                }
            })
            .collect();
        e.pointer_down(pts[0].0, pts[0].1, 0, false, false);
        for p in &pts[1..] {
            e.pointer_move(p.0, p.1, false);
        }
        e.pointer_up(100.0, 100.0);
        assert_eq!(e.scene.nodes.len(), 1);
        assert_eq!(e.scene.nodes.values().next().unwrap().kind, 0);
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
}

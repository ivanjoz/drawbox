//! DrawBox engine: the single source of truth for the scene, camera, spatial
//! index, selection, hover, history and persistence.
//!
//! JS forwards pointer/keyboard input here and reads back two zero-copy render
//! lists (`static_*` and `interactive_*`). Rust never touches the canvas.

pub mod camera;
pub mod codec;
mod draw;
pub mod history;
mod interaction;
pub mod recognizer;
pub mod render_list;
pub mod shapes;
pub mod spatial;
pub mod state;

use camera::Camera;
use codec::DrawBoxDocument;
use history::History;
use interaction::{Interaction, Tool};
use render_list::RenderList;
use spatial::SpatialIndex;
use state::{Edge, Node, NodeKind, Pt, Scene};
use std::collections::BTreeSet;
use wasm_bindgen::prelude::*;

/// Bits returned by `take_dirty()`.
pub const DIRTY_STATIC: u32 = 1;
pub const DIRTY_INTERACTIVE: u32 = 2;
pub const DIRTY_SELECTION: u32 = 4;
pub const DIRTY_TEXT_EDIT: u32 = 8;
pub const DIRTY_HISTORY: u32 = 16;
pub const DIRTY_TOOL: u32 = 32;
pub const DIRTY_CAMERA: u32 = 64;
pub const DIRTY_CLICK: u32 = 128;
pub const DIRTY_CURSOR: u32 = 256;

/// `selection_info_json().kinds` bits past the per-`NodeKind` ones (which
/// take bits 0..16, leaving room for new kinds).
pub const SEL_EDGE: u32 = 1 << 16;
pub const SEL_EDGE_LABEL: u32 = 1 << 17;

pub const ACCENT: u32 = 0x6965dbff;

/// Default cell size of a new table (world units).
pub const TABLE_CELL_W: f32 = 120.0;
pub const TABLE_CELL_H: f32 = 40.0;
/// Largest table the picker and the engine create.
pub const TABLE_MAX_DIM: usize = 50;

/// Style applied to newly created items (and mirrored by the inspector).
#[derive(Clone, Copy, Debug)]
pub struct StyleDefaults {
    pub stroke_color: u32,
    pub fill_color: u32,
    pub stroke_width: f32,
    pub stroke_style: u8,
    pub sloppiness: u8,
    pub rounded: bool,
    pub opacity: f32,
    pub routing: u8,
    pub font_size: f32,
    pub text_color: u32,
    /// `state::TEXT_ALIGN_*` (0 = each kind's default).
    pub text_align: u8,
}

impl Default for StyleDefaults {
    fn default() -> Self {
        StyleDefaults {
            stroke_color: 0x1e1e1eff,
            fill_color: 0x00000000,
            stroke_width: 2.0,
            stroke_style: state::STROKE_SOLID,
            sloppiness: 0,
            rounded: true,
            opacity: 1.0,
            routing: 0,
            font_size: 20.0,
            text_color: 0x1e1e1eff,
            text_align: state::TEXT_ALIGN_DEFAULT,
        }
    }
}

/// An inline text edit the UI should open a `<textarea>` for.
#[derive(Clone, Debug)]
pub struct TextEdit {
    /// Target item, or 0 for a new free-standing text node at `world`.
    pub id: u32,
    pub is_edge: bool,
    pub world: Pt,
    pub text: String,
    /// World point of the click that opened an existing label, so the UI can
    /// put the caret there instead of selecting all the text.
    pub click: Option<Pt>,
    /// Table cell being edited (row-major index), `None` for labels and text.
    pub cell: Option<usize>,
}

#[wasm_bindgen]
pub struct Engine {
    pub(crate) scene: Scene,
    pub(crate) camera: Camera,
    spatial: SpatialIndex,
    spatial_dirty: bool,
    pub(crate) history: History,
    pub(crate) viewer: bool,
    pub(crate) viewer_interactive: bool,
    pub(crate) viewer_pannable: bool,
    pub(crate) viewer_zoomable: bool,
    pub(crate) tool: Tool,
    /// `(rows, cols)` of tables drawn with the Table tool.
    pub(crate) table_dims: (usize, usize),
    /// Preset (`shapes::*`) the Polygon tool draws on the canvas.
    pub(crate) polygon_shape: u8,
    pub(crate) selection: BTreeSet<u32>,
    pub(crate) hovered: u32,
    pub(crate) hovered_anchor: Option<(u32, usize)>,
    /// Global Select-tool mode: `true` = shapes show connector anchors (hover
    /// and selection), `false` = selected shapes show resize handles and
    /// anchors stay hidden. Toggled by clicking the selected shape's outline.
    pub(crate) connect_mode: bool,
    pub(crate) state: Interaction,
    pub(crate) dirty: u32,
    pub(crate) defaults: StyleDefaults,
    static_list: RenderList,
    interactive_list: RenderList,
    pub(crate) grid: u8,
    pub(crate) text_edit: Option<TextEdit>,
    clicked: u32,
    pub(crate) cursor: u8,
    pub(crate) eraser_marks: BTreeSet<u32>,
}

impl Engine {
    fn create(viewer: bool) -> Engine {
        Engine {
            scene: Scene { next_id: 1, ..Default::default() },
            camera: Camera::default(),
            spatial: SpatialIndex::default(),
            spatial_dirty: true,
            history: History::new(!viewer),
            viewer,
            viewer_interactive: false,
            viewer_pannable: false,
            viewer_zoomable: false,
            tool: Tool::Select,
            table_dims: (3, 3),
            polygon_shape: shapes::TRIANGLE,
            selection: BTreeSet::new(),
            hovered: 0,
            hovered_anchor: None,
            connect_mode: false,
            state: Interaction::Idle,
            dirty: DIRTY_STATIC | DIRTY_INTERACTIVE,
            defaults: StyleDefaults::default(),
            static_list: RenderList::default(),
            interactive_list: RenderList::default(),
            grid: if viewer { 0 } else { 2 },
            text_edit: None,
            clicked: 0,
            cursor: 0,
            eraser_marks: BTreeSet::new(),
        }
    }

    // ----- mutation helpers (all scene writes go through these so history sees them) -----

    pub(crate) fn mark_scene(&mut self) {
        self.spatial_dirty = true;
        self.dirty |= DIRTY_STATIC | DIRTY_INTERACTIVE;
    }

    pub(crate) fn mark_overlay(&mut self) {
        self.dirty |= DIRTY_INTERACTIVE;
    }

    pub(crate) fn mark_selection(&mut self) {
        self.dirty |= DIRTY_SELECTION | DIRTY_INTERACTIVE;
    }

    pub(crate) fn node_mut(&mut self, id: u32) -> Option<&mut Node> {
        if !self.scene.nodes.contains_key(&id) {
            return None;
        }
        self.history.touch_node(&self.scene, id);
        self.mark_scene();
        self.scene.nodes.get_mut(&id)
    }

    pub(crate) fn edge_mut(&mut self, id: u32) -> Option<&mut Edge> {
        if !self.scene.edges.contains_key(&id) {
            return None;
        }
        self.history.touch_edge(&self.scene, id);
        self.mark_scene();
        self.scene.edges.get_mut(&id)
    }

    pub(crate) fn insert_node(&mut self, node: Node) {
        self.history.touch_node(&self.scene, node.id);
        self.scene.nodes.insert(node.id, node);
        self.mark_scene();
    }

    pub(crate) fn insert_edge(&mut self, edge: Edge) {
        self.history.touch_edge(&self.scene, edge.id);
        self.scene.edges.insert(edge.id, edge);
        self.mark_scene();
    }

    /// Removes an item. Edges bound to a removed node keep their current
    /// position but become unbound at that end.
    pub(crate) fn remove_item(&mut self, id: u32) {
        if self.scene.nodes.contains_key(&id) {
            let bound: Vec<(u32, Pt, Pt)> = self
                .scene
                .edges
                .values()
                .filter(|e| e.start_node_id == id || e.end_node_id == id)
                .map(|e| {
                    let (s, t) = self.scene.edge_endpoints(e);
                    (e.id, s, t)
                })
                .collect();
            for (eid, s, t) in bound {
                if let Some(e) = self.edge_mut(eid) {
                    if e.start_node_id == id {
                        (e.start_node_id, e.start_x, e.start_y) = (0, s.0, s.1);
                    }
                    if e.end_node_id == id {
                        (e.end_node_id, e.end_x, e.end_y) = (0, t.0, t.1);
                    }
                }
            }
            self.history.touch_node(&self.scene, id);
            self.scene.nodes.remove(&id);
        } else if self.scene.edges.contains_key(&id) {
            self.history.touch_edge(&self.scene, id);
            self.scene.edges.remove(&id);
        }
        self.selection.remove(&id);
        self.mark_scene();
    }

    pub(crate) fn tx_begin(&mut self) {
        self.history.begin();
    }

    pub(crate) fn tx_commit(&mut self, coalesce: Option<&'static str>) {
        self.scene.sync_edges();
        if self.history.commit(&self.scene, coalesce) {
            self.dirty |= DIRTY_HISTORY | DIRTY_SELECTION;
        }
    }

    pub(crate) fn tx_rollback(&mut self) {
        self.history.rollback(&mut self.scene);
        self.scene.sync_edges();
        self.selection.retain(|id| self.scene.exists(*id));
        self.mark_scene();
        self.mark_selection();
    }

    pub(crate) fn index(&mut self) -> &SpatialIndex {
        if self.spatial_dirty {
            self.spatial.rebuild(&self.scene);
            self.spatial_dirty = false;
        }
        &self.spatial
    }

    pub(crate) fn new_node(&mut self, kind: NodeKind, x: f32, y: f32, w: f32, h: f32) -> Node {
        let d = self.defaults;
        // Icon captions and table cells read better a step smaller.
        let small_text = matches!(kind, NodeKind::Icon | NodeKind::Table);
        Node {
            id: self.scene.alloc_id(),
            kind: kind as u8,
            x,
            y,
            w,
            h,
            // A text node's stroke is an optional border around its box: off by default.
            stroke_color: if kind == NodeKind::Text { 0 } else { d.stroke_color },
            fill_color: if kind.fillable() && kind != NodeKind::Text { d.fill_color } else { 0 },
            stroke_width: d.stroke_width,
            stroke_style: d.stroke_style,
            sloppiness: d.sloppiness,
            rounded: d.rounded,
            opacity: d.opacity,
            z_index: self.scene.max_z() + 1,
            label: String::new(),
            font_size: if small_text { (d.font_size * 0.8).max(10.0) } else { d.font_size },
            points: Vec::new(),
            wrap: false,
            min_h: 0.0,
            image: String::new(),
            text_color: d.text_color,
            text_align: d.text_align,
            cells: Vec::new(),
            col_widths: Vec::new(),
            row_heights: Vec::new(),
            angle: 0.0,
            shape: 0,
        }
    }

    /// A library shape (`shapes::*`) of its default size at `(x, y)`.
    pub(crate) fn new_polygon(&mut self, shape: u8, x: f32, y: f32) -> Node {
        let shape = shape.min(shapes::COUNT - 1);
        let (w, h) = shapes::default_size(shape);
        let mut n = self.new_node(NodeKind::Polygon, x, y, w, h);
        n.shape = shape;
        n
    }

    /// A `rows × cols` table with even columns and rows and empty cells.
    pub(crate) fn new_table(&mut self, rows: usize, cols: usize, x: f32, y: f32, w: f32, h: f32) -> Node {
        let (rows, cols) = (rows.clamp(1, TABLE_MAX_DIM), cols.clamp(1, TABLE_MAX_DIM));
        let mut n = self.new_node(NodeKind::Table, x, y, w, h);
        n.cells = vec![String::new(); rows * cols];
        n.col_widths = vec![1.0 / cols as f32; cols];
        n.row_heights = vec![1.0 / rows as f32; rows];
        n.rounded = false;
        n
    }

    /// Inserts a finished node centred on screen point `(sx, sy)`, selects it
    /// and returns to the Select tool, all as one undo step.
    fn place_node(&mut self, mut n: Node, sx: f32, sy: f32) -> u32 {
        self.cancel_interaction();
        self.cancel_text_edit();
        let (cx, cy) = self.camera.screen_to_world(sx, sy);
        (n.x, n.y) = (cx - n.w * 0.5, cy - n.h * 0.5);
        let id = n.id;
        self.tx_begin();
        self.insert_node(n);
        self.tx_commit(None);
        self.set_tool(interaction::Tool::Select as u8);
        self.selection.clear();
        self.selection.insert(id);
        self.mark_selection();
        id
    }

    /// Applies `f` to every selected table inside one history entry.
    /// Edits one table as a single undo step (no-op for anything else).
    fn edit_table(&mut self, id: u32, f: impl FnOnce(&mut Node)) {
        if self.viewer || !self.scene.nodes.get(&id).is_some_and(|n| n.kind() == NodeKind::Table) {
            return;
        }
        // A cell editor open on this table would point at a shifted cell.
        self.cancel_interaction();
        self.cancel_text_edit();
        self.tx_begin();
        if let Some(n) = self.node_mut(id) {
            f(n);
        }
        self.tx_commit(None);
        self.mark_selection();
    }

    fn edit_selected_tables(&mut self, f: impl Fn(&mut Node)) {
        self.tx_begin();
        for id in self.selection.clone() {
            if self.scene.nodes.get(&id).is_some_and(|n| n.kind() == NodeKind::Table)
                && let Some(n) = self.node_mut(id) {
                f(n);
            }
        }
        self.tx_commit(None);
        self.mark_selection();
    }

    pub(crate) fn new_edge(&mut self, line: bool) -> Edge {
        let d = self.defaults;
        Edge {
            id: self.scene.alloc_id(),
            kind: line as u8,
            routing: d.routing,
            stroke_color: d.stroke_color,
            stroke_width: d.stroke_width,
            stroke_style: d.stroke_style,
            sloppiness: d.sloppiness,
            opacity: d.opacity,
            z_index: self.scene.max_z() + 1,
            font_size: (d.font_size * 0.8).max(10.0),
            text_color: d.text_color,
            ..Default::default()
        }
    }

    fn load_scene(&mut self, scene: Scene) {
        self.scene = scene;
        self.history.clear();
        self.selection.clear();
        self.hovered = 0;
        self.hovered_anchor = None;
        self.state = Interaction::Idle;
        self.text_edit = None;
        self.eraser_marks.clear();
        self.mark_scene();
        self.dirty |= DIRTY_HISTORY | DIRTY_SELECTION | DIRTY_TEXT_EDIT;
    }

    /// Applies `f` to every selected node/edge inside one history entry, and
    /// to the defaults for future items.
    fn apply_style(&mut self, key: &'static str, f: impl Fn(Option<&mut Node>, Option<&mut Edge>, &mut StyleDefaults)) {
        f(None, None, &mut self.defaults);
        self.tx_begin();
        for id in self.selection.clone() {
            if let Some(n) = self.node_mut(id) {
                f(Some(n), None, &mut StyleDefaults::default());
            } else if let Some(e) = self.edge_mut(id) {
                f(None, Some(e), &mut StyleDefaults::default());
            }
        }
        self.tx_commit(Some(key));
        self.dirty |= DIRTY_SELECTION;
    }

    /// All items as `(z, id)` in paint order.
    fn z_order(&self) -> Vec<(i32, u32)> {
        let mut v: Vec<(i32, u32)> = self
            .scene
            .nodes
            .values()
            .map(|n| (n.z_index, n.id))
            .chain(self.scene.edges.values().map(|e| (e.z_index, e.id)))
            .collect();
        v.sort();
        v
    }

    fn set_z(&mut self, id: u32, z: i32) {
        if self.scene.z_of(id) == z {
            return;
        }
        if let Some(n) = self.node_mut(id) {
            n.z_index = z;
        } else if let Some(e) = self.edge_mut(id) {
            e.z_index = z;
        }
    }
}

/// Perceived brightness (YIQ luma, 0..255) of `0xRRGGBBAA`.
fn luma(c: u32) -> f32 {
    let ch = |s: u32| ((c >> s) & 0xff) as f32;
    0.299 * ch(24) + 0.587 * ch(16) + 0.114 * ch(8)
}

/// Brightness below which a fill counts as dark and wants light text. Tuned so
/// the mid/dark shades of the palette (4 and 5) take white text, except yellow.
const DARK_LUMA: f32 = 160.0;

/// `text` if it reads on `fill`; otherwise white on dark fills and the default
/// dark ink on light ones. A (mostly) transparent fill shows the white canvas.
fn readable_text(fill: u32, text: u32) -> u32 {
    let dark_fill = fill & 0xff >= 0x80 && luma(fill) < DARK_LUMA;
    let dark_text = luma(text) < DARK_LUMA;
    match (dark_fill, dark_text) {
        (true, true) => 0xffffffff,
        (false, false) => 0x1e1e1eff,
        _ => text,
    }
}

#[wasm_bindgen]
impl Engine {
    /// An editing engine (`Mode::Editor`).
    #[wasm_bindgen(constructor)]
    pub fn new() -> Engine {
        Engine::create(false)
    }

    /// A read-only engine for `<DrawBoxRenderer />` (`Mode::Viewer`): no tools,
    /// no history, no creation handles.
    pub fn new_viewer(interactive: bool, pannable: bool, zoomable: bool) -> Engine {
        let mut e = Engine::create(true);
        e.set_viewer_options(interactive, pannable, zoomable);
        e
    }

    pub fn set_viewer_options(&mut self, interactive: bool, pannable: bool, zoomable: bool) {
        self.viewer_interactive = interactive;
        self.viewer_pannable = pannable;
        self.viewer_zoomable = zoomable;
        if !interactive && self.hovered != 0 {
            self.hovered = 0;
            self.mark_overlay();
        }
    }

    pub fn is_viewer(&self) -> bool {
        self.viewer
    }

    // ----- viewport & camera -----

    /// Viewport size in CSS pixels.
    pub fn set_viewport(&mut self, width: f32, height: f32) {
        self.camera.width = width.max(1.0);
        self.camera.height = height.max(1.0);
        self.dirty |= DIRTY_STATIC | DIRTY_INTERACTIVE | DIRTY_CAMERA;
    }

    pub fn zoom(&self) -> f32 {
        self.camera.zoom
    }
    pub fn camera_x(&self) -> f32 {
        self.camera.x
    }
    pub fn camera_y(&self) -> f32 {
        self.camera.y
    }

    pub fn set_zoom_limits(&mut self, min: f32, max: f32) {
        self.camera.min_zoom = min.max(0.01);
        self.camera.max_zoom = max.max(self.camera.min_zoom);
        let z = self.camera.zoom;
        self.camera.zoom_centered(z);
        self.dirty |= DIRTY_STATIC | DIRTY_INTERACTIVE | DIRTY_CAMERA;
    }

    pub fn set_zoom(&mut self, zoom: f32) {
        self.camera.zoom_centered(zoom);
        self.dirty |= DIRTY_STATIC | DIRTY_INTERACTIVE | DIRTY_CAMERA;
    }

    pub fn zoom_in(&mut self) {
        self.set_zoom(step_zoom(self.camera.zoom, true));
    }
    pub fn zoom_out(&mut self) {
        self.set_zoom(step_zoom(self.camera.zoom, false));
    }

    pub fn pan_by(&mut self, dx: f32, dy: f32) {
        self.camera.pan_by(dx, dy);
        self.dirty |= DIRTY_STATIC | DIRTY_INTERACTIVE | DIRTY_CAMERA;
    }

    /// One step of a two-finger touch gesture: the fingers' midpoint moved by
    /// `(dx, dy)` and now sits at `(sx, sy)`, and their spread changed by
    /// `scale`. Pans, then zooms about the midpoint so the content under the
    /// fingers follows them. A viewer only pans / zooms when allowed to.
    pub fn pinch(&mut self, sx: f32, sy: f32, dx: f32, dy: f32, scale: f32) {
        if !self.viewer || self.viewer_pannable {
            self.camera.pan_by(dx, dy);
        }
        if (!self.viewer || self.viewer_zoomable) && scale.is_finite() && scale > 0.0 {
            let z = self.camera.zoom * scale;
            self.camera.zoom_at(sx, sy, z);
        }
        self.dirty |= DIRTY_STATIC | DIRTY_INTERACTIVE | DIRTY_CAMERA;
    }

    /// Drops the gesture in progress (a second finger landed, or a long press
    /// opened the context menu), undoing what it did so far. Keeps the selection.
    pub fn cancel_gesture(&mut self) {
        self.cancel_interaction();
        self.mark_overlay();
    }

    /// Centers and scales the camera so the whole scene fits with `padding`
    /// CSS pixels on every side.
    pub fn fit_view(&mut self, padding: f32) {
        match self.scene.bounds() {
            Some(b) => self.camera.fit(b, padding),
            None => {
                self.camera.zoom = 1.0;
                self.camera.x = self.camera.width * 0.5;
                self.camera.y = self.camera.height * 0.5;
            }
        }
        self.dirty |= DIRTY_STATIC | DIRTY_INTERACTIVE | DIRTY_CAMERA;
    }

    /// Scene bounds `[x0, y0, x1, y1]`, empty when the scene is empty.
    pub fn scene_bounds(&self) -> Vec<f32> {
        self.scene.bounds().map(|b| vec![b.0, b.1, b.2, b.3]).unwrap_or_default()
    }

    /// 0 none, 1 lines, 2 dots.
    pub fn set_grid(&mut self, kind: u8) {
        self.grid = kind.min(2);
        self.dirty |= DIRTY_STATIC;
    }

    // ----- tools -----

    pub fn set_tool(&mut self, tool: u8) {
        self.cancel_interaction();
        self.tool = Tool::from_u8(tool);
        if self.tool != Tool::Select && self.tool != Tool::Hand
            && !self.selection.is_empty() {
                self.selection.clear();
                self.mark_selection();
            }
        self.hovered = 0;
        self.hovered_anchor = None;
        self.cursor = interaction::tool_cursor(self.tool);
        self.dirty |= DIRTY_TOOL | DIRTY_INTERACTIVE | DIRTY_CURSOR;
    }

    pub fn tool(&self) -> u8 {
        self.tool as u8
    }

    /// Size of the tables the Table tool draws on the canvas.
    pub fn set_table_dims(&mut self, rows: usize, cols: usize) {
        self.table_dims = (rows.clamp(1, TABLE_MAX_DIM), cols.clamp(1, TABLE_MAX_DIM));
    }
    /// Preset (`shapes::*`) the Polygon tool draws on the canvas.
    pub fn set_polygon_shape(&mut self, shape: u8) {
        self.polygon_shape = shape.min(shapes::COUNT - 1);
    }
    pub fn polygon_shape(&self) -> u8 {
        self.polygon_shape
    }
    /// Global Select-tool mode: connector anchors (`true`) or resize handles.
    pub fn set_connect_mode(&mut self, on: bool) {
        self.connect_mode = on;
        self.hovered_anchor = None;
        self.mark_overlay();
    }
    pub fn connect_mode(&self) -> bool {
        self.connect_mode
    }

    /// CSS cursor hint (see `CURSORS` in protocol.ts).
    pub fn cursor(&self) -> u8 {
        self.cursor
    }

    // ----- frame protocol -----

    /// Returns and clears the accumulated `DIRTY_*` flags.
    pub fn take_dirty(&mut self) -> u32 {
        std::mem::take(&mut self.dirty)
    }

    pub fn build_static(&mut self) {
        let mut list = std::mem::take(&mut self.static_list);
        self.draw_static(&mut list);
        self.static_list = list;
    }
    pub fn static_ptr(&self) -> *const f32 {
        self.static_list.buf.as_ptr()
    }
    pub fn static_len(&self) -> usize {
        self.static_list.buf.len()
    }
    pub fn static_strings(&self) -> Vec<String> {
        self.static_list.strings.clone()
    }

    pub fn build_interactive(&mut self) {
        let mut list = std::mem::take(&mut self.interactive_list);
        self.draw_interactive(&mut list);
        self.interactive_list = list;
    }
    pub fn interactive_ptr(&self) -> *const f32 {
        self.interactive_list.buf.as_ptr()
    }
    pub fn interactive_len(&self) -> usize {
        self.interactive_list.buf.len()
    }
    pub fn interactive_strings(&self) -> Vec<String> {
        self.interactive_list.strings.clone()
    }

    // ----- pointer input (screen coordinates in CSS pixels) -----

    pub fn pointer_down(&mut self, sx: f32, sy: f32, button: u8, shift: bool, pan: bool) {
        interaction::pointer_down(self, sx, sy, button, shift, pan);
    }
    /// `straight` (Ctrl/Cmd held) turns the rest of a pen stroke into a
    /// straight segment from where it was first held.
    pub fn pointer_move(&mut self, sx: f32, sy: f32, shift: bool, straight: bool) {
        interaction::pointer_move(self, sx, sy, shift, straight);
    }
    pub fn pointer_up(&mut self, sx: f32, sy: f32) {
        interaction::pointer_up(self, sx, sy);
    }
    pub fn pointer_leave(&mut self) {
        if matches!(self.state, Interaction::Idle) && (self.hovered != 0 || self.hovered_anchor.is_some()) {
            self.hovered = 0;
            self.hovered_anchor = None;
            self.mark_overlay();
        }
    }
    pub fn double_click(&mut self, sx: f32, sy: f32) {
        interaction::double_click(self, sx, sy);
    }
    /// Returns true when the wheel was consumed (JS should preventDefault).
    pub fn wheel(&mut self, sx: f32, sy: f32, dx: f32, dy: f32, zoom_gesture: bool) -> bool {
        interaction::wheel(self, sx, sy, dx, dy, zoom_gesture)
    }

    /// Screen box `[x, y, w, h]` (CSS px) of cell `row`,`col` of table `id`;
    /// empty when there is no such cell.
    pub fn table_cell_screen_rect(&self, id: u32, row: usize, col: usize) -> Vec<f32> {
        let Some(n) = self.scene.nodes.get(&id).filter(|n| n.kind() == NodeKind::Table) else {
            return Vec::new();
        };
        let (rows, cols) = n.table_dims();
        if row >= rows || col >= cols {
            return Vec::new();
        }
        n.table_cell_rect(row * cols + col).map_or_else(Vec::new, |(x, y, w, h)| {
            let (sx, sy) = self.camera.world_to_screen(x, y);
            let z = self.camera.zoom;
            vec![sx, sy, w * z, h * z]
        })
    }

    /// Right-click at screen `(sx, sy)`: selects the item under the pointer
    /// (keeping the selection if it is already part of it) and returns
    /// `[id, row, col, rows, cols]` for the context menu. `id` is 0 over
    /// empty canvas; `row`/`col` are the table cell under the pointer and
    /// `rows`/`cols` that table's size, all -1 elsewhere.
    pub fn context_target(&mut self, sx: f32, sy: f32) -> Vec<i32> {
        let (id, cell) = interaction::context_target(self, sx, sy);
        let (rows, cols) = self.scene.nodes.get(&id).map_or((0, 0), |n| n.table_dims());
        match cell {
            Some(c) if cols > 0 => vec![id as i32, (c / cols) as i32, (c % cols) as i32, rows as i32, cols as i32],
            _ => vec![id as i32, -1, -1, -1, -1],
        }
    }

    /// Escape: cancels the active gesture, else clears the selection.
    pub fn cancel(&mut self) {
        if !matches!(self.state, Interaction::Idle) {
            self.cancel_interaction();
        } else if !self.selection.is_empty() {
            self.selection.clear();
            self.mark_selection();
        }
    }

    /// Id of the node clicked in viewer mode (0 = none); read after `DIRTY_CLICK`.
    pub fn clicked_node(&self) -> u32 {
        self.clicked
    }
    pub fn hovered_item(&self) -> u32 {
        self.hovered
    }

    pub fn node_label(&self, id: u32) -> String {
        self.scene
            .nodes
            .get(&id)
            .map(|n| n.label.clone())
            .or_else(|| self.scene.edges.get(&id).map(|e| e.label.clone()))
            .unwrap_or_default()
    }

    // ----- inline text editing -----

    pub fn text_edit_active(&self) -> bool {
        self.text_edit.is_some()
    }

    /// `[screenX, screenY, width, height, fontSizePx, mode, colorRGB, nodeId,
    /// wrap(0|1), minHeight, clickX, clickY, bgRGB, bgAlpha(0..1), rounded(0|1),
    /// halign(0 left, 1 centre, 2 right), borderRGB, borderAlpha, borderWidth, cell]`
    /// for the active edit, in CSS pixels; empty when no edit is active.
    /// `mode`: 0 text node, 1 label centred in the box, 2 caption hanging
    /// from the top of the box (icons). `wrap`/`minHeight`/`bg*`/`rounded`/
    /// `border*` describe a text node's box (see `Node`); `click` is where the
    /// edit was opened (NaN if new text); `cell` is the table cell (-1 if none).
    pub fn text_edit_geometry(&self) -> Vec<f32> {
        let Some(te) = &self.text_edit else { return Vec::new() };
        let z = self.camera.zoom;
        let d = &self.defaults;
        let (mut wrap, mut min_h, mut bg, mut rounded, mut border, mut border_w) = (false, 0.0, 0u32, false, 0u32, 0.0);
        let (x, y, w, h, fs, mode, color, halign) = if te.is_edge {
            let e = self.scene.edges.get(&te.id);
            let fs = e.map(|e| e.font_size).unwrap_or(16.0);
            let color = e.map(|e| e.text_rgba()).unwrap_or(d.text_color);
            (te.world.0 - 100.0, te.world.1 - fs, 200.0, fs * 2.0, fs, 1.0, color, state::TEXT_ALIGN_CENTER)
        } else if let Some(n) = self.scene.nodes.get(&te.id) {
            if let Some((x, y, w, h)) = te.cell.and_then(|c| n.table_cell_rect(c)) {
                (x, y, w, h, n.font_size, 1.0, n.text_rgba(), n.text_halign())
            } else if n.kind() == NodeKind::Icon {
                let (x, y, w) = n.icon_caption_origin();
                (x, y, w, n.font_size * state::LINE_HEIGHT, n.font_size, 2.0, n.text_rgba(), state::TEXT_ALIGN_CENTER)
            } else if n.kind() == NodeKind::Text {
                (wrap, min_h, bg, rounded) = (n.wrap, n.min_h, n.fill_color, n.rounded);
                if n.text_border() {
                    (border, border_w) = (n.stroke_color, n.stroke_width);
                }
                let (w, h) = (n.w.max(n.font_size), n.h.max(n.font_size * 1.25));
                (n.x, n.y, w, h, n.font_size, 0.0, n.text_rgba(), n.text_halign())
            } else {
                let (x, y, w, h) = n.label_rect();
                (x, y, w, h, n.font_size, 1.0, n.text_rgba(), n.text_halign())
            }
        } else {
            let fs = d.font_size;
            let halign = if d.text_align == state::TEXT_ALIGN_DEFAULT { state::TEXT_ALIGN_LEFT } else { d.text_align };
            (te.world.0, te.world.1 - fs * 0.625, fs, fs * 1.25, fs, 0.0, d.text_color, halign)
        };
        let (sx, sy) = self.camera.world_to_screen(x, y);
        let flag = |b: bool| if b { 1.0 } else { 0.0 };
        let click = te.click.map(|c| self.camera.world_to_screen(c.0, c.1)).unwrap_or((f32::NAN, f32::NAN));
        vec![
            sx, sy, w * z, h * z, fs * z, mode, (color >> 8) as f32, te.id as f32,
            flag(wrap), min_h * z, click.0, click.1,
            (bg >> 8) as f32, (bg & 0xff) as f32 / 255.0, flag(rounded),
            (halign - 1) as f32, (border >> 8) as f32, (border & 0xff) as f32 / 255.0, border_w * z,
            te.cell.map_or(-1.0, |c| c as f32),
        ]
    }

    pub fn text_edit_text(&self) -> String {
        self.text_edit.as_ref().map(|t| t.text.clone()).unwrap_or_default()
    }

    /// Commits the edit. `w`/`h` are the text box size in world units (used to
    /// size free-standing text nodes); `wrap`/`min_h` are that box's user-set
    /// fixed width and minimum height (see `Node`).
    pub fn commit_text(&mut self, text: &str, w: f32, h: f32, wrap: bool, min_h: f32) {
        let Some(te) = self.text_edit.take() else { return };
        self.dirty |= DIRTY_TEXT_EDIT;
        self.mark_scene();
        self.tx_begin();
        if te.is_edge {
            if let Some(e) = self.edge_mut(te.id) {
                e.label = text.to_string();
            }
        } else if te.id == 0 {
            if !text.trim().is_empty() {
                let fs = self.defaults.font_size;
                let mut n = self.new_node(NodeKind::Text, te.world.0, te.world.1 - fs * 0.625, w, h);
                n.label = text.to_string();
                (n.wrap, n.min_h) = (wrap, min_h.max(0.0));
                let id = n.id;
                self.insert_node(n);
                self.selection.clear();
                self.selection.insert(id);
            }
        } else if let Some(cell) = te.cell {
            if let Some(slot) = self.node_mut(te.id).and_then(|n| n.cells.get_mut(cell)) {
                *slot = text.to_string();
            }
        } else if self.scene.nodes.get(&te.id).is_some_and(|n| n.kind() == NodeKind::Text) {
            if text.trim().is_empty() {
                self.remove_item(te.id);
            } else if let Some(n) = self.node_mut(te.id) {
                n.label = text.to_string();
                n.w = w;
                n.h = h;
                (n.wrap, n.min_h) = (wrap, min_h.max(0.0));
            }
        } else if let Some(n) = self.node_mut(te.id) {
            n.label = text.to_string();
        }
        self.tx_commit(None);
        self.mark_selection();
    }

    pub fn cancel_text_edit(&mut self) {
        if self.text_edit.take().is_some() {
            self.dirty |= DIRTY_TEXT_EDIT;
            self.mark_scene();
        }
    }

    /// Opens an edit on cell `cell` (row-major) of table `id`, e.g. to move
    /// to the next cell with Tab. False if there is no such cell.
    pub fn edit_cell(&mut self, id: u32, cell: usize) -> bool {
        if self.viewer {
            return false;
        }
        self.cancel_interaction();
        interaction::request_cell_edit(self, id, cell, None)
    }

    // ----- tables -----

    /// Adds a `rows × cols` table centred on screen point `(sx, sy)`, selects
    /// it and returns its id.
    pub fn add_table(&mut self, rows: usize, cols: usize, sx: f32, sy: f32) -> u32 {
        if self.viewer {
            return 0;
        }
        let (rows, cols) = (rows.clamp(1, TABLE_MAX_DIM), cols.clamp(1, TABLE_MAX_DIM));
        let n = self.new_table(rows, cols, 0.0, 0.0, cols as f32 * TABLE_CELL_W, rows as f32 * TABLE_CELL_H);
        self.place_node(n, sx, sy)
    }

    // ----- shape library -----

    /// Adds library shape `shape` (`shapes::*`) at its default size centred
    /// on screen point `(sx, sy)`, selects it and returns its id. It also
    /// becomes the shape the Polygon tool draws.
    pub fn add_polygon(&mut self, shape: u8, sx: f32, sy: f32) -> u32 {
        if self.viewer {
            return 0;
        }
        self.set_polygon_shape(shape);
        let n = self.new_polygon(shape, 0.0, 0.0);
        self.place_node(n, sx, sy)
    }

    /// Number of library shapes (`shapes::COUNT`).
    pub fn shape_count() -> u8 {
        shapes::COUNT
    }

    /// SVG path data of library shape `shape` in a `w`×`h` box, for previews.
    pub fn shape_svg_path(shape: u8, w: f32, h: f32) -> String {
        shapes::svg_path(shape, w, h)
    }

    /// Appends a row to every selected table.
    pub fn table_add_row(&mut self) {
        self.edit_selected_tables(|n| n.table_add_line(false));
    }
    /// Appends a column to every selected table.
    pub fn table_add_column(&mut self) {
        self.edit_selected_tables(|n| n.table_add_line(true));
    }
    /// Removes the last row of every selected table (one always stays).
    pub fn table_remove_row(&mut self) {
        self.edit_selected_tables(|n| n.table_remove_line(false));
    }
    /// Removes the last column of every selected table (one always stays).
    pub fn table_remove_column(&mut self) {
        self.edit_selected_tables(|n| n.table_remove_line(true));
    }
    /// Inserts an empty column (`col`) or row before line `at` of table `id`
    /// (`at == count` appends).
    pub fn table_insert_line_at(&mut self, id: u32, col: bool, at: usize) {
        self.edit_table(id, |n| n.table_insert_line(col, at));
    }
    /// Removes column (`col`) or row `at` of table `id` (one always stays).
    pub fn table_remove_line_at(&mut self, id: u32, col: bool, at: usize) {
        self.edit_table(id, |n| n.table_remove_line_at(col, at));
    }

    // ----- selection & editing commands -----

    pub fn select_all(&mut self) {
        self.selection = self.scene.nodes.keys().chain(self.scene.edges.keys()).copied().collect();
        self.mark_selection();
    }

    pub fn clear_selection(&mut self) {
        self.selection.clear();
        self.mark_selection();
    }

    pub fn selection_count(&self) -> usize {
        self.selection.len()
    }

    pub fn delete_selected(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        self.tx_begin();
        for id in self.selection.clone() {
            self.remove_item(id);
        }
        self.tx_commit(None);
        self.selection.clear();
        self.mark_selection();
    }

    /// Copies the selection (offset by 20 world units). Edges between two
    /// duplicated nodes are rebound to the copies.
    pub fn duplicate_selected(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        self.tx_begin();
        let mut remap = std::collections::HashMap::new();
        let mut z = self.scene.max_z();
        let sel = self.selection.clone();
        let order: Vec<u32> = self.z_order().into_iter().map(|(_, id)| id).filter(|id| sel.contains(id)).collect();
        let mut new_sel = BTreeSet::new();
        for &id in &order {
            if let Some(n) = self.scene.nodes.get(&id).cloned() {
                let nid = self.scene.alloc_id();
                z += 1;
                remap.insert(id, nid);
                self.insert_node(Node { id: nid, x: n.x + 20.0, y: n.y + 20.0, z_index: z, ..n });
                new_sel.insert(nid);
            }
        }
        for &id in &order {
            if let Some(e) = self.scene.edges.get(&id).cloned() {
                let (s, t) = self.scene.edge_endpoints(&e);
                let nid = self.scene.alloc_id();
                z += 1;
                let mut c = Edge { id: nid, z_index: z, ..e.clone() };
                c.start_node_id = remap.get(&e.start_node_id).copied().unwrap_or(0);
                c.end_node_id = remap.get(&e.end_node_id).copied().unwrap_or(0);
                (c.start_x, c.start_y) = (s.0 + 20.0, s.1 + 20.0);
                (c.end_x, c.end_y) = (t.0 + 20.0, t.1 + 20.0);
                self.insert_edge(c);
                new_sel.insert(nid);
            }
        }
        self.tx_commit(None);
        self.selection = new_sel;
        self.mark_selection();
    }

    /// Moves the selection by `(dx, dy)` world units (arrow-key nudge).
    pub fn nudge(&mut self, dx: f32, dy: f32) {
        if self.selection.is_empty() {
            return;
        }
        self.tx_begin();
        interaction::translate_selection(self, dx, dy);
        self.tx_commit(Some("nudge"));
    }

    /// 0 send to back, 1 send backward, 2 bring forward, 3 bring to front.
    pub fn reorder(&mut self, op: u8) {
        if self.selection.is_empty() {
            return;
        }
        let mut order: Vec<u32> = self.z_order().into_iter().map(|(_, id)| id).collect();
        let sel = self.selection.clone();
        match op {
            0 => order.sort_by_key(|id| !sel.contains(id)),
            3 => order.sort_by_key(|id| sel.contains(id)),
            1 => {
                for i in 1..order.len() {
                    if sel.contains(&order[i]) && !sel.contains(&order[i - 1]) {
                        order.swap(i, i - 1);
                    }
                }
            }
            _ => {
                for i in (0..order.len().saturating_sub(1)).rev() {
                    if sel.contains(&order[i]) && !sel.contains(&order[i + 1]) {
                        order.swap(i, i + 1);
                    }
                }
            }
        }
        self.tx_begin();
        for (z, id) in order.into_iter().enumerate() {
            self.set_z(id, z as i32);
        }
        self.tx_commit(None);
    }

    // ----- style inspector -----

    /// `0xRRGGBBAA`
    pub fn set_stroke_color(&mut self, c: u32) {
        self.apply_style("stroke", move |n, e, d| {
            // Legacy items take their text colour from the stroke: pin it first
            // so the text keeps its colour (e.g. when the stroke goes transparent).
            if let Some(n) = n {
                if n.text_color == 0 {
                    n.text_color = n.stroke_color;
                }
                n.stroke_color = c;
            }
            if let Some(e) = e {
                if e.text_color == 0 {
                    e.text_color = e.stroke_color;
                }
                e.stroke_color = c;
            }
            d.stroke_color = c;
        });
    }
    /// `0xRRGGBBAA` of labels and text.
    pub fn set_text_color(&mut self, c: u32) {
        self.apply_style("text_color", move |n, e, d| {
            if let Some(n) = n {
                // A legacy text node's stroke *was* its text colour; it must not
                // turn into a border now that the colours are separate.
                if n.text_color == 0 && n.kind() == NodeKind::Text {
                    n.stroke_color = 0;
                }
                n.text_color = c;
            }
            if let Some(e) = e { e.text_color = c }
            d.text_color = c;
        });
    }
    /// `state::TEXT_ALIGN_LEFT` (1), `_CENTER` (2) or `_RIGHT` (3); nodes only.
    pub fn set_text_align(&mut self, a: u8) {
        let a = a.min(state::TEXT_ALIGN_RIGHT);
        self.apply_style("text_align", move |n, _, d| {
            if let Some(n) = n { n.text_align = a }
            d.text_align = a;
        });
    }
    /// Also flips the text to white / dark when it would not read on the new fill.
    pub fn set_fill_color(&mut self, c: u32) {
        self.apply_style("fill", move |n, _, d| {
            if let Some(n) = n
                && n.kind().fillable()
            {
                n.fill_color = c;
                let text = n.text_rgba();
                let fixed = readable_text(c, text);
                if fixed != text {
                    // Same legacy-text rule as `set_text_color`.
                    if n.text_color == 0 && n.kind() == NodeKind::Text {
                        n.stroke_color = 0;
                    }
                    n.text_color = fixed;
                }
            }
            d.fill_color = c;
            d.text_color = readable_text(c, d.text_color);
        });
    }
    pub fn set_stroke_width(&mut self, w: f32) {
        self.apply_style("width", move |n, e, d| {
            if let Some(n) = n { n.stroke_width = w }
            if let Some(e) = e { e.stroke_width = w }
            d.stroke_width = w;
        });
    }
    /// 0 solid, 1 dashed, 2 dotted.
    pub fn set_stroke_style(&mut self, s: u8) {
        self.apply_style("dash", move |n, e, d| {
            if let Some(n) = n { n.stroke_style = s }
            if let Some(e) = e { e.stroke_style = s }
            d.stroke_style = s;
        });
    }
    /// 0 clean, 1 sketchy, 2 rough.
    pub fn set_sloppiness(&mut self, s: u8) {
        self.apply_style("sloppiness", move |n, e, d| {
            if let Some(n) = n { n.sloppiness = s }
            if let Some(e) = e { e.sloppiness = s }
            d.sloppiness = s;
        });
    }
    pub fn set_rounded(&mut self, r: bool) {
        self.apply_style("rounded", move |n, _, d| {
            if let Some(n) = n { n.rounded = r }
            d.rounded = r;
        });
    }
    /// 0..=1
    pub fn set_opacity(&mut self, o: f32) {
        let o = o.clamp(0.0, 1.0);
        self.apply_style("opacity", move |n, e, d| {
            if let Some(n) = n { n.opacity = o }
            if let Some(e) = e { e.opacity = o }
            d.opacity = o;
        });
    }
    /// 0 straight, 1 curved, 2 orthogonal.
    pub fn set_routing(&mut self, r: u8) {
        self.apply_style("routing", move |_, e, d| {
            if let Some(e) = e { e.routing = r }
            d.routing = r;
        });
    }
    pub fn set_font_size(&mut self, fs: f32) {
        let fs = fs.clamp(6.0, 200.0);
        self.apply_style("font", move |n, e, d| {
            if let Some(n) = n {
                if n.kind() == NodeKind::Text && n.font_size > 0.0 {
                    let k = fs / n.font_size;
                    n.w *= k;
                    n.h *= k;
                    n.min_h *= k;
                }
                n.font_size = fs;
            }
            if let Some(e) = e { e.font_size = fs }
            d.font_size = fs;
        });
    }
    /// 0 arrow, 1 line, 2 filled triangle (for selected edges).
    pub fn set_edge_kind(&mut self, k: u8) {
        self.apply_style("edge_kind", move |_, e, _| {
            if let Some(e) = e { e.kind = k.min(2) }
        });
    }

    /// Bitmask of what the selection contains, so the inspector only offers
    /// properties that apply: bit `NodeKind as u8` per node kind (0 rect …
    /// 8 polygon), `SEL_EDGE` for any edge, `SEL_EDGE_LABEL` for a labelled one.
    fn selection_kinds(&self) -> u32 {
        self.selection.iter().fold(0, |m, id| {
            if let Some(n) = self.scene.nodes.get(id) {
                m | 1 << n.kind() as u32
            } else if let Some(e) = self.scene.edges.get(id) {
                m | SEL_EDGE | if e.label.is_empty() { 0 } else { SEL_EDGE_LABEL }
            } else {
                m
            }
        })
    }

    /// Style of the first selected item (or the defaults) plus selection
    /// counts, as JSON for the inspector.
    pub fn selection_info_json(&self) -> String {
        let d = self.defaults;
        let mut v = serde_json::json!({
            "count": self.selection.len(),
            "nodes": self.selection.iter().filter(|id| self.scene.nodes.contains_key(id)).count(),
            "edges": self.selection.iter().filter(|id| self.scene.edges.contains_key(id)).count(),
            "strokeColor": d.stroke_color,
            "fillColor": d.fill_color,
            "strokeWidth": d.stroke_width,
            "strokeStyle": d.stroke_style,
            "sloppiness": d.sloppiness,
            "rounded": d.rounded,
            "opacity": d.opacity,
            "routing": d.routing,
            "fontSize": d.font_size,
            "edgeKind": 0,
            "textColor": d.text_color,
            "textAlign": d.text_align,
            "kinds": self.selection_kinds(),
            "tableRows": 0,
            "tableCols": 0,
        });
        if let Some(id) = self.selection.iter().next() {
            if let Some(n) = self.scene.nodes.get(id) {
                v["strokeColor"] = n.stroke_color.into();
                v["fillColor"] = n.fill_color.into();
                v["strokeWidth"] = n.stroke_width.into();
                v["strokeStyle"] = n.stroke_style.into();
                v["sloppiness"] = n.sloppiness.into();
                v["rounded"] = n.rounded.into();
                v["opacity"] = n.opacity.into();
                v["fontSize"] = n.font_size.into();
                v["textColor"] = n.text_rgba().into();
                v["textAlign"] = n.text_halign().into();
                let (rows, cols) = n.table_dims();
                v["tableRows"] = rows.into();
                v["tableCols"] = cols.into();
            } else if let Some(e) = self.scene.edges.get(id) {
                v["strokeColor"] = e.stroke_color.into();
                v["strokeWidth"] = e.stroke_width.into();
                v["strokeStyle"] = e.stroke_style.into();
                v["sloppiness"] = e.sloppiness.into();
                v["opacity"] = e.opacity.into();
                v["routing"] = e.routing.into();
                v["fontSize"] = e.font_size.into();
                v["edgeKind"] = e.kind.into();
                v["textColor"] = e.text_rgba().into();
            }
        }
        v.to_string()
    }

    // ----- images -----

    /// Adds a picture (`data` = encoded PNG/JPEG/WebP/GIF bytes) as a `w`×`h`
    /// world-unit image node centred on screen point `(sx, sy)`, selects it
    /// and returns its id. Identical bytes are stored once.
    pub fn add_image(&mut self, data: &[u8], mime: &str, w: f32, h: f32, sx: f32, sy: f32) -> u32 {
        if self.viewer || data.is_empty() {
            return 0;
        }
        self.cancel_interaction();
        self.cancel_text_edit();
        let file_id = state::ImageFile::content_id(data);
        self.scene.files.entry(file_id.clone()).or_insert_with(|| state::ImageFile {
            id: file_id.clone(),
            mime: mime.to_string(),
            data: data.to_vec(),
        });
        let (cx, cy) = self.camera.screen_to_world(sx, sy);
        let (w, h) = (w.max(1.0), h.max(1.0));
        self.tx_begin();
        let mut n = self.new_node(NodeKind::Image, cx - w * 0.5, cy - h * 0.5, w, h);
        n.image = file_id;
        // Photos read better with square corners and no tint, whatever the
        // defaults are; both can still be changed in the inspector.
        (n.rounded, n.opacity) = (false, 1.0);
        let id = n.id;
        self.insert_node(n);
        self.tx_commit(None);
        self.set_tool(interaction::Tool::Select as u8);
        self.selection.clear();
        self.selection.insert(id);
        self.mark_selection();
        id
    }

    /// Adds an icon (`svg` = a standalone SVG document drawn with
    /// `currentColor`) as a `w`×`h` world-unit node centred on screen point
    /// `(sx, sy)`, selects it and returns its id. It takes the stroke colour.
    pub fn add_icon(&mut self, svg: &str, w: f32, h: f32, sx: f32, sy: f32) -> u32 {
        if self.viewer || svg.is_empty() {
            return 0;
        }
        let data = svg.as_bytes();
        let file_id = state::ImageFile::content_id(data);
        self.scene.files.entry(file_id.clone()).or_insert_with(|| state::ImageFile {
            id: file_id.clone(),
            mime: "image/svg+xml".to_string(),
            data: data.to_vec(),
        });
        let mut n = self.new_node(NodeKind::Icon, 0.0, 0.0, w.max(1.0), h.max(1.0));
        n.image = file_id;
        n.opacity = 1.0;
        self.place_node(n, sx, sy)
    }

    /// `"<file id>|<rgb>"` for every icon colour in the scene, so an export
    /// can decode each tinted icon before it draws (see `OP_ICON`).
    pub fn icon_refs(&self) -> Vec<String> {
        let mut refs: Vec<String> = self
            .scene
            .nodes
            .values()
            .filter(|n| n.kind() == NodeKind::Icon && self.scene.files.contains_key(&n.image))
            .map(|n| format!("{}|{}", n.image, n.stroke_color >> 8))
            .collect();
        refs.sort();
        refs.dedup();
        refs
    }

    /// Ids of the pictures the scene's image nodes show (for preloading).
    pub fn image_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = self
            .scene
            .nodes
            .values()
            .filter(|n| n.kind() == NodeKind::Image && self.scene.files.contains_key(&n.image))
            .map(|n| n.image.clone())
            .collect();
        ids.sort();
        ids.dedup();
        ids
    }

    /// Encoded bytes of picture `id` (empty if unknown).
    pub fn image_data(&self, id: &str) -> Vec<u8> {
        self.scene.files.get(id).map(|f| f.data.clone()).unwrap_or_default()
    }

    /// MIME type of picture `id` (empty if unknown).
    pub fn image_mime(&self, id: &str) -> String {
        self.scene.files.get(id).map(|f| f.mime.clone()).unwrap_or_default()
    }

    // ----- history -----

    pub fn undo(&mut self) {
        self.cancel_interaction();
        if let Some(ids) = self.history.undo(&mut self.scene) {
            self.after_history(ids);
        }
    }
    pub fn redo(&mut self) {
        self.cancel_interaction();
        if let Some(ids) = self.history.redo(&mut self.scene) {
            self.after_history(ids);
        }
    }
    pub fn can_undo(&self) -> bool {
        self.history.can_undo()
    }
    pub fn can_redo(&self) -> bool {
        self.history.can_redo()
    }

    // ----- persistence -----

    pub fn item_count(&self) -> usize {
        self.scene.nodes.len() + self.scene.edges.len()
    }

    /// Empties the scene (a new document).
    pub fn clear(&mut self) {
        self.load_scene(Scene { next_id: 1, ..Default::default() });
    }

    pub fn export_colbin(&mut self) -> Vec<u8> {
        self.scene.sync_edges();
        DrawBoxDocument::from_scene(&self.scene).to_colbin()
    }

    pub fn export_colbin_base64(&mut self) -> String {
        codec::base64url_encode(&self.export_colbin())
    }

    pub fn import_colbin(&mut self, bytes: &[u8]) -> Result<(), JsValue> {
        let scene = DrawBoxDocument::from_colbin(bytes)
            .and_then(|d| d.into_scene())
            .map_err(|e| JsValue::from_str(&e))?;
        self.load_scene(scene);
        Ok(())
    }

    pub fn import_colbin_base64(&mut self, data: &str) -> Result<(), JsValue> {
        let bytes = codec::base64url_decode(data.trim()).map_err(|e| JsValue::from_str(&e))?;
        self.import_colbin(&bytes)
    }

    pub fn export_json(&mut self) -> String {
        self.scene.sync_edges();
        serde_json::to_string_pretty(&DrawBoxDocument::from_scene(&self.scene)).unwrap_or_default()
    }

    pub fn import_json(&mut self, json: &str) -> Result<(), JsValue> {
        let doc: DrawBoxDocument =
            serde_json::from_str(json).map_err(|e| JsValue::from_str(&format!("invalid JSON: {e}")))?;
        let scene = doc.into_scene().map_err(|e| JsValue::from_str(&e))?;
        self.load_scene(scene);
        Ok(())
    }
}

impl Default for Engine {
    fn default() -> Self {
        Engine::new()
    }
}

impl Engine {
    fn after_history(&mut self, ids: Vec<u32>) {
        // Select what the step touched, so the user sees what changed.
        self.selection = ids.into_iter().filter(|id| self.scene.exists(*id)).collect();
        self.hovered = 0;
        self.hovered_anchor = None;
        self.mark_scene();
        self.dirty |= DIRTY_HISTORY | DIRTY_SELECTION;
    }

    pub(crate) fn cancel_interaction(&mut self) {
        let was_idle = matches!(self.state, Interaction::Idle);
        self.state = Interaction::Idle;
        self.eraser_marks.clear();
        if self.history.in_tx() {
            self.tx_rollback();
        }
        if !was_idle {
            self.mark_scene();
        }
    }

    pub(crate) fn set_clicked(&mut self, id: u32) {
        self.clicked = id;
        self.dirty |= DIRTY_CLICK;
    }
}

/// Zoom steps used by the +/- buttons.
fn step_zoom(z: f32, up: bool) -> f32 {
    const STEPS: [f32; 15] = [0.1, 0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 2.0, 2.5, 3.0, 4.0];
    if up {
        STEPS.iter().copied().find(|s| *s > z + 1e-3).unwrap_or(z * 1.25)
    } else {
        STEPS.iter().rev().copied().find(|s| *s < z - 1e-3).unwrap_or(z / 1.25)
    }
}

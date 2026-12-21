//! `rstar` R-Tree over every node and edge bounding box, used for viewport
//! culling, hover hit-testing and magnetic anchor snapping.

use crate::state::Scene;
use rstar::{AABB, RTree, RTreeObject};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpatialItem {
    pub id: u32,
    pub is_edge: bool,
    pub min: [f32; 2],
    pub max: [f32; 2],
}

impl RTreeObject for SpatialItem {
    type Envelope = AABB<[f32; 2]>;
    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners(self.min, self.max)
    }
}

#[derive(Default)]
pub struct SpatialIndex {
    tree: RTree<SpatialItem>,
}

impl SpatialIndex {
    /// Bulk-loads the tree from the scene (O(n log n)); called lazily after
    /// mutations, so a burst of edits costs one rebuild.
    pub fn rebuild(&mut self, scene: &Scene) {
        let mut items = Vec::with_capacity(scene.nodes.len() + scene.edges.len());
        for n in scene.nodes.values() {
            let (x0, y0, x1, y1) = n.visual_bbox();
            let pad = (n.stroke_width * 0.5).max(n.text_bg_pad());
            items.push(SpatialItem {
                id: n.id,
                is_edge: false,
                min: [x0 - pad, y0 - pad],
                max: [x1 + pad, y1 + pad],
            });
        }
        for e in scene.edges.values() {
            let (x0, y0, x1, y1) = scene.edge_path(e).bbox();
            // Room for the arrowhead and label.
            let pad = 16.0 + e.stroke_width;
            items.push(SpatialItem {
                id: e.id,
                is_edge: true,
                min: [x0 - pad, y0 - pad],
                max: [x1 + pad, y1 + pad],
            });
        }
        self.tree = RTree::bulk_load(items);
    }

    pub fn query_rect(&self, x0: f32, y0: f32, x1: f32, y1: f32) -> impl Iterator<Item = &SpatialItem> {
        self.tree
            .locate_in_envelope_intersecting(&AABB::from_corners([x0, y0], [x1, y1]))
    }

    pub fn query_point(&self, x: f32, y: f32, pad: f32) -> impl Iterator<Item = &SpatialItem> {
        self.query_rect(x - pad, y - pad, x + pad, y + pad)
    }
}

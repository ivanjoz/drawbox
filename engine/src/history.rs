//! Delta-based Undo/Redo.
//!
//! A transaction records the *before* state of each item the first time it is
//! touched; committing pairs it with the *after* state. An entry therefore holds
//! only the items that changed — never a scene snapshot. Undo writes the
//! befores back, redo the afters (`None` = item absent).

use crate::state::{Edge, Node, Scene};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Entry {
    nodes: Vec<(u32, Option<Node>, Option<Node>)>,
    edges: Vec<(u32, Option<Edge>, Option<Edge>)>,
    /// Consecutive entries with the same key over the same items are merged
    /// (an opacity slider drag is one undo step, not a hundred).
    coalesce: Option<&'static str>,
}

impl Entry {
    fn ids(&self) -> Vec<u32> {
        self.nodes.iter().map(|c| c.0).chain(self.edges.iter().map(|c| c.0)).collect()
    }
}

#[derive(Default)]
pub struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    tx_nodes: BTreeMap<u32, Option<Node>>,
    tx_edges: BTreeMap<u32, Option<Edge>>,
    tx_open: bool,
    pub enabled: bool,
}

const MAX_ENTRIES: usize = 500;

impl History {
    pub fn new(enabled: bool) -> Self {
        History { enabled, ..Default::default() }
    }

    pub fn begin(&mut self) {
        if !self.tx_open {
            self.tx_open = true;
            self.tx_nodes.clear();
            self.tx_edges.clear();
        }
    }

    pub fn in_tx(&self) -> bool {
        self.tx_open
    }

    /// Records the before-state of node `id` (call before mutating it).
    pub fn touch_node(&mut self, scene: &Scene, id: u32) {
        if self.tx_open && self.enabled {
            self.tx_nodes.entry(id).or_insert_with(|| scene.nodes.get(&id).cloned());
        }
    }

    pub fn touch_edge(&mut self, scene: &Scene, id: u32) {
        if self.tx_open && self.enabled {
            self.tx_edges.entry(id).or_insert_with(|| scene.edges.get(&id).cloned());
        }
    }

    /// Closes the transaction. Returns true when an entry was pushed.
    pub fn commit(&mut self, scene: &Scene, coalesce: Option<&'static str>) -> bool {
        if !self.tx_open {
            return false;
        }
        self.tx_open = false;
        if !self.enabled {
            return false;
        }
        let mut entry = Entry { coalesce, ..Default::default() };
        for (id, before) in std::mem::take(&mut self.tx_nodes) {
            let after = scene.nodes.get(&id).cloned();
            if before != after {
                entry.nodes.push((id, before, after));
            }
        }
        for (id, before) in std::mem::take(&mut self.tx_edges) {
            let after = scene.edges.get(&id).cloned();
            if before != after {
                entry.edges.push((id, before, after));
            }
        }
        if entry.nodes.is_empty() && entry.edges.is_empty() {
            return false;
        }
        self.redo.clear();
        if let (Some(key), Some(last)) = (coalesce, self.undo.last_mut())
            && last.coalesce == Some(key) && last.ids() == entry.ids() {
                for (slot, new) in last.nodes.iter_mut().zip(entry.nodes) {
                    slot.2 = new.2;
                }
                for (slot, new) in last.edges.iter_mut().zip(entry.edges) {
                    slot.2 = new.2;
                }
                return true;
            }
        self.undo.push(entry);
        if self.undo.len() > MAX_ENTRIES {
            self.undo.remove(0);
        }
        true
    }

    /// Abandons the open transaction, restoring every touched item.
    pub fn rollback(&mut self, scene: &mut Scene) {
        if !self.tx_open {
            return;
        }
        self.tx_open = false;
        for (id, before) in std::mem::take(&mut self.tx_nodes) {
            put(&mut scene.nodes, id, before);
        }
        for (id, before) in std::mem::take(&mut self.tx_edges) {
            put(&mut scene.edges, id, before);
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Applies the last entry's befores. Returns the ids it touched.
    pub fn undo(&mut self, scene: &mut Scene) -> Option<Vec<u32>> {
        let entry = self.undo.pop()?;
        apply(scene, &entry, false);
        let ids = entry.ids();
        self.redo.push(entry);
        Some(ids)
    }

    pub fn redo(&mut self, scene: &mut Scene) -> Option<Vec<u32>> {
        let entry = self.redo.pop()?;
        apply(scene, &entry, true);
        let ids = entry.ids();
        self.undo.push(entry);
        Some(ids)
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.tx_open = false;
        self.tx_nodes.clear();
        self.tx_edges.clear();
    }
}

fn put<T>(map: &mut std::collections::HashMap<u32, T>, id: u32, v: Option<T>) {
    match v {
        Some(v) => {
            map.insert(id, v);
        }
        None => {
            map.remove(&id);
        }
    }
}

fn apply(scene: &mut Scene, entry: &Entry, forward: bool) {
    for (id, before, after) in &entry.nodes {
        put(&mut scene.nodes, *id, if forward { after.clone() } else { before.clone() });
    }
    for (id, before, after) in &entry.edges {
        put(&mut scene.edges, *id, if forward { after.clone() } else { before.clone() });
    }
    scene.sync_edges();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_roundtrip() {
        let mut scene = Scene::default();
        let mut h = History::new(true);
        h.begin();
        h.touch_node(&scene, 1);
        scene.nodes.insert(1, Node { id: 1, w: 10.0, ..Default::default() });
        assert!(h.commit(&scene, None));

        h.begin();
        h.touch_node(&scene, 1);
        scene.nodes.get_mut(&1).unwrap().x = 50.0;
        h.commit(&scene, None);

        h.undo(&mut scene);
        assert_eq!(scene.nodes[&1].x, 0.0);
        h.undo(&mut scene);
        assert!(scene.nodes.is_empty());
        h.redo(&mut scene);
        h.redo(&mut scene);
        assert_eq!(scene.nodes[&1].x, 50.0);
    }

    #[test]
    fn coalesces_same_key() {
        let mut scene = Scene::default();
        scene.nodes.insert(1, Node { id: 1, opacity: 1.0, ..Default::default() });
        let mut h = History::new(true);
        for v in [0.9, 0.8, 0.7] {
            h.begin();
            h.touch_node(&scene, 1);
            scene.nodes.get_mut(&1).unwrap().opacity = v;
            h.commit(&scene, Some("opacity"));
        }
        h.undo(&mut scene);
        assert_eq!(scene.nodes[&1].opacity, 1.0);
        assert!(!h.can_undo());
    }
}

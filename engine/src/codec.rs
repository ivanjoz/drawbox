//! Persistence: `colbin` binary (hybrid row-columnar — 8+ nodes/edges are
//! transposed into bit-packed columns) plus Base64URL and debug JSON.

use crate::state::{Edge, ImageFile, Node, Scene};
use colbin::Colbin;
use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u8 = 1;

#[derive(Colbin, Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct DrawBoxDocument {
    #[cb(1)]
    pub version: u8,
    #[cb(2)]
    pub nodes: Vec<Node>,
    #[cb(3)]
    pub edges: Vec<Edge>,
    /// Pictures shown by image nodes (only the ones still referenced).
    #[cb(4)]
    pub files: Vec<ImageFile>,
}

impl DrawBoxDocument {
    pub fn from_scene(scene: &Scene) -> Self {
        let mut nodes: Vec<Node> = scene.nodes.values().cloned().collect();
        let mut edges: Vec<Edge> = scene.edges.values().cloned().collect();
        // Deterministic output: same scene, same bytes.
        nodes.sort_by_key(|n| n.id);
        edges.sort_by_key(|e| e.id);
        let mut ids: Vec<&String> =
            nodes.iter().filter(|n| n.kind().uses_file()).map(|n| &n.image).collect();
        ids.sort();
        ids.dedup();
        let files = ids.into_iter().filter_map(|id| scene.files.get(id).cloned()).collect();
        DrawBoxDocument { version: SCHEMA_VERSION, nodes, edges, files }
    }

    pub fn into_scene(self) -> Result<Scene, String> {
        if self.version > SCHEMA_VERSION {
            return Err(format!(
                "document schema v{} is newer than this engine (v{SCHEMA_VERSION})",
                self.version
            ));
        }
        let mut scene = Scene::default();
        let mut max_id = 0;
        for n in self.nodes {
            max_id = max_id.max(n.id);
            scene.nodes.insert(n.id, n);
        }
        for e in self.edges {
            max_id = max_id.max(e.id);
            scene.edges.insert(e.id, e);
        }
        if scene.nodes.keys().any(|id| scene.edges.contains_key(id)) || scene.exists(0) {
            return Err("document has an invalid or duplicated item id".into());
        }
        scene.next_id = max_id + 1;
        scene.files = self.files.into_iter().map(|f| (f.id.clone(), f)).collect();
        scene.sync_edges();
        Ok(scene)
    }

    pub fn to_colbin(&self) -> Vec<u8> {
        self.encode()
    }

    pub fn from_colbin(bytes: &[u8]) -> Result<Self, String> {
        if bytes.is_empty() {
            return Err("empty colbin payload".into());
        }
        Self::decode(bytes).map_err(|e| format!("colbin decode failed: {e}"))
    }
}

const B64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Base64URL without padding.
pub fn base64url_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        let chars = chunk.len() + 1;
        for i in 0..chars {
            out.push(B64URL[(n >> (18 - 6 * i) & 63) as usize] as char);
        }
    }
    out
}

/// Decodes Base64URL; also accepts standard Base64 (`+/`), padding and
/// whitespace, so a pasted snippet from anywhere loads.
pub fn base64url_decode(s: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let mut acc: u32 = 0;
    let mut bits = 0;
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            b'=' | b' ' | b'\n' | b'\r' | b'\t' => continue,
            _ => return Err(format!("invalid base64 character {:?}", c as char)),
        };
        acc = acc << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Ok(out)
}

/// `#[serde(with)]` helper: bytes as a Base64URL string (debug JSON).
pub mod serde_base64 {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(data: &[u8], s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&super::base64url_encode(data))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let s = String::deserialize(d)?;
        super::base64url_decode(&s).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::NodeKind;

    fn sample_scene(n: u32) -> Scene {
        let mut s = Scene::default();
        for i in 1..=n {
            s.nodes.insert(
                i,
                Node {
                    id: i,
                    kind: (i % 3) as u8,
                    x: i as f32 * 10.5,
                    y: -3.25,
                    w: 160.0,
                    h: 80.0,
                    stroke_color: 0x1e1e1eff,
                    stroke_width: 2.0,
                    opacity: 1.0,
                    label: format!("Node {i}"),
                    font_size: 20.0,
                    points: if i == 2 { vec![0, 65535, 32000, 100] } else { vec![] },
                    cells: if i == 3 { vec!["Id".into(), String::new(), "ñandú".into(), "2".into()] } else { vec![] },
                    col_widths: if i == 3 { vec![0.25, 0.75] } else { vec![] },
                    row_heights: if i == 3 { vec![0.5, 0.5] } else { vec![] },
                    ..Default::default()
                },
            );
        }
        let id = n + 1;
        s.edges.insert(
            id,
            Edge {
                id,
                start_node_id: 1,
                start_nx: 1.0,
                start_ny: 0.5,
                end_x: 400.0,
                end_y: 12.0,
                stroke_color: 0xff0000ff,
                stroke_width: 2.0,
                opacity: 1.0,
                label: "yes".into(),
                ..Default::default()
            },
        );
        s.next_id = id + 1;
        s.sync_edges();
        s
    }

    #[test]
    fn colbin_roundtrip_row_and_table() {
        // 3 nodes stays row-wise; 20 crosses colbin's table threshold.
        for n in [3, 20] {
            let doc = DrawBoxDocument::from_scene(&sample_scene(n));
            let bytes = doc.to_colbin();
            let back = DrawBoxDocument::from_colbin(&bytes).unwrap();
            assert_eq!(back, doc, "roundtrip with {n} nodes");
            let json = serde_json::to_string(&doc).unwrap();
            assert!(bytes.len() < json.len() / 2, "{} bytes vs json {}", bytes.len(), json.len());
        }
    }

    #[test]
    fn base64url_roundtrip() {
        for len in 0..40 {
            let data: Vec<u8> = (0..len).map(|i| (i * 37 + 11) as u8).collect();
            let enc = base64url_encode(&data);
            assert!(!enc.contains('=') && !enc.contains('+') && !enc.contains('/'));
            assert_eq!(base64url_decode(&enc).unwrap(), data);
        }
        assert_eq!(base64url_decode("aGVsbG8=").unwrap(), b"hello");
    }

    #[test]
    fn images_roundtrip_and_unreferenced_files_are_dropped() {
        let mut s = sample_scene(3);
        let png = vec![0x89, b'P', b'N', b'G', 0, 1, 2, 3, 255];
        let id = ImageFile::content_id(&png);
        s.files.insert(id.clone(), ImageFile { id: id.clone(), mime: "image/png".into(), data: png });
        s.files.insert("orphan".into(), ImageFile { id: "orphan".into(), mime: "image/png".into(), data: vec![1] });
        let nid = s.next_id;
        s.nodes.insert(nid, Node { id: nid, kind: NodeKind::Image as u8, w: 64.0, h: 32.0, image: id.clone(), ..Default::default() });
        s.next_id += 1;

        let doc = DrawBoxDocument::from_scene(&s);
        assert_eq!(doc.files.len(), 1, "only the referenced file is saved");
        let back = DrawBoxDocument::from_colbin(&doc.to_colbin()).unwrap();
        assert_eq!(back, doc);
        let json: DrawBoxDocument = serde_json::from_str(&serde_json::to_string(&doc).unwrap()).unwrap();
        assert_eq!(json, doc);
        let scene = back.into_scene().unwrap();
        assert_eq!(scene.files[&id].data, s.files[&id].data);
        assert_eq!(scene.nodes[&nid].image, id);
    }

    #[test]
    fn rejects_garbage() {
        assert!(DrawBoxDocument::from_colbin(&[]).is_err());
        assert!(DrawBoxDocument::from_colbin(&[0xff, 0x00, 0x13]).is_err());
    }
}

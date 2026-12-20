// A small starter flowchart, authored as DrawBox JSON and converted to colbin.
import { Engine, loadEngine } from './lib';

const base = {
  stroke_color: 0x1e1e1eff,
  stroke_width: 2,
  stroke_style: 0,
  sloppiness: 0,
  opacity: 1,
};

function node(id: number, kind: number, x: number, y: number, w: number, h: number, label: string, fill: number, z = id) {
  return { ...base, id, kind, x, y, w, h, fill_color: fill, rounded: true, z_index: z, label, font_size: 20, points: [] };
}

function edge(
  id: number,
  from: number,
  fromAnchor: [number, number],
  to: number,
  toAnchor: [number, number],
  label = '',
  routing = 0,
) {
  return {
    ...base,
    id,
    kind: 0,
    start_x: 0,
    start_y: 0,
    end_x: 0,
    end_y: 0,
    start_node_id: from,
    start_nx: fromAnchor[0],
    start_ny: fromAnchor[1],
    end_node_id: to,
    end_nx: toAnchor[0],
    end_ny: toAnchor[1],
    routing,
    label,
    z_index: id,
    font_size: 16,
  };
}

const GREEN = 0xb2f2bbff;
const BLUE = 0xa5d8ffff;
const YELLOW = 0xffec99ff;
const RED = 0xffc9c9ff;
const TOP: [number, number] = [0.5, 0];
const BOTTOM: [number, number] = [0.5, 1];
const LEFT: [number, number] = [0, 0.5];
const RIGHT: [number, number] = [1, 0.5];

const SAMPLE = {
  version: 1,
  nodes: [
    { ...node(20, 3, 214, -80, 175, 35, 'Order flow', 0), font_size: 28, fill_color: 0 },
    node(1, 2, 220, 0, 160, 70, 'Start', GREEN),
    node(2, 0, 200, 130, 200, 80, 'Receive order', BLUE),
    node(3, 1, 210, 270, 180, 130, 'In stock?', YELLOW),
    node(4, 0, 200, 470, 200, 80, 'Ship order', BLUE),
    node(5, 0, 520, 295, 180, 80, 'Backorder items', RED),
    node(6, 2, 220, 620, 160, 70, 'End', GREEN),
  ],
  edges: [
    edge(7, 1, BOTTOM, 2, TOP),
    edge(8, 2, BOTTOM, 3, TOP),
    edge(9, 3, BOTTOM, 4, TOP, 'yes'),
    edge(10, 3, RIGHT, 5, LEFT, 'no'),
    edge(11, 4, BOTTOM, 6, TOP),
    edge(12, 5, BOTTOM, 4, RIGHT, 'restocked', 2),
  ],
};

export async function sampleDocument(): Promise<string> {
  await loadEngine();
  const e = new Engine();
  try {
    e.import_json(JSON.stringify(SAMPLE));
    return e.export_colbin_base64();
  } finally {
    e.free();
  }
}

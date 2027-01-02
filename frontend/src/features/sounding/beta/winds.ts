import type { SoundingPlot, Wind, WindName } from "../../../types/soundingPlot";
import type { HodographOptions } from "../../../types/soundingView";
import { type Drawing } from "./drawing";

const bands = [1, 3, 6, 9, 12] as const;

export function windColor(d: Drawing, height: number | null, ground: number | null | undefined) {
  if (height == null || ground == null || height < ground) return d.ink;
  const index = bands.findIndex(km => height - ground <= km * 1000);
  return d.layers[index === -1 ? bands.length - 1 : index] ?? d.ink;
}

export function windGeometry(data: SoundingPlot, options: HodographOptions, winter: boolean, range?: number) {
  const filter = options.vectors ?? (winter ? "none" : "all");
  const names: WindName[] = filter === "all" ? ["right", "left", "mean", "upshear", "downshear"] :
    filter === "movers" ? ["right", "left"] : filter === "none" ? [] : [filter];
  const levels = data.levels.filter(l => l.wind && l.pressure >= (options.topPressure ?? 150));
  const winds: Wind[] = [[0, 0]];
  for (const l of levels) if (l.wind) winds.push(l.wind);
  for (const name of names) { const v = data.vectors[name]; if (v) winds.push(v); }
  // Winter layer means are fixed reference points, like the AGL marks on
  // the trace. The vector switch controls the storm-motion arrows.
  const means: { name: "PBL" | "DGZ"; wind: Wind }[] = [];
  if (winter && data.winter) {
    if (data.winter.pblWind) means.push({ name: "PBL", wind: data.winter.pblWind });
    if (data.winter.growthWind) means.push({ name: "DGZ", wind: data.winter.growthWind });
    for (const mark of means) winds.push(mark.wind);
  }
  const mover = names.includes("right") && data.vectors.right ? "right" :
    filter === "left" && data.vectors.left ? "left" : null;
  if (mover && data.inflow) for (const w of data.inflowWinds) if (w) winds.push(w);
  const frame = options.frame ?? "fit";
  const center = frame === "origin" || range ? [0, 0] : frame === "fit" ? null : data.vectors[frame];
  const axis = (i: 0 | 1) => {
    const column = winds.map(w => w[i]);
    return center?.[i] ?? (Math.min(...column) + Math.max(...column)) / 2;
  };
  const u = axis(0), v = axis(1);
  const extent = Math.max(...winds.map(w => Math.max(Math.abs(w[0] - u), Math.abs(w[1] - v))));
  const radius = range ?? Math.max(30, extent + 7);
  const scale = 222 / radius;
  const px = (w: number) => 250 + (w - u) * scale;
  const py = (w: number) => 344 - (w - v) * scale;
  return { names, means, levels, extent, radius, scale, px, py, mover } as const;
}

export function drawInflowRays(d: Drawing, data: SoundingPlot, geo: ReturnType<typeof windGeometry>) {
  const { mover, px, py } = geo;
  const storm = mover && data.vectors[mover];
  if (!storm || !data.inflow) return [];
  const [base, cap, half] = data.inflowWinds;
  const x = px(storm[0]), y = py(storm[1]);
  const marks: Place[] = [];
  // Reserve the strokes as well as their endpoints. A label has 7 px of
  // clearance, so points at most 12 px apart cover the whole line.
  const reserve = (ax: number, ay: number, bx: number, by: number) => {
    const count = Math.max(1, Math.ceil(Math.hypot(bx - ax, by - ay) / 12));
    for (let i = 1; i <= count; ++i) {
      marks.push({ x: ax + (bx - ax) * i / count, y: ay + (by - ay) * i / count });
    }
  };
  // Distinguish the base from the cap without an extra legend. The chord
  // runs from the surface to the measured 500 m wind, never to the cap.
  for (const [wind, dashed] of [[base, false], [cap, true]] as const) {
    if (!wind) continue;
    const bx = px(wind[0]), by = py(wind[1]);
    if (dashed) d.c.setLineDash([7, 5]);
    d.line(x, y, bx, by, d.inflow, dashed ? 1.9 : 2.5);
    if (dashed) d.c.setLineDash([]);
    d.circle(bx, by, 4.2, d.inflow, 1.8);
    reserve(x, y, bx, by);
  }
  if (base && half) {
    const hx = px(half[0]), hy = py(half[1]);
    d.line(px(base[0]), py(base[1]), hx, hy, d.descent, 2.4);
    d.circle(hx, hy, 4, d.descent, 2);
    reserve(px(base[0]), py(base[1]), hx, hy);
  }
  return marks;
}

export function drawWinds(d: Drawing, data: SoundingPlot, geo: ReturnType<typeof windGeometry>) {
  const { c, line, text, circle, clip, grid, paper, ink, label, layers } = d;
  const { px, py, names, levels, radius, scale } = geo;
  const ox = px(0), oy = py(0);
  clip(15, 97, 470, 494);
  if (d.light) d.rect(15, 97, 470, 494, d.plot);
  const step = radius > 120 ? 40 : radius > 65 ? 20 : 10;
  for (let a = 0; a < Math.PI; a += Math.PI / 6) {
    c.globalAlpha = 0.5; const dx = Math.cos(a) * 700, dy = Math.sin(a) * 700;
    line(ox - dx, oy - dy, ox + dx, oy + dy);
  }
  c.globalAlpha = 1;
  line(ox, 97, ox, 591, label); line(15, oy, 485, oy, label);
  const speeds: number[] = [];
  for (let r = step; r < 3 * radius && r <= 1600; r += step) {
    const minor = d.light && r % (2 * step) !== 0;
    circle(ox, oy, r * scale, minor ? grid + "a6" : grid, minor ? 1 : 1.1);
    if (px(r) > 26 && px(r) < 470 && oy > 96 && oy < 561) speeds.push(r);
  }
  type Tag = { x: number; y: number; value: string; color: string; layer: boolean; motion?: string | null; ring?: number };
  const tags: Tag[] = [];
  for (const { name, wind } of geo.means) {
    const pbl = name === "PBL";
    tags.push({ x: px(wind[0]), y: py(wind[1]), value: name, color: pbl ? d.lift : d.water, layer: true, ring: pbl ? 6 : 9 });
  }
  const labels = { right: "RM", left: "LM", mean: "MW", upshear: "UP", downshear: "DN" };
  for (const name of names) {
    const wind = data.vectors[name];
    if (!wind) continue;
    const primary = name === geo.mover;
    const motion = primary ? data.flow[name] : null;
    tags.push({ x: px(wind[0]), y: py(wind[1]), value: labels[name], color: primary ? d.inflow : ink, layer: false, motion });
  }
  const ground = data.levels[0]?.height;
  for (const [i, b] of levels.entries()) {
    const a = levels[i - 1];
    if (!a?.wind || !b.wind) continue;
    let ax = px(a.wind[0]), ay = py(a.wind[1]);
    const bx = px(b.wind[0]), by = py(b.wind[1]);
    if (ground == null || a.height == null || b.height == null || b.height <= a.height) {
      line(ax, ay, bx, by, ink, 4.3);
      continue;
    }
    // Split each drawn segment at the same pixel as its height marker, even on sparse grids.
    for (const [index, km] of bands.entries()) {
      const level = ground + km * 1000;
      if (level <= a.height || level > b.height) continue;
      const f = (level - a.height) / (b.height - a.height);
      const x = px(a.wind[0]) * (1 - f) + bx * f;
      const y = py(a.wind[1]) * (1 - f) + by * f;
      const color = layers[index] ?? ink;
      line(ax, ay, x, y, color, 4.3);
      tags.push({ x, y, value: String(km) + " km", color, layer: true });
      ax = x; ay = y;
    }
    line(ax, ay, bx, by, windColor(d, b.height, ground), 4.3);
  }
  const points = levels.flatMap(({ wind }) => wind ? [{ x: px(wind[0]), y: py(wind[1]) }] : []);
  points.push(...drawInflowRays(d, data, geo));
  const occupied: Box[] = [];
  for (const speed of speeds) {
    const x = px(speed);
    const y = [oy + 14, oy - 14, oy + 28, oy - 28].find(cy => cy > 104 && cy < 584 &&
      !tags.some(p => Math.abs(p.x - x) < 22 && Math.abs(p.y - cy) < 18) &&
      !points.some(p => Math.abs(p.x - x) < 14 && Math.abs(p.y - cy) < 12));
    if (y === undefined) continue;
    occupied.push({ x, y, half: 12 });
    text(String(speed), x, y, 13, label, 500, "center");
  }
  const marks = [...tags, ...points];
  for (const tag of tags) {
    const { x, y, value, color, layer, motion } = tag;
    if (x < 15 || x > 485 || y < 97 || y > 591) continue;
    let half = motion ? 43 : layer ? 24 : 13;
    let pos = findLabelSpace(x, y, half, marks, occupied);
    if (!pos && motion) {
      half = 13;
      pos = findLabelSpace(x, y, half, marks, occupied);
    }
    if (pos) {
      occupied.push({ ...pos, half });
      if (Math.abs(pos.y - y) > 12 || Math.abs(pos.x - x) > half + 16) {
        const dx = Math.min(half, Math.max(-half, x - pos.x));
        const dy = Math.min(10, Math.max(-10, y - pos.y));
        line(x, y, pos.x + dx, pos.y + dy, color, 1.1);
      }
      const title = motion && half > 13 ? value + " " + motion : value;
      text(title, pos.x, pos.y, layer || motion ? 15 : 14, color, 650, "center", 2 * half);
    }
    if (tag.ring) {
      circle(x, y, tag.ring, color, 2.3);
    } else if (motion) {
      circle(x, y, 6, color, 2, paper);
      circle(x, y, 1.5, color, 1, color);
    } else circle(x, y, layer ? 3.6 : 4.3, layer ? paper : ink, 1.6, layer ? color : paper);
  }
  c.restore();
}

type Place = { x: number; y: number };
type Box = Place & { half: number };

function findLabelSpace(x: number, y: number, half: number, marks: readonly Place[], boxes: readonly Box[]) {
  const side = x < 250 ? -1 : 1;
  const direction = y < 344 ? -1 : 1;
  for (const offset of [0, 22, 44, 66, 88]) {
    for (const dy of offset ? [offset * direction, -offset * direction] : [0]) {
      for (const dx of [side * (half + 11), -side * (half + 11), 0]) {
        const tx = x + dx, ty = y + dy;
        if (tx - half < 18 || tx + half > 482 || ty < 109 || ty > 579) continue;
        if (marks.some(p => Math.abs(p.x - tx) < half + 7 && Math.abs(p.y - ty) < 15)) continue;
        if (boxes.some(p => Math.abs(p.x - tx) < half + p.half + 4 && Math.abs(p.y - ty) < 22)) continue;
        return { x: tx, y: ty };
      }
    }
  }
  return null;
}

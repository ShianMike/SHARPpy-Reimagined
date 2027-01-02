import type { SoundingPlot } from "../../../types/soundingPlot";
import { fmt, type Drawing } from "./drawing";
import type { Axis } from "./profileAxes";

export function hailComparison(d: Drawing, data: SoundingPlot, axis: Axis) {
  const { line, text, mono, ink, label, grid } = d;
  const s = data.severe, ship = data.metrics.ship;
  const px = (value: number) => 655 + 352 * (value - axis.min) / (axis.max - axis.min);
  d.heading("Significant Hail", 546, 1250);
  text("SHIP", 948, 1251, 17, label, 600, "right");
  mono(fmt(ship, 1), 1022, 1250, 23, ink);
  for (const t of axis.ticks) {
    const x = px(t);
    line(x, 1280, x, 1373, grid + "9e");
    mono(String(t), x, 1399, 16, label, "center");
  }
  for (const [i, [name, [low, q1, q3, high]]] of s.shipRanges.entries()) {
    const y = 1300 + i * 51, color = i === 0 ? d.lift : d.temp;
    text(name.replace("<=", "≤").replace(">=", "≥").replace('"', " in"), 546, y, 18, color, 600);
    line(px(low), y, px(q1), y, color, 2);
    line(px(q3), y, px(high), y, color, 2);
    for (const edge of [low, high]) line(px(edge), y - 8, px(edge), y + 8, color, 1.7);
    d.rect(px(q1), y - 13, px(q3) - px(q1), 26, color + "3b");
    d.c.strokeStyle = color; d.c.lineWidth = 1.8;
    d.c.strokeRect(px(q1), y - 13, px(q3) - px(q1), 26);
  }
  if (ship !== null) {
    const x = px(ship);
    line(x, 1277, x, 1376, ink, 2.5);
    d.circle(x, 1277, 4, ink, 1, ink);
  }
}

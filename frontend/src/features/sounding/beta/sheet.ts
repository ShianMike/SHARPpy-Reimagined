import type { UnitPreferences } from "../../../lib/displayUnits";
import type { SoundingPlot } from "../../../types/soundingPlot";
import type { SoundingColorStyle, SoundingSummary, RenderChoice } from "../../../types/soundings";
import type { ViewRequest } from "../../../types/soundingView";
import { header } from "./header";
import { drawing, W, sheetHeight, side, type SkewGeometry } from "./drawing";
import { severeCharts } from "./heightCharts";
import type { ProfileAxes } from "./profileAxes";
import { lowerTable, parcelTable, windTable } from "./tables";
import { winterTable } from "./winter";
import { drawThermal } from "./thermal";
import { drawWinds, windGeometry } from "./winds";

export interface SheetOptions {
  summary: SoundingSummary; view: ViewRequest; choice: RenderChoice; style: SoundingColorStyle;
  temperature: UnitPreferences["temperature"];
  axes?: ProfileAxes;
}

export function drawSheet(c: CanvasRenderingContext2D, data: SoundingPlot, options: SheetOptions, skew: SkewGeometry) {
  const d = drawing(c, options.style, options.temperature);
  const { line, rect, paper } = d;
  c.lineCap = "round"; c.lineJoin = "round";
  const winter = options.view.mode === "winter";
  rect(0, 0, W, sheetHeight(winter), paper);
  header(d, data, options);
  const row = data.parcels.find(p => p.key === options.choice);
  if (!row) throw new Error("The selected ascent is unavailable.");
  drawThermal(d, data, row, winter, skew);
  c.save();
  c.translate(side, 0);
  line(0, 118, 0, 873);
  const geo = windGeometry(data, options.view.hodograph ?? {}, winter, options.view.animationRange);
  drawWinds(d, data, geo);
  windTable(d, data, winter);
  if (winter) winterTable(d, data);
  else parcelTable(d, data.parcels, options.choice);
  c.restore();
  lowerTable(d, data, winter);
  if (!winter) severeCharts(d, data, options.view.hodograph?.vectors === "left" ? 2 : 1, options.axes);
  return geo;
}

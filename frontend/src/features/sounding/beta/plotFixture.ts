import sample from "@contracts/public/soundings/plot.example.json";
import { vi } from "vitest";
import { parseSoundingPlot } from "../../../lib/contracts/soundingPlot";
import { temperatureScale, type Drawing } from "./drawing";

export const data = parseSoundingPlot(sample);
export const parsed = (overrides: Record<string, unknown>) => parseSoundingPlot({ profile: { ...sample.profile, ...overrides } });
export const layerInk = () => ({
  temperature: temperatureScale("source"),
  line: vi.fn<Drawing["line"]>(), rect: vi.fn<Drawing["rect"]>(),
  text: vi.fn<Drawing["text"]>(), mono: vi.fn<Drawing["mono"]>(), heading: vi.fn<Drawing["heading"]>(), circle: vi.fn<Drawing["circle"]>(),
  c: { setLineDash: vi.fn(), save: vi.fn(), restore: vi.fn(), rotate: vi.fn(), translate: vi.fn(),
    beginPath: vi.fn(), moveTo: vi.fn(), lineTo: vi.fn(), closePath: vi.fn(), fill: vi.fn(),
    strokeRect: vi.fn(), stroke: vi.fn(), fillStyle: "" },
  plot: "plot", light: false,
  inflow: "inflow", descent: "descent",
  layers: ["temp", "lift", "dew", "water", "high"],
  label: "label", ink: "ink", temp: "temp", dew: "dew", water: "water", high: "high", grid: "grid", lift: "lift", paper: "paper",
});

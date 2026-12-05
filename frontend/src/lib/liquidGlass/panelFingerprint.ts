// Allocation-free panel fingerprints replacing per-frame string keys in the glass renderer.

import { MAX_LIQUID_PANELS } from "./shaders";
import type { LiquidPanelSnapshot } from "./surfaceCollector";

const FINGERPRINT_FIELDS = 6;

function quantize(value: number, scale: number): number {
  const scaled = Math.round(value * scale);
  return Number.isNaN(scaled) ? 0 : scaled / scale;
}

export interface FrameOptionsKey {
  width: number;
  height: number;
  backdropVersion: number;
  dpr: number;
  darkMode: boolean;
  quality: number;
  keyFillAngle: number;
}

export interface BackdropOptionsKey {
  dpr: number;
  quality: number;
  r: number;
  g: number;
  b: number;
}

export function frameOptionsEqual(a: FrameOptionsKey, b: FrameOptionsKey): boolean {
  return a.width === b.width && a.height === b.height && a.backdropVersion === b.backdropVersion && a.dpr === b.dpr
    && a.darkMode === b.darkMode && a.quality === b.quality && Object.is(a.keyFillAngle, b.keyFillAngle);
}

export function backdropOptionsEqual(a: BackdropOptionsKey, b: BackdropOptionsKey): boolean {
  return a.dpr === b.dpr && a.quality === b.quality && a.r === b.r && a.g === b.g && a.b === b.b;
}

export class PanelFingerprint {
  private readonly values = new Float64Array(MAX_LIQUID_PANELS * FINGERPRINT_FIELDS);
  private readonly elevations = new Float64Array(MAX_LIQUID_PANELS);
  private count = -1;

  matches(panels: readonly LiquidPanelSnapshot[]): boolean {
    if (panels.length !== this.count) return false;
    for (let i = 0; i < panels.length; i += 1) {
      const p = panels[i];
      if (p === undefined) return false;
      const base = i * FINGERPRINT_FIELDS;
      if (quantize(p.cx, 100) !== this.values[base]) return false;
      if (quantize(p.cy, 100) !== this.values[base + 1]) return false;
      if (quantize(p.halfW, 100) !== this.values[base + 2]) return false;
      if (quantize(p.halfH, 100) !== this.values[base + 3]) return false;
      if (quantize(p.radius, 100) !== this.values[base + 4]) return false;
      if (quantize(p.opacity, 10000) !== this.values[base + 5]) return false;
      if (p.elevation !== this.elevations[i]) return false;
    }
    return true;
  }

  update(panels: readonly LiquidPanelSnapshot[]): void {
    this.count = panels.length;
    for (let i = 0; i < panels.length; i += 1) {
      const p = panels[i];
      if (p === undefined) continue;
      const base = i * FINGERPRINT_FIELDS;
      this.values[base] = quantize(p.cx, 100);
      this.values[base + 1] = quantize(p.cy, 100);
      this.values[base + 2] = quantize(p.halfW, 100);
      this.values[base + 3] = quantize(p.halfH, 100);
      this.values[base + 4] = quantize(p.radius, 100);
      this.values[base + 5] = quantize(p.opacity, 10000);
      this.elevations[i] = p.elevation;
    }
  }

  reset(): void { this.count = -1; }
}

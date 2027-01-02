import { useCallback, useLayoutEffect, useRef, useState } from "react";
import { useSoundingStore } from "../../stores/soundingStore";
import type { SoundingView } from "../../types/soundingView";

export interface ZoomAnchor {
  x: number;
  y: number;
  clientX: number;
  clientY: number;
}

export function useSoundingZoom(data: SoundingView | undefined, compact: boolean, clearInspection: () => void) {
  const viewport = useRef<HTMLDivElement>(null);
  const frame = useRef<HTMLDivElement>(null);
  const anchor = useRef<ZoomAnchor | null>(null);
  const zoom = useSoundingStore((state) => state.zoom);
  const setZoom = useSoundingStore((state) => state.setZoom);
  const [size, setSize] = useState({ width: 0, height: 0 });
  const ratio = window.devicePixelRatio || 1;
  const inset = compact ? 0 : 24;
  const width = data === undefined ? 1 : Math.max(1, size.width - inset) / data.width;
  const height = data === undefined ? 1 : Math.max(1, size.height - inset) / data.height;
  const minimum = Math.min(width, height, (compact ? 1 : 0.1) / ratio);
  const fitWidth = zoom === "width";
  const bounds = zoom === "plot" && data?.inspection.levels.length ? data.inspection.bounds : null;
  const fit = Math.min(1 / ratio, width, fitWidth ? Infinity : height);
  const scale = typeof zoom === "number" ? Math.max(minimum, zoom / ratio)
    : bounds === null ? fit : Math.max(minimum, Math.min(2 / ratio,
      0.94 * width / (bounds.right - bounds.left), 0.94 * height / (bounds.bottom - bounds.top)));

  useLayoutEffect(() => {
    const element = viewport.current;
    if (element === null) return;
    const measure = (): void => {
      if (!compact) clearInspection();
      setSize({ width: element.clientWidth, height: element.clientHeight });
    };
    let pending: number | null = null;
    const observer = new ResizeObserver(() => {
      pending ??= requestAnimationFrame(() => { pending = null; measure(); });
    });
    measure();
    // Image scrollbars must not change the box used to fit that same image.
    observer.observe(element, { box: "border-box" });
    return () => { observer.disconnect(); if (pending !== null) cancelAnimationFrame(pending); };
  }, [clearInspection, compact]);

  const panTo = useCallback((x: number, y: number): void => {
    const element = viewport.current;
    if (element === null) return;
    element.scrollLeft = x;
    element.scrollTop = y;
  }, []);
  const align = useCallback((focus: ZoomAnchor): void => {
    const view = viewport.current;
    if (view === null || frame.current === null) return;
    const bounds = frame.current.getBoundingClientRect();
    panTo(view.scrollLeft + bounds.left + focus.x * bounds.width - focus.clientX,
      view.scrollTop + bounds.top + focus.y * bounds.height - focus.clientY);
  }, [panTo]);
  const zoomTo = useCallback((value: number, focus?: ZoomAnchor): void => {
    const next = Math.max(minimum, Math.min(2 / ratio, value));
    if (next === scale) {
      if (focus !== undefined) align(focus);
      return;
    }
    const bounds = frame.current?.getBoundingClientRect();
    const view = viewport.current?.getBoundingClientRect();
    if (focus !== undefined) anchor.current = focus;
    else if (compact && bounds?.width && bounds.height && view !== undefined) {
      const clientX = view.left + view.width / 2, clientY = view.top + view.height / 2;
      anchor.current = { x: (clientX - bounds.left) / bounds.width, y: (clientY - bounds.top) / bounds.height, clientX, clientY };
    }
    setZoom(Math.min(2, next * ratio));
  }, [align, compact, minimum, ratio, scale, setZoom]);

  // Keep the same piece of the plot beneath the fingers (or the view centre).
  useLayoutEffect(() => {
    const focus = anchor.current;
    anchor.current = null;
    if (focus !== null) align(focus);
  }, [align, scale]);

  useLayoutEffect(() => {
    const view = viewport.current;
    if (bounds === null || view === null) return;
    const { left, right, top, bottom } = bounds;
    const rect = view.getBoundingClientRect();
    align({
      x: (left + right) / 2, y: (top + bottom) / 2,
      clientX: rect.left + view.clientWidth / 2, clientY: rect.top + view.clientHeight / 2,
    });
  }, [align, bounds, scale, size]);
  const fitPlot = (): void => { clearInspection(); setZoom("plot"); };

  const onFit = useCallback((nextFitWidth: boolean): void => {
    clearInspection();
    setZoom(nextFitWidth ? "width" : "all");
    panTo(0, 0);
  }, [clearInspection, panTo, setZoom]);
  return { viewport, frame, scale, ratio, fitted: zoom === "width" || zoom === "all", fitWidth, zoomTo, panTo, onFit, fitPlot };
}

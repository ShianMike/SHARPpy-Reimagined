// Registry of mounted Liquid Glass UI surfaces.

export type LiquidElevation = "chrome" | "floating" | "popover";

const surfaces = new Map<HTMLElement, LiquidElevation>();
const tokens = new WeakMap<HTMLElement, symbol>();
const listeners = new Set<() => void>();
let sizes: ResizeObserver | undefined;

function notify(): void {
  for (const listener of listeners) {
    listener();
  }
}

/** Registers a mounted surface element and returns an unregister cleanup callback. */
export function registerGlassSurface(element: HTMLElement, elevation: LiquidElevation): () => void {
  const token = Symbol("liquid-surface");
  const prev = surfaces.get(element);
  tokens.set(element, token);
  surfaces.set(element, elevation);
  if (prev === undefined) sizes?.observe(element, { box: "border-box" });
  if (prev !== elevation) {
    notify();
  }
  return () => {
    if (tokens.get(element) !== token) {
      return;
    }
    tokens.delete(element);
    if (surfaces.delete(element)) {
      sizes?.unobserve(element);
      notify();
    }
  };
}

/** Returns a read-only view of all currently registered surface elements. */
export function getRegisteredSurfaces(): ReadonlyMap<HTMLElement, LiquidElevation> {
  return surfaces;
}

/** Subscribes to surface registration, size and elevation changes. */
export function subscribeSurfaceRegistry(listener: () => void): () => void {
  // Wrapped text can resize a glass preview without changing its classes or
  // adding any elements. Watch the boxes only while WebGL is drawing them.
  if (listeners.size === 0 && typeof ResizeObserver === "function") {
    sizes = new ResizeObserver(notify);
    for (const element of surfaces.keys()) sizes.observe(element, { box: "border-box" });
  }
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
    if (listeners.size === 0) { sizes?.disconnect(); sizes = undefined; }
  };
}

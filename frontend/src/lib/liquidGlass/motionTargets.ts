// Relevance predicates shared by the glass host's mutation and motion listeners.

import { getRegisteredSurfaces } from "./surfaceRegistry";

const GLASS_SELECTOR = '[data-material="glass"], .glass, [data-popover], [data-popover-backdrop]';
const PAINT_TRANSITIONS = new Set([
  "color",
  "background-color",
  "border-color",
  "outline-color",
  "box-shadow",
  "fill",
  "stroke",
  "filter",
  "text-shadow",
  "caret-color",
]);
const CHILD_ONLY_TRANSITIONS = new Set(["opacity", "scale", "transform", "translate"]);

// Canvas/SVG subtrees and CSS-only tooltips repaint themselves and never change glass topology;
// unrelated DOM edits must not trigger a collection pass. No layout reads happen in here.
const inPaintSubtree = (el: Element): boolean =>
  el instanceof SVGElement ||
  el.tagName === "CANVAS" ||
  el.tagName === "SVG" ||
  el.closest('svg, [role="tooltip"], [data-sounding-level]') !== null;
const touchesGlass = (el: Element): boolean => el.closest(GLASS_SELECTOR) !== null || el.querySelector(GLASS_SELECTOR) !== null;
const touchesRegistered = (el: Element): boolean => {
  for (const surface of getRegisteredSurfaces().keys()) if (el.contains(surface)) return true;
  return false;
};
const hasRegistered = (el: Element): boolean => el instanceof HTMLElement && getRegisteredSurfaces().has(el);
const isGlassRootOrAncestor = (el: Element): boolean =>
  hasRegistered(el) || touchesRegistered(el) || el.matches(GLASS_SELECTOR) || el.querySelector(GLASS_SELECTOR) !== null;

export const isRelevantMotionTarget = (target: EventTarget | null): boolean =>
  target instanceof Element &&
  !inPaintSubtree(target) &&
  (hasRegistered(target) || touchesRegistered(target) || touchesGlass(target));
export const isPaintOnlyTransition = (event: Event): boolean =>
  event.type.startsWith("transition") &&
  "propertyName" in event &&
  typeof event.propertyName === "string" &&
  PAINT_TRANSITIONS.has(event.propertyName);
export const isGeometryTransition = (event: Event): boolean => {
  if (!(event.target instanceof Element) || !isRelevantMotionTarget(event.target) || isPaintOnlyTransition(event)) {
    return false;
  }
  if (
    event.type.startsWith("transition") &&
    "propertyName" in event &&
    typeof event.propertyName === "string" &&
    CHILD_ONLY_TRANSITIONS.has(event.propertyName)
  ) {
    return isGlassRootOrAncestor(event.target);
  }
  return true;
};
const relevantNode = (node: Node): boolean => node instanceof Element && !inPaintSubtree(node) && (touchesGlass(node) || touchesRegistered(node));
export const isRelevantMutation = (m: MutationRecord): boolean =>
  m.type === "attributes" ? isRelevantMotionTarget(m.target) : [...m.addedNodes, ...m.removedNodes].some(relevantNode);
export const classifyMutation = (m: MutationRecord): "dirty" | "probe" | null => {
  if (m.type === "attributes") {
    if (!(m.target instanceof Element) || !isRelevantMotionTarget(m.target)) return null;
    return isGlassRootOrAncestor(m.target) ? "dirty" : "probe";
  }
  let sawProbe = false;
  for (const node of [...m.addedNodes, ...m.removedNodes]) {
    if (!(node instanceof Element) || inPaintSubtree(node)) continue;
    if (isGlassRootOrAncestor(node)) return "dirty";
    if (touchesGlass(node)) sawProbe = true;
  }
  return sawProbe ? "probe" : null;
};

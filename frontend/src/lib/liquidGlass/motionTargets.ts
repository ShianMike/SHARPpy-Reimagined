// Relevance predicates shared by the glass host's mutation and motion listeners.

import { getRegisteredSurfaces } from "./surfaceRegistry";

const GLASS_SELECTOR = '[data-material="glass"], .glass, [data-popover], [data-popover-backdrop]';

// Canvas/SVG subtrees repaint themselves and never change glass topology; unrelated
// DOM edits must not trigger a collection pass. No layout reads happen in here.
const inPaintSubtree = (el: Element): boolean => el.tagName === "CANVAS" || el.tagName === "SVG" || el.closest("svg") !== null;
const touchesGlass = (el: Element): boolean => el.closest(GLASS_SELECTOR) !== null || el.querySelector(GLASS_SELECTOR) !== null;
const touchesRegistered = (el: Element): boolean => {
  for (const surface of getRegisteredSurfaces().keys()) if (el.contains(surface)) return true;
  return false;
};

export const isRelevantMotionTarget = (target: EventTarget | null): boolean =>
  target instanceof HTMLElement && !inPaintSubtree(target) &&
  (getRegisteredSurfaces().has(target) || touchesRegistered(target) || touchesGlass(target));
const relevantNode = (node: Node): boolean => node instanceof Element && !inPaintSubtree(node) && (touchesGlass(node) || touchesRegistered(node));
export const isRelevantMutation = (m: MutationRecord): boolean =>
  m.type === "attributes" ? isRelevantMotionTarget(m.target) : [...m.addedNodes, ...m.removedNodes].some(relevantNode);

const FOCUSABLE =
  'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), summary, [tabindex]:not([tabindex="-1"])';

const POPOVER_ANCHORS = new WeakMap<Element, HTMLElement>();

export function registerPopoverAnchor(element: Element, anchor: HTMLElement): void {
  POPOVER_ANCHORS.set(element, anchor);
}

export function popoverTrigger(anchor: HTMLElement | null): HTMLElement | null {
  return anchor !== null && anchor !== document.body && anchor !== document.documentElement ? anchor : null;
}

export function isFocusableVisible(item: HTMLElement, container: HTMLElement): boolean {
  if (item.tagName === "SUMMARY" && (!(item.parentElement instanceof HTMLDetailsElement) || item.parentElement.querySelector("summary") !== item)) return false;
  if (item.closest("[hidden], [inert]") !== null) return false;
  const closedDetails = item.closest("details:not([open])");
  if (closedDetails !== null && item.closest("summary")?.parentElement !== closedDetails) return false;
  for (let cur: HTMLElement | null = item; cur !== null && cur !== container; cur = cur.parentElement) {
    const style = getComputedStyle(cur);
    if (style.display === "none" || style.visibility === "hidden") return false;
  }
  return true;
}

export function focusables(container: HTMLElement): HTMLElement[] {
  return Array.from(container.querySelectorAll<HTMLElement>(FOCUSABLE))
    .filter((item) => item.tabIndex >= 0 && isFocusableVisible(item, container));
}

export function firstPopoverFocus(container: HTMLElement): HTMLElement | undefined {
  const auto = container.querySelector<HTMLElement>("[data-autofocus]:not([disabled])");
  if (auto !== null && isFocusableVisible(auto, container)) return auto;
  for (const item of container.querySelectorAll<HTMLElement>(FOCUSABLE)) {
    if (item.tabIndex >= 0 && isFocusableVisible(item, container)) return item;
  }
  return undefined;
}

export function isInsidePopoverTree(element: HTMLElement | null, anchor: HTMLElement | null, target: EventTarget | null): boolean {
  let node = target instanceof Node ? target : null;
  const visited = new Set<Node>();
  while (node !== null && !visited.has(node)) {
    visited.add(node);
    if (element?.contains(node) === true || popoverTrigger(anchor)?.contains(node) === true) return true;
    const popup = (node instanceof Element ? node : node.parentElement)?.closest("[data-popover]");
    node = popoverTrigger(popup == null ? null : POPOVER_ANCHORS.get(popup) ?? null);
  }
  return false;
}

export function isTopmostPopoverEscape(element: HTMLElement | null, event: globalThis.KeyboardEvent): boolean {
  if (event.key !== "Escape" || event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return false;
  const target = event.target instanceof Element ? event.target : null;
  if (target?.closest('[data-popover][data-open="true"]') !== null || element === null) return false;
  return Array.from(document.querySelectorAll<HTMLElement>('[data-popover][data-open="true"]')).at(-1) === element;
}

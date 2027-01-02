import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent as ReactPointerEvent, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { Surface } from "../ui/Surface";
import { GlassContextBoundary } from "./GlassSurface";
import { trackPopoverViewport } from "./popoverViewport";
import { cx } from "../lib/cx";
import { firstPopoverFocus, focusables, isInsidePopoverTree, isTopmostPopoverEscape, popoverTrigger, registerPopoverAnchor } from "./popoverFocus";
import styles from "./Popover.module.css";
import { useUiStore } from "../stores/uiStore";

function spacingPx(element: HTMLElement, token: "--chrome-gap" | "--space-5"): number {
  const raw = getComputedStyle(element).getPropertyValue(token).trim();
  const factor = raw.endsWith("rem") ? parseFloat(getComputedStyle(document.documentElement).fontSize) : 1;
  return parseFloat(raw) * factor;
}

export type PopoverCloseReason = "escape" | "tab" | "outside";

export interface PopoverProps {
  open: boolean;
  anchor: HTMLElement | null;
  onClose: (reason: PopoverCloseReason) => void;
  role: "dialog" | "listbox";
  /** Accessible name; or name it by an element with labelledBy. */
  label?: string;
  labelledBy?: string;
  /** "first": data-autofocus or the first control; "none": focus stays where it is. */
  initialFocus: "first" | "container" | "none";
  /** Which anchor edge the popover lines up with. */
  align?: "start" | "end";
  /** Top opens above its anchor; right opens alongside it and flips left when there is no room. */
  side?: "top" | "bottom" | "right";
  /** "anchor": match the trigger; other widths use tokens or the content's own width. */
  width?: "popover" | "search" | "content" | "anchor";
  id?: string;
  className?: string | undefined;
  testId?: string;
  /** Header marked data-popover-drag; a data-popover-move button supports keyboard movement. */
  movable?: boolean;
  /** Keep a movable header in place as the content below it changes height. */
  keepPosition?: boolean;
  /** Group separate surfaces under the same positioning and focus boundary. */
  unframed?: boolean;
  /** Soften the workspace behind a focused popup. */
  backdrop?: boolean;
  children: ReactNode | (() => ReactNode);
}

export function Popover({
  open,
  anchor,
  onClose,
  role,
  label,
  labelledBy,
  initialFocus,
  align = "start",
  side = "bottom",
  width = "content",
  id,
  className,
  testId,
  movable = false,
  keepPosition = false,
  unframed = false,
  backdrop = false,
  children,
}: PopoverProps): ReactNode {
  const [present, setPresent] = useState(open);
  if (open && !present) setPresent(true);
  const ref = useRef<HTMLElement | null>(null);
  const moved = useRef<{ x: number; y: number } | null>(null);
  const drag = useRef<{ offsetX: number; offsetY: number; width: number; height: number; gap: number; pointer: number } | null>(null);
  const placeRef = useRef<() => void>(() => undefined);
  const onCloseRef = useRef(onClose);
  useLayoutEffect(() => {
    onCloseRef.current = onClose;
  });

  useLayoutEffect(() => {
    if (open || !present) return;
    let closing = true;
    const element = ref.current;
    const animations = element !== null && typeof element.getAnimations === "function" ? element.getAnimations() : [];
    void Promise.allSettled(animations.map((animation) => animation.finished)).then(() => {
      if (closing) setPresent(false);
    });
    return () => { closing = false; };
  }, [open, present]);

  // Movable popups start centered; the CSS clamps every popup inside the viewport.
  useLayoutEffect(() => {
    const element = ref.current;
    if (!open || anchor === null || element === null) {
      return;
    }
    moved.current = movable && id !== undefined ? useUiStore.getState().popupPositions[id] ?? null : null;
    registerPopoverAnchor(element, anchor);
    // Child menus are portalled beside their parent, so they need an explicit stacking level.
    const parent = anchor.closest<HTMLElement>("[data-popover]");
    element.dataset.nested = String(parent !== null);
    element.toggleAttribute("data-over-workspace", anchor.closest("[data-workspace]") !== null);
    element.style.setProperty("--popover-depth", String(parent === null ? 0 : Number(parent.style.getPropertyValue("--popover-depth")) + 1));
    drag.current = null;
    const place = (): void => {
      const rect = anchor.getBoundingClientRect();
      // The trigger can still be returning from its pressed scale when the popup opens.
      const scale = movable ? 1 : Number.parseFloat(getComputedStyle(anchor).scale) || 1;
      const gap = spacingPx(element, "--chrome-gap") || 0;
      const boxWidth = element.offsetWidth, boxHeight = element.offsetHeight;
      const viewW = window.innerWidth, viewH = window.innerHeight;
      const centerX = rect.left + rect.width / 2, centerY = rect.top + rect.height / 2;
      const targetWidth = rect.width / scale, targetHeight = rect.height / scale;
      const left = centerX - targetWidth / 2, right = centerX + targetWidth / 2;
      const top = centerY - targetHeight / 2, bottom = centerY + targetHeight / 2;
      const clamp = (value: number, extent: number, size: number): number => Math.max(gap, Math.min(value, extent - size - gap));
      if (moved.current !== null) moved.current = { x: clamp(moved.current.x, viewW, boxWidth), y: clamp(moved.current.y, viewH, boxHeight) };
      const flipped = side === "right" && right + gap + boxWidth > viewW - gap && left >= boxWidth + 2 * gap;
      const beside = flipped ? left - boxWidth - gap : right + gap;
      const x = moved.current?.x ?? (movable ? (viewW - boxWidth) / 2 : side === "right" ? beside : align === "end" ? right - boxWidth : left);
      const y = moved.current?.y ?? (movable ? (viewH - boxHeight) / 2 : side === "top" ? top - boxHeight - gap : side === "right" ? top : bottom);
      if (movable && (unframed || keepPosition)) moved.current = { x, y };
      if (width === "anchor") element.style.setProperty("--popover-anchor-w", `${String(targetWidth)}px`);
      element.style.setProperty("--popover-bottom", `${String(viewH - top + gap)}px`);
      if (!movable) {
        element.toggleAttribute("data-flipped", flipped);
        element.style.setProperty("--popover-anchor-x", `${String(centerX)}px`);
        element.style.setProperty("--popover-anchor-y", `${String(centerY)}px`);
      }
      element.style.setProperty("--popover-x", `${String(x)}px`);
      element.style.setProperty("--popover-y", `${String(y)}px`);
      element.style.setProperty("--popover-gap", !movable && side === "bottom" ? "var(--space-1)" : `calc(var(--space-1) * 0)`);
      element.style.setProperty("--popover-measured-w", `${String(boxWidth)}px`);
      element.style.setProperty("--popover-measured-h", `${String(boxHeight)}px`);
    };
    placeRef.current = place;
    const stopTracking = trackPopoverViewport(element, place);
    let frame: number | null = null;
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(() => {
      // Positioning can resize this popup; wait until resize delivery has finished.
      frame ??= requestAnimationFrame(() => { frame = null; place(); });
    });
    observer?.observe(element);
    observer?.observe(anchor);
    const onScroll = (event: Event): void => {
      if (event.target instanceof Node && element.contains(event.target)) return;
      place();
    };
    if (!movable) window.addEventListener("scroll", onScroll, { capture: true, passive: true });
    return () => {
      observer?.disconnect();
      if (frame !== null) cancelAnimationFrame(frame);
      stopTracking();
      if (!movable) window.removeEventListener("scroll", onScroll, { capture: true });
    };
  }, [open, anchor, align, side, width, movable, unframed, keepPosition, id]);

  // Initial focus when it opens.
  useEffect(() => {
    const element = ref.current;
    if (!open || element === null || initialFocus === "none") return;
    const first = initialFocus === "first" ? firstPopoverFocus(element) : undefined;
    (first ?? element).focus();
  }, [open, initialFocus, unframed]);

  // A press outside closes it; document-level Escape closes the topmost open popover.
  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: PointerEvent): void => {
      if (!isInsidePopoverTree(ref.current, anchor, event.target)) onCloseRef.current("outside");
    };
    const onDocumentKeyDown = (event: globalThis.KeyboardEvent): void => {
      if (!isTopmostPopoverEscape(ref.current, event)) return;
      event.preventDefault(); event.stopPropagation(); popoverTrigger(anchor)?.focus(); onCloseRef.current("escape");
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("keydown", onDocumentKeyDown, true);
    return () => { document.removeEventListener("pointerdown", onPointerDown, true); document.removeEventListener("keydown", onDocumentKeyDown, true); };
  }, [open, anchor]);

  if (!open && !present) return null;

  const closeToAnchor = (event: KeyboardEvent, reason: PopoverCloseReason): void => {
    event.preventDefault(); event.stopPropagation(); popoverTrigger(anchor)?.focus(); onCloseRef.current(reason);
  };

  const onKeyDown = (event: KeyboardEvent<HTMLElement>): void => {
    if (!open) return;
    const element = ref.current;
    if (element === null) {
      return;
    }
    if (event.key === "Escape") {
      closeToAnchor(event, "escape");
      return;
    }
    if (movable && event.target instanceof HTMLElement && element.contains(event.target) && event.target.hasAttribute("data-popover-move")) {
      const step = spacingPx(element, "--space-5") || 1;
      const delta = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[event.key];
      if (delta !== undefined || event.key === "Home") {
        event.preventDefault();
        const box = element.getBoundingClientRect();
        moved.current = delta === undefined ? null : { x: box.left + (delta[0] ?? 0), y: box.top + (delta[1] ?? 0) };
        placeRef.current();
        if (id !== undefined) useUiStore.getState().setPopupPosition(id, delta === undefined ? null : moved.current);
        return;
      }
    }
    if (event.key !== "Tab") {
      return;
    }
    const items = focusables(element);
    const active = document.activeElement;
    const leavingForward = !event.shiftKey && (items.length === 0 || active === items[items.length - 1]);
    const leavingBack = event.shiftKey && (items.length === 0 || active === items[0] || active === element);
    if (leavingForward || leavingBack) {
      closeToAnchor(event, "tab");
    }
  };

  const onPointerDown = (event: ReactPointerEvent<HTMLElement>): void => {
    const target = event.target;
    if (drag.current !== null || !movable || event.button !== 0 || !(target instanceof Element)) return;
    const handle = target.closest("[data-popover-drag]");
    if (handle === null || !event.currentTarget.contains(handle)) return;
    const control = target.closest("button, input, select, a");
    if (control !== null && !control.hasAttribute("data-popover-move")) return;
    const el = event.currentTarget;
    const box = el.getBoundingClientRect();
    drag.current = {
      offsetX: event.clientX - box.left,
      offsetY: event.clientY - box.top,
      width: el.offsetWidth,
      height: el.offsetHeight,
      gap: spacingPx(el, "--chrome-gap") || 0,
      pointer: event.pointerId,
    };
    el.setPointerCapture(event.pointerId);
    el.dataset.dragging = "true";
  };
  const endDrag = (event: ReactPointerEvent<HTMLElement>): void => {
    if (drag.current === null || drag.current.pointer !== event.pointerId) return;
    if (id !== undefined) useUiStore.getState().setPopupPosition(id, moved.current);
    drag.current = null;
    delete event.currentTarget.dataset.dragging;
    if (event.currentTarget.hasPointerCapture(event.pointerId)) event.currentTarget.releasePointerCapture(event.pointerId);
  };

  const Container = unframed ? "section" : Surface;
  return createPortal(
    <GlassContextBoundary>
    {backdrop && open ? <div data-popover-backdrop data-motion="fade" aria-hidden="true" /> : null}
    <Container
        ref={ref}
        id={id}
        {...(unframed ? {} : { elevation: "popover" as const })}
        role={role}
        aria-label={label}
        aria-labelledby={labelledBy}
        aria-hidden={open ? undefined : true}
        inert={!open}
        data-open={open}
        data-popover
        tabIndex={initialFocus === "none" ? undefined : -1}
        className={cx(styles.popover, className)}
        data-width={width}
        data-side={side}
        data-testid={testId}
        onKeyDown={onKeyDown}
        data-movable={movable}
        onPointerDown={onPointerDown}
        onPointerMove={(event) => {
          const activeDrag = drag.current;
          if (activeDrag === null || activeDrag.pointer !== event.pointerId) return;
          const clamp = (value: number, extent: number, size: number): number =>
            Math.max(activeDrag.gap, Math.min(value, extent - size - activeDrag.gap));
          const x = clamp(event.clientX - activeDrag.offsetX, window.innerWidth, activeDrag.width);
          const y = clamp(event.clientY - activeDrag.offsetY, window.innerHeight, activeDrag.height);
          moved.current = { x, y };
          const el = event.currentTarget;
          el.style.setProperty("--popover-x", `${String(x)}px`);
          el.style.setProperty("--popover-y", `${String(y)}px`);
        }}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onLostPointerCapture={(event) => {
          if (event.target === event.currentTarget && drag.current?.pointer === event.pointerId) {
            drag.current = null;
            delete event.currentTarget.dataset.dragging;
          }
        }}
      >
        {typeof children === "function" ? children() : children}
    </Container>
    </GlassContextBoundary>,
    document.body,
  );
}

/**
 * A software keyboard can shrink the visible viewport without changing the
 * layout viewport. Leave pinch zoom alone so users can pan enlarged content.
 */
export function trackPopoverViewport(element: HTMLElement, place: () => void): () => void {
  const viewport = window.visualViewport;
  const resize = (): void => {
    if (viewport && viewport.scale === 1 && viewport.height > 0) {
      element.style.setProperty("--viewport-top", `${String(viewport.offsetTop)}px`);
      element.style.setProperty("--viewport-height", `${String(viewport.height)}px`);
    } else {
      element.style.removeProperty("--viewport-top");
      element.style.removeProperty("--viewport-height");
    }
    place();
  };
  resize();
  window.addEventListener("resize", resize);
  viewport?.addEventListener("resize", resize);
  viewport?.addEventListener("scroll", resize);
  return () => {
    window.removeEventListener("resize", resize);
    viewport?.removeEventListener("resize", resize);
    viewport?.removeEventListener("scroll", resize);
  };
}

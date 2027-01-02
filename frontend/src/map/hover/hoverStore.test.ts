import { expect, it, vi } from "vitest";
import { useHoverStore } from "./hoverStore";

it("clears transient readouts only once across linked camera events and keeps the popup", () => {
  const pinned = { kind: "alert" as const, panel: 2, id: "alert", point: null };
  useHoverStore.setState({ pointer: { panel: 2, longitude: -97, latitude: 35, x: 4, y: 8 }, pinned });
  const notify = vi.fn();
  const unsubscribe = useHoverStore.subscribe(notify);
  try {
    for (let i = 0; i < 60; i++) useHoverStore.getState().clear(true);
    expect(notify).toHaveBeenCalledOnce();
    expect(useHoverStore.getState().pointer).toBeNull();
    expect(useHoverStore.getState().pinned).toBe(pinned);
    useHoverStore.getState().clear();
    useHoverStore.getState().clear();
    expect(useHoverStore.getState().pinned).toBeNull();
    expect(notify).toHaveBeenCalledTimes(2);
  } finally {
    unsubscribe();
    useHoverStore.setState(useHoverStore.getInitialState(), true);
  }
});

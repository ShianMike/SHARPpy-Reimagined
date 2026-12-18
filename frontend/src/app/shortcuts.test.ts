// @vitest-environment jsdom
import { afterEach, expect, it } from "vitest";
import { useAppStore } from "../stores/appStore";
import { handleGlobalKey } from "./shortcuts";

afterEach(() => {
  useAppStore.setState(useAppStore.getInitialState(), true);
});

it("clears map selection on Escape in overview, map, and live workspaces only", () => {
  for (const workspace of ["sounding", "status", "settings"] as const) {
    useAppStore.getState().selectStation("72357");
    useAppStore.getState().setActiveWorkspace(workspace);
    const ev = new KeyboardEvent("keydown", { key: "Escape", cancelable: true });
    handleGlobalKey(ev);
    expect(useAppStore.getState().selectedStationId).toBe("72357");
    expect(ev.defaultPrevented).toBe(false);
  }

  for (const workspace of ["overview", "map", "live"] as const) {
    useAppStore.getState().selectStation("72357");
    useAppStore.getState().setActiveWorkspace(workspace);
    const ev = new KeyboardEvent("keydown", { key: "Escape", cancelable: true });
    handleGlobalKey(ev);
    expect(useAppStore.getState().selectedStationId).toBeNull();
    expect(ev.defaultPrevented).toBe(true);
  }
});

it("ignores Escape when focus is inside a text input", () => {
  const input = document.createElement("input");
  document.body.append(input);
  try {
    useAppStore.getState().selectStation("72357");
    useAppStore.getState().setActiveWorkspace("map");
    const ev = new KeyboardEvent("keydown", { key: "Escape", cancelable: true, bubbles: true });
    input.dispatchEvent(ev);
    handleGlobalKey(ev);
    expect(useAppStore.getState().selectedStationId).toBe("72357");
    expect(ev.defaultPrevented).toBe(false);
  } finally {
    input.remove();
  }
});

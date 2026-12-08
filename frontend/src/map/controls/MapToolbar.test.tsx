// @vitest-environment jsdom
import { act, cleanup, screen, within } from "@testing-library/react";
import { afterEach, expect, it } from "vitest";
import { createTransport } from "../../lib/backend/fixtureTransport";
import { useAppStore } from "../../stores/appStore";
import { useForecastStore } from "../../stores/forecastStore";
import { useMapStore } from "../../stores/mapStore";
import { renderWithBackend } from "../../test/backendHarness";
import { MapToolbar } from "./MapToolbar";

function renderToolbar() {
  return renderWithBackend(<MapToolbar feedbackTarget={null} onZoomIn={() => undefined}
    onZoomOut={() => undefined} onResetView={() => undefined} onLayoutChange={useMapStore.getState().setPanelLayout} />, createTransport());
}

afterEach(() => {
  cleanup();
  useAppStore.setState(useAppStore.getInitialState(), true);
  useForecastStore.setState(useForecastStore.getInitialState(), true);
  useMapStore.setState(useMapStore.getInitialState(), true);
});

it("places run comparison next to the four-panel control on split Model Viewer maps", () => {
  useAppStore.getState().setActiveWorkspace("map");
  const { view, queryClient } = renderToolbar();
  const toolbar = within(screen.getByRole("toolbar", { name: "Map" }));
  const comparison = { name: "Compare runs" };
  try {
    expect(toolbar.queryByRole("button", comparison)).toBeNull();
    for (const layout of [2, 4] as const) {
      act(() => { useMapStore.getState().setPanelLayout(layout); });
      const four = toolbar.getByRole("button", { name: "Four synchronized panels" });
      const compare = toolbar.getByRole("button", { ...comparison, pressed: false });
      const buttons = toolbar.getAllByRole("button");
      expect(buttons[buttons.indexOf(four) + 1]).toBe(compare);
    }
    act(() => { useAppStore.getState().setActiveWorkspace("live"); });
    const live = screen.getByRole("toolbar", { name: "Map" });
    expect(live.getAttribute("aria-orientation")).toBe("vertical");
    expect(within(live).queryByRole("button", comparison)).toBeNull();
  } finally {
    view.unmount();
    queryClient.clear();
  }
});

it("disables both comparison toggles while a forecast export is running", () => {
  useAppStore.getState().setActiveWorkspace("map");
  useMapStore.getState().setPanelLayout(4);
  useForecastStore.getState().setRunComparison({ primary: "refd-1km", secondary: "tmp-2m" }, 3);
  const { view, queryClient } = renderToolbar();
  try {
    const compare = screen.getByRole("button", { name: "Compare runs", pressed: true });
    const parameters = screen.getByRole("button", { name: "Compare two parameters", pressed: true });
    act(() => { useForecastStore.setState({ exporting: true }); });
    expect(compare).toHaveProperty("disabled", true);
    expect(parameters).toHaveProperty("disabled", true);
    act(() => { useForecastStore.setState({ exporting: false }); });
    expect(compare).toHaveProperty("disabled", false);
    expect(parameters).toHaveProperty("disabled", false);
  } finally {
    view.unmount();
    queryClient.clear();
  }
});

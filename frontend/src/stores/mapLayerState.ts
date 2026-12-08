import { defaultLayerStates, type LayerId, type LayerState } from "../map/layers/registry";
import type { MapState } from "./mapStore";

export function modelViewerLayers(): Record<LayerId, LayerState> {
  const layers = defaultLayerStates();
  layers.roads.visible = false;
  layers.rivers.visible = false;
  return layers;
}

/** The layers a panel shows. */
export function panelLayers(state: Pick<MapState, "layers" | "panels"> & Partial<Pick<MapState, "view" | "livePanels" | "comparisonLayers">>, panel: number): Record<LayerId, LayerState> {
  if (state.view === "live") return state.livePanels?.[panel]?.layers ?? state.layers;
  return state.comparisonLayers?.[panel] ?? (panel === 0 ? state.layers : (state.panels[panel - 1]?.layers ?? state.layers));
}

export function comparisonLayerStates(state: MapState, count: number): Record<LayerId, LayerState>[] {
  // Match the active map's field rendering without changing the saved layout.
  const layer = { ...panelLayers(state, state.activePanel)["model-field"], visible: true };
  return Array.from({ length: count }, (_, panel) => ({ ...panelLayers(state, panel), "model-field": layer }));
}

/** The state change that patches one layer of the active panel. */
export function patchLayer(state: MapState, id: LayerId, patch: (layer: LayerState) => LayerState): Partial<MapState> {
  if (state.view === "live") return { livePanels: state.livePanels.map((panel, index) => index === state.activePanel ? { ...panel, layers: { ...panel.layers, [id]: patch(panel.layers[id]) } } : panel) };
  if (state.comparisonLayers !== null) return { comparisonLayers: state.comparisonLayers.map((layers, panel) =>
    panel === state.activePanel ? { ...layers, [id]: patch(layers[id]) } : layers) };
  if (state.activePanel === 0) {
    return { layers: { ...state.layers, [id]: patch(state.layers[id]) } };
  }
  const index = state.activePanel - 1;
  const panels = state.panels.map((panel, i) =>
    i === index ? { ...panel, layers: { ...panel.layers, [id]: patch(panel.layers[id]) } } : panel,
  );
  return { panels };
}

// The timeline anchors the model and valid time. In Compare runs, each panel
// resolves its own forecast lead from that shared valid time.

import { create } from "zustand";
import { subscribeWithSelector } from "zustand/middleware";
import { useMapStore } from "./mapStore";

export interface RunComparison {
  primary: string;
  secondary: string | null;
}

export interface ForecastState {
  /** Null: the map catalogue's field model (HRRR). */
  modelKey: string | null;
  /** RFC 3339; null takes the model's suggested run. */
  runTime: string | null;
  /** Null takes the model's default hour. */
  forecastHour: number | null;
  runComparison: RunComparison | null;
  playing: boolean;
  exporting: boolean;
  /** A new model starts at its suggested run and default hour. */
  setModel: (key: string) => void;
  setRun: (runTime: string) => void;
  setHour: (hour: number) => void;
  setRunComparison: (comparison: RunComparison | null, forecastHour?: number) => void;
  setPlaying: (playing: boolean) => void;
}

export const useForecastStore = create<ForecastState>()(
  subscribeWithSelector((set) => ({
    modelKey: null,
    runTime: null,
    forecastHour: null,
    runComparison: null,
    playing: false,
    exporting: false,
    setModel: (key) => {
      useMapStore.getState().setComparingRuns(false);
      set({ modelKey: key, runTime: null, forecastHour: null, runComparison: null, playing: false });
    },
    setRun: (runTime) => {
      set({ runTime });
    },
    setHour: (hour) => {
      set({ forecastHour: hour });
    },
    setRunComparison: (runComparison, forecastHour) => {
      useMapStore.getState().setComparingRuns(runComparison !== null);
      set({ runComparison, playing: false, ...(forecastHour === undefined ? {} : { forecastHour }) });
    },
    setPlaying: (playing) => {
      set({ playing });
    },
  })),
);

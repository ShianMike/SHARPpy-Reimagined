// The boot sequence (DESIGN-frontend F2, F6), in this order:
// 1. probe the graphics device and select the profile;
// 2. write <html data-graphics-profile> before React renders, so the glass
//    tokens match the profile at first paint;
// 3. pick the transport by build mode (Vite folds the condition away, so the
//    desktop bundle holds neither the fixture transport nor its catalogue);
// 4. create the QueryClient, then render BackendProvider and <App/>.
// Before all of these, the stored preferences become the stores' initial values.
// A desktop build opened in a plain browser gets a full-window notice instead.

import { QueryClientProvider } from "@tanstack/react-query";
import { IconContext } from "@phosphor-icons/react";
import { StrictMode, useEffect, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { version } from "../package.json";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/glass.css";
import "./styles/motion.css";
import { App, DesktopOnlyNotice } from "./app/App";
import { BackendClient } from "./lib/backend/client";
import { BackendProvider } from "./lib/backend/BackendProvider";
import { createQueryClient } from "./lib/backend/queryOptions";
import type { Transport } from "./lib/backend/transport";
import { probeGraphics, watchDevicePixelRatio } from "./lib/graphics/probe";
import { MARKS, markOnce } from "./lib/metrics";
import { useAppStore } from "./stores/appStore";
import { useGraphicsStore } from "./stores/graphicsStore";
import { recordLog, startSessionLog } from "./stores/logStore";
import { applyPreferences, createPreferencesRepository, DEFAULT_PREFERENCES, startPreferenceSync } from "./stores/preferences";
import { useUiStore } from "./stores/uiStore";
import type { GraphicsProfile } from "./types/graphics";
import { startSoundingRecovery } from "./features/sounding/soundingRecovery";
import { startSoundingRetention } from "./features/sounding/soundingRetention";

function startGraphics(): void {
  useGraphicsStore.getState().setCapabilities(probeGraphics());
  const writeProfile = (profile: GraphicsProfile): void => {
    document.documentElement.dataset.graphicsProfile = profile;
  };
  writeProfile(useGraphicsStore.getState().effective.profile);
  useGraphicsStore.subscribe((state) => state.effective.profile, writeProfile);
  // Automatic is re-evaluated when the device pixel ratio changes, not on resize.
  watchDevicePixelRatio((ratio) => {
    const capabilities = useGraphicsStore.getState().capabilities;
    if (capabilities !== null) {
      useGraphicsStore.getState().setCapabilities({ ...capabilities, devicePixelRatio: ratio });
    }
  });
}

async function loadTransport(): Promise<Transport> {
  const module =
    import.meta.env.MODE === "fixture"
      ? await import("./lib/backend/fixtureTransport")
      : import.meta.env.MODE === "live"
        ? await import("./lib/backend/httpTransport")
        : await import("./lib/backend/tauriTransport");
  return module.createTransport();
}

/** Sets sharppy:shell-painted once the first shell render is committed. */
function ShellPaintedMark(): null {
  useEffect(() => {
    requestAnimationFrame(() => {
      markOnce(MARKS.shellPainted);
    });
  }, []);
  return null;
}

/** Preferences first, so the graphics override applies to the first profile selection. */
function startPreferences(): boolean {
  const repository = createPreferencesRepository(() => window.localStorage);
  const preferences = repository.load();
  applyPreferences(preferences);
  const stop = startPreferenceSync(repository);
  // A pending debounced write is flushed when the page goes away.
  window.addEventListener("pagehide", stop, { once: true });
  return preferences !== DEFAULT_PREFERENCES;
}

async function boot(container: HTMLElement): Promise<void> {
  const stopLog = startSessionLog();
  window.addEventListener("pagehide", stopLog, { once: true });
  const returning = startPreferences();
  useUiStore.getState().prepareReleaseNotes(version, returning);
  startGraphics();
  const root = createRoot(container);
  const desktop = "__TAURI_INTERNALS__" in window;
  if (!desktop && !["fixture", "live"].includes(import.meta.env.MODE)) {
    root.render(<DesktopOnlyNotice />);
    return;
  }
  if (desktop) {
    useAppStore.setState({ platform: "detecting" });
    void import("./lib/backend/tauriTransport").then(({ getDesktopPlatform }) => getDesktopPlatform()).then(
      (platform) => { useAppStore.setState({ platform }); },
      (error: unknown) => {
        useAppStore.setState({ platform: "unknown" });
        recordLog("warning", "desktop", "Could not determine the desktop platform", String(error));
      },
    );
  }
  const client = new BackendClient(await loadTransport());
  const stopRetention = startSoundingRetention(client);
  window.addEventListener("pagehide", stopRetention, { once: true });
  const stopRecovery = startSoundingRecovery(client);
  window.addEventListener("pagehide", stopRecovery, { once: true });
  const queryClient = createQueryClient();
  const tree: ReactNode = (
    // One weight for every icon; individual icons never set a weight prop.
    <IconContext.Provider value={{ weight: "bold" }}>
      <QueryClientProvider client={queryClient}>
        <BackendProvider client={client}>
          <App />
          <ShellPaintedMark />
        </BackendProvider>
      </QueryClientProvider>
    </IconContext.Provider>
  );
  root.render(<StrictMode>{tree}</StrictMode>);
}

const container = document.getElementById("root");
if (container === null) {
  throw new Error("index.html has no #root element");
}
void boot(container);

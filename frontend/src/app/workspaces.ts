// The rail destinations (DESIGN-frontend F8) and their labels.

import { PulseIcon, HouseIcon, RadioIcon, TerminalWindowIcon, GlobeHemisphereEastIcon, GearIcon, type Icon } from "@phosphor-icons/react";
import type { WorkspaceId } from "../stores/appStore";

export interface WorkspaceDefinition {
  id: WorkspaceId;
  label: string;
  icon: Icon;
}

export const WORKSPACES: readonly WorkspaceDefinition[] = [
  // Every workspace is rendered by its own feature; the map is special only in
  // that it fills the window instead of sitting in the panel.
  { id: "overview", label: "Overview", icon: HouseIcon },
  { id: "map", label: "Model Viewer", icon: GlobeHemisphereEastIcon },
  { id: "live", label: "Live Tracking", icon: RadioIcon },
  { id: "sounding", label: "Soundings", icon: PulseIcon },
  { id: "status", label: "Logs", icon: TerminalWindowIcon },
  { id: "settings", label: "Settings", icon: GearIcon },
];

export function workspaceDefinition(id: WorkspaceId): WorkspaceDefinition {
  const found = WORKSPACES.find((workspace) => workspace.id === id);
  if (found === undefined) {
    throw new Error(`Unknown workspace ${id}`);
  }
  return found;
}

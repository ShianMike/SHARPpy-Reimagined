import type { ToggleEvent } from "react";
import type { SoundingSection } from "../../stores/soundingPreferences";
import { useSoundingStore } from "../../stores/soundingStore";

export function useSoundingSection(section: SoundingSection) {
  const open = useSoundingStore(state => (state.editing ? state.editSections : state.inspectSections)[section]);
  const setSectionOpen = useSoundingStore(state => state.setSectionOpen);
  return {
    open,
    onToggle: (event: ToggleEvent<HTMLDetailsElement>) => {
      const next = event.currentTarget.open;
      if (next !== open) setSectionOpen(section, next);
    },
  };
}

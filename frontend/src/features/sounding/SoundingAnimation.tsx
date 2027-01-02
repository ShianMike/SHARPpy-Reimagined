import { useState } from "react";
import { FilmStripIcon } from "@phosphor-icons/react";
import { Action } from "../../ui/Controls";
import { useSoundingStore } from "../../stores/soundingStore";
import { useUiStore } from "../../stores/uiStore";
import type { ImageMode, RenderChoice } from "../../types/soundings";
import type { ViewRequest } from "../../types/soundingView";
import { viewForSoundingAnimation } from "./prepareSoundingAnimation";
import { SoundingAnimationDialog } from "./SoundingAnimationDialog";

export function SoundingAnimation({ id, choice, quality, view, ready }: {
  id: string; choice: RenderChoice; quality: ImageMode; view: ViewRequest; ready: boolean;
}) {
  const layout = useUiStore((state) => state.soundingLayout);
  const colorStyle = useUiStore((state) => state.soundingColorStyle);
  const summary = useSoundingStore((state) => state.open.find((item) => item.soundingId === id));
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null);
  const supported = summary !== undefined && (summary.kind === "model" ? summary.box === undefined : summary.timeCount > 1);
  if (!supported) return null;
  const frameView = viewForSoundingAnimation(view);
  return <>
    <Action aria-label="Animate Sounding" disabled={!ready} onClick={(event) => { setAnchor(event.currentTarget); }}><FilmStripIcon className="icon-sm" />Animate</Action>
    {anchor === null ? null : <SoundingAnimationDialog key={JSON.stringify([id, choice, quality, frameView, layout, colorStyle])}
      anchor={anchor} summary={summary} choice={choice} quality={quality} view={frameView} onClose={() => { setAnchor(null); }} />}
  </>;
}

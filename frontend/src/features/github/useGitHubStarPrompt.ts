import { useEffect, useRef, useState } from "react";
import { isGitHubStarEligible } from "../../stores/githubStarPreferences";
import { useUiStore } from "../../stores/uiStore";

export const REQUIRED_INTERACTIONS = 4;
export const INTERACTION_COOLDOWN_MS = 1_000;
export const INACTIVITY_DELAY_MS = 30_000;

const MODIFIER_KEYS = new Set(["Shift", "Control", "Alt", "Meta"]);

export function useGitHubStarPrompt(blocked: boolean): boolean {
  const githubStar = useUiStore((state) => state.githubStar);
  const eligible = isGitHubStarEligible(githubStar);
  const [ready, setReady] = useState(false);
  const interactionsRef = useRef(0);
  const lastCountedAtRef = useRef(-Infinity);

  useEffect(() => {
    if (!eligible || blocked || ready) return;
    let timer: number | null = null;
    let pendingVisible = false;

    const clearTimer = (): void => {
      if (timer !== null) {
        window.clearTimeout(timer);
        timer = null;
      }
    };

    const scheduleInactivity = (): void => {
      if (interactionsRef.current < REQUIRED_INTERACTIONS) return;
      clearTimer();
      timer = window.setTimeout(() => {
        timer = null;
        if (document.visibilityState === "visible") {
          setReady(true);
        } else {
          pendingVisible = true;
        }
      }, INACTIVITY_DELAY_MS);
    };

    const recordActivity = (countInteraction: boolean): void => {
      pendingVisible = false;
      if (countInteraction) {
        const now = Date.now();
        if (now - lastCountedAtRef.current >= INTERACTION_COOLDOWN_MS) {
          interactionsRef.current += 1;
          lastCountedAtRef.current = now;
        }
      }
      scheduleInactivity();
    };

    const onPointerDown = (): void => { recordActivity(true); };
    const onKeyDown = (event: KeyboardEvent): void => {
      recordActivity(!MODIFIER_KEYS.has(event.key));
    };
    const onActivity = (): void => { recordActivity(false); };
    const onVisibility = (): void => {
      if (document.visibilityState === "visible" && pendingVisible) {
        pendingVisible = false;
        setReady(true);
      }
    };

    scheduleInactivity();
    window.addEventListener("pointerdown", onPointerDown, { capture: true, passive: true });
    window.addEventListener("keydown", onKeyDown, { capture: true, passive: true });
    window.addEventListener("wheel", onActivity, { capture: true, passive: true });
    window.addEventListener("input", onActivity, { capture: true, passive: true });
    document.addEventListener("visibilitychange", onVisibility);

    return () => {
      clearTimer();
      window.removeEventListener("pointerdown", onPointerDown, { capture: true });
      window.removeEventListener("keydown", onKeyDown, { capture: true });
      window.removeEventListener("wheel", onActivity, { capture: true });
      window.removeEventListener("input", onActivity, { capture: true });
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [eligible, blocked, ready]);

  return eligible && !blocked && ready;
}

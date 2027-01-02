import type { ReactNode } from "react";
import type { Theme } from "../../stores/uiStore";
import type { SoundingColorStyle } from "../../types/soundings";
import styles from "./AppearancePreview.module.css";

function MapScene({ light }: { light: boolean }): ReactNode {
  return <g className={light ? styles.day : styles.night}>
    <path fill="var(--water)" d="M0 0H180V86H0Z" />
    <g stroke="currentColor" strokeWidth="calc(var(--hairline) * .7)" strokeLinejoin="round">
      <path fill="var(--land)" d="M0 0H148L141 11 143 17 135 21 138 28 148 27 151 22 150 30 142 33 135 32 129 37 125 33 120 38 97 43 95 47 97 49 95 60 90 69 82 65 84 71 86 78 80 86H0Z" />
      <path fill="var(--land)" d="M98 47L116 39 114 43 123 41 112 47 99 49Z" />
      <path fill="none" opacity=".75" d="M0 36H77L84 41 91 42 96 46M82 40L78 47 83 49 80 54 88 61 82 65M0 64H81L83 68M94 46L97 35 94 31 96 12 89 0M96 30L138 27M106 30L108 39M97 19L136 17M113 18L110 7 115 0M121 18L132 0M120 29L122 36M55 64V86" />
      <path fill="none" opacity=".45" d="M-3 74Q26 72 34 60T61 50L80 54 95 46 104 34 122 34 136 20M0 29L16 26 33 28 52 24 71 26 86 22 95 30 95 46M57 86L68 68 80 54M74 0Q68 13 71 26L64 39 61 50 68 68M135 20L109 25 95 30 92 14M15 86L28 64 25 47 33 28 23 10" />
    </g>
    <g opacity=".82">
      <path fill="var(--map-domain)" opacity=".45" d="M9 86Q3 69 17 61T27 45Q26 39 36 38T50 27Q53 14 71 14L83 0H118Q105 9 105 16T92 23L79 31Q65 49 52 48T41 61L30 77 17 86Z" />
      <path fill="var(--map-spotter-active)" d="M15 79L19 65 27 62 30 51 43 40 50 39 55 25 69 17 75 18 87 6 103 0 98 11 91 14 87 22 77 23 68 35 56 37 47 45 42 44 36 55 33 64Z" />
      <path fill="var(--spc-slight-fill)" d="M25 68L31 55 38 50 34 57ZM52 37L59 25 69 21 67 28 60 34ZM78 19L86 10 94 8 88 15Z" />
    </g>
    <path d="M95 46h.1M80 54h.1M136 20h.1M68 68h.1M71 26h.1M34 60h.1M95 30h.1M109 34h.1" stroke="currentColor" strokeWidth="var(--focus-ring-width)" strokeLinecap="round" />
    <path fill="var(--chrome)" stroke="currentColor" strokeWidth="var(--hairline)" strokeOpacity=".45"
      d="M7 24a6 6 0 0 1 12 0V61a6 6 0 0 1-12 0ZM53 73h74a4 4 0 0 1 0 8H53a4 4 0 0 1 0-8Z" />
    <g stroke="currentColor" strokeLinecap="round">
      <path d="M13 25h.1M13 47h.1M13 58h.1" strokeWidth="var(--space-1)" />
      <path d="M64 77H123" opacity=".6" strokeWidth="var(--selection-indicator-w)" />
      <path d="M64 77H91" stroke="var(--brand-orange)" strokeWidth="var(--selection-indicator-w)" />
    </g>
    <path d="M13 36h.1M91 77h.1" stroke="var(--brand-orange)" strokeWidth="calc(var(--space-1) + var(--hairline))" strokeLinecap="round" />
    <path fill="var(--brand-orange)" d="M55 75L59 77 55 79Z" />
  </g>;
}

export function ThemePreview({ theme }: { theme: Theme }): ReactNode {
  return <svg className={styles.preview} aria-hidden="true" viewBox="0 0 180 86">
    <MapScene light={theme === "light"} />
    {theme === "system" ? <g className={styles.split}><MapScene light /></g> : null}
  </svg>;
}

export function SoundingPreview({ palette, beta }: { palette: SoundingColorStyle; beta: boolean }): ReactNode {
  return <svg className={styles.preview} data-palette={palette} data-beta={beta} aria-hidden="true" viewBox="0 0 180 86" fill="none">
    <g stroke="currentColor" strokeWidth="calc(var(--hairline) * .7)" opacity=".36">
      <path d="M0 10H110M0 24H110M0 38H110M0 50H110M0 61H110M0 70H110M0 78H110M110 0V86" />
      <path d="M0 24L14 0M0 53L30 0M0 81L46 0M13 86L62 0M29 86L78 0M45 86L94 0M61 86L110 0M77 86L110 28M93 86L110 56" />
      <path d="M0 14Q35 50 39 86M21 0Q58 46 62 86M48 0Q79 39 85 86M76 0Q102 35 108 86" opacity=".6" />
      <circle cx="145" cy="43" r="29" /><circle cx="145" cy="43" r="20" /><circle cx="145" cy="43" r="10" />
      <path d="M113 43H177M145 8V78" />
    </g>
    <path d="M88 10l12 3m-12-3 4-5m0 6 4-5M88 24l12 1m-12-1 3-5m1 5 3-5M88 39l12-2m-12 2 1-6m2 5 1-5M89 54l11-5m-11 5v-6M94 67l6-7m-6 7-2-4M102 78l-2-7m2 7-4-2" stroke="currentColor" opacity=".83" />
    <g strokeWidth="var(--focus-ring-width)" strokeLinejoin="round" strokeLinecap="round">
      <path className={styles.secondaryTrace} d="M21 -1L24 9 20 15 29 20 20 26 27 32 22 37 32 41 35 48 45 52 41 56 48 60 50 66 58 71 61 78 59 87M138 38L148 33 154 34 160 31" />
      <path className={styles.primaryTrace} d="M44 -1L38 7 39 11 34 15 40 23 41 28 48 33 48 38 56 44 55 49 63 52 68 57 65 62 71 66 75 72 74 75 81 87M141 59L132 54 131 47 138 38" />
      <path className={styles.upperWind} d="M160 31L165 32 172 26" />
    </g>
  </svg>;
}

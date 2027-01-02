import { ArrowUpRightIcon, GlobeHemisphereWestIcon, XIcon } from "@phosphor-icons/react";
import { useId, useState, type ReactNode } from "react";
import { Popover } from "../../components/Popover";
import { cx } from "../../lib/cx";
import { IconAction } from "../../ui/Controls";
import { CONUS_BOUNDS, type RegionBounds } from "../runtime/camera";
import pickers from "./MapPickers.module.css";
import toolbar from "./MapToolbar.module.css";
import styles from "./RegionPicker.module.css";

// Camera presets only. The forecast model and the selected radar stay unchanged.
const regions: Record<string, Record<string, RegionBounds>> = {
  "US & Canada": {
    CONUS: CONUS_BOUNDS,
    Alaska: [[-179, 50], [-129, 72]],
    Hawaii: [[-161, 18], [-154, 23]],
    Canada: [[-142, 41], [-52, 78]],
  },
  "Europe & Africa": {
    Europe: [[-12, 34], [42, 72]],
    "Central Europe": [[-4.5, 43], [21, 58.5]],
    "UK & Ireland": [[-11, 49], [2.5, 61]],
    Africa: [[-19, -36], [53, 38]],
  },
  "Latin America": {
    Mexico: [[-118, 14], [-86, 33]],
    Caribbean: [[-89, 9], [-59, 28]],
    "Central America": [[-93, 7], [-76, 19]],
    "South America": [[-83, -57], [-33, 14]],
    Brazil: [[-75, -35], [-33, 6]],
    Argentina: [[-74, -56], [-52, -21]],
  },
  "Asia & Pacific": {
    India: [[67, 6], [98, 37]],
    "East Asia": [[100, 20], [150, 54]],
    Japan: [[122, 24], [147, 46]],
    Philippines: [[116, 4], [127, 22]],
    Australia: [[112, -44], [155, -10]],
    "New Zealand": [[165, -48], [179.5, -33]],
  },
};

export function RegionPicker({ onRegionChange }: { onRegionChange: (bounds: RegionBounds) => void }): ReactNode {
  const id = useId();
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null);
  const close = (): void => {
    anchor?.focus({ preventScroll: true });
    setAnchor(null);
  };
  return <>
    <IconAction icon={GlobeHemisphereWestIcon} label="Map Region" hintSide="right" aria-haspopup="dialog"
      aria-expanded={anchor !== null} aria-controls={anchor ? id : undefined}
      onClick={(event) => { setAnchor(anchor === null ? event.currentTarget : null); }} />
    <Popover id={id} role="dialog" label="Map Region" side="right" initialFocus="first" className={cx(toolbar.dockPicker, pickers.dock, styles.picker)}
      anchor={anchor} open={anchor !== null} onClose={() => { setAnchor(null); }}>
      {() => <>
        <header>
          <strong>Map Region</strong>
          <IconAction icon={XIcon} label="Close region picker" size="sm" onClick={close} />
        </header>
        <div className={styles.regions}>
          {Object.entries(regions).map(([group, choices]) => (
            <div key={group} role="group" aria-label={group}>
              <h3>{group}</h3>
              {Object.entries(choices).map(([name, bounds]) => (
                <button key={name} type="button" data-autofocus={bounds === CONUS_BOUNDS || undefined}
                  onClick={() => { close(); onRegionChange(bounds); }}>
                  {name}
                  {bounds === CONUS_BOUNDS ? <span aria-hidden="true">Default</span>
                    : <ArrowUpRightIcon className="icon-sm" aria-hidden="true" />}
                </button>
              ))}
            </div>
          ))}
        </div>
      </>}
    </Popover>
  </>;
}

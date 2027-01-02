import { CheckIcon, ColumnsIcon, GitDiffIcon, GridFourIcon, RowsIcon, SquareIcon } from "@phosphor-icons/react";
import { useId, useState, type ReactNode } from "react";
import { Popover } from "../../components/Popover";
import { cx } from "../../lib/cx";
import { useForecastContext } from "../../features/forecast/useForecast";
import { useForecastStore } from "../../stores/forecastStore";
import { useMapStore, type PanelLayout } from "../../stores/mapStore";
import { IconAction } from "../../ui/Controls";
import { usePanelField } from "../panelField";
import pickers from "./MapPickers.module.css";
import styles from "./MapToolbar.module.css";

const layouts = [
  { count: 1, icon: SquareIcon, label: "One map" },
  { count: 2, icon: ColumnsIcon, label: "Two panels" },
  { count: 4, icon: GridFourIcon, label: "Four panels" },
] as const;

function CompareRunsControls({ layout }: { layout: PanelLayout }): ReactNode {
  const panel = useMapStore((state) => state.activePanel);
  const comparison = useForecastStore((state) => state.runComparison);
  const setRunComparison = useForecastStore((state) => state.setRunComparison);
  const exporting = useForecastStore((state) => state.exporting);
  const context = useForecastContext();
  const field = usePanelField(panel);
  const primary = field.variant?.key ?? field.product?.key;
  const canCompare = context?.fieldsAvailable === true && primary !== undefined;
  const alternate = layout === 4 && comparison?.secondary === null
    ? field.selectableProducts.find(({ key, variants }) => key !== comparison.primary
      && !variants?.some((variant) => variant.key === comparison.primary))
    : undefined;

  return <div className={cx(styles.compare, pickers.compare)}>
    <button type="button" aria-pressed={comparison !== null} disabled={exporting || (comparison === null && !canCompare)}
      onClick={() => {
        if (comparison !== null) setRunComparison(null);
        else if (canCompare) setRunComparison({ primary, secondary: null }, context.hour);
      }}>
      <GitDiffIcon className="icon" aria-hidden="true" />Compare runs
      {comparison !== null ? <CheckIcon className="icon" aria-hidden="true" /> : null}
    </button>
    {layout === 4 && comparison !== null ? <button type="button"
      aria-pressed={comparison.secondary !== null} disabled={exporting || (comparison.secondary === null && alternate === undefined)}
      onClick={() => {
        if (comparison.secondary !== null) setRunComparison({ ...comparison, secondary: null });
        else if (alternate !== undefined) setRunComparison({ ...comparison, secondary: alternate.key });
      }}>
      <RowsIcon className="icon" aria-hidden="true" />Compare two parameters
      {comparison.secondary !== null ? <CheckIcon className="icon" aria-hidden="true" /> : null}
    </button> : null}
  </div>;
}

export function PanelLayoutPicker({ forecast, onLayoutChange }: {
  forecast: boolean;
  onLayoutChange: (layout: PanelLayout) => void;
}): ReactNode {
  const id = useId();
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null);
  const current = useMapStore((state) => state.panelLayout);
  const selected = layouts.find(({ count }) => count === current) ?? layouts[0];
  const choose = (layout: PanelLayout): void => {
    anchor?.focus({ preventScroll: true });
    setAnchor(null);
    if (layout === 1 && useForecastStore.getState().runComparison !== null) {
      useForecastStore.getState().setRunComparison(null);
    }
    onLayoutChange(layout);
  };

  return <>
    <IconAction icon={selected.icon} label="Map Layout" hintSide="right" hintText={`Map Layout · ${selected.label}`}
      aria-description={selected.label} aria-haspopup="dialog" aria-expanded={anchor !== null} aria-controls={anchor ? id : undefined}
      data-map-layout={current} onClick={(event) => { setAnchor(anchor === null ? event.currentTarget : null); }} />
    <Popover id={id} open={anchor !== null} anchor={anchor} onClose={() => { setAnchor(null); }}
      role="dialog" label="Map Layout" initialFocus="first" side="right" className={cx(styles.dockPicker, styles.picker, pickers.dock, pickers.layout)}>
      <div className={cx(styles.choices, pickers.choices)} role="group" aria-label="Synchronized maps">
        {layouts.map(({ count, label, icon: Icon }) => (
          <button key={count} type="button" data-layout-option={count} data-autofocus={current === count || undefined}
            aria-pressed={current === count} onClick={() => { choose(count); }}>
            <Icon aria-hidden="true" />{label}
          </button>
        ))}
      </div>
      {forecast && current > 1 ? <CompareRunsControls layout={current} /> : null}
    </Popover>
  </>;
}

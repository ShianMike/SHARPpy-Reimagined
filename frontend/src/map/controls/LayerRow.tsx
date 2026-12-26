import {
  BellIcon, BroadcastIcon, CaretDownIcon, CaretRightIcon, CaretUpIcon, CheckIcon, CloudLightningIcon,
  CloudRainIcon, CloudSnowIcon, CrosshairIcon, EyeIcon, FlagIcon, GlobeIcon, GridFourIcon, MapPinAreaIcon,
  MapPinIcon, MapTrifoldIcon, PathIcon, PlusIcon, RoadHorizonIcon, SelectionIcon, SlidersHorizontalIcon,
  SnowflakeIcon, TagIcon, ThermometerIcon, TornadoIcon, UsersIcon, WarningIcon, WavesIcon, WindIcon, type Icon,
} from "@phosphor-icons/react";
import { useId, useRef, useState, type ReactNode } from "react";
import { IconAction } from "../../ui/Controls";
import { useMapStore } from "../../stores/mapStore";
import type { LayerDescriptor, LayerId, LayerState, OrderableLayerId } from "../layers/registry";
import { OpacityControl } from "./OpacityControl";
import styles from "./LayerRow.module.css";

const LAYER_ICONS: Partial<Record<LayerId, Icon>> = {
  basemap: MapTrifoldIcon, roads: RoadHorizonIcon, rivers: WavesIcon, "model-domain": SelectionIcon,
  stations: MapPinIcon, "station-labels": TagIcon, "place-labels": MapPinAreaIcon, "radar-site-labels": BroadcastIcon,
  "model-field": GridFourIcon, satellite: GlobeIcon, radar: CrosshairIcon, "storm-reports": FlagIcon,
  "spc-cat": CloudLightningIcon, "spc-torn": TornadoIcon, "spc-wind": WindIcon, "spc-hail": CloudSnowIcon,
  "wpc-ero": CloudRainIcon, "wpc-winter": SnowflakeIcon, "surface-plots": ThermometerIcon, isobars: PathIcon,
  "spotter-network": UsersIcon, warnings: WarningIcon, watches: BellIcon,
};

export interface LayerRowProps {
  layer: LayerDescriptor;
  state: LayerState;
  /** Position of an enabled weather layer in the draw order. */
  order?: { id: OrderableLayerId; fromTop: number; count: number } | undefined;
  variant?: "stack" | "map";
  quickOpacity?: boolean;
  children?: ReactNode;
  disclosure?: { expanded: boolean; onChange: (expanded: boolean) => void; targetId: string };
}

export function LayerRow({ layer, state, order, variant = "map", quickOpacity, children, disclosure }: LayerRowProps): ReactNode {
  const { setLayerVisible, setLayerOpacity, moveLayer } = useMapStore.getState();
  const [localExpanded, setLocalExpanded] = useState(false);
  const expanded = disclosure?.expanded ?? localExpanded;
  const setExpanded = disclosure?.onChange ?? setLocalExpanded;
  const row = useRef<HTMLDivElement>(null);
  const ownDetailsId = useId();
  const hasSettings = state.visible && (layer.opacityControl || children != null || disclosure !== undefined);
  const LayerIcon = LAYER_ICONS[layer.id];
  const symbol = LayerIcon === undefined ? null : <LayerIcon className={styles.symbol} aria-hidden="true" />;
  const opacity = layer.opacityControl ? <OpacityControl label={`${layer.label} opacity`} value={state.opacity}
    onChange={(value) => { setLayerOpacity(layer.id, value); }} /> : null;

  const toggle = (): void => {
    const focused = row.current?.contains(document.activeElement) === true;
    setLayerVisible(layer.id, !state.visible);
    setExpanded(false);
    if (focused && variant === "stack") requestAnimationFrame(() => {
      // The switch moves between the active and available lists.
      if (row.current === null && document.activeElement === document.body)
        document.querySelector<HTMLElement>(`[data-testid="layer-row-${layer.id}"] [role="switch"]`)?.focus();
    });
  };

  return (
    <div ref={row} className={styles.row} data-variant={variant} data-visible={state.visible} data-expanded={expanded} data-testid={`layer-row-${layer.id}`}>
      <div className={styles.rowHead}>
        {order === undefined ? null : <span className={styles.rank} aria-hidden="true">{order.fromTop + 1}</span>}
        {hasSettings ? <button type="button" className={styles.layerDisclosure} aria-label={`${layer.label} settings`}
          aria-expanded={expanded} aria-controls={disclosure?.targetId ?? ownDetailsId} onClick={() => { setExpanded(!expanded); }}>
          {order === undefined ? symbol : null}
          <span>{layer.label}</span>
          {disclosure !== undefined ? <SlidersHorizontalIcon className="icon" aria-hidden="true" />
            : expanded ? <CaretDownIcon className="icon-sm" aria-hidden="true" /> : <CaretRightIcon className="icon-sm" aria-hidden="true" />}
        </button> : null}
        {order === undefined ? null : <span className={styles.orderButtons} role="group" aria-label={`${layer.label} draw order`}>
          <IconAction icon={CaretUpIcon} size="sm" label={`Move ${layer.label} up`} disabled={order.fromTop === 0} onClick={() => { moveLayer(order.id, 1); }} />
          <IconAction icon={CaretDownIcon} size="sm" label={`Move ${layer.label} down`} disabled={order.fromTop === order.count - 1} onClick={() => { moveLayer(order.id, -1); }} />
        </span>}
        <button type="button" className={styles.visibility} role="switch" aria-checked={state.visible} aria-label={layer.label}
          aria-description={state.visible ? "Visible on map. Activate to hide." : "Hidden. Activate to add to the map."}
          title={`${state.visible ? "Hide" : "Show"} ${layer.label}`} onClick={toggle}>
          {hasSettings ? null : <>{symbol}<span>{layer.label}</span></>}
          {variant === "map" ? <span className={styles.check} aria-hidden="true">{state.visible ? <CheckIcon weight="bold" /> : null}</span>
            : state.visible ? <EyeIcon className="icon" aria-hidden="true" /> : <PlusIcon className="icon" aria-hidden="true" />}
        </button>
      </div>
      {quickOpacity && state.visible ? <div className={styles.quickOpacity}>{opacity}</div> : null}
      {disclosure !== undefined ? null : <div id={ownDetailsId} className={styles.rowDetails} data-motion="disclosure" inert={!expanded || !state.visible} hidden={!expanded || !state.visible}>
        {expanded && state.visible ? <>{opacity}{children}</> : null}
      </div>}
    </div>
  );
}

// The model field row's own controls (Phase 4): the product, grouped by the
// catalogue's categories; the frame's state (loading, the backend's error with
// its action, or the hour shown and its source); the colour scale; and the
// product's description and caveat from sharpmod.

import type { ReactNode } from "react";
import { CaretDownIcon, InfoIcon } from "@phosphor-icons/react";
import { Action } from "../../ui/Controls";
import { useForecastContext } from "../../features/forecast/useForecast";
import { compactUtc, forecastLabel } from "../../features/sounding/soundingTime";
import { SoundingErrorNotice } from "../../features/sounding/SoundingErrorNotice";
import { SourceSelect } from "../../features/sounding/SourceFields";
import { useForecastStore } from "../../stores/forecastStore";
import { panelLayers, useMapStore } from "../../stores/mapStore";
import type { FieldProduct } from "../../types/map";
import { parameterChoice, groupMapParameters } from "../mapParameters";
import { selectPanelProduct, usePanelField, type PanelField } from "../panelField";
import { FieldLegend } from "./FieldLegend";
import styles from "./LayerPanel.module.css";

function ProductSelect({ panel, products, value, selected }: { panel: number; products: readonly FieldProduct[]; value: string; selected: string | null }): ReactNode {
  return (
    <SourceSelect label="Product" value={value}
      options={groupMapParameters(products).flatMap(({ category, products }) => products
        .map((product) => ({ value: parameterChoice(product, selected), label: product.label, detail: category })))}
      onChange={(key) => { selectPanelProduct(panel, key); }} />
  );
}

function FrameState({ field, ready }: { field: PanelField; ready: boolean }): ReactNode {
  const context = useForecastContext();
  const { frame, request } = field;
  if (field.blocked === "comparison-unavailable") {
    return <p className={styles.hint} data-feedback="warning">{field.comparison?.target == null ? "Comparison run unavailable" : "Frame unavailable at this valid time"}</p>;
  }
  if (field.blocked === "checking-run") {
    return <p className={styles.hint} data-feedback="loading">Checking run availability</p>;
  }
  if (field.blocked === "loading-models") {
    return <p className={styles.hint} data-feedback="loading">Loading the forecast models</p>;
  }
  if (field.blocked === "other-model" && field.catalog.data !== undefined) {
    const fieldModel = field.catalog.data.fieldModel;
    const label = context?.models.find((model) => model.key === fieldModel)?.label ?? fieldModel;
    return (
      <div className={styles.status}>
        <p className={styles.hint}>{`Map fields come from ${label} runs; ${context?.model.label ?? "this model"} has none here.`}</p>
        <Action
          onClick={() => {
            useForecastStore.getState().setModel(fieldModel);
          }}
        >{`Use ${label}`}</Action>
      </div>
    );
  }
  if (request === null) {
    return null;
  }
  if (frame.isError) {
    return (
      <SoundingErrorNotice
        error={frame.error}
        operation="get_weather_field"
        onRetry={() => {
          void frame.refetch();
        }}
        busy={frame.isFetching}
        testId="field-error"
      />
    );
  }
  if (!ready) {
    return <p className={styles.hint} data-testid="field-loading" data-feedback="loading">{`Loading ${forecastLabel(request.forecastHour)}. A new model hour takes a few seconds.`}</p>;
  }
  return null;
}

/** Product and frame controls in the selected layer's settings area. */
export function FieldControls({ panel }: { panel: number }): ReactNode {
  const field = usePanelField(panel);
  const smoothing = useMapStore((state) => panelLayers(state, panel)["model-field"].smoothing ?? false);
  const { catalog, comparison, product, request } = field;
  const productsAvailable = comparison === null ? catalog.data !== undefined : field.selectableProducts.length > 0;
  const catalogError = catalog.isError ? <SoundingErrorNotice
    error={catalog.error} operation="get_map_catalog" onRetry={() => { void catalog.refetch(); }}
    busy={catalog.isFetching} testId="map-catalog-error" /> : null;
  if (catalogError !== null && (comparison === null || !productsAvailable)) return catalogError;
  if (!productsAvailable || (comparison === null && product === null)) {
    if (field.blocked === "comparison-unavailable") return <FrameState field={field} ready={false} />;
    return <p className={styles.hint} data-feedback="loading">Loading the map products</p>;
  }
  const shown = field.frame.data;
  const ready = !field.frame.isError && shown !== undefined && request !== null && shown.forecastHour === request.forecastHour
    && (comparison === null || (shown.runTime === request.runTime && shown.product === request.product));
  return (
    <div className={styles.extra}>
      <ProductSelect panel={panel} products={field.selectableProducts} selected={field.variant?.key ?? null} value={field.variant?.key ?? product?.key ?? comparison?.product ?? ""} />
      {product?.variants !== undefined && product.variants.length > 0 ? (
        <SourceSelect
          label="Field"
          value={field.variant?.key ?? product.key}
          options={product.variants.map((variant) => ({ value: variant.key, label: variant.label }))}
          onChange={(key) => { selectPanelProduct(panel, key); }}
        />
      ) : null}
      <div className={styles.rendering}>
        <span>Pixels</span>
        <div className={styles.renderingOptions} role="group" aria-label="Pixel rendering" aria-description="Applies to all model parameters in this panel.">
          <button type="button" aria-pressed={!smoothing} title="Original pixel edges" onClick={() => { useMapStore.getState().setFieldSmoothing(false); }}>Sharp</button>
          <button type="button" aria-pressed={smoothing} title="Smooth shapes, crisp colors" onClick={() => { useMapStore.getState().setFieldSmoothing(true); }}>Smooth</button>
        </div>
      </div>
      {product === null ? null : <FieldLegend palette={product.palette} compact />}
      {catalogError ?? <FrameState field={field} ready={ready} />}
      {product === null ? null : <details className={styles.fieldDetails}>
        <summary><InfoIcon className="icon-sm" aria-hidden="true" /><span>Details &amp; source</span><CaretDownIcon className="chevron icon-sm" aria-hidden="true" /></summary>
        <div>
          {ready ? <p className={styles.hint} data-testid="field-shown">{`${forecastLabel(shown.forecastHour)} of the ${compactUtc(shown.runTime)} run, valid ${compactUtc(shown.validTime)}. ${shown.attribution}.`}</p> : null}
          {product.description === "" ? null : <p className={styles.hint}>{product.description}</p>}
          {product.contour === null ? null : <p className={styles.hint}>{`Contours every ${String(product.contour.interval)} ${product.contour.label}.`}</p>}
          {product.caveat === "" ? null : <p className={styles.warning}>{product.caveat}</p>}
        </div>
      </details>}
    </div>
  );
}

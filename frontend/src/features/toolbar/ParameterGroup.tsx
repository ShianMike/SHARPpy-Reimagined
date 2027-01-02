import { CheckIcon } from "@phosphor-icons/react";
import { memo, type ReactNode } from "react";
import { displayUnit, type UnitPreferences } from "../../lib/displayUnits";
import { matchesProduct, parameterChoice } from "../../map/mapParameters";
import type { FieldProduct } from "../../types/map";
import styles from "./ParameterPicker.module.css";

export const ParameterGroup = memo(function ParameterGroup({
  category, products, showHeading, selected, units, onPreview, onChoose,
}: {
  category: string;
  products: readonly FieldProduct[];
  showHeading: boolean;
  selected: string | null;
  units: UnitPreferences;
  onPreview: (product: FieldProduct) => void;
  onChoose: (key: string) => void;
}): ReactNode {
  return <div className={styles.group}>
    {showHeading ? <h3 className={styles.heading}>{category}</h3> : null}
    {products.map((product) => {
      const unit = displayUnit(product.palette.units, units, product.palette.display) || "Index";
      const active = matchesProduct(product, selected);
      const key = parameterChoice(product, selected);
      const variant = product.variants?.find((option) => option.key === key);
      return <button type="button" key={product.key} className={styles.field}
        aria-label={`${product.label}, ${unit}`} aria-pressed={active}
        aria-description={[variant && `${variant.label}.`, product.description, product.caveat].filter(Boolean).join(" ")}
        onFocus={() => { onPreview(product); }} onMouseEnter={() => { onPreview(product); }}
        onClick={() => { onChoose(key); }}>
        {active ? <CheckIcon weight="bold" className="icon-sm" aria-hidden="true" /> : null}
        <span>{product.label}</span>
        <span className={styles.unit}>{unit}</span>
      </button>;
    })}
  </div>;
});

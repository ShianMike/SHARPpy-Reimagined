import { DotsSixIcon, MagnifyingGlassIcon, XIcon } from "@phosphor-icons/react";
import { memo, useCallback, useMemo, useState, type CSSProperties, type ReactNode } from "react";
import { useUiStore } from "../../stores/uiStore";
import { displayUnit, type UnitPreferences } from "../../lib/displayUnits";
import { groupMapParameters, normalizeParameterSearch, parameterSearchText } from "../../map/mapParameters";
import { selectPanelProduct } from "../../map/panelField";
import type { FieldProduct } from "../../types/map";
import { Action, IconAction } from "../../ui/Controls";
import { Surface } from "../../ui/Surface";
import styles from "./ForecastControls.module.css";

const matchesProduct = (product: FieldProduct, key: string | null): boolean =>
  key !== null && (product.key === key || product.variants?.some((variant) => variant.key === key) === true);

interface ParameterGroupList {
  category: string;
  products: readonly FieldProduct[];
}

const ParameterBrowser = memo(function ParameterBrowser({
  panel,
  selected,
  units,
  category,
  categoryIndex,
  matches,
  resultGroups,
  resultCount,
  onSelectCategory,
  onResetFilters,
  onPreview,
  onDone,
}: {
  panel: number;
  selected: string | null;
  units: UnitPreferences;
  category: string;
  categoryIndex: number;
  matches: readonly ParameterGroupList[];
  resultGroups: readonly ParameterGroupList[];
  resultCount: number;
  onSelectCategory: (category: string) => void;
  onResetFilters: () => void;
  onPreview: (key: string) => void;
  onDone: () => void;
}): ReactNode {
  return (
    <div className={styles.parameterBrowser}>
      <nav aria-label="Parameter categories" className={styles.categories} data-selection-track="vertical"
        style={{ "--selection-index": categoryIndex } as CSSProperties}>
        <button type="button" aria-current={category === "All" ? "true" : undefined} onClick={() => { onSelectCategory("All"); }}>
          <span>All</span><small>{matches.reduce((count, group) => count + group.products.length, 0)}</small>
        </button>
        {matches.map((group) => <button type="button" key={group.category} aria-current={category === group.category ? "true" : undefined}
          onClick={() => { onSelectCategory(group.category); }}><span>{group.category}</span><small>{group.products.length}</small></button>)}
      </nav>
      <section key={category} data-motion="fade" className={styles.results} aria-label="Parameter results">
        <div className={styles.resultHeading}><strong>{category === "All" ? "All parameters" : category}</strong><span aria-live="polite">{resultCount}</span></div>
        {resultGroups.map((group) => <div key={group.category} className={styles.parameterGroup}>
          {category === "All" ? <h3 className={styles.parameterGroupTitle}>{group.category}</h3> : null}
          {group.products.map((product) => {
            const unit = displayUnit(product.palette.units, units, product.palette.display) || "Index";
            return <button type="button" className={styles.product} key={product.key} aria-label={`${product.label}, ${unit}`}
              aria-pressed={matchesProduct(product, selected)} aria-description={`${product.description} ${product.caveat}`}
              onFocus={() => { onPreview(product.key); }} onMouseEnter={() => { onPreview(product.key); }} onClick={() => {
                const next = matchesProduct(product, selected) && selected !== null ? selected : product.key;
                selectPanelProduct(panel, next, true);
                onDone();
              }}><strong>{product.label}</strong><span className={styles.productUnit}>{unit}</span></button>;
          })}
        </div>)}
        {resultCount > 0 ? null : <div className={styles.empty}><p>No matching parameters.</p><Action onClick={onResetFilters}>Reset filters</Action></div>}
      </section>
    </div>
  );
});

export function ParameterPicker({ panel, products, selected, anchor, onClose }: {
  panel: number; products: readonly FieldProduct[]; selected: string | null; anchor: HTMLElement | null; onClose: () => void;
}): ReactNode {
  const units = useUiStore((state) => state.units);
  const [query, setQuery] = useState("");
  const [chosenCategory, setCategory] = useState("All");
  const [preview, setPreview] = useState(selected);
  const groups = useMemo(() => groupMapParameters(products), [products]);
  const matches = useMemo(() => {
    const filter = normalizeParameterSearch(query);
    return filter === "" ? groups : groups.map((group) => ({
      ...group,
      products: group.products.filter((product) => parameterSearchText(product).includes(filter)),
    }));
  }, [groups, query]);
  const categoryIndex = useMemo(() => Math.max(0, ["All", ...groups.map((group) => group.category)].indexOf(chosenCategory)), [groups, chosenCategory]);
  const category = categoryIndex === 0 ? "All" : groups[categoryIndex - 1]?.category ?? "All";
  const resultGroups = useMemo(
    () => matches.filter((group) => group.products.length > 0 && (category === "All" || group.category === category)),
    [matches, category],
  );
  const results = useMemo(() => resultGroups.flatMap((group) => group.products), [resultGroups]);
  const detail = results.find((product) => matchesProduct(product, preview))
    ?? results.find((product) => matchesProduct(product, selected))
    ?? results[0];
  const done = useCallback((): void => { onClose(); anchor?.focus(); }, [onClose, anchor]);
  const resetFilters = useCallback((): void => { setQuery(""); setCategory("All"); }, []);
  return <>
    <Surface as="section" elevation="popover" aria-label="Parameter browser" className={styles.parameterMain}>
    <header className={styles.dialogHeader} data-popover-drag><IconAction icon={DotsSixIcon} size="sm" label="Move popup" data-popover-move aria-description="Drag to move. Arrow keys move the popup; Home centers it on the screen." /><h2>Parameters</h2><IconAction icon={XIcon} size="sm" label="Close parameter selector" onClick={done} /></header>
    <label className={styles.search}><MagnifyingGlassIcon className="icon-sm" aria-hidden="true" /><input data-autofocus type="search" aria-label="Search parameters" placeholder="Find a parameter…" value={query} onChange={(event) => { setQuery(event.target.value); }} /></label>
    <ParameterBrowser
      panel={panel}
      selected={selected}
      units={units}
      category={category}
      categoryIndex={categoryIndex}
      matches={matches}
      resultGroups={resultGroups}
      resultCount={results.length}
      onSelectCategory={setCategory}
      onResetFilters={resetFilters}
      onPreview={setPreview}
      onDone={done}
    />
    </Surface>
    <Surface as="section" elevation="popover" aria-label="Parameter description" className={styles.parameterDetail} id="parameter-description" tabIndex={0}>{detail === undefined ? <p>Search by name or choose a category.</p> : <><strong>{detail.label}<span className={styles.productUnit}>{displayUnit(detail.palette.units, units, detail.palette.display) || "Index"}</span></strong><p>{detail.description}</p>{detail.caveat === "" ? null : <p>{detail.caveat}</p>}</>}</Surface>
  </>;
}

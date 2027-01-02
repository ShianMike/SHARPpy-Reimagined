import { CaretDownIcon, CaretUpIcon, DotsSixIcon, MagnifyingGlassIcon, XIcon } from "@phosphor-icons/react";
import { useCallback, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent, type ReactNode } from "react";
import { displayUnit, type UnitPreferences } from "../../lib/displayUnits";
import { coreMapParameters, groupMapParameters, matchesProduct, normalizeParameterSearch, parameterChoice, parameterSearchText } from "../../map/mapParameters";
import { selectPanelProduct } from "../../map/panelField";
import { useUiStore } from "../../stores/uiStore";
import type { FieldProduct } from "../../types/map";
import { Action, IconAction } from "../../ui/Controls";
import { Surface } from "../../ui/Surface";
import { ParameterGroup } from "./ParameterGroup";
import styles from "./ParameterPicker.module.css";

function ParameterDetail({ product, selected, units }: {
  product: FieldProduct; selected: string | null; units: UnitPreferences;
}): ReactNode {
  const key = parameterChoice(product, selected);
  const variant = product.variants?.find((item) => item.key === key);
  const region = useRef<HTMLElement>(null);
  useLayoutEffect(() => {
    if (region.current) region.current.scrollTop = 0;
  }, [key]);
  const { palette } = product;
  const unit = displayUnit(palette.units, units, palette.display) || "Index";
  const colors = palette.stops.map(([, color], index, stops) => palette.stepped
    ? `${color} ${String(100 * index / stops.length)}% ${String(100 * (index + 1) / stops.length)}%`
    : color);
  return <section ref={region} aria-label="Parameter description" className={styles.detail} id="parameter-description" tabIndex={0}>
    <div className={styles.readout}>
      <strong>{product.label}</strong>
      {variant ? <span>{variant.label}</span> : null}
      <span className={styles.sample} aria-hidden="true" style={{ "--colors": colors.join(", ") } as CSSProperties} />
      <span className={styles.unit}>{unit}</span>
    </div>
    <p>{product.description}</p>
    {product.caveat === "" ? null : <p className={styles.caveat}>{product.caveat}</p>}
  </section>;
}

function navigate(event: KeyboardEvent<HTMLElement>, search: HTMLInputElement | null): void {
  const target = event.target;
  if (!(target instanceof HTMLButtonElement) || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
  if (!["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End", "PageUp", "PageDown"].includes(event.key)) return;
  event.preventDefault();
  const buttons = Array.from(event.currentTarget.querySelectorAll("button"));
  const index = buttons.indexOf(target);
  const backward = event.key === "ArrowUp" || event.key === "ArrowLeft" || event.key === "PageUp";
  let next = index + (backward ? -1 : 1);
  if (event.key === "Home") next = 0;
  else if (event.key === "End") next = buttons.length - 1;
  else if (event.key === "PageUp" || event.key === "PageDown") {
    const page = Math.max(1, Math.floor(event.currentTarget.clientHeight / (target.offsetHeight || 1)) - 1);
    next = Math.max(0, Math.min(buttons.length - 1, index + (backward ? -page : page)));
  }
  if (next < 0) search?.focus();
  else buttons[next]?.focus();
}

interface PickerProps {
  model: string;
  panel: number;
  products: readonly FieldProduct[];
  selected: string | null;
  anchor: HTMLElement | null;
  onClose: () => void;
}

export function ParameterPicker(props: PickerProps): ReactNode {
  return <ParameterBrowser key={props.model} {...props} />;
}

function ParameterBrowser({ model, panel, products, selected, anchor, onClose }: PickerProps): ReactNode {
  const units = useUiStore((state) => state.units);
  const [expanded, setExpanded] = useState(false);
  const [query, setQuery] = useState("");
  const [chosenCategory, setCategory] = useState("All");
  const [searchCategory, setSearchCategory] = useState("All");
  const [preview, setPreview] = useState<FieldProduct | null>(null);
  const search = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLElement>(null);
  const core = useMemo(() => coreMapParameters(model, products), [model, products]);
  const filter = normalizeParameterSearch(query);
  const searching = filter !== "";
  const source = expanded || searching ? products : core;
  const groups = useMemo(() => groupMapParameters(source), [source]);
  const matches = useMemo(() => filter === "" ? groups : groups.map((group) => ({
    ...group,
    products: group.products.filter((product) => parameterSearchText(product).includes(filter)),
  })), [groups, filter]);
  const activeCategory = searching ? searchCategory : chosenCategory;
  const category = groups.some((group) => group.category === activeCategory) ? activeCategory : "All";
  const visible = useMemo(() => matches.filter((group) =>
    group.products.length > 0 && (category === "All" || group.category === category)), [matches, category]);
  const categories = useMemo(() => [
    { name: "All", label: "All Categories", count: matches.reduce((n, group) => n + group.products.length, 0) },
    ...matches.map((group) => ({ name: group.category, label: group.category, count: group.products.length })),
  ], [matches]);
  const results = useMemo(() => visible.flatMap((group) => group.products), [visible]);
  // A field outside the core list is still selected on the map.
  const current = useMemo(() => products.find((product) => matchesProduct(product, selected)), [products, selected]);
  const showCurrent = current && ((!searching && category === "All") || results.includes(current));
  const detail = preview && results.includes(preview) ? preview : showCurrent ? current : results[0];
  const done = useCallback((): void => { onClose(); anchor?.focus(); }, [onClose, anchor]);
  const choose = useCallback((key: string): void => {
    selectPanelProduct(panel, key, true);
    done();
  }, [panel, done]);

  useLayoutEffect(() => {
    const region = list.current;
    if (!region) return;
    region.scrollTop = 0;
    if (filter === "" && region.clientHeight) region.querySelector("[aria-pressed=true]")?.scrollIntoView({ block: "nearest" });
  }, [category, filter, expanded, current?.key]);

  function clearSearch(): void {
    setQuery("");
    setPreview(null);
    search.current?.focus();
  }

  function resetFilters(): void {
    setCategory("All");
    setExpanded(false);
    clearSearch();
  }

  function searchKey(event: KeyboardEvent<HTMLInputElement>): void {
    if (event.nativeEvent.isComposing || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    if (event.key === "Enter" && results.length === 1 && results[0]) {
      event.preventDefault();
      choose(parameterChoice(results[0], selected));
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const buttons = list.current?.querySelectorAll("button");
      buttons?.[event.key === "ArrowDown" ? 0 : buttons.length - 1]?.focus();
    }
  }

  return <Surface as="section" elevation="popover" aria-label="Parameter browser" className={styles.browser}>
    <header className={styles.header}>
      <div className={styles.handle} data-popover-drag>
        <IconAction icon={DotsSixIcon} size="sm" label="Move popup" data-popover-move
          aria-description="Drag to move. Arrow keys move the popup. Home centers it on the screen." />
        <h2>Parameters</h2>
      </div>
      <div className={styles.search}>
        <MagnifyingGlassIcon className="icon" aria-hidden="true" />
        <input ref={search} data-autofocus type="search" aria-label="Search parameters" placeholder="Search all parameters"
          onFocus={(event) => {
            // A fast reopen can reuse the instance during the popover's closing animation.
            if (anchor !== null && event.relatedTarget === anchor) resetFilters();
          }}
          value={query} onKeyDown={searchKey} onChange={(event) => {
            setQuery(event.target.value);
            setSearchCategory("All");
            setPreview(null);
          }} />
        <span role="status">{filter ? `${String(results.length)} ${results.length === 1 ? "result" : "results"}` : null}</span>
        {query && <IconAction icon={XIcon} size="sm" label="Clear search" onClick={clearSearch} />}
      </div>
      <div className={styles.actions}>
        {core !== products && !searching ? <button className={styles.expand} type="button" aria-expanded={expanded}
          onClick={() => {
            setExpanded(!expanded);
            setPreview(null);
            if (expanded && !core.some((item) => item.category === category)) setCategory("All");
          }}>
          {expanded ? "Show Fewer" : "Show All"}
          {expanded ? <CaretUpIcon className="icon-sm" aria-hidden="true" /> : <CaretDownIcon className="icon-sm" aria-hidden="true" />}
        </button> : null}
        <IconAction icon={XIcon} size="sm" label="Close parameter selector" onClick={done} />
      </div>
    </header>
    <div className={styles.body}>
      <nav aria-label="Parameter categories" className={styles.categories} onKeyDown={(event) => { navigate(event, search.current); }}>
        {categories.map(({ name, label, count }) =>
          <button key={name} type="button" aria-current={category === name ? "true" : undefined}
            aria-label={`${label}, ${String(count)} ${count === 1 ? "parameter" : "parameters"}`}
            onClick={(event) => {
              if (searching) setSearchCategory(name);
              else setCategory(name);
              setPreview(null);
              if (event.currentTarget.clientWidth) event.currentTarget.scrollIntoView({ block: "nearest", inline: "nearest" });
            }}>
            <span>{label}</span><small>{count}</small>
          </button>)}
      </nav>
      <section ref={list} className={styles.results} aria-label="Parameter results"
        onKeyDown={(event) => { navigate(event, search.current); }}>
        {visible.map((group) => <ParameterGroup key={group.category} {...group} showHeading={category === "All"}
          selected={selected} units={units} onPreview={setPreview} onChoose={choose} />)}
        {results.length === 0 ? <div className={styles.empty}>
          <p>No matching parameters.</p>
          <Action onClick={resetFilters}>Reset Filters</Action>
        </div> : null}
      </section>
    </div>
    {detail ? <ParameterDetail product={detail} selected={selected} units={units} /> : null}
  </Surface>;
}

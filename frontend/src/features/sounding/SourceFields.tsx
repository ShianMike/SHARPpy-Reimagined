import { CalendarDotsIcon, CheckIcon, CaretDownIcon, DotsSixIcon, MagnifyingGlassIcon, XIcon, type Icon } from "@phosphor-icons/react";
import { createContext, Fragment, useContext, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Popover } from "../../components/Popover";
import { cx } from "../../lib/cx";
import { formatCoordinates, stationLocation } from "../../stations/stationFormat";
import type { Station } from "../../types/contracts";
import { IconAction } from "../../ui/Controls";
import { RunCalendar } from "../toolbar/RunCalendar";
import { SourceChoices, verticalChoice, type ChoiceLayout, type SourceOption } from "./SourceChoices";
import choices from "./SourceChoices.module.css";
import { releaseTime, utcDate } from "./soundingTime";
import styles from "./Sounding.module.css";
import panel from "./SourcePanel.module.css";
import toolbar from "../toolbar/ForecastControls.module.css";
import mobile from "./SoundingPopups.module.css";

// The same picker also appears on the map. Follow the sounding sheet through portals.
export const CompactSounding = createContext(false);

// Decimal keyboards do not always include a minus key.
export function CoordinateField({ label, name, id, value, onChange, invalid, required, onBlur, disabled, placeholder }: {
  label: ReactNode; name: string; id?: string; value: string; onChange: (value: string) => void;
  invalid?: boolean; required?: boolean; onBlur?: () => void; disabled?: boolean; placeholder?: string;
}): ReactNode {
  const inSheet = useContext(CompactSounding);
  const fallbackId = useId();
  const inputId = id ?? fallbackId;
  const toggle = (): void => {
    const text = value.trim();
    onChange(text.startsWith("-") ? text.slice(1) : "-" + text.replace(/^\+/, ""));
  };
  return <div className={styles.field}>
    <label htmlFor={inputId}>{label}</label>
    <div className={panel.coordinate}>
      <input id={inputId} className={styles.input} inputMode="decimal" aria-label={name} aria-required={required}
        aria-invalid={invalid} aria-describedby={invalid ? `${inputId}-error` : undefined}
        disabled={disabled} placeholder={placeholder} value={value} onBlur={onBlur}
        onChange={(event) => { onChange(event.target.value); }} />
      {inSheet ? <button type="button" aria-label={`Change sign of ${name.toLowerCase()}`} aria-controls={inputId}
        disabled={disabled} onPointerDown={(event) => { event.preventDefault(); }} onClick={toggle}>±</button> : null}
    </div>
  </div>;
}

export function StationDetails({ station }: { station: Station }): ReactNode {
  const name = stationLocation(station.name);
  return <>
    <strong title={name}>{name}</strong>
    <span className={panel.coordinates}>{formatCoordinates(station)}</span>
  </>;
}

export function SourceSelect<T extends string | number>({ label, inlineLabel, value, options: inputOptions, onChange, disabled = false, compact = false, toolbarIcon: ToolbarIcon, popup, searchLabel, placeholder }: {
  label: string; value: T; options: readonly SourceOption<T>[]; onChange: (value: T) => void; disabled?: boolean; compact?: boolean; placeholder?: string;
  inlineLabel?: string; toolbarIcon?: Icon; popup?: "list" | ChoiceLayout; searchLabel?: string;
}): ReactNode {
  const id = useId();
  const inSheet = useContext(CompactSounding);
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null);
  const list = useRef<HTMLDivElement>(null);
  const [open, setOpen] = useState(false);
  const [focusSearch, setFocusSearch] = useState(false);
  const [opensAbove, setOpensAbove] = useState(false);
  const [focused, setFocused] = useState(0);
  const [query, setQuery] = useState("");
  const search = useRef({ text: "", time: 0 });
  const toolbarPicker = ToolbarIcon !== undefined && popup !== undefined;
  const floatingPicker = toolbarPicker || (inSheet && popup !== undefined);
  const controlMenu = popup === undefined && (inlineLabel !== undefined || compact);
  const layout = popup === "list" ? undefined : popup;
  const ModelOptions = layout === "models" ? "div" : Fragment;
  const [domain, setDomain] = useState<string | null>(null);
  const domains = layout === "models" ? [...new Set(inputOptions.flatMap((item) => item.group ?? []))] : [];
  const filter = query.trim().toLowerCase();
  const groups = [...new Set(inputOptions.map((option) => option.group))];
  const grouped = groups.length < 2 ? inputOptions : groups.flatMap((group) => inputOptions.filter((option) => option.group === group));
  const options = filter === "" ? domain === null ? grouped : grouped.filter((option) => option.group === domain)
    : grouped.filter((option) => [option.label, option.shortLabel, option.detail, option.group, option.region, option.grid]
      .join(" ").toLowerCase().includes(filter));
  const selected = Math.max(0, options.findIndex((option) => option.value === value));
  const current = inputOptions.find((option) => option.value === value);
  const selectedLabel = current?.label ?? placeholder ?? inputOptions[0]?.label ?? "Choose…";
  const show = (keyboard: boolean): void => {
    setFocusSearch(keyboard);
    if (controlMenu && anchor !== null) {
      const { top, bottom } = anchor.getBoundingClientRect();
      const viewport = window.visualViewport;
      const visible = viewport?.scale === 1 && viewport.height > 0 ? viewport : null;
      const start = visible?.offsetTop ?? 0;
      setOpensAbove(top - start > start + (visible?.height ?? window.innerHeight) - bottom);
    }
    setQuery("");
    setDomain(null);
    setFocused(Math.max(0, grouped.findIndex((option) => option.value === value)));
    search.current.text = "";
    setOpen(true);
  };
  const choose = (next: T): void => { onChange(next); setOpen(false); setQuery(""); anchor?.focus(); };
  const onKeyDown = (event: KeyboardEvent<HTMLDivElement>): void => {
    if (disabled || options.length === 0) return;
    let next = focused;
    if (layout !== undefined && list.current !== null && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
      next = verticalChoice(list.current, focused, event.key === "ArrowDown" ? 1 : -1);
    } else if (event.key === "ArrowDown") next = (focused + 1) % options.length;
    else if (event.key === "ArrowUp") next = (focused + options.length - 1) % options.length;
    else if (layout !== undefined && event.key === "ArrowRight") next = (focused + 1) % options.length;
    else if (layout !== undefined && event.key === "ArrowLeft") next = (focused + options.length - 1) % options.length;
    else if (event.key === "Home") next = 0;
    else if (event.key === "End") next = options.length - 1;
    else if (event.key.length === 1 && event.key !== " " && !event.ctrlKey && !event.metaKey && !event.altKey) {
      const now = event.timeStamp;
      search.current = { text: (now - search.current.time < 700 ? search.current.text : "") + event.key.toLowerCase(), time: now };
      const match = options.findIndex((option) => option.label.toLowerCase().startsWith(search.current.text)
        || (layout === "members" && option.label.split(" ").at(-1)?.startsWith(search.current.text) === true));
      if (match !== -1) next = match;
    } else return;
    event.preventDefault();
    setFocused(next);
    list.current?.querySelectorAll<HTMLButtonElement>("[role=option]")[next]?.focus();
  };
  return <div className={ToolbarIcon === undefined ? cx(styles.field, inlineLabel !== undefined && styles.inlineField) : toolbar.select} data-compact={compact}>
    {compact || ToolbarIcon !== undefined ? null : <label htmlFor={id}>{inlineLabel ?? label}</label>}
    <button ref={setAnchor} id={id} type="button" value={value} disabled={disabled} role="combobox" aria-label={label} aria-description={toolbarPicker ? selectedLabel : undefined} aria-haspopup={popup === undefined ? "listbox" : "dialog"} aria-expanded={open} aria-controls={open ? `${id}-options` : undefined}
      className={ToolbarIcon === undefined ? styles.fieldButton : toolbar.trigger} onClick={(event) => { if (open) setOpen(false); else show(event.detail === 0); }} onKeyDown={(event) => {
        if (event.key === "ArrowDown" || event.key === "ArrowUp") { event.preventDefault(); show(true); }
      }}>{ToolbarIcon === undefined ? <span>{selectedLabel}</span> : <><ToolbarIcon className="icon-sm" aria-hidden="true" /><span className={toolbar.triggerCopy}>
        <span className={toolbar.name}>{inlineLabel ?? label}</span>
        <strong>{selectedLabel}</strong>
        {current?.shortLabel === undefined ? null : <strong className={toolbar.compactValue} data-length={selectedLabel.length > 18 ? "long" : selectedLabel.length > 12 ? "medium" : undefined}>{current.shortLabel}</strong>}
      </span></>}<CaretDownIcon className="chevron icon-sm" aria-hidden="true" /></button>
    <Popover open={open} anchor={anchor} onClose={() => { setOpen(false); setQuery(""); }}
      role={popup === undefined ? "listbox" : "dialog"} label={label} id={`${id}-options`} initialFocus="first"
      width={popup === undefined ? "anchor" : "content"} movable={floatingPicker} keepPosition={toolbarPicker || (inSheet && layout === "models")}
      side={popup !== undefined && !floatingPicker ? "right" : opensAbove ? "top" : "bottom"}
      className={cx(inSheet && mobile.popup, layout !== undefined ? cx(choices.panel, layout === "models" && choices.models, inSheet && choices.sheet)
        : popup === undefined ? cx(styles.sourceMenu, controlMenu && styles.controlMenu)
        : toolbarPicker ? cx(toolbar.picker, toolbar.forecastPicker, toolbar.sourcePicker) : cx(styles.sourcePicker, inlineLabel !== undefined && styles.formPicker))}>{() => <>
      {popup === undefined ? null : <header className={layout !== undefined ? choices.header : toolbarPicker ? toolbar.dialogHeader : styles.pickerHeader} data-popover-drag={floatingPicker ? true : undefined}>
        {toolbarPicker ? <IconAction icon={DotsSixIcon} size="sm" label="Move popup" data-popover-move aria-description="Drag to move. Arrow keys move the popup; Home centers it on the screen." /> : null}
        <h2>{layout === "members" && toolbarPicker ? "Ensemble Field" : label}</h2>
        {layout === "models" ? <span className={choices.count}>{String(options.length)} {options.length === 1 ? "model" : "models"}</span> : null}
        <IconAction icon={XIcon} size="sm" label={`Close ${label.toLowerCase()} picker`} onClick={() => { setOpen(false); setQuery(""); anchor?.focus(); }} />
      </header>}
      <ModelOptions>
        {searchLabel === undefined ? null : <label className={layout !== undefined ? choices.search : toolbarPicker ? toolbar.search : styles.pickerSearch}>
          <MagnifyingGlassIcon className="icon-sm" aria-hidden="true" />
          <input data-autofocus={!inSheet || focusSearch ? true : undefined} type="search" aria-label={searchLabel} placeholder={searchLabel} value={query} onChange={(event) => { setQuery(event.target.value); setDomain(null); setFocused(0); if (list.current !== null) list.current.scrollTop = 0; }} onKeyDown={(event) => {
            if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
            event.preventDefault();
            const choices = list.current?.querySelectorAll<HTMLButtonElement>("[role=option]");
            choices?.[event.key === "ArrowDown" ? 0 : choices.length - 1]?.focus();
          }} />
        </label>}
        {domains.length > 1 ? <nav className={choices.domains} aria-label="Model groups">
          {[null, ...domains].map((category) => <button key={category ?? "all"} type="button" aria-pressed={domain === category}
            onClick={() => { setQuery(""); setDomain(category); setFocused(0); if (list.current !== null) list.current.scrollTop = 0; }}>
            {category ?? "All"}
          </button>)}
        </nav> : null}
        <div ref={list} onKeyDown={onKeyDown} className={layout !== undefined ? choices.body : popup === undefined ? undefined : toolbarPicker ? toolbar.dialogBody : styles.pickerBody} role={popup === undefined ? undefined : "listbox"} aria-label={popup === undefined ? undefined : label}>
          {layout !== undefined ? <SourceChoices layout={layout} options={options} value={value} focused={focused} disabled={disabled} setFocused={setFocused} choose={choose} /> : groups.map((group) => <div key={group ?? ""} role={group === undefined ? undefined : "group"} aria-label={group} className={group === undefined ? undefined : styles.sourceGroup}>
            {group === undefined ? null : <div className={styles.sourceGroupHeading} aria-hidden="true">{group}</div>}
            <div className={toolbarPicker ? toolbar.modelChoices : undefined}>
              {options.map((option, index) => option.group !== group ? null : <button key={option.value} type="button" value={option.value} disabled={disabled} role="option" aria-label={option.label} aria-description={option.detail} aria-selected={option.value === value} tabIndex={focused === index ? 0 : -1}
                data-autofocus={searchLabel === undefined && selected === index ? true : undefined} className={toolbarPicker ? toolbar.modelChoice : styles.sourceOption} onFocus={() => { setFocused(index); }} onClick={() => { choose(option.value); }}>
                <span className={toolbarPicker ? toolbar.modelIdentity : undefined}>{toolbarPicker ? <strong>{option.label}</strong> : option.shortLabel ?? option.label}{option.detail === undefined ? null : <small>{option.detail}</small>}</span>
                {toolbarPicker && option.value === value ? <CheckIcon className="icon-sm" aria-hidden="true" /> : null}
              </button>)}
            </div>
          </div>)}
          {options.length === 0 ? <p role="status" className={styles.pickerEmpty}>No matches.</p> : null}
        </div>
      </ModelOptions>
      {toolbarPicker && searchLabel !== undefined ? <footer className={toolbar.pickerFooter}>
        <span role="status">{filter === "" ? `${String(inputOptions.length)} choices` : `${String(options.length)} of ${String(inputOptions.length)}`}</span>
        <span>Selected <strong>{selectedLabel}</strong></span>
      </footer> : null}
    </>}</Popover>
  </div>;
}

export function SourceDate({ label = "Date (UTC)", inlineLabel = label, value, min = "0001-01-01", max = utcDate(new Date()), disabled = false, onChange }: {
  label?: string; inlineLabel?: string; value: string; min?: string; max?: string; disabled?: boolean; onChange: (date: string) => void;
}): ReactNode {
  const id = useId();
  const inSheet = useContext(CompactSounding);
  const [anchor, setAnchor] = useState<HTMLButtonElement | null>(null);
  const [open, setOpen] = useState(false);
  const time = releaseTime(value, 0);
  const close = (): void => { setOpen(false); anchor?.focus(); };
  return <div className={cx(styles.field, styles.inlineField)}>
    <label htmlFor={id}>{inlineLabel}</label>
    <button ref={setAnchor} id={id} type="button" value={value} disabled={disabled} aria-label={label} aria-haspopup="dialog" aria-expanded={open} aria-controls={open ? `${id}-calendar` : undefined}
      className={styles.fieldButton} onClick={() => { setOpen(!open); }}>
      <span>{time === null ? "Choose a date" : new Intl.DateTimeFormat("en-GB", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" }).format(new Date(time))}</span><CalendarDotsIcon className="icon-sm" aria-hidden="true" />
    </button>
    <Popover open={open} anchor={anchor} onClose={() => { setOpen(false); }} role="dialog" label={label} id={`${id}-calendar`}
      initialFocus="first" movable={inSheet} side={inSheet ? "bottom" : "right"}
      className={cx(styles.sourceCalendar, inSheet && mobile.popup, inSheet && mobile.calendar)}>
      <RunCalendar value={time === null ? max : value} min={min} max={max} label={label} closeLabel="Done" onChange={onChange} onClose={close} />
    </Popover>
  </div>;
}

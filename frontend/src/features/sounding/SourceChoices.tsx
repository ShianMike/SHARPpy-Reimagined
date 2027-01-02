import { ClockIcon, CrosshairSimpleIcon, StackIcon, TimerIcon } from "@phosphor-icons/react";
import type { CSSProperties, ReactNode } from "react";
import styles from "./SourceChoices.module.css";

export type ChoiceLayout = "models" | "members" | "cycles" | "clock" | "forecast";
export interface SourceOption<T> {
  value: T;
  label: string;
  shortLabel?: string;
  detail?: string | undefined;
  group?: string;
  grid?: string | null;
  region?: string;
  archived?: boolean;
  cycle?: "Pending" | "Latest" | undefined;
}

function memberLabel(label: string): { group: string; number: string } | null {
  // NAEFS and HGEFS each have two independent numbering systems. Keep the source key
  // and accessible name intact even when only the number is printed.
  const match = /^(Member|Run member|GEFS|GEPS|AIGEFS) (\d+)$/u.exec(label);
  const number = match?.[2];
  if (number === undefined) return null;
  const group = match?.[1] === "GEFS" || match?.[1] === "GEPS" || match?.[1] === "AIGEFS" ? match[1] : "Members";
  return { group, number: number.padStart(2, "0") };
}

/** Follow visual columns even when the popup reflows or a group ends early. */
export function verticalChoice(list: HTMLDivElement, index: number, direction: 1 | -1): number {
  const options = Array.from(list.querySelectorAll<HTMLElement>("[role=option]"));
  const origin = options[index]?.getBoundingClientRect();
  if (origin === undefined || origin.height === 0) return (index + direction + options.length) % options.length;
  const x = origin.left + origin.width / 2;
  let target = index, distance = Infinity, row: number | undefined;
  for (let step = 1; step < options.length; step += 1) {
    const next = (index + step * direction + options.length) % options.length;
    const box = options[next]?.getBoundingClientRect();
    if (box === undefined || box.top === origin.top) continue;
    row ??= box.top;
    if (row !== box.top) break;
    const dx = Math.abs(box.left + box.width / 2 - x);
    if (dx < distance) { target = next; distance = dx; }
  }
  return target === index ? (index + direction + options.length) % options.length : target;
}

function ClockScale({ selected }: { selected: string }): ReactNode {
  const hour = Number(selected.slice(0, 2));
  return <div className={styles.scale} aria-hidden="true">
    <ClockIcon className="icon-sm" />
    <span>{Array.from({ length: 24 }, (_, slot) =>
      <i key={slot} data-current={slot === hour} />)}</span>
    <strong>{selected}</strong>
  </div>;
}

function contents<T>(layout: ChoiceLayout, option: SourceOption<T>): ReactNode {
  const { label, shortLabel, detail } = option;
  if (layout === "models") {
    return <>
      <span className={styles.identity}>{shortLabel ?? label}
        {option.archived === true ? <small>Archive</small> : null}
      </span>
      <small>{option.region === option.group ? null : option.region}</small>
      <span className={styles.spacing}>{option.grid}</span>
    </>;
  }
  if (layout === "members") {
    const member = memberLabel(label);
    if (member !== null) return member.number;
    const Icon = label === "Control" ? CrosshairSimpleIcon : StackIcon;
    return <><Icon aria-hidden="true" className="icon-sm" />{label}</>;
  }
  if (layout === "cycles") return <>
    <strong>{label}</strong>
    {option.cycle === undefined ? null : <span className={styles.status} data-status={option.cycle}>{option.cycle}</span>}
    <small>{detail}</small>
  </>;
  return <><strong>{label}</strong>{detail === undefined ? null : <small>{detail}</small>}</>;
}

function groupName<T>(layout: ChoiceLayout, option: SourceOption<T>): string {
  if (layout === "members") return memberLabel(option.label)?.group ?? "";
  if (layout === "clock") return "";
  return option.group ?? "";
}

export function SourceChoices<T extends string | number>({
  layout, options, value, focused, disabled, setFocused, choose,
}: {
  layout: ChoiceLayout; options: readonly SourceOption<T>[]; value: T; focused: number;
  disabled: boolean; setFocused: (index: number) => void; choose: (next: T) => void;
}): ReactNode {
  const groups = new Map<string, number[]>();
  options.forEach((option, index) => {
    const name = groupName(layout, option);
    const group = groups.get(name);
    if (group === undefined) groups.set(name, [index]);
    else group.push(index);
  });
  const shortDays = layout === "forecast" && Array.from(groups.values()).every((day) => day.length <= 8);
  const clock = layout === "clock" || layout === "cycles";
  const selected = options.find((option) => option.value === value)?.label;
  return <>
    {clock && selected !== undefined ? <ClockScale selected={selected} /> : null}
    {Array.from(groups, ([name, indexes]) => {
      const named = layout === "members" && name === "";
      const rows = layout === "models" || (layout === "cycles" && indexes.length <= 6);
      const columns = rows ? 1 : named ? Math.min(indexes.length, 2)
        : layout === "members" ? indexes.length > 30 ? 7 : indexes.length % 5 === 0 ? 5 : 6
        : shortDays || layout === "cycles" || (layout === "clock" && indexes.length === 8) ? 4 : 6;
      return <div key={name} role={name === "" ? undefined : "group"} aria-label={name || undefined}
        className={styles.group} data-layout={layout} data-named={named} data-rows={rows}
        style={{ "--choice-columns": columns } as CSSProperties}>
        {name === "" ? null : <div className={styles.caption} aria-hidden="true">
          {layout === "forecast" ? <TimerIcon className="icon-sm" /> : null}
          <span>{name}</span>
          {layout === "models" ? <span>Grid</span> : layout === "cycles" ? <span>Range</span> : null}
        </div>}
        <div className={styles.cells}>
          {indexes.map((index) => {
            const option = options[index];
            if (option === undefined) return null;
            const description = option.cycle === undefined ? option.detail : [option.cycle, option.detail].join(" · ");
            return <button key={option.value} type="button" value={option.value} role="option" disabled={disabled}
              aria-label={option.label} aria-description={description} aria-selected={option.value === value}
              tabIndex={focused === index ? 0 : -1} data-autofocus={layout !== "models" && focused === index ? true : undefined}
              className={styles.option} onFocus={() => { setFocused(index); }} onClick={() => { choose(option.value); }}>
              {contents(layout, option)}
            </button>;
          })}
        </div>
      </div>;
    })}
  </>;
}

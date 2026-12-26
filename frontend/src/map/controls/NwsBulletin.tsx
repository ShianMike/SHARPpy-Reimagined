import { Fragment, type ReactNode } from "react";
import styles from "./MapDetailPopup.module.css";

interface Row {
  label: string;
  text: string;
}

interface Block {
  kind: "fields" | "section" | "list" | "paragraph";
  rows: [Row, ...Row[]];
}

// Match NWS field markers only at line starts. Ellipses also occur in ordinary prose.
const field = /^(?:\*\s*)?(WHAT|WHERE|WHEN|IMPACTS?|HAZARDS?|SOURCE|TIMING|VISIBILITY|ADDITIONAL DETAILS|ADDITIONAL INFORMATION)\s*(?:\.{3}|…)\s*/u;
const period = /^\.(TODAY|TONIGHT|OVERNIGHT|THIS AFTERNOON|THIS EVENING|REST OF TODAY|REST OF TONIGHT|(?:MON|TUE|WED|THU|FRI|SAT|SUN)(?: NIGHT)?)\.{3}\s*/u;

function bulletinBlocks(text: string): Block[] {
  const blocks: Block[] = [];
  let current: Row | undefined;
  for (const raw of text.split(/\r\n?|\n/u)) {
    const line = raw.trim();
    if (!line) {
      current = undefined;
      continue;
    }
    const marker = field.exec(line) ?? period.exec(line);
    const bullet = /^[*-]\s+/u.exec(line);
    if (!marker && !bullet && current !== undefined) {
      // CAP wraps sentences at a fixed column, independent of the popup width.
      current.text += (current.text ? " " : "") + line;
      continue;
    }
    const name = marker?.[1] ?? "";
    const kind = marker ? (name.startsWith("ADDITIONAL ") ? "section" : "fields") : bullet ? "list" : "paragraph";
    current = {
      label: name.charAt(0) + name.slice(1).toLowerCase(),
      text: line.slice((marker ?? bullet)?.[0].length ?? 0),
    };
    const last = blocks.at(-1);
    if (last?.kind === kind && (kind === "fields" || kind === "list")) last.rows.push(current);
    else blocks.push({ kind, rows: [current] });
  }
  return blocks;
}

function bulletinText(text: string): ReactNode {
  // Keep arbitrary provider text inert. Only link explicit NWS and NOAA addresses.
  return text.split(/(\b(?:https?:\/\/|www\.)[^\s<>"']+)/iu).map((part, i) => {
    if (i % 2 === 0) return part;
    const url = part.replace(/[.,;:!?)]+$/u, "");
    const address = url.replace(/^https?:\/\//iu, "");
    if (!/^(?:[a-z0-9-]+\.)*(?:weather|noaa)\.gov(?:\/.*)?$/iu.test(address)) return part;
    return <Fragment key={i}>
      <a href={`https://${address}`} target="_blank" rel="noopener noreferrer">{address}</a>{part.slice(url.length)}
    </Fragment>;
  });
}

export function NwsBulletin({ text }: { text: string }) {
  return <div className={styles.bulletin}>
    {bulletinBlocks(text).map(({ kind, rows }, index) => {
      if (kind === "fields") return <dl className={styles.fields} key={index}>
        {rows.map((row, i) => <Fragment key={i}>
          <dt>{row.label}</dt><dd>{bulletinText(row.text)}</dd>
        </Fragment>)}
      </dl>;
      if (kind === "list") return <ul key={index}>
        {rows.map((row, i) => {
          const prefix = /^(Forecast|Recent Activity|Flood History)\.{3}\s*/iu.exec(row.text);
          return <li key={i}>
            {prefix && <><strong>{prefix[1]}</strong> – </>}
            {bulletinText(row.text.slice(prefix?.[0].length ?? 0))}
          </li>;
        })}
      </ul>;
      const row = rows[0];
      if (kind === "section") return <Fragment key={index}>
        <h3>{row.label}</h3>
        {row.text && <p>{bulletinText(row.text)}</p>}
      </Fragment>;
      return <p key={index}>{bulletinText(row.text.replace(/^\.{3}(.+)\.{3}$/u, "$1"))}</p>;
    })}
  </div>;
}

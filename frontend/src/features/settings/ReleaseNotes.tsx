import { CaretDownIcon } from "@phosphor-icons/react";
import { useId, type ReactNode } from "react";
import notes from "../../../release-notes.json";
import styles from "./WhatsNew.module.css";

type Highlight = { section?: string; title: string; description: string };
const RELEASES: Readonly<Record<string, { summary: string; highlights: readonly Highlight[] }>> = notes;

export function ReleaseNotes({ version, summaryOnly = false }: { version: string; summaryOnly?: boolean }): ReactNode {
  const group = useId();
  const release = RELEASES[version];
  if (release === undefined) return <p className={styles.intro}>Highlights weren’t included with this version.</p>;
  const intro = <p className={styles.intro}>{release.summary}</p>;
  if (summaryOnly) return intro;
  return <div className={styles.notes}>
    {intro}
    {release.highlights.map((item) =>
      <details key={item.title} className={styles.highlight} name={group} onToggle={({ currentTarget }) => {
        if (currentTarget.open && currentTarget.clientHeight) currentTarget.scrollIntoView({ block: "nearest" });
      }}>
        <summary>
          {item.section ? <span>{item.section}</span> : null}
          <strong>{item.title}</strong>
          <CaretDownIcon className="icon-sm" aria-hidden="true" />
        </summary>
        <p>{item.description}</p>
      </details>)}
  </div>;
}

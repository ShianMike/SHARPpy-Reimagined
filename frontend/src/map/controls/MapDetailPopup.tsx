import { XIcon } from "@phosphor-icons/react";
import { useState, type CSSProperties, type ReactNode } from "react";
import { Popover } from "../../components/Popover";
import { IconAction } from "../../ui/Controls";
import { useHoverStore } from "../hover/hoverStore";
import styles from "./MapDetailPopup.module.css";

interface MapDetailPopupProps {
  title: string;
  subtitle: string;
  label?: string;
  closeLabel: string;
  dismissOnOutside?: boolean;
  colour?: string;
  timing?: ReactNode;
  bodyKey?: string;
  children: ReactNode;
  footer?: ReactNode;
}

export function MapDetailPopup({ title, subtitle, label, closeLabel, dismissOnOutside = false, colour, timing, bodyKey, children, footer }: MapDetailPopupProps) {
  const [anchor] = useState(() => document.activeElement instanceof HTMLElement ? document.activeElement : document.body);
  const close = (): void => { useHoverStore.getState().pin(null); };
  return <Popover open movable role="dialog" label={label ?? title} initialFocus="first" anchor={anchor}
    onClose={(reason) => { if (dismissOnOutside || reason !== "outside") close(); }} className={styles.popup}>
    <header className={styles.header} data-popover-drag>
      <div className={styles.title}>
        {colour === undefined ? null : <span aria-hidden="true" className={styles.swatch} style={{ "--alert-colour": colour } as CSSProperties} />}
        <h2 dir="auto" aria-live="polite">{title}</h2>
        <IconAction icon={XIcon} size="sm" label={closeLabel} onClick={() => { anchor.focus({ preventScroll: true }); close(); }} />
      </div>
      {subtitle === "" ? null : <p>{subtitle}</p>}
      {timing}
    </header>
    <div key={bodyKey} className={styles.body} tabIndex={0}>{children}</div>
    {footer === undefined ? null : <footer className={styles.footer}>{footer}</footer>}
  </Popover>;
}

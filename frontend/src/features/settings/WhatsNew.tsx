import { XIcon } from "@phosphor-icons/react";
import { useState, type ReactNode } from "react";
import { version } from "../../../package.json";
import { Popover } from "../../components/Popover";
import { useUiStore } from "../../stores/uiStore";
import { BrandLink } from "../../ui/BrandMark";
import { Action, IconAction } from "../../ui/Controls";
import { ReleaseNotes } from "./ReleaseNotes";
import styles from "./WhatsNew.module.css";

export function WhatsNew(): ReactNode {
  const [anchor] = useState(() => document.activeElement instanceof HTMLElement ? document.activeElement : document.body);
  const close = (): void => {
    useUiStore.getState().setWhatsNewOpen(false);
    if (anchor.isConnected) anchor.focus();
  };
  return <Popover open anchor={anchor} movable keepPosition backdrop role="dialog" label={`What’s New in ${version}`}
    initialFocus="container" className={styles.dialog} onClose={close}>
    <header className={styles.header} data-popover-drag>
      <BrandLink markClassName={styles.mark}>{null}</BrandLink>
      <h2>What’s New</h2>
      <span className={styles.version}>v{version}</span>
      <IconAction icon={XIcon} size="sm" label="Close release highlights" onClick={close} />
    </header>
    <ReleaseNotes version={version} />
    <footer className={styles.footer}>
      <p>Reopen in Settings → Updates</p>
      <Action tone="accent" onClick={close}>Got it</Action>
    </footer>
  </Popover>;
}

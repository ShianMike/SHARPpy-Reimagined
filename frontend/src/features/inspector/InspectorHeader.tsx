import { XIcon, type Icon } from "@phosphor-icons/react";
import type { ReactNode } from "react";
import { IconAction } from "../../ui/Controls";
import styles from "./Inspector.module.css";

export function InspectorHeader({ icon: Icon, title, children, onClose }: {
  icon: Icon;
  title: string;
  children?: ReactNode;
  onClose?: (() => void) | undefined;
}): ReactNode {
  return <header className={styles.header} role="group" aria-label="Detail panel">
    <h2><Icon className="icon" aria-hidden="true" />{title}</h2>
    {children}
    {onClose === undefined ? null : <IconAction icon={XIcon} size="sm" label="Close map details" onClick={onClose} />}
  </header>;
}

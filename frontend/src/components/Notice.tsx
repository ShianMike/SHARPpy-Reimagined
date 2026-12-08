// A notice: a title, a message, an optional muted detail line, and actions.
// "floating" makes it its own glass surface (map notices); "flat" sits inside
// another surface or an opaque workspace.

import { WarningCircleIcon, InfoIcon, WarningIcon, type Icon } from "@phosphor-icons/react";
import type { ReactNode } from "react";
import { Surface } from "../ui/Surface";
import styles from "./Notice.module.css";

export type NoticeTone = "info" | "warning" | "danger" | "neutral";

export interface NoticeProps {
  tone: NoticeTone;
  title: string;
  message?: string;
  detail?: string;
  actions?: ReactNode;
  surface?: "floating" | "flat";
  /** Status for quiet updates; alert only for failures that need attention now. */
  role?: "status" | "alert";
  testId?: string;
  showIcon?: boolean;
  icon?: Icon;
  /** Extra content after the detail line, such as a log path. */
  children?: ReactNode;
}

export function Notice({
  tone,
  title,
  message,
  detail,
  actions,
  surface = "flat",
  role = "status",
  testId,
  showIcon = true,
  icon,
  children,
}: NoticeProps): ReactNode {
  const Icon = icon ?? (tone === "danger" ? WarningCircleIcon : tone === "warning" ? WarningIcon : InfoIcon);
  const body = (
    <>
      <div className={styles.contentRow}>
        {showIcon ? <span className={styles.icon} aria-hidden="true"><Icon /></span> : null}
        <div className={styles.content}>
          <p className={styles.title}>{title}</p>
          {message === undefined && detail === undefined && children === undefined ? null : <div className={styles.body}>
            {message === undefined ? null : <p className={styles.message}>{message}</p>}
            {detail === undefined ? null : <p className={styles.detail}>{detail}</p>}
            {children}
          </div>}
        </div>
      </div>
      {actions === undefined ? null : <div className={styles.actions}>{actions}</div>}
    </>
  );
  if (surface === "floating") {
    return (
      <Surface className={styles.notice} data-motion="enter" data-tone={tone} role={role} data-testid={testId}>
        {body}
      </Surface>
    );
  }
  return (
    <div className={styles.notice} data-motion="fade" data-tone={tone} role={role} data-testid={testId}>
      {body}
    </div>
  );
}

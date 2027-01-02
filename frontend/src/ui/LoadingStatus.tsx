import type { ReactNode } from "react";
import { WeatherTrace } from "./WeatherTrace";
import styles from "./LoadingStatus.module.css";

export function LoadingStatus({ children }: { children: ReactNode }): ReactNode {
  return <div className={styles.status} data-feedback="loading" role="status" data-motion="fade">
    <WeatherTrace />
    <div className={styles.copy}>{children}</div>
  </div>;
}

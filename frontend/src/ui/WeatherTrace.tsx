import type { ReactNode } from "react";
import styles from "./WeatherTrace.module.css";

export function WeatherTrace(): ReactNode {
  return <svg className={styles.trace} viewBox="0 0 42 32" fill="none" aria-hidden="true">
    <path className={styles.grid} d="M1 6H41M1 16H41M1 26H41M1 30 15 2M13 30 27 2M25 30 39 2" />
    <path className={styles.greenTrace} pathLength="1" d="M15 30 18 25 10 21 15 16 12 13 19 9 22 2" />
    <path className={styles.orangeTrace} pathLength="1" d="M29 30 24 25 25 21 20 17 26 14 24 11 29 6 30 2" />
  </svg>;
}

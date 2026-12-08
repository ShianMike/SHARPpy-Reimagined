import { DownloadSimpleIcon, HardDriveIcon, MemoryIcon, ArrowClockwiseIcon, SquareIcon } from "@phosphor-icons/react";
import type { useFrameDownload } from "../../map/useFrameDownload";
import { Notice } from "../../components/Notice";
import { Action, IconAction } from "../../ui/Controls";
import styles from "./ForecastDownloads.module.css";

/** Download controls live in the existing forecast-hour picker. */
export function ForecastDownloads({ download }: { download: ReturnType<typeof useFrameDownload> }) {
  const failedHours = download.hourStates.some((item) => item.state === "failed");
  const failed = download.failed || failedHours;
  const Icon = download.running ? SquareIcon : failed ? ArrowClockwiseIcon : DownloadSimpleIcon;
  return <div className={styles.downloads}>
    <div className={styles.row}>
      <p className={styles.counts} aria-label="Forecast cache summary" aria-description={download.message}>
        <HardDriveIcon className="icon-sm" aria-hidden="true" /><span><strong>{download.cacheError ? "—" : download.cached}</strong> saved</span>
        <MemoryIcon className="icon-sm" aria-hidden="true" /><span><strong>{download.ready}</strong> ready</span>
      </p>
      <div className={styles.actions}>
        <IconAction icon={ArrowClockwiseIcon} size="sm" label="Check Cache" hintSide="top" disabled={download.disabled} onClick={download.refresh} />
        {!download.complete || download.running ? <Action className={styles.primary} tone={download.running ? "quiet" : "accent"} disabled={download.disabled && !download.running} onClick={download.toggle}>
          <Icon className="icon-sm" aria-hidden="true" />{download.running ? "Stop Download" : failed ? "Retry Missing Hours" : "Load Hours"}
        </Action> : null}
      </div>
    </div>
    {!download.cacheError && download.total > 0 ? <progress className={styles.progress} aria-label={download.running ? "Downloaded Forecast Hours" : "Saved Forecast Hours"}
      max={download.total} value={download.running ? download.loaded : download.cached} /> : null}
    {download.cacheError || failed && !download.running ? <div className={styles.error}><Notice tone="warning"
      icon={download.cacheError ? HardDriveIcon : DownloadSimpleIcon} title={download.cacheError ? "Saved hours unavailable" : "Some hours could not download"}
      message={download.cacheError ? "Use Check Cache to read the saved hours again." : failedHours
        ? "Select a failed hour above to retry it, or retry all missing hours." : "Some hours are unavailable for this run."} /></div> : null}
  </div>;
}

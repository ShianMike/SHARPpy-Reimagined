import type { ReactNode } from "react";
import type { SoundingProgress } from "../../types/soundings";
import { LoadingStatus } from "../../ui/LoadingStatus";
import styles from "./Sounding.module.css";

const STAGES: Record<SoundingProgress["stage"], readonly [phase: string, detail?: string]> = {
  waiting: ["Waiting for data"],
  downloading: ["Downloading model data"],
  decoding: ["Decoding model data", "Reading the downloaded or cached data and extracting the vertical profile."],
  calculating: ["Calculating sounding", "Computing parcels, winds and derived sounding parameters."],
  processing: ["Preparing sounding", "Preparing the extracted profile for calculation."],
};

function transferSize(bytes: number): string {
  if (bytes < 1000) return `${bytes.toFixed(0)} B`;
  if (bytes < 1_000_000) return `${(bytes / 1000).toFixed(1)} KB`;
  return `${(bytes / 1_000_000).toFixed(1)} MB`;
}

export function DownloadStatus({ label, progress }: { label: string; progress: SoundingProgress | undefined }): ReactNode {
  const received = progress?.downloadedBytes ?? 0;
  const downloading = progress?.stage === "downloading";
  const [phase, detail] = STAGES[progress?.stage ?? "waiting"];
  return (
    <LoadingStatus>
      <div key={progress?.stage ?? "waiting"} className={styles.busyPhase} data-motion="fade">
        <strong>{phase} · {label}</strong>
        {detail === undefined ? null : <span>{detail}</span>}
      </div>
      {received > 0 ? <span className={styles.transfer} aria-live="off">
        <span>{transferSize(received)} received</span>
        {downloading ? <span>{transferSize(progress.bytesPerSecond)}/s</span> : null}
      </span> : null}
    </LoadingStatus>
  );
}

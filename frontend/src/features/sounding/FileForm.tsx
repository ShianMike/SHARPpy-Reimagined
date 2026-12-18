// A sounding file from disk (SPC text, BUFKIT, UWyo text, sharpmod .npz, and
// the other formats sharpmod's decoders read). The file is read here and sent
// to the backend, which decides whether it is a sounding.
import { useRef, useState, type ReactNode } from "react";
import { FileArrowUpIcon } from "@phosphor-icons/react";
import { Notice } from "../../components/Notice";
import { Action } from "../../ui/Controls";
import { SoundingErrorNotice } from "./SoundingErrorNotice";
import { useOpenSounding } from "./soundingQueries";
import { SourceSelect } from "./SourceFields";
import { WrfForm } from "./WrfForm";
import styles from "./Sounding.module.css";

/** The bridge accepts 5 MiB; anything larger is refused before it is read. */
export const MAX_FILE_BYTES = 5 * 1024 * 1024;

/** Let the file reader encode the bytes and send only the Base64 payload. */
export function fileToBase64(file: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const url = reader.result;
      if (typeof url !== "string") {
        reject(new Error("Could not encode the sounding file."));
        return;
      }
      // The MIME type can contain commas. Base64 never does.
      resolve(url.slice(url.lastIndexOf(",") + 1));
    };
    reader.onerror = () => { reject(reader.error ?? new Error("Could not read the sounding file.")); };
    reader.readAsDataURL(file);
  });
}

export function FileForm(): ReactNode {
  const [format, setFormat] = useState("profile");
  return <div className={styles.form}>
    <SourceSelect label="Import format" value={format} options={[
      { value: "profile", label: "Point sounding" }, { value: "wrf", label: "Raw WRF dataset" },
    ]} onChange={setFormat} />
    {format === "wrf" ? <WrfForm /> : <ProfileFileForm />}
  </div>;
}

function ProfileFileForm(): ReactNode {
  const input = useRef<HTMLInputElement>(null);
  const [file, setFile] = useState<File | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [reading, setReading] = useState(false);
  const open = useOpenSounding();
  const submit = async (): Promise<void> => {
    if (file === null || open.isPending || reading) {
      return;
    }
    if (file.size === 0 || file.size > MAX_FILE_BYTES) {
      setProblem(file.size === 0 ? `${file.name} is empty.` : `${file.name} is larger than 5 MiB.`);
      return;
    }
    setProblem(null);
    setReading(true);
    try {
      open.mutate({ kind: "file", fileName: file.name, contentBase64: await fileToBase64(file) });
    } catch {
      setProblem(`Could not read ${file.name}. Choose the file again and retry.`);
    } finally {
      setReading(false);
    }
  };
  const chooseFile = (): void => {
    if (input.current !== null) {
      input.current.value = "";
      input.current.click();
    }
  };
  return (
    <div className={styles.form}>
      <div className={styles.fileField}>
        <FileArrowUpIcon aria-hidden="true" />
        <strong>{file === null ? "Import a sounding" : file.name}</strong>
        <span className={styles.hint}>{file === null ? "Files up to 5 MiB" : `${(file.size / 1024).toFixed(1)} KiB`}</span>
        <Action onClick={chooseFile}>{file === null ? "Browse files" : "Change file"}</Action>
        <input
          ref={input}
          hidden
          type="file"
          aria-label="File"
          onChange={(event) => {
            setFile(event.target.files?.[0] ?? null);
            setProblem(null);
            // A new file makes the last failure's notice stale.
            if (open.isError) {
              open.reset();
            }
          }}
        />
      </div>
      <p className={styles.hint}>NPZ, SPC, BUFKIT, PECAN or UWyo.</p>
      <div className={styles.actions}>
        <Action
          tone="accent"
          disabled={file === null || open.isPending || reading}
          onClick={() => {
            void submit();
          }}
          data-testid="open-file"
        >
          Open sounding
        </Action>
        {(reading || open.isPending) && file !== null ? <span className={styles.busy} data-motion="fade" role="status">{`Reading ${file.name}`}</span> : null}
      </div>
      {problem === null ? null : <Notice tone="warning" role="alert" icon={FileArrowUpIcon} title={file?.size === 0 ? "File is empty" : file !== null && file.size > MAX_FILE_BYTES ? "File is too large" : "File could not be read"}
        message={problem} actions={<Action onClick={chooseFile}>Choose another file</Action>} />}
      {open.isError ? (
        <SoundingErrorNotice
          error={open.error}
          operation="open_sounding"
          onRetry={() => {
            void submit();
          }}
          busy={open.isPending}
          testId="file-error"
        />
      ) : null}
    </div>
  );
}

// A sounding file from disk (SPC text, BUFKIT, UWyo text, sharpmod .npz, and
// the other formats sharpmod's decoders read). The file is read here and sent
// to the backend, which decides whether it is a sounding.
import { useId, useRef, useState, type ReactNode } from "react";
import { CaretRightIcon, FileArrowUpIcon, FileTextIcon, FolderOpenIcon } from "@phosphor-icons/react";
import { Notice } from "../../components/Notice";
import { Action } from "../../ui/Controls";
import { SoundingErrorNotice } from "./SoundingErrorNotice";
import { useOpenSounding } from "./soundingQueries";
import { SourceSelect } from "./SourceFields";
import { WrfForm } from "./WrfForm";
import { LoadingStatus } from "../../ui/LoadingStatus";
import styles from "./Sounding.module.css";
import panel from "./SourcePanel.module.css";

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
    <SourceSelect label="Import format" inlineLabel="Format" value={format} options={[
      { value: "profile", label: "Point sounding" }, { value: "wrf", label: "Raw WRF dataset" },
    ]} onChange={setFormat} />
    {format === "wrf" ? <WrfForm /> : <ProfileFileForm />}
  </div>;
}

function ProfileFileForm(): ReactNode {
  const input = useRef<HTMLInputElement>(null);
  const fileDetails = useId();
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
  const browseLabel = file === null ? "Browse files" : "Change file";
  const FileIcon = file === null ? FolderOpenIcon : FileTextIcon;
  return (
    <div className={styles.form}>
      <button type="button" className={panel.browse} aria-label={browseLabel} aria-describedby={`${fileDetails} ${fileDetails}-detail`}
        onClick={chooseFile} disabled={reading || open.isPending}>
        <FileIcon className="icon" aria-hidden="true" />
        <span className={panel.fileInfo}>
          {file === null ? <>
            <span className={panel.fileTitle}>
              <strong>{browseLabel}</strong>
              <small id={fileDetails}>5 MiB max</small>
            </span>
            <span id={`${fileDetails}-detail`}>NPZ, SPC, BUFKIT, PECAN or UWyo</span>
          </> : <>
            <strong id={fileDetails}>{file.name}</strong>
            <span><span id={`${fileDetails}-detail`}>{(file.size / 1024).toFixed(1)} KiB</span> · <span className={panel.changeFile}>{browseLabel}</span></span>
          </>}
        </span>
        <CaretRightIcon className="icon-sm" aria-hidden="true" />
      </button>
      <input ref={input} hidden type="file" aria-label="File" onChange={(event) => {
        setFile(event.target.files?.[0] ?? null);
        setProblem(null);
        if (open.isError) open.reset();
      }} />
      {file === null ? null : (
        <div className={styles.actions}>
          <Action tone="accent" disabled={open.isPending || reading} onClick={() => { void submit(); }} data-testid="open-file">
            Open sounding
          </Action>
          {reading || open.isPending ? <LoadingStatus>{`Reading ${file.name}`}</LoadingStatus> : null}
        </div>
      )}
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

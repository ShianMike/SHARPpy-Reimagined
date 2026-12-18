// Same public DTOs and binary frames as Tauri, through the local Vite proxy.
import { fetchHostedBackendWithEdge } from "./edge";
import type { CommandName, Transport } from "./transport";

export function createTransport(): Transport {
  const send = async (command: CommandName, args?: Readonly<Record<string, unknown>>, signal?: AbortSignal): Promise<unknown> => {
    const response = await fetchHostedBackendWithEdge(command, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ id: 1, method: command, params: args ?? {} }),
      ...(signal === undefined ? {} : { signal }),
    });
    const mediaType = response.headers.get("Content-Type")?.split(";", 1)[0]?.trim().toLowerCase();
    const raw: unknown = mediaType === "application/octet-stream"
      ? await response.arrayBuffer()
      : await response.json();
    if (!response.ok) {
      // BackendClient parses structured rejections exactly as it does Tauri's.
      throw raw;
    }
    return raw;
  };
  return {
    call: (command, args) => send(command, args),
    callAbortable: (command, args, signal) => send(command, args, signal),
    listen: () => Promise.reject(new Error("Browser development uses the existing health polling.")),
  };
}

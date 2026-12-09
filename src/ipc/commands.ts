// Typed wrappers over the Tauri commands in src-tauri/src/{session,config}.rs.
// Payload types come from ts-rs (src/ipc/bindings); the commands themselves are hand-written because the raw
// output channel cannot be described by the generators (ADR-0004).
import { type Channel, invoke } from "@tauri-apps/api/core";
import type { Dashboard } from "./bindings/Dashboard";
import type { SessionSummary } from "./bindings/SessionSummary";
import type { Loaded } from "./bindings/Loaded";

export type SessionId = number;
export const PRESPAWNED: SessionId = 0;

export interface SessionInfo {
  id: SessionId;
  shell: string;
}

export const attach = (id: SessionId, output: Channel<ArrayBuffer>) => invoke<SessionInfo>("session_attach", { id, output });
export const create = (cols: number, rows: number, output: Channel<ArrayBuffer>, cwd?: string) =>
  invoke<SessionInfo>("session_create", { cols, rows, output, cwd: cwd ?? null });
export const close = (id: SessionId) => invoke<null>("session_close", { id });
export const write = (id: SessionId, data: string) => invoke<null>("session_write", { id, data });
export const resize = (id: SessionId, cols: number, rows: number) => invoke<null>("session_resize", { id, cols, rows });
export const ack = (id: SessionId, bytes: number) => invoke<null>("session_ack", { id, bytes });
export const openUrl = (url: string) => invoke<null>("open_url", { url });
export const configGet = () => invoke<Loaded>("config_get");
/** `provider`: one provider id, or `null` for all of them together. */
export const aiDashboard = (provider: string | null) => invoke<Dashboard>("ai_dashboard", { provider });
export const aiReindex = () => invoke<null>("ai_reindex");
export const aiSession = (cwd: string, sinceMs: number) => invoke<SessionSummary | null>("ai_session", { cwd, sinceMs });
export const stateLoad = () => invoke<string | null>("state_load");
export const stateSave = (json: string) => invoke<null>("state_save", { json });

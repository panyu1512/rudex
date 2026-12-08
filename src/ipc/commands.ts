// Typed wrappers over the Tauri commands in src-tauri/src/session.rs.
// shortcut: hand-written; tauri-specta generates these from F2 on (it cannot type the raw output channel).
import { type Channel, invoke } from "@tauri-apps/api/core";

export type SessionId = number;
export const PRESPAWNED: SessionId = 0;

export const attach = (id: SessionId, output: Channel<ArrayBuffer>) => invoke<null>("session_attach", { id, output });
export const write = (id: SessionId, data: string) => invoke<null>("session_write", { id, data });
export const resize = (id: SessionId, cols: number, rows: number) => invoke<null>("session_resize", { id, cols, rows });
export const ack = (id: SessionId, bytes: number) => invoke<null>("session_ack", { id, bytes });
export const openUrl = (url: string) => invoke<null>("open_url", { url });

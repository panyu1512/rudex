// Display name and icon of each usage provider id (from Rust's `usage.provider`).
import claudeIcon from "./assets/claude.svg";
import opencodeIcon from "./assets/opencode.svg";

export const PROVIDERS: Record<string, { name: string; icon: string }> = {
  "claude-code": { name: "Claude Code", icon: claudeIcon },
  opencode: { name: "opencode", icon: opencodeIcon },
};

export const providerName = (id: string) => PROVIDERS[id]?.name ?? id;

/** Only Claude Code has a 5-hour limit window and a per-pane session. */
export const hasClaudeParts = (view: string | null) => view === null || view === "claude-code";

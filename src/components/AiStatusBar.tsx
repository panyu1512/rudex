// Always-visible bottom bar with the AI usage essentials. Fixed height from the first frame, so showing data or
// opening the details (an overlay) never resizes the terminal.
import { compact, duration, money, totalTokens } from "../aiFormat";
import claudeIcon from "../assets/claude.svg";
import { useAi } from "../stores/ai";
import { useNow } from "../useNow";

export function AiStatusBar() {
  const { data, session, open, toggle } = useAi();
  const now = useNow();
  const w = data?.window;

  let summary: string;
  if (!data) summary = "…";
  else if (data.status.records === 0) summary = "no usage found";
  else
    summary = [
      session && `this session ${money(session.summary.cost, session.summary.partialCost)} · ${compact(totalTokens(session.summary.tokens))} tok`,
      w ? `5 h window ${money(w.summary.cost, w.summary.partialCost)} · ${duration(w.endMs - now)} left` : "no active 5 h window",
      `today ${money(data.today.cost, data.today.partialCost)}`,
      `30 d ${money(data.last30.cost, data.last30.partialCost)}`,
      data.activeModel,
    ]
      .filter(Boolean)
      .join("  ·  ");

  return (
    <footer className="ai-statusbar" aria-label="AI usage">
      <span className="ai-statusbar-source">
        <img src={claudeIcon} alt="" className="ai-logo" />
        Claude Code
      </span>
      <span className="ai-statusbar-summary" title="Estimated from local logs">
        {summary}
      </span>
      <button type="button" aria-expanded={open} aria-controls="ai-details" onClick={toggle}>
        {open ? "Hide details ▾" : "Details ▴"}
      </button>
    </footer>
  );
}

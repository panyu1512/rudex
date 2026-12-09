// Always-visible bottom bar with the AI usage essentials. Fixed height from the first frame, so showing data or
// opening the details (an overlay) never resizes the terminal.
import { compact, duration, money, totalTokens } from "../aiFormat";
import { hasClaudeParts, PROVIDERS, providerName } from "../aiProviders";
import { useAi } from "../stores/ai";
import { useNow } from "../useNow";

/** The provider being shown, with its icon; "All assistants" with every icon for the global view. */
export function AiSource() {
  const view = useAi((s) => s.view);
  const ids = view === null ? Object.keys(PROVIDERS) : [view];
  return (
    <>
      {ids.map((id) => PROVIDERS[id] && <img key={id} src={PROVIDERS[id].icon} alt="" className="ai-logo" />)}
      {view === null ? "All assistants" : providerName(view)}
    </>
  );
}

export function AiStatusBar() {
  const { data, view, session: paneSession, open, toggle } = useAi();
  const session = hasClaudeParts(view) ? paneSession : null;
  const now = useNow();
  const w = data?.window;

  let summary: string;
  if (!data) summary = "…";
  else if (data.status.records === 0) summary = "no usage found";
  else
    summary = [
      session && `this session ${money(session.summary.cost, session.summary.partialCost)} · ${compact(totalTokens(session.summary.tokens))} tok`,
      hasClaudeParts(view) && (w ? `5 h window ${money(w.summary.cost, w.summary.partialCost)} · ${duration(w.endMs - now)} left` : "no active 5 h window"),
      `today ${money(data.today.cost, data.today.partialCost)}`,
      `30 d ${money(data.last30.cost, data.last30.partialCost)}`,
      data.activeModel,
    ]
      .filter(Boolean)
      .join("  ·  ");

  return (
    <footer className="ai-statusbar" aria-label="AI usage">
      <span className="ai-statusbar-source">
        <AiSource />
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

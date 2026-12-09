// AI usage side panel (loaded on demand). All figures come from local logs; costs are estimates.
import { useEffect, useRef, useState } from "react";
import { useNow } from "../useNow";
import type { Day } from "../ipc/bindings/Day";
import type { Group } from "../ipc/bindings/Group";
import type { Summary } from "../ipc/bindings/Summary";
import * as ipc from "../ipc/commands";
import { compact, duration, money, projectName, totalTokens } from "../aiFormat";
import { useAi } from "../stores/ai";
import { AiSource } from "./AiStatusBar";
import { hasClaudeParts, PROVIDERS, providerName } from "../aiProviders";
import { nextTabIndex } from "../a11y";
import * as registry from "../terminal/registry";
import { sessionOf, useTabs } from "../stores/tabs";

function focusTerminal() {
  const { tabs, active } = useTabs.getState();
  const tab = tabs.find((t) => t.id === active);
  if (tab) registry.get(sessionOf(tab))?.term.focus();
}

export default function AiPanel() {
  const { data, error, view, toggle } = useAi();
  const ref = useRef<HTMLElement>(null);

  // Keyboard users land inside the panel; Esc (only when focus is here, so vim keeps its Esc) closes it and
  // hands focus back to the terminal.
  useEffect(() => ref.current?.focus(), []);
  const onKeyDown = (e: React.KeyboardEvent) => {
    if (e.key !== "Escape") return;
    e.preventDefault();
    toggle();
    focusTerminal();
  };

  // Close on a click anywhere outside (the terminal included). The Details button toggles on its own.
  useEffect(() => {
    const onDown = (e: PointerEvent) => {
      const target = e.target as Element;
      if (ref.current?.contains(target) || target.closest('[aria-controls="ai-details"]')) return;
      toggle();
    };
    document.addEventListener("pointerdown", onDown, true);
    return () => document.removeEventListener("pointerdown", onDown, true);
  }, [toggle]);

  return (
    <section ref={ref} id="ai-details" className="ai-panel" aria-label="AI usage details" tabIndex={-1} onKeyDown={onKeyDown}>
      <header className="ai-head">
        <h2>
          <AiSource />
        </h2>
        <span className="ai-note">local · estimated cost</span>
        <button type="button" aria-label="Close AI usage details" onClick={() => { toggle(); focusTerminal(); }}>
          ×
        </button>
      </header>
      {data && data.providers.length > 1 && <ViewTabs providers={data.providers.map((p) => p.name)} />}
      {error && <p role="alert" className="ai-warn">{error}</p>}
      {!data ? (
        <p className="ai-muted">Loading…</p>
      ) : data.status.records === 0 ? (
        <p className="ai-muted">No AI usage found (Claude Code in ~/.claude/projects, opencode in ~/.local/share/opencode).</p>
      ) : (
        <>
          {hasClaudeParts(view) && (
            <>
              <SessionCard />
              <WindowCard data={data} />
            </>
          )}
          <section className="ai-tiles" aria-label="Totals">
            <Tile label="Today" s={data.today} />
            <Tile label="7 days" s={data.last7} />
            <Tile label="30 days" s={data.last30} />
          </section>
          <DailyChart days={data.days} />
          <TokenBreakdown s={data.last30} />
          <Ranking title="Projects · 30 days" groups={data.projects} name={projectName} />
          {view === null && <Ranking title="Assistants · 30 days" groups={data.providers} name={providerName} />}
          <Ranking title="Models · 30 days" groups={data.models} name={(m) => m} />
        </>
      )}
      {data && <StatusFooter data={data} />}
    </section>
  );
}

type Dashboard = NonNullable<ReturnType<typeof useAi.getState>["data"]>;

/** One tab per assistant with usage, plus "All" (WAI-ARIA tabs; arrows move and select). */
function ViewTabs({ providers }: { providers: string[] }) {
  const { view, setView } = useAi();
  const views: (string | null)[] = [null, ...providers];
  return (
    <div role="tablist" aria-label="Assistant" className="ai-view-tabs">
      {views.map((v, i) => (
        <button
          key={v ?? "all"}
          type="button"
          role="tab"
          aria-selected={v === view}
          tabIndex={v === view ? 0 : -1}
          onClick={() => setView(v)}
          onKeyDown={(e) => {
            const next = nextTabIndex(e.key, i, views.length);
            if (next === undefined) return;
            e.preventDefault();
            setView(views[next] ?? null);
            (e.currentTarget.parentElement?.children[next] as HTMLElement | undefined)?.focus();
          }}
        >
          {v === null ? "All" : (
            <>
              {PROVIDERS[v] && <img src={PROVIDERS[v].icon} alt="" className="ai-logo" />}
              {providerName(v)}
            </>
          )}
        </button>
      ))}
    </div>
  );
}

function SessionCard() {
  const session = useAi((s) => s.session);
  if (!session) return null;
  const s = session.summary;
  return (
    <section className="ai-card" aria-label="This pane's Claude Code session">
      <h3>This session</h3>
      <p className="ai-hero">{money(s.cost, s.partialCost)}</p>
      <p className="ai-muted">
        {compact(totalTokens(s.tokens))} tokens · {s.messages} responses{session.model ? ` · ${session.model}` : ""}
      </p>
    </section>
  );
}

function WindowCard({ data }: { data: Dashboard }) {
  const now = useNow();
  const w = data.window;
  const end = w ? new Date(w.endMs).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : "";
  return (
    <section className="ai-card" aria-label="Current 5-hour window">
      <h3>5-hour window <span className="ai-muted">(estimate)</span></h3>
      {w ? (
        <>
          <p className="ai-hero">{money(w.summary.cost, w.summary.partialCost)}</p>
          <p className="ai-muted">
            {compact(totalTokens(w.summary.tokens))} tokens · {w.summary.messages} responses · ends {end} ({duration(w.endMs - now)} left)
          </p>
        </>
      ) : (
        <p className="ai-muted">No active window.</p>
      )}
      {data.activeModel && <p className="ai-muted">Model: {data.activeModel}</p>}
    </section>
  );
}

function Tile({ label, s }: { label: string; s: Summary }) {
  return (
    <div className="ai-tile">
      <span className="ai-muted">{label}</span>
      <strong>{money(s.cost, s.partialCost)}</strong>
      <span className="ai-muted">{compact(totalTokens(s.tokens))} tok</span>
    </div>
  );
}

/** One series (cost per day), so no legend: the title names it. Hover or focus a day for its figures. */
function DailyChart({ days }: { days: Day[] }) {
  const [hover, setHover] = useState<Day | null>(null);
  const max = Math.max(...days.map((d) => d.summary.cost), 0);
  const shown = hover ?? days.at(-1);
  return (
    <section className="ai-card" aria-label="Daily cost, last 30 days">
      <h3>Daily cost · 30 days</h3>
      <p className="ai-muted ai-readout" aria-live="polite">
        {shown ? `${shown.date}: ${money(shown.summary.cost, shown.summary.partialCost)} · ${compact(totalTokens(shown.summary.tokens))} tokens` : ""}
      </p>
      <div className="ai-chart" role="list" onMouseLeave={() => setHover(null)}>
        <span className="ai-axis-max ai-muted">{money(max)}</span>
        {days.map((d) => {
          const pct = max > 0 ? (d.summary.cost / max) * 100 : 0;
          return (
            <button
              key={d.date}
              type="button"
              role="listitem"
              className="ai-col"
              aria-label={`${d.date}: ${money(d.summary.cost, d.summary.partialCost)}`}
              onMouseEnter={() => setHover(d)}
              onFocus={() => setHover(d)}
            >
              <span className="ai-bar" style={{ height: `${pct > 0 ? Math.max(pct, 2) : 0}%` }} />
            </button>
          );
        })}
      </div>
      <div className="ai-axis ai-muted">
        <span>{days[0]?.date.slice(5)}</span>
        <span>today</span>
      </div>
      <details>
        <summary className="ai-muted">Table</summary>
        <table className="ai-table">
          <thead>
            <tr><th>Date</th><th>Cost</th><th>Tokens</th></tr>
          </thead>
          <tbody>
            {days.filter((d) => d.summary.messages > 0).map((d) => (
              <tr key={d.date}>
                <td>{d.date}</td>
                <td>{money(d.summary.cost, d.summary.partialCost)}</td>
                <td>{compact(totalTokens(d.summary.tokens))}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </details>
    </section>
  );
}

function TokenBreakdown({ s }: { s: Summary }) {
  const t = s.tokens;
  const rows: [string, number][] = [
    ["Input", t.input],
    ["Output", t.output],
    ["Cache write", t.cacheWrite5m + t.cacheWrite1h],
    ["Cache read", t.cacheRead],
  ];
  return (
    <section className="ai-card" aria-label="Tokens, last 30 days">
      <h3>Tokens · 30 days</h3>
      <dl className="ai-kv">
        {rows.map(([k, v]) => (
          <div key={k}>
            <dt>{k}</dt>
            <dd>{compact(v)}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

function Ranking({ title, groups, name }: { title: string; groups: Group[]; name: (s: string) => string }) {
  if (groups.length === 0) return null;
  return (
    <section className="ai-card" aria-label={title}>
      <h3>{title}</h3>
      <table className="ai-table">
        <tbody>
          {groups.map((g) => (
            <tr key={g.name}>
              <td title={g.name}>{name(g.name)}</td>
              <td>{money(g.summary.cost, g.summary.partialCost)}</td>
              <td className="ai-muted">{g.summary.messages}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </section>
  );
}

function StatusFooter({ data }: { data: Dashboard }) {
  const s = data.status;
  const updated = s.lastIngestMs ? new Date(s.lastIngestMs).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }) : "never";
  return (
    <footer className="ai-foot ai-muted">
      <p>
        {s.records.toLocaleString()} responses · {s.files} files · updated {updated}
      </p>
      {s.unrecognized > 0 && <p className="ai-warn">{s.unrecognized} log lines not recognized (format changed?)</p>}
      {s.unpricedModels.length > 0 && <p className="ai-warn">No price for: {s.unpricedModels.join(", ")}</p>}
      {s.pricingErrors.map((e) => (
        <p key={e} className="ai-warn">{e}</p>
      ))}
      <button type="button" onClick={() => void ipc.aiReindex()}>
        Rebuild from logs
      </button>
    </footer>
  );
}

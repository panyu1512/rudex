// Find in the active terminal's scrollback. Enter: next, Shift+Enter: previous, Esc: close.
import { useState } from "react";
import type { Entry } from "../terminal/registry";
import { SEARCH_DECORATIONS } from "../terminal/registry";
import { useSearch } from "../stores/search";

export function SearchBar({ entry }: { entry: Entry | undefined }) {
  const { result, setOpen } = useSearch();
  const [query, setQuery] = useState("");

  const find = (term: string, backwards = false) => {
    if (!entry || !term) {
      entry?.search.clearDecorations();
      return;
    }
    const options = { decorations: SEARCH_DECORATIONS, incremental: !backwards };
    if (backwards) entry.search.findPrevious(term, options);
    else entry.search.findNext(term, options);
  };

  const close = () => {
    entry?.search.clearDecorations();
    setOpen(false);
    entry?.term.focus();
  };

  const status = !query ? "" : result && result.count > 0 ? `${result.index} of ${result.count}` : "no results";

  return (
    <div className="search-bar" role="search">
      <input
        aria-label="Find in terminal"
        placeholder="Find"
        autoFocus
        value={query}
        onChange={(e) => {
          setQuery(e.target.value);
          find(e.target.value);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter") find(query, e.shiftKey);
          if (e.key === "Escape") close();
        }}
      />
      <span className="search-status" aria-live="polite">
        {status}
      </span>
      <button type="button" aria-label="Previous match" onClick={() => find(query, true)}>
        ↑
      </button>
      <button type="button" aria-label="Next match" onClick={() => find(query)}>
        ↓
      </button>
      <button type="button" aria-label="Close find" onClick={close}>
        ×
      </button>
    </div>
  );
}

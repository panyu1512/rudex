import { useState } from "react";
import { label, useTabs } from "../stores/tabs";
import { nextTabIndex } from "../a11y";

interface Props {
  onNew: () => void;
  onClose: (tabId: number) => void;
}

export function TabBar({ onNew, onClose }: Props) {
  const { tabs, active, renaming, activate, move, rename, setRenaming } = useTabs();
  const [dragged, setDragged] = useState<number | null>(null);

  return (
    <nav className="tabbar" data-tauri-drag-region>
      <div role="tablist" aria-label="Tabs" className="tabs">
        {tabs.map((tab, index) => (
          // The close button is a sibling, not a child: a control inside role="tab" is unreachable by screen readers.
          <div
            key={tab.id}
            role="presentation"
            className={`tab${tab.id === active ? " active" : ""}`}
            draggable={renaming !== tab.id}
            onDragStart={() => setDragged(tab.id)}
            onDragOver={(e) => e.preventDefault()}
            onDrop={() => {
              if (dragged !== null) move(dragged, index);
              setDragged(null);
            }}
          >
            {renaming === tab.id ? (
              <input
                aria-label="Tab name"
                autoFocus
                defaultValue={label(tab)}
                onBlur={(e) => rename(tab.id, e.currentTarget.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") rename(tab.id, e.currentTarget.value);
                  if (e.key === "Escape") setRenaming(null);
                }}
              />
            ) : (
              <div
                role="tab"
                data-tab-id={tab.id}
                tabIndex={tab.id === active ? 0 : -1}
                aria-selected={tab.id === active}
                aria-controls="terminals"
                aria-keyshortcuts="Delete"
                className="title"
                onClick={() => activate(tab.id)}
                onDoubleClick={() => setRenaming(tab.id)}
                // WAI-ARIA tabs, manual activation: arrows move focus, Enter/Space opens the tab, Delete closes it.
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    activate(tab.id);
                    return;
                  }
                  if (e.key === "Delete" || e.key === "Backspace") {
                    e.preventDefault();
                    onClose(tab.id);
                    return;
                  }
                  const next = nextTabIndex(e.key, index, tabs.length);
                  if (next === undefined) return;
                  e.preventDefault();
                  const id = tabs[next]?.id;
                  (e.currentTarget.closest('[role="tablist"]')?.querySelector(`[data-tab-id="${id}"]`) as HTMLElement | null)?.focus();
                }}
              >
                {label(tab)}
              </div>
            )}
            {/* Mouse affordance only: a tablist may own nothing but tabs. Keyboard: Delete on the tab, or ⌘W. */}
            <button type="button" className="close" tabIndex={-1} aria-hidden="true" onClick={() => onClose(tab.id)}>
              ×
            </button>
          </div>
        ))}
      </div>
      <button type="button" className="new-tab" aria-label="New tab" onClick={onNew}>
        +
      </button>
    </nav>
  );
}

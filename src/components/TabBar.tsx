import { useState } from "react";
import { label, useTabs } from "../stores/tabs";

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
          <div
            key={tab.id}
            role="tab"
            tabIndex={-1}
            aria-selected={tab.id === active}
            className="tab"
            draggable={renaming !== tab.id}
            onClick={() => activate(tab.id)}
            onDoubleClick={() => setRenaming(tab.id)}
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
              <span className="title">{label(tab)}</span>
            )}
            <button
              type="button"
              className="close"
              aria-label={`Close ${label(tab)}`}
              onClick={(e) => {
                e.stopPropagation();
                onClose(tab.id);
              }}
            >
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

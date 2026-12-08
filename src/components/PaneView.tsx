// Renders a tab's pane tree. Each leaf is a slot the registry moves its terminal into (the xterm instance, and its
// scrollback, survive splits, closes and tab switches).
import { useLayoutEffect, useRef } from "react";
import * as registry from "../terminal/registry";
import { leaves, type PaneNode, type Tab, useTabs } from "../stores/tabs";

const KEY_STEP = 0.05;

export function PaneView({ tab }: { tab: Tab }) {
  return <Node node={tab.root} path="" tab={tab} />;
}

function Node({ node, path, tab }: { node: PaneNode; path: string; tab: Tab }) {
  const box = useRef<HTMLDivElement>(null);
  if (node.kind === "leaf") {
    const all = leaves(tab.root);
    const title = tab.titles[node.sessionId] ?? "shell";
    const label = all.length > 1 ? `Terminal: ${title} (pane ${all.indexOf(node.sessionId) + 1} of ${all.length})` : `Terminal: ${title}`;
    return <Slot sessionId={node.sessionId} focused={tab.focus === node.sessionId} split={all.length > 1} label={label} />;
  }

  const horizontal = node.dir === "row"; // side by side
  const setRatio = (ratio: number) => useTabs.getState().setRatio(tab.id, path, ratio);
  const onPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    e.preventDefault();
    const target = e.currentTarget;
    target.setPointerCapture(e.pointerId);
    const move = (ev: PointerEvent) => {
      const rect = box.current?.getBoundingClientRect();
      if (!rect) return;
      setRatio(horizontal ? (ev.clientX - rect.left) / rect.width : (ev.clientY - rect.top) / rect.height);
    };
    const up = () => {
      target.removeEventListener("pointermove", move);
      target.removeEventListener("pointerup", up);
    };
    target.addEventListener("pointermove", move);
    target.addEventListener("pointerup", up);
  };
  const onKeyDown = (e: React.KeyboardEvent) => {
    const delta = { ArrowLeft: -1, ArrowUp: -1, ArrowRight: 1, ArrowDown: 1 }[e.key];
    if (delta === undefined) return;
    e.preventDefault();
    setRatio(node.ratio + delta * KEY_STEP);
  };

  return (
    <div ref={box} className={`pane-split ${node.dir}`}>
      <div className="pane" style={{ flex: `${node.ratio} 1 0` }}>
        <Node node={node.a} path={`${path}a`} tab={tab} />
      </div>
      <div
        className="pane-separator"
        role="separator"
        tabIndex={0}
        aria-label="Resize panes"
        aria-orientation={horizontal ? "vertical" : "horizontal"}
        aria-valuemin={10}
        aria-valuemax={90}
        aria-valuenow={Math.round(node.ratio * 100)}
        onPointerDown={onPointerDown}
        onKeyDown={onKeyDown}
      />
      <div className="pane" style={{ flex: `${1 - node.ratio} 1 0` }}>
        <Node node={node.b} path={`${path}b`} tab={tab} />
      </div>
    </div>
  );
}

function Slot({ sessionId, focused, split, label }: { sessionId: number; focused: boolean; split: boolean; label: string }) {
  const el = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const slot = el.current;
    if (!slot) return;
    registry.attach(sessionId, slot, focused);
    return () => registry.detach(sessionId);
  }, [sessionId, focused]);
  return (
    <div
      ref={el}
      role="group"
      aria-label={label}
      className={`pane-slot${focused && split ? " focused" : ""}`}
      onMouseDown={() => useTabs.getState().focusPane(sessionId)}
    />
  );
}

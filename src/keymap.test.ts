import { expect, test } from "vitest";
import { actionFor, chordFromEvent } from "./keymap";
import vectors from "./keymap.vectors.json";

// Same vectors as rudex-config's `frontend_vectors_are_normalized`: both sides agree on the chord format.
test.each(vectors)("$chord", ({ event, chord }) => {
  expect(chordFromEvent(event)).toBe(chord);
});

test("actionFor looks the chord up in the keymap", () => {
  const e = { key: "T", ctrlKey: false, altKey: false, shiftKey: true, metaKey: true };
  expect(actionFor(e, { "shift+cmd+t": "new_tab" })).toBe("new_tab");
  expect(actionFor(e, {})).toBeUndefined();
});

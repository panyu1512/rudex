import { expect, test } from "vitest";
import { MAX_TITLE, sanitizeTitle } from "./sanitize";

test("control characters and bidi overrides are removed", () => {
  expect(sanitizeTitle("vim\x07 notes\x1b[31m.md")).toBe("vim notes[31m.md");
  expect(sanitizeTitle("safe‮gnp.exe")).toBe("safegnp.exe");
  expect(sanitizeTitle("  ~/src  ")).toBe("~/src");
});

test("titles are capped", () => {
  expect(sanitizeTitle("x".repeat(500))).toHaveLength(MAX_TITLE);
});

import { expect, test } from "vitest";
import { compact, duration, isDark, money, projectName, totalTokens } from "./aiFormat";

test("money marks lower bounds", () => {
  expect(money(12.345)).toBe("$12.35");
  expect(money(0.5, true)).toBe("≥ $0.50");
});

test("compact token counts", () => {
  expect(compact(1_234)).toBe("1.2K");
  expect(compact(19_746_000)).toBe("19.7M");
});

test("totals, names, durations", () => {
  expect(totalTokens({ input: 1, output: 2, cacheWrite5m: 3, cacheWrite1h: 4, cacheRead: 5 })).toBe(15);
  expect(projectName("/home/me/src/rudex")).toBe("rudex");
  expect(projectName("")).toBe("unknown");
  expect(duration(2 * 3_600_000 + 13 * 60_000)).toBe("2 h 13 min");
  expect(duration(-5)).toBe("0 min");
});

test("theme brightness picks the chart palette", () => {
  expect(isDark("#0e0f12")).toBe(true);
  expect(isDark("#fafafa")).toBe(false);
});

// Text that any program can send through the terminal (OSC 0/2 titles) before it reaches the UI.

/** C0/C1 controls, and bidi overrides that can make a title display as something it is not. */
const unsafe = (code: number) =>
  code < 0x20 || (code >= 0x7f && code <= 0x9f) || (code >= 0x202a && code <= 0x202e) || (code >= 0x2066 && code <= 0x2069);

export const MAX_TITLE = 80;

export function sanitizeTitle(title: string): string {
  return [...title]
    .filter((c) => !unsafe(c.codePointAt(0) ?? 0))
    .join("")
    .trim()
    .slice(0, MAX_TITLE);
}

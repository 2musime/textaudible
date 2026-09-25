// WCAG AA contrast for every text colour on every surface it is used on.
//
// Reads the colour tokens from src/styles.css itself, so the check follows the
// palette rather than a copy of it. Each pair below is a real use in the UI;
// add one when a new text colour or surface appears. AA asks 4.5:1 for body
// text, which is what almost all of this interface is.
//
// Usage: node scripts/check-contrast.mjs
import { readFileSync } from "node:fs";

const css = readFileSync(new URL("../src/styles.css", import.meta.url), "utf8");
const root = /:root\s*\{([\s\S]*?)\n\}/.exec(css)?.[1] ?? "";
const tokens = Object.fromEntries(
  [...root.matchAll(/--([a-z-]+):\s*(#[0-9a-fA-F]{6})\s*;/g)].map((m) => [m[1], m[2]]),
);

// [text, background, where]
const PAIRS = [
  ["ink", "bg", "body text"],
  ["ink", "surface", "text on panels"],
  ["ink-soft", "bg", "hints and secondary text"],
  ["ink-soft", "surface", "hints on panels, disabled main button"],
  ["ink-soft", "surface-sunk", "disabled main button"],
  ["ink-faint", "bg", "counts, placeholders, line numbers"],
  ["ink-faint", "surface", "gutter numbers, disabled buttons"],
  ["ink-faint", "surface-sunk", "disabled play button"],
  ["ink", "accent-wash", "current gutter line"],
  ["accent-active", "accent-wash", "selected choice"],
  ["accent-ink", "accent", "main button, play button"],
  ["danger", "bg", "error text"],
  ["danger", "danger-wash", "warnings and error panels"],
  ["ok", "ok-wash", "done notices"],
];

function luminance(hex) {
  const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const [r, g, b] = c.map((x) => (x <= 0.03928 ? x / 12.92 : ((x + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function ratio(a, b) {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

let failed = 0;
for (const [fg, bg, where] of PAIRS) {
  if (!tokens[fg] || !tokens[bg]) {
    console.log(`missing token: --${tokens[fg] ? bg : fg}`);
    failed++;
    continue;
  }
  const r = ratio(tokens[fg], tokens[bg]);
  if (r < 4.5) {
    console.log(`${r.toFixed(2)}:1  --${fg} on --${bg} (${where})`);
    failed++;
  }
}
if (failed) {
  console.log(`${failed} pair(s) below WCAG AA 4.5:1`);
  process.exit(1);
}
console.log(`all ${PAIRS.length} pairs meet WCAG AA`);

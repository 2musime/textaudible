// WCAG AAA contrast for every text colour on every surface it is used on.
//
// Reads the colour tokens from src/styles.css itself, so the check follows the
// palette rather than a copy of it. Each pair below is a real use in the UI;
// add one when a new text colour or surface appears. The bar is WCAG AAA,
// 7:1, for all text including secondary and disabled (raised from AA 4.5:1
// in 1.1.0).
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
  ["accent-ink", "ok", "saved state of the main button"],
  ["accent-ink", "accent-active", "main button while generating"],
];

const MIN = 7;

// WCAG 1.4.11: the edges that show where a control is need 3:1.
const EDGES = [
  ["line-strong", "bg", "input, editor and choice borders"],
  ["line-strong", "surface", "choice borders on panels"],
  ["accent", "bg", "focus ring, played waveform"],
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
  if (r < MIN) {
    console.log(`${r.toFixed(2)}:1  --${fg} on --${bg} (${where})`);
    failed++;
  }
}
for (const [fg, bg, where] of EDGES) {
  const r = ratio(tokens[fg], tokens[bg]);
  if (r < 3) {
    console.log(`${r.toFixed(2)}:1  --${fg} on --${bg} (${where}), needs 3:1`);
    failed++;
  }
}
if (failed) {
  console.log(`${failed} pair(s) below WCAG AAA ${MIN}:1`);
  process.exit(1);
}
console.log(`all ${PAIRS.length} text pairs meet WCAG AAA (${MIN}:1), all ${EDGES.length} edges 3:1`);

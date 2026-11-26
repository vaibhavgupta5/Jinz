// Checks WCAG AA contrast for the token pairs used for text and UI boundaries.
import fs from "node:fs";
import { wcagContrast, parse } from "culori";

const css = fs.readFileSync(new URL("../src/styles/globals.css", import.meta.url), "utf8");

function block(selector) {
  const start = css.indexOf(`${selector} {`);
  const end = css.indexOf("\n}", start);
  return css.slice(start, end);
}
function tokens(selector) {
  const map = {};
  for (const m of block(selector).matchAll(/--([\w-]+):\s*([^;]+);/g)) map[m[1]] = m[2].trim();
  return map;
}
function resolve(map, v, depth = 0) {
  const ref = v.match(/^var\(--([\w-]+)\)$/);
  return ref && depth < 5 ? resolve(map, map[ref[1]], depth + 1) : v;
}

// [foreground, background, minimum ratio]
const pairs = [
  ["foreground", "background", 4.5],
  ["card-foreground", "card", 4.5],
  ["popover-foreground", "popover", 4.5],
  ["primary-foreground", "primary", 4.5],
  ["secondary-foreground", "secondary", 4.5],
  ["muted-foreground", "background", 4.5],
  ["muted-foreground", "muted", 4.5],
  ["muted-foreground", "card", 4.5],
  ["accent-foreground", "accent", 4.5],
  ["brand-foreground", "brand", 4.5],
  ["foreground", "sidebar", 4.5],
  ["sidebar-accent-foreground", "sidebar-accent", 4.5],
  ["warning-foreground", "warning", 4.5],
  ["destructive", "background", 3],
  ["ring", "background", 3],
];

let failed = 0;
for (const mode of ["light", "dark"]) {
  const t = { ...tokens(":root"), ...(mode === "dark" ? tokens(".dark") : {}) };
  for (const [fg, bg, min] of pairs) {
    const a = parse(resolve(t, t[fg]));
    const b = parse(resolve(t, t[bg]));
    const ratio = wcagContrast(a, b);
    const ok = ratio >= min;
    if (!ok) failed++;
    console.log(`${ok ? "ok  " : "FAIL"} ${mode.padEnd(5)} ${fg} on ${bg}: ${ratio.toFixed(2)} (need ${min})`);
  }
}
process.exit(failed ? 1 : 0);

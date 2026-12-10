#!/usr/bin/env node
/**
 * Prism UI `roots.json` -> Paperclip `tokens.pc` OKLCH generator (T53).
 *
 * Reads a Prism UI OKLCH root definition JSON (`{ pages: [...], accents: [...] }`) and emits a
 * target-agnostic (`target any`) `tokens.pc` preserving raw perceptual `oklch(L C H)` values for
 * both CSS Web (`paperclip-html`) and Display P3 + reactive `@Environment` SwiftUI (`paperclip-native`).
 *
 * Usage:
 *   node scripts/prism-roots-to-pc.mjs <roots.json> [--out path/to/tokens.pc]
 */
import fs from 'node:fs';
import path from 'node:path';

const args = process.argv.slice(2);
if (args.length === 0 || args.includes('--help')) {
  console.log('Usage: node scripts/prism-roots-to-pc.mjs <roots.json> [--out tokens.pc]');
  process.exit(0);
}

const inputPath = args[0];
const outIdx = args.indexOf('--out');
const outPath = outIdx >= 0 ? args[outIdx + 1] : null;

const raw = JSON.parse(fs.readFileSync(inputPath, 'utf8'));
const pages = raw.pages ?? [];
const accents = raw.accents ?? [];

const pascal = (s) =>
  String(s)
    .replace(/[^a-zA-Z0-9]+(.)/g, (_, c) => c.toUpperCase())
    .replace(/^./, (c) => c.toUpperCase());

const fmtOklch = ([l, c, h]) => `oklch(${Number(l).toFixed(3)} ${Number(c).toFixed(3)} ${Number(h).toFixed(0)})`;

const lines = [
  '// Generated from Prism UI OKLCH roots.json by scripts/prism-roots-to-pc.mjs',
  'public variant dark',
  'public variant mobile trigger { viewport.width < 640px }',
  'public variant block',
  '',
];

for (const p of pages) lines.push(`public variant page${pascal(p.name)}`);
for (const a of accents) lines.push(`public variant accent${pascal(a.name)}`);
lines.push('');

const basePage = pages[0] ?? { name: 'stone', light: [0.985, 0.004, 85], dark: [0.185, 0.006, 60] };
const baseAccent = accents[0] ?? { name: 'amber', light: [0.56, 0.145, 48], dark: [0.785, 0.135, 58] };

lines.push(`public token ground: color = ${fmtOklch(basePage.light)}`);
lines.push(`public token blockBg: color = ${fmtOklch([basePage.light[0] - 0.043, basePage.light[1] + 0.001, basePage.light[2]])}`);
lines.push(`public token well: color = ${fmtOklch([basePage.light[0] - 0.055, basePage.light[1] + 0.001, basePage.light[2]])}`);
lines.push(`public token blockWell: color = ${fmtOklch([basePage.light[0] - 0.103, basePage.light[1] + 0.001, basePage.light[2]])}`);
lines.push(`public token field: color = ${fmtOklch([basePage.light[0] - 0.055, basePage.light[1] + 0.001, basePage.light[2]])}`);
lines.push(`public token blockField: color = ${fmtOklch([0.996, 0.002, basePage.light[2]])}`);
lines.push(`public token fill: color = ${fmtOklch([basePage.light[0] - 0.055, basePage.light[1] + 0.001, basePage.light[2]])}`);
lines.push(`public token blockFill: color = ${fmtOklch([basePage.light[0] - 0.103, basePage.light[1] + 0.001, basePage.light[2]])}`);
lines.push(`public token borderSubtle: color = ${fmtOklch([basePage.light[0] - 0.113, basePage.light[1] + 0.002, basePage.light[2]])}`);
lines.push(`public token blockBorder: color = ${fmtOklch([basePage.light[0] - 0.163, basePage.light[1] + 0.002, basePage.light[2]])}`);
lines.push(`public token accent: color = ${fmtOklch(baseAccent.light)}`);
lines.push('');

// Light page variants come BEFORE `dark` so Light page tokens never leak into Dark mode!
for (const p of pages.slice(1)) {
  const vn = `page${pascal(p.name)}`;
  lines.push(`token variant ${vn} {`);
  lines.push(`  ground: ${fmtOklch(p.light)}`);
  lines.push(`  blockBg: ${fmtOklch([p.light[0] - 0.043, p.light[1] + 0.003, p.light[2]])}`);
  lines.push(`  well: ${fmtOklch([p.light[0] - 0.055, p.light[1] + 0.003, p.light[2]])}`);
  lines.push(`  blockWell: ${fmtOklch([p.light[0] - 0.103, p.light[1] + 0.004, p.light[2]])}`);
  lines.push('}');
}
lines.push('');

lines.push('token variant dark {');
lines.push(`  ground: ${fmtOklch(basePage.dark)}`);
lines.push(`  blockBg: ${fmtOklch([basePage.dark[0] + 0.057, basePage.dark[1], basePage.dark[2]])}`);
lines.push(`  well: ${fmtOklch([basePage.dark[0] - 0.04, basePage.dark[1], basePage.dark[2]])}`);
lines.push(`  blockWell: ${fmtOklch([basePage.dark[0] - 0.04, basePage.dark[1], basePage.dark[2]])}`);
lines.push(`  blockField: ${fmtOklch([basePage.dark[0] + 0.117, basePage.dark[1], basePage.dark[2]])}`);
lines.push(`  accent: ${fmtOklch(baseAccent.dark)}`);
lines.push('}');
lines.push('');

for (const p of pages.slice(1)) {
  const vn = `page${pascal(p.name)}`;
  lines.push(`token variant dark + ${vn} {`);
  lines.push(`  ground: ${fmtOklch(p.dark)}`);
  lines.push(`  blockBg: ${fmtOklch([p.dark[0] + 0.057, p.dark[1] + 0.002, p.dark[2]])}`);
  lines.push(`  well: ${fmtOklch([p.dark[0] - 0.04, p.dark[1], p.dark[2]])}`);
  lines.push(`  blockWell: ${fmtOklch([p.dark[0] - 0.04, p.dark[1], p.dark[2]])}`);
  lines.push('}');
}

for (const a of accents.slice(1)) {
  const vn = `accent${pascal(a.name)}`;
  lines.push(`token variant ${vn} {`);
  lines.push(`  accent: ${fmtOklch(a.light)}`);
  lines.push('}');
  lines.push(`token variant dark + ${vn} {`);
  lines.push(`  accent: ${fmtOklch(a.dark)}`);
  lines.push('}');
}

lines.push('');
lines.push('token variant block {');
lines.push('  well: blockWell');
lines.push('  fill: blockFill');
lines.push('  field: blockField');
lines.push('  borderSubtle: blockBorder');
lines.push('}');
lines.push('');

const output = lines.join('\n');
if (outPath) {
  fs.mkdirSync(path.dirname(outPath), { recursive: true });
  fs.writeFileSync(outPath, output, 'utf8');
  console.log(`Wrote ${outPath} (${pages.length} pages × ${accents.length} accents)`);
} else {
  process.stdout.write(output);
}

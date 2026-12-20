#!/usr/bin/env node
/**
 * Transitive Production Bundle & Artifact Hygiene Gate (Wall 28).
 *
 * Inspects actual built production `dist` outputs (after `pnpm check:dotwork` /
 * `pnpm --filter @dotwork/player build`) to enforce:
 *  1. Zero-React runtime guarantee across Web Studio, Tauri Desktop, and Desktop Embed.
 *  2. Shared Vite/Rollup chunk-splitting integrity (no accidental regression to a single monolith).
 *  3. Zero unlowered `var(alias.token)` or quad-dash `var(----token)` in emitted `.css`.
 *  4. Two-tier isolation for `@dotwork/player` (zero Studio / UI / Tinkertank / designer-wasm leakage,
 *     zero React in core player bundles, and `player_wasm_bg.wasm` <= 1 MiB).
 */
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { extname, join, relative, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const ROOT = resolve(import.meta.dirname, '..');
const PLAYER_WASM_MAX_BYTES = 1024 * 1024; // 1 MiB strict consumer cap

const ZERO_REACT_PATTERNS = [
  { label: 'react.transitional.element', re: /Symbol\.for\(["']react\.transitional\.element["']\)/ },
  { label: 'react.element', re: /Symbol\.for\(["']react\.element["']\)/ },
  { label: 'react-dom hydrateRoot/createRoot', re: /__REACT_DEVTOOLS_GLOBAL_HOOK__|react-dom\.production/ },
];

const PLAYER_FORBIDDEN_TIER2_PATTERNS = [
  { label: 'Studio runtime leakage (@dotwork/studio / StudioMachineGroup)', re: /StudioMachineGroup|createStudioRuntime|mountStudioApp/ },
  { label: 'Tinkertank runtime leakage (MachineGroup)', re: /createMachineGroup|replayTrace/ },
  { label: 'Designer WASM leakage (dotwork_designer_wasm)', re: /dotwork_designer_wasm|designer_core_wasm/ },
  { label: 'Studio UI leakage (createStageViewportWidget)', re: /createStageViewportWidget|createFilesNav/ },
];

const REQUIRED_STUDIO_CHUNKS = [
  'ui-pc-dom-',
  'studio-core-',
  'designer-core-wasm-',
  'ui-mounts-',
  'engine-brushwork-',
  'engine-html-',
  'engine-skin-',
  'engine-code-runtime-',
];

const BAD_CSS_VAR_RE = /\bvar\(\s*(?:[^-\s]|----)/;

function walkFiles(dir, out = []) {
  if (!existsSync(dir)) return out;
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) walkFiles(full, out);
    else out.push(full);
  }
  return out;
}

export function checkStudioDist(rootDir, label, distAssetsDir, violations) {
  const relDir = relative(rootDir, distAssetsDir);
  if (!existsSync(distAssetsDir)) {
    violations.push(`[${label}] missing built assets directory: ${relDir}`);
    return;
  }

  const files = walkFiles(distAssetsDir);
  const jsFiles = files.filter((f) => extname(f) === '.js');
  const cssFiles = files.filter((f) => extname(f) === '.css');

  if (jsFiles.length === 0) {
    violations.push(`[${label}] no .js chunks found in ${relDir}`);
  }
  if (cssFiles.length === 0) {
    violations.push(`[${label}] no .css bundles found in ${relDir}`);
  }

  // 1. Chunk splitting integrity
  const basenames = jsFiles.map((f) => f.slice(f.lastIndexOf('/') + 1));
  for (const prefix of REQUIRED_STUDIO_CHUNKS) {
    if (!basenames.some((name) => name.startsWith(prefix))) {
      violations.push(`[${label}] missing expected split chunk prefix "${prefix}*.js" in ${relDir}`);
    }
  }

  // 2. Zero React runtime symbols in any shipped JS chunk
  for (const file of jsFiles) {
    const src = readFileSync(file, 'utf8');
    for (const pat of ZERO_REACT_PATTERNS) {
      if (pat.re.test(src)) {
        violations.push(`[${label}] forbidden React runtime signature (${pat.label}) in ${relative(rootDir, file)}`);
      }
    }
  }

  // 3. Zero unlowered or quad-dash CSS var() references
  for (const file of cssFiles) {
    const css = readFileSync(file, 'utf8');
    const m = BAD_CSS_VAR_RE.exec(css);
    if (m) {
      const snippet = css.slice(Math.max(0, m.index - 24), m.index + 48).replace(/\s+/g, ' ');
      violations.push(`[${label}] invalid CSS var() in ${relative(rootDir, file)}: ...${snippet}...`);
    }
  }
}

export function checkPlayerDist(rootDir, playerDistDir, violations) {
  const relDir = relative(rootDir, playerDistDir);
  if (!existsSync(playerDistDir)) {
    violations.push(`[player] missing built dist directory: ${relDir}`);
    return;
  }

  const files = walkFiles(playerDistDir);
  const jsFiles = files.filter((f) => extname(f) === '.js');
  const cssFiles = files.filter((f) => extname(f) === '.css');
  if (jsFiles.length === 0) {
    violations.push(`[player] no .js bundles found in ${relDir}`);
  }

  // 1. Strict 1 MiB cap on consumer player_wasm_bg.wasm
  const wasmPath = join(playerDistDir, 'player_wasm_bg.wasm');
  if (!existsSync(wasmPath)) {
    violations.push(`[player] missing player_wasm_bg.wasm in ${relDir}`);
  } else {
    const size = statSync(wasmPath).size;
    if (size > PLAYER_WASM_MAX_BYTES) {
      violations.push(
        `[player] player_wasm_bg.wasm exceeds 1 MiB cap: ${size} bytes > ${PLAYER_WASM_MAX_BYTES}`,
      );
    }
  }

  // 2. Two-tier consumer isolation (zero Studio / Tinkertank / Designer WASM leakage)
  for (const file of jsFiles) {
    const rel = relative(rootDir, file);
    const src = readFileSync(file, 'utf8');
    for (const pat of PLAYER_FORBIDDEN_TIER2_PATTERNS) {
      if (pat.re.test(src)) {
        violations.push(`[player] Tier-2 leakage (${pat.label}) in ${rel}`);
      }
    }
    // Core player bundles (everything except the optional react.js React adapter) must be zero-React
    const isReactAdapter = file.endsWith('/react.js') || file.endsWith('\\react.js');
    if (!isReactAdapter) {
      for (const pat of ZERO_REACT_PATTERNS) {
        if (pat.re.test(src)) {
          violations.push(`[player] forbidden React runtime signature (${pat.label}) in ${rel}`);
        }
      }
    }
  }

  // 3. Any CSS emitted in player dist must also pass CSS var() hygiene
  for (const file of cssFiles) {
    const css = readFileSync(file, 'utf8');
    const m = BAD_CSS_VAR_RE.exec(css);
    if (m) {
      const snippet = css.slice(Math.max(0, m.index - 24), m.index + 48).replace(/\s+/g, ' ');
      violations.push(`[player] invalid CSS var() in ${relative(rootDir, file)}: ...${snippet}...`);
    }
  }
}

export function checkBundleHygiene(rootDir = ROOT) {
  const violations = [];
  checkStudioDist(rootDir, 'web-studio', join(rootDir, 'designers/dotwork-web/app/dist/assets'), violations);
  checkStudioDist(rootDir, 'desktop-app', join(rootDir, 'designers/dotwork-desktop/dist/assets'), violations);
  checkStudioDist(rootDir, 'desktop-embed', join(rootDir, 'designers/dotwork-desktop/dist-embed/assets'), violations);
  checkPlayerDist(rootDir, join(rootDir, 'libs/player/dist'), violations);
  return violations;
}

const isMain = process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href;
if (isMain) {
  const violations = checkBundleHygiene(ROOT);
  if (violations.length > 0) {
    console.error(`Bundle hygiene check FAILED (${violations.length} violation(s)):`);
    for (const v of violations) console.error(`  - ${v}`);
    process.exit(1);
  }
  console.log('Bundle hygiene check PASSED (Web Studio, Desktop, Desktop Embed, and @dotwork/player verified).');
}

// Shared zero-dependency loader for `dotwork.toml`.
// Used by Vite HMR (`scripts/vite-paperclip-hmr.mjs`) and fast CLI wrappers (`scripts/pc-bin.mjs`).

import { existsSync, readFileSync } from 'node:fs';
import { dirname, isAbsolute, resolve } from 'node:path';

export const CONFIG_FILENAME = 'dotwork.toml';

/**
 * Strip a `#` comment outside of single- or double-quoted strings.
 * @param {string} line
 * @returns {string}
 */
function stripComment(line) {
  let inSingle = false;
  let inDouble = false;
  let escaped = false;
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (inDouble) {
      if (escaped) {
        escaped = false;
      } else if (ch === '\\') {
        escaped = true;
      } else if (ch === '"') {
        inDouble = false;
      }
      continue;
    }
    if (inSingle) {
      if (ch === "'") inSingle = false;
      continue;
    }
    if (ch === '"') {
      inDouble = true;
    } else if (ch === "'") {
      inSingle = true;
    } else if (ch === '#') {
      return line.slice(0, i);
    }
  }
  return line;
}

/**
 * Parse a TOML scalar value (string, bool, integer/float).
 * @param {string} raw
 * @returns {string | number | boolean}
 */
function parseScalar(raw) {
  const trimmed = raw.trim();
  if (trimmed === 'true') return true;
  if (trimmed === 'false') return false;
  if (trimmed.startsWith('"') && trimmed.endsWith('"') && trimmed.length >= 2) {
    return JSON.parse(trimmed);
  }
  if (trimmed.startsWith("'") && trimmed.endsWith("'") && trimmed.length >= 2) {
    return trimmed.slice(1, -1);
  }
  if (/^[+-]?\d+(?:\.\d+)?$/.test(trimmed)) {
    return Number(trimmed);
  }
  return trimmed;
}

/**
 * Parse a TOML array expression `[ ... ]` (may span multiple lines).
 * @param {string} raw
 * @returns {Array<string | number | boolean>}
 */
function parseArray(raw) {
  const inner = raw.trim().slice(1, -1).trim();
  if (!inner) return [];
  const items = [];
  let buf = '';
  let inSingle = false;
  let inDouble = false;
  let escaped = false;
  for (let i = 0; i < inner.length; i += 1) {
    const ch = inner[i];
    if (inDouble) {
      buf += ch;
      if (escaped) {
        escaped = false;
      } else if (ch === '\\') {
        escaped = true;
      } else if (ch === '"') {
        inDouble = false;
      }
      continue;
    }
    if (inSingle) {
      buf += ch;
      if (ch === "'") inSingle = false;
      continue;
    }
    if (ch === '"') {
      inDouble = true;
      buf += ch;
    } else if (ch === "'") {
      inSingle = true;
      buf += ch;
    } else if (ch === ',') {
      if (buf.trim()) items.push(parseScalar(buf));
      buf = '';
    } else {
      buf += ch;
    }
  }
  if (buf.trim()) items.push(parseScalar(buf));
  return items;
}

/**
 * Count bracket balance outside quoted strings so multi-line arrays assemble cleanly.
 * @param {string} text
 * @returns {number}
 */
function bracketDepth(text) {
  let depth = 0;
  let inSingle = false;
  let inDouble = false;
  let escaped = false;
  for (let i = 0; i < text.length; i += 1) {
    const ch = text[i];
    if (inDouble) {
      if (escaped) escaped = false;
      else if (ch === '\\') escaped = true;
      else if (ch === '"') inDouble = false;
      continue;
    }
    if (inSingle) {
      if (ch === "'") inSingle = false;
      continue;
    }
    if (ch === '"') inDouble = true;
    else if (ch === "'") inSingle = true;
    else if (ch === '[') depth += 1;
    else if (ch === ']') depth -= 1;
  }
  return depth;
}

/**
 * Lightweight TOML subset parser sufficient for `dotwork.toml` (tables, scalars, multi-line arrays, comments).
 * @param {string} text
 * @returns {Record<string, any>}
 */
export function parseToml(text) {
  const root = {};
  let current = root;
  const lines = text.split(/\r?\n/);

  for (let i = 0; i < lines.length; i += 1) {
    const cleaned = stripComment(lines[i]).trim();
    if (!cleaned) continue;

    if (cleaned.startsWith('[[') && cleaned.endsWith(']]')) {
      const sectionPath = cleaned
        .slice(2, -2)
        .split('.')
        .map((s) => s.trim())
        .filter(Boolean);
      if (sectionPath.length > 0) {
        let cursor = root;
        for (let s = 0; s < sectionPath.length - 1; s += 1) {
          const seg = sectionPath[s];
          if (!cursor[seg] || typeof cursor[seg] !== 'object') {
            cursor[seg] = {};
          }
          cursor = cursor[seg];
        }
        const leaf = sectionPath[sectionPath.length - 1];
        if (!Array.isArray(cursor[leaf])) {
          cursor[leaf] = [];
        }
        const item = {};
        cursor[leaf].push(item);
        current = item;
      }
      continue;
    }

    if (cleaned.startsWith('[') && cleaned.endsWith(']') && !cleaned.startsWith('[[')) {
      const sectionPath = cleaned
        .slice(1, -1)
        .split('.')
        .map((s) => s.trim())
        .filter(Boolean);
      let cursor = root;
      for (const seg of sectionPath) {
        if (!cursor[seg] || typeof cursor[seg] !== 'object') {
          cursor[seg] = {};
        }
        cursor = cursor[seg];
      }
      current = cursor;
      continue;
    }

    const eqIdx = cleaned.indexOf('=');
    if (eqIdx === -1) continue;
    const key = cleaned.slice(0, eqIdx).trim();
    let valueRaw = cleaned.slice(eqIdx + 1).trim();

    if (valueRaw.startsWith('[')) {
      while (bracketDepth(valueRaw) > 0 && i + 1 < lines.length) {
        i += 1;
        const nextPart = stripComment(lines[i]).trim();
        if (nextPart) valueRaw += ' ' + nextPart;
      }
      current[key] = parseArray(valueRaw);
    } else {
      current[key] = parseScalar(valueRaw);
    }
  }

  return root;
}

/**
 * Walk upward from `startDir` to locate the nearest `dotwork.toml`.
 * @param {string} [startDir]
 * @returns {string | null}
 */
export function findDotworkConfig(startDir = process.cwd()) {
  let dir = resolve(startDir);
  while (true) {
    const candidate = resolve(dir, CONFIG_FILENAME);
    if (existsSync(candidate)) return candidate;
    const parent = dirname(dir);
    if (parent === dir) return null;
    dir = parent;
  }
}

/**
 * Load and normalize `dotwork.toml` starting from `startDir` (or an explicit `dotwork.toml` file path).
 * Returns sensible defaults if no `dotwork.toml` is found.
 *
 * @param {string} [startDirOrFile]
 */
export function loadDotworkConfig(startDirOrFile = process.cwd()) {
  let configPath = null;
  if (startDirOrFile && startDirOrFile.endsWith(CONFIG_FILENAME) && existsSync(startDirOrFile)) {
    configPath = resolve(startDirOrFile);
  } else {
    configPath = findDotworkConfig(startDirOrFile);
  }

  const rootDir = configPath ? dirname(configPath) : resolve(startDirOrFile);
  const raw = configPath ? parseToml(readFileSync(configPath, 'utf8')) : {};
  const pc = raw.paperclip ?? {};
  const exp = raw.export ?? {};
  const mcp = raw.mcp ?? {};

  const dirs = Array.isArray(pc.dirs)
    ? pc.dirs.map(String)
    : configPath
      ? []
      : ['libs/ui/src/studio-ui.dotproj/pc'];
  const entries = Array.isArray(pc.entries)
    ? pc.entries.map(String)
    : configPath
      ? []
      : ['libs/ui/src/primitives/StatusToast.pc'];

  const derivedWatch = [
    ...dirs,
    ...entries.map((entry) => dirname(entry)),
  ];
  const watch = Array.isArray(pc.watch) && pc.watch.length > 0
    ? pc.watch.map(String)
    : Array.from(new Set(derivedWatch));

  return {
    configPath,
    rootDir,
    paperclip: {
      dirs,
      entries,
      watch,
      tokensEntry: typeof pc.tokens_entry === 'string' && pc.tokens_entry.trim()
        ? pc.tokens_entry.trim()
        : null,
      target: typeof pc.target === 'string' && pc.target.trim() ? pc.target.trim() : 'react',
      emitDts: Boolean(pc.emit_dts),
    },
    export: {
      playerJs: typeof exp.player_js === 'string' && exp.player_js.trim()
        ? exp.player_js.trim()
        : 'libs/player/dist/dotwork-player.js',
    },
    mcp: {
      url: typeof mcp.url === 'string' && mcp.url.trim() ? mcp.url.trim() : null,
    },
  };
}

/**
 * Resolve Paperclip directories, entries, and watch directories against `config.rootDir`.
 * @param {ReturnType<typeof loadDotworkConfig>} config
 */
export function resolvePaperclipPaths(config) {
  const resolveFromRoot = (p) => (isAbsolute(p) ? p : resolve(config.rootDir, p));
  return {
    rootDir: config.rootDir,
    dirs: config.paperclip.dirs.map(resolveFromRoot),
    entries: config.paperclip.entries.map(resolveFromRoot),
    watchDirs: Array.from(new Set(config.paperclip.watch.map(resolveFromRoot))),
    tokensEntry: config.paperclip.tokensEntry ? resolveFromRoot(config.paperclip.tokensEntry) : null,
  };
}

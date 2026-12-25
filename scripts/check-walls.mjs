// Mechanical wall enforcer for Dotwork architecture (modeled on Unplug's scripts/check-walls.mjs).
// Run: node scripts/check-walls.mjs

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { basename, dirname, isAbsolute, join, relative, resolve } from 'node:path';
import ts from 'typescript';

// --root is used by the boundary regression tests against disposable fixtures.
let root;
if (process.argv[2] === '--root') {
  if (!process.argv[3]) throw new Error('--root requires a directory path');
  root = resolve(process.argv[3]);
} else {
  root = resolve(join(import.meta.dirname, '..'));
}

const REGEX_PREV_KEYWORDS = new Set([
  'return', 'case', 'throw', 'in', 'of', 'typeof', 'void', 'delete', 'await', 'yield', 'new', 'else',
]);

function stripTomlComment(line) {
  let quote = '';
  for (let i = 0; i < line.length; i += 1) {
    const ch = line[i];
    if (quote) {
      if (quote === '"' && ch === '\\' && i + 1 < line.length) {
        i += 1;
        continue;
      }
      if (ch === quote) quote = '';
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (ch === '#') {
      return line.slice(0, i);
    }
  }
  return line;
}

function splitTomlKeyPath(raw) {
  const parts = [];
  let cur = '';
  let quote = '';
  for (let i = 0; i < raw.length; i += 1) {
    const ch = raw[i];
    if (quote) {
      if (quote === '"' && ch === '\\' && i + 1 < raw.length) {
        cur += raw[i + 1];
        i += 1;
        continue;
      }
      if (ch === quote) {
        quote = '';
      } else {
        cur += ch;
      }
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (ch === '.') {
      const seg = cur.trim();
      if (seg) parts.push(seg);
      cur = '';
    } else {
      cur += ch;
    }
  }
  const tail = cur.trim();
  if (tail) parts.push(tail);
  return parts;
}

function isCargoDepSection(parts) {
  if (parts.length === 0) return { isDep: false, depName: null };
  const depTables = new Set(['dependencies', 'dev-dependencies', 'build-dependencies']);
  if (depTables.has(parts[0])) {
    return { isDep: true, depName: parts.length >= 2 ? parts[1] : null };
  }
  if (parts[0] === 'target' && parts.length >= 3 && depTables.has(parts[2])) {
    return { isDep: true, depName: parts.length >= 4 ? parts[3] : null };
  }
  return { isDep: false, depName: null };
}

/**
 * Parse a Cargo.toml dependency inventory (sections, dotted keys, target tables,
 * subtables, and aliased `package = "..."` entries) while ignoring comments and
 * non-dependency sections like `[package]` or `[features]`.
 */
function parseCargoDependencyPackages(tomlText) {
  const pkgs = new Set();
  let inDepTable = false;
  let inNamedDepSubtable = false;
  for (const rawLine of tomlText.split(/\r?\n/)) {
    const line = stripTomlComment(rawLine).trim();
    if (!line) continue;
    if (line.startsWith('[') && !line.startsWith('[[')) {
      const closeIdx = line.lastIndexOf(']');
      if (closeIdx > 0) {
        const header = line.slice(1, closeIdx).trim();
        const parts = splitTomlKeyPath(header);
        const sec = isCargoDepSection(parts);
        inDepTable = sec.isDep;
        inNamedDepSubtable = sec.isDep && sec.depName !== null;
        if (sec.depName) pkgs.add(sec.depName);
      }
      continue;
    }
    if (!inDepTable) continue;
    const eqIdx = line.indexOf('=');
    if (eqIdx <= 0) continue;
    const lhs = line.slice(0, eqIdx).trim();
    const rhs = line.slice(eqIdx + 1).trim();
    const keyParts = splitTomlKeyPath(lhs);
    if (keyParts.length === 0) continue;
    if (inNamedDepSubtable) {
      if (keyParts[0] === 'package') {
        const m = rhs.match(/^["']([^"']+)["']/);
        if (m) pkgs.add(m[1]);
      }
      continue;
    }
    pkgs.add(keyParts[0]);
    if (keyParts[1] === 'package') {
      const m = rhs.match(/^["']([^"']+)["']/);
      if (m) pkgs.add(m[1]);
    } else if (rhs.includes('package')) {
      const m = rhs.match(/\bpackage\s*=\s*["']([^"']+)["']/);
      if (m) pkgs.add(m[1]);
    }
  }
  return pkgs;
}

function canStartRegexLiteral(out) {
  let j = out.length - 1;
  while (j >= 0 && (out[j] === ' ' || out[j] === '\t' || out[j] === '\r')) j -= 1;
  if (j < 0) return true;
  const prev = out[j];
  if ('=(,:;[{!?&|^~+-*%<>\n'.includes(prev)) return true;
  if (/[A-Za-z0-9_$]/.test(prev)) {
    let k = j;
    while (k >= 0 && /[A-Za-z0-9_$]/.test(out[k])) k -= 1;
    const word = out.slice(k + 1, j + 1);
    return REGEX_PREV_KEYWORDS.has(word);
  }
  return false;
}

/**
 * Strip `//` and `/* ... *\/` comments while preserving string literals (`"..."`, `'...'`, `` `...` ``)
 * and JS/TS regex literals (`/pattern/flags`) so quotes or `//` inside strings/regexes never blind wall checks.
 */
function stripCommentsPreservingStrings(text, isJsLike = true) {
  let out = '';
  let i = 0;
  const n = text.length;
  let quote = '';
  while (i < n) {
    const ch = text[i];
    const next = i + 1 < n ? text[i + 1] : '';
    if (quote) {
      out += ch;
      if (ch === '\\' && i + 1 < n) {
        out += next;
        i += 2;
        continue;
      }
      if (ch === quote) quote = '';
      i += 1;
      continue;
    }
    if (ch === '/' && next === '/') {
      while (i < n && text[i] !== '\n') i += 1;
      continue;
    }
    if (ch === '/' && next === '*') {
      i += 2;
      while (i < n && !(text[i] === '*' && i + 1 < n && text[i + 1] === '/')) {
        if (text[i] === '\n') out += '\n';
        i += 1;
      }
      if (i < n) i += 2;
      continue;
    }
    if (isJsLike && ch === '/' && next !== '/' && next !== '*' && canStartRegexLiteral(out)) {
      let j = i + 1;
      let inClass = false;
      let closed = false;
      while (j < n && text[j] !== '\n') {
        if (text[j] === '\\' && j + 1 < n) {
          j += 2;
          continue;
        }
        if (text[j] === '[') inClass = true;
        else if (text[j] === ']') inClass = false;
        else if (text[j] === '/' && !inClass) {
          closed = true;
          j += 1;
          while (j < n && /[a-z]/i.test(text[j])) j += 1;
          break;
        }
        j += 1;
      }
      if (closed) {
        out += text.slice(i, j);
        i = j;
        continue;
      }
    }
    if (ch === '"' || ch === "'" || ch === '`') {
      quote = ch;
    }
    out += ch;
    i += 1;
  }
  return out;
}

const TARGET_ROOTS = [
  'libs/stage-protocol',
  'libs/a2ui',
  'libs/bundler-core',
  'libs/vite',
  'libs/live-bar',
  'libs/particle-shapes',
  'libs/particle-host',
  'libs/render-host',
  'libs/player',
  'libs/code-runtime',
  'libs/html-host',
  'libs/pc-dom',
  'libs/ui',
  'libs/studio',
  'designers/dotwork-web/app',
  'designers/dotwork-desktop',
];

for (const folder of TARGET_ROOTS) {
  if (!existsSync(join(root, folder))) throw new Error(`Missing architectural root: ${folder}`);
}

function walkFiles(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).flatMap((name) => {
    if (['node_modules', 'dist', '.git', '.build', 'build', 'target'].includes(name) || name.endsWith('.xcodeproj') || name.endsWith('.xcframework')) return [];
    const full = join(dir, name);
    if (statSync(full).isDirectory()) return walkFiles(full);
    return /\.(ts|tsx|js|mjs|cjs|css|rs|swift|kt|toml|json|yml|yaml|h|c|cpp|m|mm|metal|wgsl|html|machine)$/.test(name) ? [full] : [];
  });
}

const files = ['libs', 'designers'].flatMap((r) => walkFiles(join(root, r)));
// Resolve workspace package names as well as relative paths. Otherwise an alias could
// silently bypass both monorepo walls (including outside src/, e.g. a build script).
const packages = new Map();
for (const path of files) {
  const text = readFileSync(path, 'utf8');
  const folder = relative(root, dirname(path));
  if (basename(path) === 'package.json') {
    const manifest = JSON.parse(text);
    if (manifest.name) packages.set(manifest.name, folder);
  } else if (basename(path) === 'Cargo.toml') {
    const name = text.match(/\[package\][\s\S]*?\bname\s*=\s*"([^"]+)"/)?.[1];
    if (name) { packages.set(name, folder); packages.set(name.replaceAll('-', '_'), folder); }
  } else if (basename(path) === 'Package.swift') {
    for (const m of text.matchAll(/\bname:\s*"([^"]+)"/g)) packages.set(m[1], folder);
  }
}

function importTarget(path, spec) {
  if (spec.startsWith('.') || isAbsolute(spec)) return relative(root, resolve(dirname(path), spec));
  for (const [name, folder] of packages) {
    if (spec === name || spec.startsWith(name + '/') || spec.startsWith(name + '::')) return folder + spec.slice(name.length);
  }
  return spec;
}

function parseFile(path) {
  const rel = relative(root, path);
  const text = readFileSync(path, 'utf8');
  const isJsLike = /\.(ts|tsx|js|mjs|cjs)$/.test(path);
  const code = stripCommentsPreservingStrings(text, isJsLike);
  const imports = [];
  const re = /^\s*(import|export)\s+(type\s+)?[^'"]*?from\s+['"]([^'"]+)['"]|^\s*import\s+['"]([^'"]+)['"]|import\(\s*['"]([^'"]+)['"]\s*\)/gm;
  for (const m of code.matchAll(re)) {
    const spec = m[3] ?? m[4] ?? m[5];
    const typeOnly = Boolean(m[2]);
    const target = importTarget(path, spec);
    imports.push({ spec, target, typeOnly });
  }
  // CJS, resource imports, Rust modules and Swift imports/package dependencies.
  const extra = /\b(?:require(?:\.resolve)?|import|include_str!|include_bytes!)\s*\(\s*['"]([^'"]+)['"]|\b(?:path|from)\s*[:=]\s*['"]([^'"]+)['"]|^\s*(?:@testable\s+)?import\s+([\w]+)\s*$|^\s*(?:pub\s+)?(?:use|extern\s+crate)\s+([\w]+)(?:::|;)/gm;
  for (const m of code.matchAll(extra)) {
    const spec = m[1] ?? m[2] ?? m[3] ?? m[4];
    imports.push({ spec, target: importTarget(path, spec), typeOnly: false });
  }
  for (const m of code.matchAll(/(?:#include|@import)\s*(?:url\()?\s*['"]([^'"]+)['"]/g)) {
    imports.push({ spec: m[1], target: importTarget(path, m[1]), typeOnly: false });
  }
  if (basename(path) === 'package.json') {
    const manifest = JSON.parse(text);
    for (const deps of ['dependencies', 'devDependencies', 'peerDependencies', 'optionalDependencies']) {
      for (const [name, version] of Object.entries(manifest[deps] ?? {})) {
        const spec = /^(file|link):/.test(version) ? version.replace(/^(file|link):/, '') : name;
        imports.push({ spec, target: importTarget(path, spec), typeOnly: false });
      }
    }
  }
  const pkgRoot = TARGET_ROOTS.find((r) => rel.startsWith(r + '/')) ?? null;
  return { rel, text, code, imports, pkgRoot };
}

const all = files.map(parseFile);
const broken = [];
const fail = (wall, file, why) => broken.push(`wall ${wall}  ${file.rel}: ${why}`);

const isSrc = (f) => f.pkgRoot && f.rel.startsWith(f.pkgRoot + '/src/');

const EXTERNAL_HOST_RE = /\b(layerthing|LTDials|lt_vertex)\b|\.layerthing/i;

function walkDocs(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).flatMap((name) => {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) return walkDocs(full);
    return /\.md$/.test(name) ? [full] : [];
  });
}

for (const docPath of walkDocs(join(root, 'docs'))) {
  const rel = relative(root, docPath);
  const hit = readFileSync(docPath, 'utf8').match(EXTERNAL_HOST_RE);
  if (hit) fail(16, { rel }, `contains disallowed external host reference "${hit[0]}"`);
}

for (const f of all) {
  // Wall 16: zero external host product leakage inside libs/, designers/dotwork-web/, or designers/dotwork-desktop/.
  if (
    f.rel.startsWith('libs/') ||
    f.rel.startsWith('designers/dotwork-web/') ||
    f.rel.startsWith('designers/dotwork-desktop/')
  ) {
    const hit = f.text.match(EXTERNAL_HOST_RE);
    if (hit) fail(16, f, `contains disallowed external host reference "${hit[0]}"`);
  }
  // Wall 20: target-agnostic Studio & UI shell — never branch on concrete target IDs
  // ('html', 'dotwork/brushwork', 'dotwork/skin'), hardcoded engine document root tags
  // ('Book', 'Skin'), or engine-specific control ID prefixes ('pc.html.', 'particle.', 'render.');
  // query registered EngineCapabilities / EnginePcStyleSchema instead.
  if (
    (f.rel.startsWith('libs/studio/src/') || f.rel.startsWith('libs/ui/src/')) &&
    /\.(ts|tsx)$/.test(f.rel)
  ) {
    const targetBranch = f.code.match(
      /\b(?:engine|targetId|target|surface)\s*[!=]==?\s*['"](?:html|dotwork\/brushwork|dotwork\/skin)['"]|\btargetId\.startsWith\(\s*['"]custom\/['"]\s*\)/,
    );
    if (targetBranch) {
      fail(
        20,
        f,
        `branches directly on target id (${targetBranch[0]}); read EngineCapabilities instead`,
      );
    }
    const rootTagCheck = f.code.match(
      /\b(?:tagType|rootTag)\s*[!=]==?\s*['"](?:Book|Skin|Entity)['"]/,
    );
    if (rootTagCheck) {
      fail(
        20,
        f,
        `hardcodes engine document root tag (${rootTagCheck[0]}); read TargetSchema-stamped isDocumentRoot instead`,
      );
    }
    const enginePrefixCheck = f.code.match(
      /\.startsWith\(\s*['"](?:pc\.html\.|particle\.|render\.)['"]\s*\)/,
    );
    if (enginePrefixCheck) {
      fail(
        20,
        f,
        `hardcodes engine control prefix (${enginePrefixCheck[0]}); route by ownership or registered EnginePcStyleSchema instead`,
      );
    }
    if (f.rel.startsWith('libs/studio/src/containers/')) {
      const manipLeak = f.code.match(
        /['"](?:entity\.x|entity\.y|entity\.size)['"]|\bresolveHtmlFrameTargetId\b/,
      );
      if (manipLeak) {
        fail(
          20,
          f,
          `hardcodes engine manipulation detail (${manipLeak[0]}); delegate via RenderEnginePlugin.selectionManipulator instead`,
        );
      }
      if (f.rel === 'libs/studio/src/containers/RightPanel.tsx') {
        const boltedOnSection = f.code.match(
          /\bMOTION_FEEL_PRESETS\b|['"](?:design-motion-presets|dials-export-footer|design-calm)['"]/,
        );
        if (boltedOnSection) {
          fail(
            20,
            f,
            `RightPanel.tsx renders bolted-on non-engine section (${boltedOnSection[0]}); inspector sections must be emitted by the engine`,
          );
        }
      }
      if (f.rel === 'libs/studio/src/containers/Stage.tsx') {
        const stageFrameLeak = f.code.match(/['"]setFrameBounds['"]|\/\^frame:/);
        if (stageFrameLeak) {
          fail(
            20,
            f,
            `Stage.tsx hardcodes frame manipulation (${stageFrameLeak[0]}); delegate via RenderEnginePlugin.selectionManipulator instead`,
          );
        }
      }
    }
  }
  // Wall 20b: Creative Exploration core (`protocol.rs`, `artifacts.rs`, `service.rs`) and shared
  // client/core exploration modules (Rust core, Web Studio slice, Apple Swift client) must stay
  // 100% engine-agnostic and Studio/SessionStore-free (zero bidirectional leakage).
  if (
    /^libs\/rust\/dotwork-server\/src\/exploration\/(protocol|artifacts|service)\.rs$/.test(f.rel) ||
    f.rel === 'libs/rust/dotwork-designer-core/src/exploration.rs' ||
    f.rel === 'libs/studio/src/domains/exploration/index.ts' ||
    f.rel === 'libs/swift/Sources/DotworkDesigner/DotworkExplorationClient.swift'
  ) {
    const coreLeak = f.code.match(
      /\bSessionStore\b|crate::sessions\b|["'](?:dotwork\/brushwork|dotwork\/skin|custom\/lottie|custom\/doodle-3d)["']/,
    );
    if (coreLeak) {
      fail(
        20,
        f,
        `exploration core/client leaks workspace or concrete engine identity (${coreLeak[0]}); keep exploration protocol, service, core, Studio slice, and Swift client 100% engine-agnostic`,
      );
    }
  }
  // Wall 20c: HostCapabilities (`exploration/protocol.rs`) and VisionProvider (`vision.rs`) must
  // remain 100% engine-agnostic (never leak Brushwork-specific `peel_hero` or `HeroRole`).
  if (
    f.rel === 'libs/rust/dotwork-server/src/exploration/protocol.rs' ||
    f.rel === 'libs/rust/dotwork-server/src/vision.rs'
  ) {
    const heroLeak = f.code.match(/\b(?:peel_hero|HeroRole|HeroScenePlan)\b/);
    if (heroLeak) {
      fail(
        20,
        f,
        `host/vision trait leaks Brushwork-specific symbol (${heroLeak[0]}); keep multiplane peeling inside exploration/engines/brushwork_hero.rs`,
      );
    }
  }
  // Wall 20d: Shadow `editGroup` metadata is retired — Brushwork grouping lives strictly in native
  // Paperclip nested `Backplate` and nested entity hold AST hierarchy.
  if (
    (f.rel.startsWith('libs/rust/dotwork-server/src/') ||
      f.rel.startsWith('libs/studio/src/') ||
      f.rel.startsWith('libs/particle-host/src/')) &&
    !f.rel.includes('/test/')
  ) {
    const editGroupLeak = f.code.match(/\b(?:carry_edit_groups|hold_group_edits|backplateGroupSiblings|previewHoldGroup|tag_attached_light_edit_groups)\b/);
    if (editGroupLeak) {
      fail(
        20,
        f,
        `re-introduced retired shadow editGroup helper (${editGroupLeak[0]}); use native Paperclip AST nesting`,
      );
    }
  }
  // Wall 20e: Studio uses universal Bring-Your-Own-View (`onSurfaceMount` / `onBoardSurfaceElement`
  // + `attachSurfaceElement` + `engineRegistry.createHost`) — never re-introduce Studio-owned
  // `<canvas>` elements, `attachCanvasElement`, `onCanvasMount`, or hardcoded root host factories.
  if (
    (f.pkgRoot === 'libs/studio' && isSrc(f)) ||
    f.rel === 'libs/ui/src/views/stage/CanvasBoardLayer.tsx'
  ) {
    const byovLeak = f.code.match(
      /\b(?:onCanvasMount|attachCanvasElement|createMainStageHost|createSkinStageHost)\b|<canvas\b/,
    );
    if (byovLeak) {
      fail(
        20,
        f,
        `Studio stage bypasses Bring-Your-Own-View (${byovLeak[0]}); mount all single- and multi-board engines via container surfaces + attachSurfaceElement`,
      );
    }
  }
  if (
    f.rel === 'libs/studio/src/session/pcActions.ts' ||
    f.rel === 'libs/studio/src/session/wsSessionSync.ts'
  ) {
    const pluginHardcode = f.code.match(/\bbrushworkEnginePlugin\b|\.engine\s*===\s*['"]particle['"]/);
    if (pluginHardcode) {
      fail(
        20,
        f,
        `Studio session sync hardcodes Brushwork (${pluginHardcode[0]}); resolve plugins dynamically via engineRegistry + describeCompiledPayload`,
      );
    }
  }
  // Wall 13: shared libraries cannot depend on any designer, even in build code.
  // Wall 14: a designer can use shared libs and its own UI, never another designer.
  // Wall 15: libs/rust/dotwork-core stays pure & zero-I/O (no studio/wgpu/fs/net/process).
  const designer = f.rel.match(/^designers\/([^/]+)\//)?.[1];
  for (const imp of f.imports) {
    const targetDesigner = imp.target.match(/^designers\/([^/]+)(?:\/|$)/)?.[1];
    if (!targetDesigner) continue;
    if (f.rel.startsWith('libs/')) fail(13, f, `shared library imports designer ${imp.spec}`);
    else if (designer && designer !== targetDesigner) fail(14, f, `designer '${designer}' imports '${targetDesigner}' (${imp.spec})`);
  }
  // Wall 5 (front-door encapsulation): no external file may deep-import into another package's internal src/ or wasm/ directory.
  if (/\.(ts|tsx|js|mjs|cjs)$/.test(f.rel) && !f.rel.includes('/test/')) {
    for (const imp of f.imports) {
      const deepMatch = imp.target.match(/^(libs\/[^/]+)\/(src|wasm)\//);
      if (deepMatch && !f.rel.startsWith(deepMatch[1] + '/')) {
        fail(5, f, `deep import into ${deepMatch[1]}/${deepMatch[2]}/ (${imp.spec}); import from its public package entry point`);
      }
    }
  }
  // Wall 5b (A2UI host-agnostic & React-optional boundary): libs/a2ui/src/ must never import
  // @dotwork/* or sibling workspace libs; protocol.ts & store.ts stay React-free; react-dom/server stays isolated in server.ts.
  if (f.pkgRoot === 'libs/a2ui' && isSrc(f)) {
    for (const imp of f.imports) {
      if (
        imp.spec.startsWith('@dotwork/') ||
        imp.spec === '@fourthplaces/machine' ||
        (imp.target.startsWith('libs/') && !imp.target.startsWith('libs/a2ui/'))
      ) {
        fail(5, f, `libs/a2ui must stay host-agnostic (disallowed import ${imp.spec})`);
      }
      if (
        (f.rel === 'libs/a2ui/src/protocol.ts' || f.rel === 'libs/a2ui/src/store.ts') &&
        (imp.spec === 'react' || imp.spec.startsWith('react/') || imp.spec === 'react-dom' || imp.spec.startsWith('react-dom/'))
      ) {
        fail(5, f, `${f.rel} must stay React-free (disallowed import ${imp.spec})`);
      }
      if (f.rel !== 'libs/a2ui/src/server.ts' && imp.spec === 'react-dom/server') {
        fail(5, f, `react-dom/server must stay isolated in libs/a2ui/src/server.ts (found in ${f.rel})`);
      }
    }
  }
  // Wall 15: libs/rust/dotwork-runtime/src/ stays pure & zero-I/O (no std::fs/net/process, naga, zip, image, wgpu, studio),
  // and libs/rust/dotwork-wasm must never depend on dotwork-player-ffi (uses dotwork-runtime directly).
  if (f.rel.startsWith('libs/rust/dotwork-runtime/')) {
    if (f.rel.endsWith('Cargo.toml')) {
      for (const bad of ['dotwork-brushwork', 'dotwork-studio', 'dotwork-compiler', 'dotwork-headless-render', 'naga', 'zip', 'image', 'wgpu', 'winit', 'tokio', 'reqwest']) {
        if (new RegExp(`^\\s*(?:${bad}(?:\\.workspace)?\\s*=|\\[(?:dev-|build-)?dependencies\\.${bad}\\])`, 'm').test(f.text)) {
          fail(15, f, `dotwork-runtime Cargo.toml depends on ${bad} (must stay pure zero-I/O & Brushwork-free)`);
        }
      }
    } else if (f.rel.startsWith('libs/rust/dotwork-runtime/src/') && f.rel.endsWith('.rs')) {
      if (f.rel.includes('/brushwork') || f.rel.endsWith('/dwpt.rs') || f.rel.endsWith('/schema/book.rs')) {
        fail(15, f, 'Brushwork/DWPT/Book modules belong in peer crate dotwork-brushwork, never inside dotwork-runtime');
      }
      for (const [label, re] of [
        ['std::fs', /\bstd::(?:fs\b|\{[^}]*\bfs\b)/],
        ['std::net', /\bstd::(?:net\b|\{[^}]*\bnet\b)/],
        ['std::process', /\bstd::(?:process\b|\{[^}]*\bprocess\b)/],
        ['dotwork_brushwork', /\bdotwork_brushwork\b/],
        ['pub mod brushwork/dwpt/book', /\bpub\s+mod\s+(?:brushwork|dwpt|book)\b/],
        ['BookDocument', /\bBookDocument\b/],
        ['from_book', /\bfn\s+from_book\b/],
        ['from_brushwork', /\bfn\s+from_brushwork\b/],
        ['dotwork_studio', /\bdotwork_studio\b/],
        ['dotwork_compiler', /\bdotwork_compiler\b/],
        ['dotwork_headless_render', /\bdotwork_headless_render\b/],
        ['naga', /\bnaga(?:::|\b\s*;)/],
        ['wgpu', /\bwgpu(?:::|\b\s*;)/],
      ]) {
        if (re.test(f.code)) fail(15, f, `dotwork-runtime/src uses ${label} (must stay pure zero-I/O & Brushwork-free)`);
      }
    }
  }
  // Wall 15e (Pure Peer Brushwork Crate): libs/rust/dotwork-brushwork stays pure zero-I/O / zero-GPU.
  if (f.rel.startsWith('libs/rust/dotwork-brushwork/')) {
    if (f.rel.endsWith('Cargo.toml')) {
      for (const bad of ['dotwork-server', 'dotwork-compiler', 'dotwork-headless-render', 'dotwork-player-ffi', 'paperclip', 'naga', 'zip', 'image', 'wgpu', 'winit', 'tokio', 'reqwest']) {
        if (new RegExp(`^\\s*(?:${bad}(?:\\.workspace)?\\s*=|\\[(?:dev-|build-)?dependencies\\.${bad}\\])`, 'm').test(f.text)) {
          fail(15, f, `dotwork-brushwork Cargo.toml depends on ${bad} (must stay pure zero-I/O)`);
        }
      }
    } else if (f.rel.startsWith('libs/rust/dotwork-brushwork/src/') && f.rel.endsWith('.rs')) {
      for (const [label, re] of [
        ['std::fs', /\bstd::(?:fs\b|\{[^}]*\bfs\b)/],
        ['std::net', /\bstd::(?:net\b|\{[^}]*\bnet\b)/],
        ['std::process', /\bstd::(?:process\b|\{[^}]*\bprocess\b)/],
        ['naga', /\bnaga(?:::|\b\s*;)/],
        ['wgpu', /\bwgpu(?:::|\b\s*;)/],
      ]) {
        if (re.test(f.code)) fail(15, f, `dotwork-brushwork/src uses ${label} (must stay pure zero-I/O)`);
      }
    }
  }
  if (f.rel === 'libs/rust/dotwork-wasm/Cargo.toml') {
    if (/^\s*dotwork-player-ffi\b/m.test(f.text)) {
      fail(15, f, 'dotwork-wasm depends on dotwork-player-ffi (must depend on dotwork-runtime directly)');
    }
    if (/^\s*dotwork-brushwork\b/m.test(f.text)) {
      fail(15, f, 'dotwork-wasm depends on dotwork-brushwork (Brushwork WASM stays isolated in dotwork-brushwork-wasm)');
    }
    if (/^\s*dotwork-designer-core\b/m.test(f.text)) {
      fail(15, f, 'dotwork-wasm depends on dotwork-designer-core (designer WASM must stay separate in dotwork-designer-wasm)');
    }
  }
  // Wall 15c (Portable Designer Core): libs/rust/dotwork-designer-core stays pure & zero-I/O,
  // and dotwork-designer-wasm stays strictly isolated from server/GPU/player-ffi crates.
  if (f.rel.startsWith('libs/rust/dotwork-designer-core/')) {
    if (f.rel.endsWith('Cargo.toml')) {
      for (const bad of ['dotwork-server', 'dotwork-compiler', 'dotwork-headless-render', 'dotwork-player-ffi', 'paperclip-html', 'naga', 'wgpu', 'winit', 'tokio', 'reqwest']) {
        if (new RegExp(`^\\s*(?:${bad}(?:\\.workspace)?\\s*=|\\[(?:dev-|build-)?dependencies\\.${bad}\\])`, 'm').test(f.text)) {
          fail(15, f, `dotwork-designer-core Cargo.toml depends on ${bad} (must stay pure zero-I/O)`);
        }
      }
    } else if (f.rel.startsWith('libs/rust/dotwork-designer-core/src/') && f.rel.endsWith('.rs')) {
      for (const [label, re] of [
        ['std::fs', /\bstd::(?:fs\b|\{[^}]*\bfs\b)/],
        ['std::net', /\bstd::(?:net\b|\{[^}]*\bnet\b)/],
        ['std::process', /\bstd::(?:process\b|\{[^}]*\bprocess\b)/],
        ['tokio', /\btokio(?:::|\b\s*;)/],
        ['wgpu', /\bwgpu(?:::|\b\s*;)/],
      ]) {
        if (re.test(f.code)) fail(15, f, `dotwork-designer-core/src uses ${label} (must stay pure zero-I/O)`);
      }
    }
  }
  if (f.rel === 'libs/rust/dotwork-designer-wasm/Cargo.toml' || f.rel === 'libs/rust/dotwork-designer-ffi/Cargo.toml') {
    for (const bad of ['dotwork-player-ffi', 'dotwork-server', 'dotwork-compiler', 'wgpu', 'tokio']) {
      if (new RegExp(`^\\s*${bad}\\b`, 'm').test(f.text)) {
        fail(15, f, `${f.rel} depends on ${bad} (must wrap dotwork-designer-core only)`);
      }
    }
  }
  // Wall 15f (Pure Workspace Core): libs/rust/dotwork-workspace-core stays 100% pure & zero-I/O
  // (zero std::fs/net/process/SystemTime, zero tokio/axum/reqwest/rusqlite/durable/dotwork-server).
  if (f.rel.startsWith('libs/rust/dotwork-workspace-core/')) {
    if (f.rel.endsWith('Cargo.toml')) {
      const deps = parseCargoDependencyPackages(f.text);
      for (const bad of [
        'dotwork-server',
        'dotwork-workspace-store',
        'dotwork-headless-render',
        'dotwork-player-ffi',
        'tokio',
        'axum',
        'reqwest',
        'rusqlite',
        'durable',
        'wgpu',
        'naga',
      ]) {
        if (deps.has(bad)) {
          fail(15, f, `dotwork-workspace-core Cargo.toml depends on ${bad} (must stay pure zero-I/O)`);
        }
      }
    } else if (f.rel.startsWith('libs/rust/dotwork-workspace-core/src/') && f.rel.endsWith('.rs')) {
      for (const [label, re] of [
        ['std::fs', /(?:::)?\bstd::(?:fs\b|\{[^}]*\bfs\b)/],
        ['std::net', /(?:::)?\bstd::(?:net\b|\{[^}]*\bnet\b)/],
        ['std::process', /(?:::)?\bstd::(?:process\b|\{[^}]*\bprocess\b)/],
        ['aliased std', /\buse\s+(?:::)?std\s+as\b|\bextern\s+crate\s+std\s+as\b/],
        ['std::time::SystemTime', /\bSystemTime\b/],
        ['tokio', /\btokio(?:::|\b\s*;|\s+as\b)/],
        ['rusqlite', /\brusqlite(?:::|\b\s*;|\s+as\b)/],
      ]) {
        if (re.test(f.code)) fail(15, f, `dotwork-workspace-core/src uses ${label} (must stay pure zero-I/O)`);
      }
    }
  }
  // Wall 15g (Workspace Store Isolation): libs/rust/dotwork-workspace-store owns OS-boundary
  // symlink-free host path containment — zero HTTP/axum/server/GPU deps.
  if (f.rel.startsWith('libs/rust/dotwork-workspace-store/')) {
    if (f.rel.endsWith('Cargo.toml')) {
      const deps = parseCargoDependencyPackages(f.text);
      for (const bad of [
        'dotwork-server',
        'dotwork-headless-render',
        'dotwork-player-ffi',
        'axum',
        'reqwest',
        'wgpu',
        'naga',
        'paperclip-lsp',
        'paperclip-html',
        'paperclip-native',
      ]) {
        if (deps.has(bad)) {
          fail(15, f, `dotwork-workspace-store Cargo.toml depends on ${bad} (must stay HTTP/server/GPU-free)`);
        }
      }
    }
  }
  // Wall 15d: Swift `DotworkDesigner` & `DotworkNativeDesigner` stay 100% pure SwiftUI + Metal (zero WebKit;
  // WebKit lives in isolated DotworkDesignerWebSurface), and `DotworkDesignerView.swift` stays pure `UI = f(state)`.
  if (
    (f.rel.startsWith('libs/swift/Sources/DotworkDesigner/') ||
      f.rel.startsWith('libs/swift/Sources/DotworkNativeDesigner/')) &&
    f.rel.endsWith('.swift')
  ) {
    if (/\bimport\b[^\n]*\bWebKit\b/.test(f.code)) {
      fail(15, f, 'DotworkDesigner imports WebKit (must stay pure SwiftUI + Metal; WebKit lives in isolated DotworkDesignerWebSurface)');
    }
    if (
      f.rel === 'libs/swift/Sources/DotworkDesigner/DotworkDesignerView.swift' ||
      f.rel === 'libs/swift/Sources/DotworkDesigner/NativeStudioReducer.swift'
    ) {
      for (const bad of ['Metal', 'MetalKit', 'CDotworkDesignerFFI', 'CDotworkPlayerFFI']) {
        if (new RegExp(`\\bimport\\b[^\\n]*\\b${bad}\\b`).test(f.code)) {
          fail(15, f, `${f.rel} imports ${bad} (pure UI/reducer layer must not touch Metal or raw FFI directly)`);
        }
      }
      if (f.rel === 'libs/swift/Sources/DotworkDesigner/NativeStudioReducer.swift' && /\bBrushworkAuthoringAdapter\b/.test(f.code)) {
        fail(15, f, 'NativeStudioReducer references BrushworkAuthoringAdapter (surface adapter belongs strictly in SideEffectEngine)');
      }
    }
  }
  // Wall 15b (Wave 5): Swift `DotworkPlayer` stays 100% pure Metal + lazy JavaScriptCore (zero WebKit).
  if (f.rel.startsWith('libs/swift/Sources/DotworkPlayer/') && f.rel.endsWith('.swift')) {
    if (/\bimport\b[^\n]*\bWebKit\b/.test(f.code)) {
      fail(15, f, 'DotworkPlayer imports WebKit (must stay pure Metal + JSC; WebKit lives in optional DotworkBrushworkWeb)');
    }
  }
  // Wall 5 + Wall 19 + Wall 21c (Wave 5 + Wave 3 + Wave 4): designers/dotwork-desktop stays thin (zero CSS outside libs/ui;
  // zero localStorage/sessionStorage in desktop view components); retired /conversations/ HTTP route is forbidden across designers/* and libs/studio/*.
  if (f.pkgRoot === 'designers/dotwork-desktop' && isSrc(f)) {
    if (f.rel.endsWith('.css')) {
      fail(5, f, 'designers/dotwork-desktop has CSS of its own; all styling belongs in libs/ui');
    }
    if (f.rel.startsWith('designers/dotwork-desktop/src/components/') && /\b(?:local|session)Storage\b/.test(f.code)) {
      fail(21, f, 'desktop view component touches web storage (keep persistence in machine/ or embedParams.ts)');
    }
  }
  if ((f.pkgRoot === 'designers/dotwork-desktop' || f.pkgRoot === 'designers/dotwork-web/app' || f.pkgRoot === 'libs/studio') && isSrc(f)) {
    if (/\/conversations\//.test(f.code)) {
      fail(19, f, `${f.pkgRoot} calls retired /conversations/ route (use /room/threads/main/messages)`);
    }
  }
  // Wall 18: libs/rust/paperclip stays 100% target-agnostic (collapsed paperclip+engine+live;
  // zero Dotwork dependencies AND zero HTML/CSS output types like CssRule/HtmlNode/HtmlPatch/DotworkCanvas).
  if (f.rel.startsWith('libs/rust/paperclip/')) {
    if (f.rel.endsWith('Cargo.toml')) {
      for (const bad of ['dotwork-', 'paperclip-html', 'paperclip-mount', 'wgpu', 'winit', 'tokio']) {
        const directRe = new RegExp(`^\\s*${bad}[a-z0-9_-]*(?:\\.workspace)?\\s*=`, 'm');
        const renamedRe = new RegExp(`package\\s*=\\s*["']${bad}[a-z0-9_-]*["']`, 'm');
        const tableRe = new RegExp(`^\\s*\\[(?:dev-|build-)?dependencies\\.${bad}[a-z0-9_-]*\\]`, 'm');
        if (directRe.test(f.text) || renamedRe.test(f.text) || tableRe.test(f.text)) {
          fail(18, f, `pure Paperclip crate depends on ${bad} (CSS/Dotwork must stay external target plugins)`);
        }
      }
    } else if (f.rel.endsWith('.rs')) {
      for (const [label, re] of [
        ['dotwork_*', /\bdotwork_[a-z_]+\b/],
        ['DotworkCanvas', /\bDotworkCanvas\b/],
        ['HtmlNode', /\bHtmlNode\b/],
        ['CssRule', /\bCssRule\b/],
        ['HtmlPatch', /\bHtmlPatch\b/],
      ]) {
        if (re.test(f.code)) fail(18, f, `pure Paperclip crate references ${label} (HTML/CSS & Dotwork are external outputs)`);
      }
      // Wall 18d: COMMON_INSTANCE_ARGS must stay strictly target-agnostic (never leak Brushwork or React/HTML args).
      if (f.rel === 'libs/rust/paperclip/src/schema.rs') {
        const commonBlock = f.code.match(/COMMON_INSTANCE_ARGS[\s\S]*?=\s*&\[([\s\S]*?)\];/)?.[1] ?? '';
        const leaked = commonBlock.match(/"(at|size|on|as|change|enter|exit|className|style)"/);
        if (leaked) {
          fail(18, f, `COMMON_INSTANCE_ARGS leaks target-specific arg ${leaked[0]} (move to TargetSchema::instance_args)`);
        }
      }
    }
  }
  // Wall 18c: libs/rust/paperclip-lsp is a pure Dotwork-agnostic library (TargetSchemaRegistry is
  // injected by host binaries like `dotwork-cli`'s `pc-lsp`). Zero gRPC/tonic/prost in workspace.
  if (f.rel.startsWith('libs/rust/paperclip-lsp/')) {
    if (f.rel.endsWith('Cargo.toml')) {
      if (/^\s*dotwork-[a-z-]*(?:\.workspace)?\s*=/m.test(f.text)) {
        fail(18, f, 'paperclip-lsp depends on a dotwork-* crate (must stay pure; inject TargetSchemaRegistry from host)');
      }
    } else if (f.rel.endsWith('.rs') && f.rel.includes('/src/')) {
      if (/\bdotwork_[a-z_]+\b/.test(f.code)) {
        fail(18, f, 'paperclip-lsp src references dotwork_* (must stay Dotwork-agnostic)');
      }
    }
  }
  // Wall 18e (Wave 3): dotwork-paperclip stays a pure target adapter (no subprocess spawning or TCP listeners;
  // host environment & ManagedWebStage lifecycle live in dotwork-env).
  if (f.rel.startsWith('libs/rust/dotwork-paperclip/src/') && f.rel.endsWith('.rs')) {
    if (/\b(?:std::process::Command|Command::new|TcpListener|TcpStream)\b/.test(f.code)) {
      fail(18, f, 'dotwork-paperclip spawns subprocesses or sockets (host environment orchestration belongs in dotwork-env)');
    }
  }
  // Wall 18f (Wave 4): paperclip-mount stays a pure, zero-I/O, Dotwork-agnostic sibling crate.
  if (f.rel.startsWith('libs/rust/paperclip-mount/')) {
    if (f.rel.endsWith('Cargo.toml')) {
      for (const bad of ['dotwork-', 'wgpu', 'winit', 'tokio', 'reqwest']) {
        const directRe = new RegExp(`^\\s*${bad}[a-z0-9_-]*(?:\\.workspace)?\\s*=`, 'm');
        const renamedRe = new RegExp(`package\\s*=\\s*["']${bad}[a-z0-9_-]*["']`, 'm');
        const tableRe = new RegExp(`^\\s*\\[(?:dev-|build-)?dependencies\\.${bad}[a-z0-9_-]*\\]`, 'm');
        if (directRe.test(f.text) || renamedRe.test(f.text) || tableRe.test(f.text)) {
          fail(18, f, `paperclip-mount depends on ${bad} (must stay pure and Dotwork-agnostic)`);
        }
      }
    } else if (f.rel.includes('/src/') && f.rel.endsWith('.rs')) {
      if (
        /\b(?:std::process\b|Command::new|TcpListener|TcpStream|std::fs\b|std::net\b)\b/.test(f.code) ||
        /\buse\s+std::[\s\S]*?;/.test(f.code) && /\buse\s+std::[^;]*\b(?:fs|process|net)\b/.test(f.code) ||
        /\buse\s+std\s+as\b/.test(f.code)
      ) {
        fail(18, f, 'paperclip-mount src performs filesystem/subprocess/socket I/O (must stay pure zero-I/O)');
      }
      if (/\bdotwork_[a-z_]+\b/.test(f.code)) {
        fail(18, f, 'paperclip-mount src references dotwork_* (must stay Dotwork-agnostic)');
      }
    }
  }
  if (f.rel.startsWith('libs/rust/') && f.rel.endsWith('Cargo.toml')) {
    if (/^\s*(?:tonic|tonic-build|prost)\s*=/m.test(f.text)) {
      fail(18, f, 'gRPC/tonic/prost is retired — use the single-port /ws bridge on dotwork-server');
    }
  }
  if (f.rel.startsWith('libs/rust/dotwork-server/src/') && f.rel.endsWith('.rs')) {
    if (/["'][^"']*designers\/[^"']*["']/.test(f.code)) {
      fail(13, f, 'dotwork-server hardcodes a designers/ path (host shells must pass UI dirs explicitly)');
    }
    if (/\bStudioHost\b/.test(f.code)) {
      fail(19, f, 'dotwork-server references retired StudioHost (use SessionStore directly)');
    }
  }
  // Wall 22: Surface isolation & zero bolted-on iframe/bridge hacks in Studio, UI, or designers.
  if (
    (f.rel.startsWith('libs/studio/src/') ||
      f.rel.startsWith('libs/ui/src/') ||
      (f.rel.startsWith('designers/') && !f.rel.includes('/src-tauri/') && !f.rel.includes('/dist-embed/'))) &&
    /\.(ts|tsx|js|mjs|cjs)$/.test(f.rel)
  ) {
    if (/<iframe\b|createElement\(\s*['"]iframe['"]\s*\)/.test(f.code)) {
      fail(22, f, 'bolts on an <iframe> directly in Studio/UI/designer (use createWebSurfaceHost behind StageHost in @dotwork/code-runtime)');
    }
    if (/contentWindow\??\.postMessage\(|['"]dotwork\.canvas-bridge\//.test(f.code)) {
      fail(22, f, 'speaks CanvasBridge postMessage directly outside @dotwork/stage-protocol + @dotwork/code-runtime');
    }
  }
  if (f.rel === 'libs/code-runtime/src/webSurfaceHost.ts') {
    if (/allow-modals/.test(f.code)) {
      fail(22, f, 'webSurfaceHost must never grant allow-modals to isolated surfaces');
    }
  }
  // Wall 23: Single source of truth for Surface::Web runtime — zero inline JS engine/bridge shims in Rust
  // and zero wildcard postMessage(..., '*') across code-runtime and dotwork-server.
  if (f.rel.startsWith('libs/rust/') && f.rel.endsWith('.rs')) {
    const prodRust = f.code.split(/^\s*#\[cfg\(test\)\]/m)[0] ?? f.code;
    if (
      (f.rel.includes('surface') || f.rel.includes('session_routes') || f.rel.includes('pc_live')) &&
      /<script\b(?![^>]*\bsrc\s*=)[^>]*\btype\s*=\s*["']module["'][^>]*>/.test(prodRust)
    ) {
      fail(23, f, 'embeds inline <script type="module"> JS in Rust surface server (bundle from libs/code-runtime/src/surfaceRuntime.ts instead)');
    }
    if (/\bfunction\s+(defineWebEngine|buildWebEngineScene)\b/.test(prodRust)) {
      fail(23, f, 'duplicates engine-kit JS inside Rust (must serve single-source surface-runtime.js)');
    }
    if (/['"]dotwork\.canvas-bridge\//.test(prodRust)) {
      fail(23, f, 'hardcodes CanvasBridge channel string in Rust (single source of truth is libs/stage-protocol/src/canvasBridge.ts)');
    }
    if (/\.postMessage\([\s\S]{0,240}?,\s*['"]\*['"]\s*\)/.test(prodRust)) {
      fail(23, f, 'uses wildcard postMessage(..., "*") in Rust (pin explicit parentOrigin)');
    }
  }
  // Wall 24: Zero contract-bypass RendererFact casts or wildcard postMessage in @dotwork/code-runtime
  // and designers, and zero wildcard CanvasBridge literals outside canvasBridge.ts.
  if (f.rel.startsWith('libs/code-runtime/src/') && f.rel.endsWith('.ts')) {
    if (/as\s+unknown\s+as\s+RendererFact\b/.test(f.code)) {
      fail(24, f, 'uses contract-bypass cast "as unknown as RendererFact" (add proper variant to RendererFact)');
    }
    if (/\.postMessage\([\s\S]{0,240}?,\s*['"]\*['"]\s*\)/.test(f.code)) {
      fail(24, f, 'uses wildcard postMessage(..., "*") (pin explicit targetOrigin / parentOrigin)');
    }
    if (/['"]dotwork\.canvas-bridge\//.test(f.code)) {
      fail(24, f, 'hardcodes CanvasBridge channel literal (import CANVAS_BRIDGE_CHANNEL from @dotwork/stage-protocol)');
    }
  }
  if (
    f.rel.startsWith('designers/') &&
    !f.rel.includes('/src-tauri/') &&
    !f.rel.includes('/dist/') &&
    !f.rel.includes('/dist-embed/') &&
    !f.rel.includes('/test/') &&
    /\.(ts|tsx|js|mjs|cjs)$/.test(f.rel)
  ) {
    if (/\.postMessage\([\s\S]{0,240}?,\s*['"]\*['"]\s*\)/.test(f.code)) {
      fail(24, f, 'uses wildcard postMessage(..., "*") in designer shell (pin explicit targetOrigin / parentOrigin)');
    }
  }
  if (f.rel.startsWith('libs/rust/') && f.rel.endsWith('Cargo.toml')) {
    if (/^\s*dotwork-studio(?:\.workspace)?\s*=/m.test(f.text)) {
      fail(19, f, 'dotwork-studio is retired — use dotwork-runtime + dotwork-server SessionStore');
    }
  }
  if (/\.(ts|tsx|js|mjs|cjs)$/.test(f.rel) && !f.rel.includes('/test/')) {
    if (/\bpkg-(?:studio|reader)\b|@dotwork\/render-host\/reader/.test(f.code)) {
      fail(19, f, 'pkg-studio / pkg-reader / @dotwork/render-host/reader are retired — use @dotwork/render-host/player-wasm and @dotwork/render-host/gpu');
    }
  }
  // Wall 18b: paperclip-html and html-host stay Dotwork-agnostic (no hardcoded "dotwork/*"
  // target IDs, no dotwork_* crate deps, and no DotworkCanvas leakage).
  if (f.rel === 'libs/rust/paperclip-html/Cargo.toml') {
    if (/^\s*dotwork-[a-z-]*(?:\.workspace)?\s*=/m.test(f.text)) {
      fail(18, f, 'paperclip-html Cargo.toml depends on a dotwork-* crate (must stay Dotwork-agnostic)');
    }
  }
  if (f.rel.startsWith('libs/rust/paperclip-html/src/') && !f.rel.includes('/bin/')) {
    for (const [label, re] of [
      ['dotwork_*', /\bdotwork_[a-z_]+\b/],
      ['DotworkCanvas', /\bDotworkCanvas\b/],
      ['"dotwork/..."', /"dotwork\/[^"]+"/],
    ]) {
      if (re.test(f.code)) fail(18, f, `paperclip-html references ${label} (host adapters belong outside paperclip-html)`);
    }
  }
  if (f.rel.startsWith('libs/html-host/src/') && /\.(ts|tsx)$/.test(f.rel)) {
    for (const [label, re] of [
      ['dotwork/* target literal', /['"]dotwork\/(?:brushwork|skin)['"]/],
      ['DotworkCanvas', /\bDotworkCanvas\b/],
    ]) {
      if (re.test(f.code)) fail(18, f, `html-host references ${label} (must remain target-agnostic)`);
    }
  }
  // Wall 19: libs/stage-protocol stays target-agnostic (no HTML/CSS IR or Brushwork Book types) and libs/html-host
  // stays zero-React / zero-Studio / zero cross-host imports.
  if (f.rel.startsWith('libs/stage-protocol/src/') && f.rel.endsWith('.ts')) {
    for (const [label, re] of [
      ['HtmlCssOutput', /\bHtmlCssOutput\b/],
      ['HtmlPatch', /\bHtmlPatch\b/],
      ['HtmlNode', /\bHtmlNode\b/],
      ['BookDocument', /\bBookDocument\b/],
      ['BookScene', /\bBookScene\b/],
      ['BookHold', /\bBookHold\b/],
      ['BookBackplate', /\bBookBackplate\b/],
      ['BookCue', /\bBookCue\b/],
      ['BookDriverSpec', /\bBookDriverSpec\b/],
      ['StyleKnobs', /\bStyleKnobs\b/],
      ['DEFAULT_STYLE_KNOBS', /\bDEFAULT_STYLE_KNOBS\b/],
      ['RenderStyle', /\bRenderStyle\b/],
      ['RenderedEntity', /\bRenderedEntity\b/],
      ['transitionState', /kind:\s*['"]transitionState['"]/],
      ['bindDriver', /kind:\s*['"]bindDriver['"]/],
      ['clearDriverBindings', /kind:\s*['"]clearDriverBindings['"]/],
      ['suggestedLook', /\bsuggestedLook\b/],
      ['setBook', /kind:\s*['"]setBook['"]/],
      ['bookLoaded', /kind:\s*['"]bookLoaded['"]/],
      ['setLookOverrides', /kind:\s*['"]setLookOverrides['"]/],
      ['dotCount', /\bdotCount\b/],
      ['TBook', /\bTBook\b/],
    ]) {
      if (re.test(f.code)) fail(19, f, `stage-protocol leaks target-specific type ${label} (belongs in its engine package)`);
    }
  }
  if (f.rel.startsWith('libs/html-host/src/')) {
    for (const imp of f.imports) {
      if (
        imp.spec === 'react' ||
        imp.spec === 'react-dom' ||
        imp.target.startsWith('libs/studio') ||
        imp.target.startsWith('libs/ui') ||
        imp.target.startsWith('libs/render-host') ||
        imp.target.startsWith('libs/particle-host')
      ) {
        fail(19, f, `html-host imports ${imp.spec} (must stay pure @dotwork/stage-protocol only)`);
      }
    }
  }
  // Wall 25a: libs/pc-dom stays zero-dependency, zero-React, and Studio-agnostic.
  if (f.rel.startsWith('libs/pc-dom/src/')) {
    for (const imp of f.imports) {
      if (
        imp.spec === 'react' ||
        imp.spec.startsWith('react/') ||
        imp.spec === 'react-dom' ||
        imp.spec.startsWith('react-dom/') ||
        imp.spec.startsWith('@dotwork/ui') ||
        imp.spec.startsWith('@dotwork/studio') ||
        imp.target.startsWith('libs/ui') ||
        imp.target.startsWith('libs/studio') ||
        imp.target.startsWith('designers/')
      ) {
        fail(25, f, `pc-dom imports ${imp.spec} (must stay zero-React and Studio-agnostic)`);
      }
    }
  }
  // Wall 25c (Generated `.pcm` mount integrity):
  // Files under `libs/ui/src/mounts/` MUST be compiler-generated strict TS (`*.mount.dom.ts` or `index.ts`),
  // carry the auto-generated banner, and never import ignored `.pc.dom.mjs` files or React.
  if (f.rel.startsWith('libs/ui/src/mounts/')) {
    if (!f.rel.endsWith('.mount.dom.ts') && !f.rel.endsWith('/index.ts')) {
      fail(25, f, 'non-canonical file under libs/ui/src/mounts/ (only generated *.mount.dom.ts and index.ts allowed)');
    }
    if (!f.text.startsWith('// Auto-generated by `')) {
      fail(25, f, 'hand-edited file under libs/ui/src/mounts/ (missing compiler Auto-generated banner)');
    }
    if (/\.pc\.dom\.mjs\b/.test(f.text)) {
      fail(25, f, 'generated mount imports ignored .pc.dom.mjs artifact (must import shared .pc.dom.ts)');
    }
    for (const imp of f.imports) {
      if (imp.spec === 'react' || imp.spec.startsWith('react/') || imp.spec === 'react-dom') {
        fail(25, f, `generated Direct-DOM mount imports ${imp.spec} (must stay zero-React)`);
      }
    }
  }
  // Wall 25b (Zero-Sidecar MountedTarget & Direct-DOM boundary):
  // DOM helpers (`libs/ui/src/dom/`) and MountedTarget surface/widget adapters (`libs/ui/src/surfaces/`,
  // `libs/ui/src/widgets/`) must stay 100% React-free and never open sidecar channels to `.machine`
  // contexts, Studio runtimes, or `telemetryBus` — strictly `spec.params` / `spec.emit` / `spec.mountSlot`.
  if (
    (f.rel.startsWith('libs/ui/src/dom/') ||
      f.rel.startsWith('libs/ui/src/surfaces/') ||
      f.rel.startsWith('libs/ui/src/widgets/')) &&
    /\.(ts|tsx|js|mjs)$/.test(f.rel)
  ) {
    for (const imp of f.imports) {
      if (
        imp.spec === 'react' ||
        imp.spec.startsWith('react/') ||
        imp.spec === 'react-dom' ||
        imp.spec.startsWith('react-dom/') ||
        imp.spec.endsWith('.gen.ts') ||
        imp.spec.endsWith('.gen') ||
        imp.spec.startsWith('@dotwork/studio') ||
        imp.target.startsWith('libs/studio') ||
        imp.target.startsWith('designers/')
      ) {
        fail(25, f, `Direct-DOM/MountedTarget boundary imports ${imp.spec} (zero React and zero .machine sidecars allowed)`);
      }
    }
    const sidecarHit = f.code.match(
      /\b(?:createStudioMachine|createStudioRuntime|MachineGroup|studioRuntime|desktopRuntime|telemetryBus|StageTelemetryBus)\b/,
    );
    if (sidecarHit) {
      fail(
        25,
        f,
        `Direct-DOM/MountedTarget boundary references sidecar symbol '${sidecarHit[0]}' (communicate strictly via MountedTarget params/emit/mountSlot)`,
      );
    }
  }
  // Wall 25d (Zero-React Studio Metal core, Web Designer, Tauri Desktop & Live Design Bar):
  // The standalone web designer shell, Tauri Desktop shell, Metal Studio runtime, and Live Design Bar
  // MUST stay 100% React-free and must never import the legacy React `@dotwork/ui` root barrel.
  if (
    f.rel.startsWith('designers/dotwork-web/app/src/') ||
    f.rel.startsWith('designers/dotwork-desktop/src/') ||
    f.rel.startsWith('libs/studio/src/runtime/') ||
    f.rel.startsWith('libs/live-bar/src/') ||
    f.rel === 'libs/studio/src/containers/quickFindCommands.ts' ||
    f.rel === 'libs/studio/src/mountStudioApp.ts' ||
    f.rel === 'libs/studio/src/metal.ts' ||
    f.rel === 'libs/ui/src/metal.ts' ||
    f.rel === 'libs/ui/src/live-bar.ts'
  ) {
    for (const imp of f.imports) {
      if (
        imp.spec === 'react' ||
        imp.spec.startsWith('react/') ||
        imp.spec === 'react-dom' ||
        imp.spec.startsWith('react-dom/')
      ) {
        fail(25, f, `zero-React Metal core/shell imports ${imp.spec}`);
      }
      if (imp.spec === '@dotwork/ui') {
        fail(25, f, "zero-React Metal core/shell imports legacy '@dotwork/ui' barrel (use '@dotwork/ui/metal')");
      }
    }
  }
  // Wall 25e (Single Authoritative StudioMachineGroup):
  // UI binders and Studio mount shells MUST NOT spawn disconnected `createMachineGroup()` islands —
  // every UI context joins `studio.group` for atomic batching, shared bus, and unified clock/trace.
  if (
    f.rel.startsWith('libs/studio/src/runtime/') ||
    f.rel === 'libs/studio/src/mountStudioApp.ts' ||
    f.rel.startsWith('libs/ui/src/')
  ) {
    if (/\bcreateMachineGroup\b/.test(f.code)) {
      fail(
        25,
        f,
        'spawns disconnected createMachineGroup() island (must share studio.group — ONE MachineGroup per Studio)',
      );
    }
  }
  // Wall 25f (Zero Raw UI DOM Authoring in @dotwork/studio Runtime):
  // Studio runtime binders may only create plain layout slot <div> containers; all buttons, spans,
  // inputs, images, and SVGs must live in `@dotwork/ui` (.pc + .pcm or Wall-25b pure widgets).
  if (
    f.rel.startsWith('libs/studio/src/runtime/') ||
    f.rel === 'libs/studio/src/mountStudioApp.ts'
  ) {
    const rawUiDomHit = f.code.match(
      /\bcreateElementNS\b|\bcreateElement\(\s*['"](?:button|span|input|textarea|select|img|svg|a|label|ul|ol|li|p|h[1-6])['"]\s*\)/,
    );
    if (rawUiDomHit) {
      fail(
        25,
        f,
        `authors raw UI DOM (${rawUiDomHit[0]}) inside @dotwork/studio runtime (move UI markup into @dotwork/ui)`,
      );
    }
  }
  // Wall 17: portable studio entry, containers, app core, and session client stay portable
  // (no hardcoded /api/ paths, localStorage, or window.history; legacy web-host engines live under domains/*/engine.ts).
  if (f.rel.startsWith('libs/studio/src/') && !f.rel.startsWith('libs/studio/src/domains/')) {
    for (const [label, re] of [
      ['hardcoded /api/ route', /['"`]\/api\//],
      ['localStorage', /\blocalStorage\b/],
      ['window.history', /\bwindow\.history\b/],
    ]) {
      if (re.test(f.code)) fail(17, f, `portable studio uses ${label} (must receive host endpoint/persistence via props)`);
    }
  }
  if (!isSrc(f)) continue;

  // Wall 1: libs/particle-shapes is standalone / repo-extractable
  if (f.pkgRoot === 'libs/particle-shapes') {
    for (const imp of f.imports) {
      if (
        imp.spec.startsWith('@dotwork/') ||
        imp.spec.startsWith('@fourthplaces/machine') ||
        imp.target.startsWith('designers/') ||
        (imp.target.startsWith('libs/') && !imp.target.startsWith('libs/particle-shapes/'))
      ) {
        fail(1, f, `particle-shapes imports ${imp.spec} (must stand alone)`);
      }
    }
  }

  // Wall 2: zero dual state systems & zero legacy event buses — ban immer, legacy @fourthplaces/machine,
  // cow.ts / produceCow, legacy rootReducer, legacy createMachine(), legacy domains/*/reducer.ts,
  // legacy domains/*/[Ee]ngine.ts, legacy events.ts / machineTypes.ts / DotworkEvent / DesktopEvent /
  // ProjectDrawerEvent / useSend / useDesktopSend, and `in command` escape hatches in `.machine` files
  // (100% of FE state management lives in Tinkertank `.machine` contexts + pure Layer 1 kernels)
  if (
    f.rel === 'libs/studio/src/app/cow.ts' ||
    f.rel === 'libs/studio/src/app/reducer.ts' ||
    f.rel === 'libs/studio/src/app/events.ts' ||
    f.rel === 'libs/studio/src/app/machineTypes.ts' ||
    f.rel === 'designers/dotwork-desktop/src/machine/events.ts' ||
    /^libs\/studio\/src\/domains\/[^/]+\/(?:reducer|events|[a-zA-Z]*[Ee]ngine)\.ts$/.test(f.rel)
  ) {
    fail(2, f, 'legacy CoW/reducer/engine/events file is retired (zero dual systems & zero legacy event bus: call .machine `.in.*` / `.actions.*` directly)');
  }
  for (const imp of f.imports) {
    if (imp.spec === 'immer') {
      fail(2, f, 'imports immer directly');
    }
    if (imp.spec === '@fourthplaces/machine' || imp.spec.startsWith('@fourthplaces/machine/')) {
      fail(2, f, `imports legacy ${imp.spec} (zero dual systems: use .machine contexts instead)`);
    }
    if (/(?:^|\/)(?:app\/cow|app\/reducer|app\/events|app\/machineTypes)(?:\.ts)?$/.test(imp.spec)) {
      fail(2, f, `imports retired legacy store/event module ${imp.spec} (zero dual systems)`);
    }
  }
  if (!f.rel.endsWith('.gen.ts')) {
    const codeNoComments = stripCommentsPreservingStrings(f.code);
    for (const [label, re] of [
      ['produceCow', /\bproduceCow\b/],
      ['rootReducer', /\brootReducer\b/],
      ['legacy createMachine()', /\bcreateMachine\s*(?:<[^>]*>)?\s*\(/],
      ['legacy DotworkEvent', /\bDotworkEvent\b/],
      ['legacy DesktopEvent', /\bDesktopEvent\b/],
      ['legacy ProjectDrawerEvent', /\bProjectDrawerEvent\b/],
      ['legacy useSend', /\buseSend\b/],
      ['legacy useDesktopSend', /\buseDesktopSend\b/],
      ['legacy subscribeHostFocus shim', /\bsubscribeHostFocus\b/],
    ]) {
      if (re.test(codeNoComments)) {
        fail(2, f, `uses retired ${label} (zero dual systems & zero legacy event bus: use .machine contexts directly)`);
      }
    }
    if (
      (f.rel.startsWith('libs/studio/src/') || f.rel.startsWith('designers/')) &&
      /\bswitch\s*\(\s*event\.type\s*\)/.test(codeNoComments)
    ) {
      fail(2, f, 'uses retired legacy switch (event.type) router (zero dual systems & zero legacy event bus: use .machine contexts directly)');
    }
  }
  // Wall 7b: ALL `.machine` pure handlers (`*.pure.ts`) & `kernels.ts` across Studio & Desktop must remain 100% pure
  if (
    /\/src\/machines\/contexts\/[^/]+\.pure\.ts$/.test(f.rel) ||
    f.rel === 'libs/studio/src/machines/kernels.ts'
  ) {
    for (const [label, re] of [
      ['fetch', /\bfetch\(/],
      ['storage', /\b(local|session)Storage\b/],
      ['timer', /\bset(Timeout|Interval)\(|\brequestAnimationFrame\(/],
      ['DOM', /\bwindow\.|\bdocument\./],
      ['clock', /\bDate\.now\(|new Date\(\s*\)|\bperformance\.now\(/],
      ['random', /\bMath\.random\(|randomUUID/],
      ['async', /\basync\b|\bawait\b|\.then\(/],
    ]) {
      if (re.test(f.code)) fail(7, f, `pure .machine handler/kernel uses ${label}`);
    }
  }

  // Wall 3: stage-protocol is zero-dependency neutral contract; ONLY particle-host may import particle-shapes;
  // particle-host and render-host are production-pure and render-host does not depend on particle-host
  if (f.pkgRoot === 'libs/stage-protocol') {
    for (const imp of f.imports) {
      if (
        imp.spec.startsWith('@dotwork/') ||
        imp.spec.startsWith('@fourthplaces/machine') ||
        imp.spec === 'react' ||
        imp.spec === 'react-dom' ||
        imp.target.startsWith('designers/') ||
        (imp.target.startsWith('libs/') && !imp.target.startsWith('libs/stage-protocol/'))
      ) {
        fail(3, f, `stage-protocol imports ${imp.spec} (must remain zero-dependency wire contract)`);
      }
    }
  } else if (f.pkgRoot === 'libs/particle-host' || f.pkgRoot === 'libs/render-host') {
    for (const imp of f.imports) {
      const badPkg =
        imp.spec === 'react' ||
        imp.spec === 'react-dom' ||
        imp.spec.startsWith('@fourthplaces/machine') ||
        imp.spec.startsWith('@dotwork/ui') ||
        imp.target.startsWith('designers/');
      if (badPkg) fail(3, f, `${f.pkgRoot.replace('libs/', '')} imports ${imp.spec} (must stay production-pure)`);
      if (
        f.pkgRoot === 'libs/render-host' &&
        (imp.spec.startsWith('@dotwork/particle-shapes') ||
          imp.target.startsWith('libs/particle-shapes/') ||
          imp.spec.startsWith('@dotwork/particle-host') ||
          imp.target.startsWith('libs/particle-host/'))
      ) {
        fail(3, f, `render-host imports ${imp.spec} (must depend only on @dotwork/stage-protocol)`);
      }
    }
    if (
      f.pkgRoot === 'libs/render-host' &&
      (/\bpkg-brushwork\b|\bbrushworkWasm\b|@dotwork\/render-host\/brushwork-wasm/.test(f.code) ||
        f.rel.includes('brushwork'))
    ) {
      fail(3, f, `render-host contains Brushwork runtime/WASM (${f.rel}); Brushwork belongs exclusively in @dotwork/particle-host`);
    }
  } else if (f.pkgRoot !== 'libs/particle-shapes') {
    for (const imp of f.imports) {
      if (imp.spec.startsWith('@dotwork/particle-shapes') || imp.target.startsWith('libs/particle-shapes/')) {
        fail(3, f, `imports particle-shapes directly (${imp.spec}); go through @dotwork/particle-host`);
      }
    }
  }

  // Wall 4 & 5: libs/ui is pure, dumb, and primitives never import views
  if (f.pkgRoot === 'libs/ui' && !f.rel.endsWith('.css')) {
    for (const imp of f.imports) {
      if (
        imp.spec.startsWith('@fourthplaces/machine') ||
        imp.spec.startsWith('@dotwork/studio') ||
        imp.target.startsWith('libs/studio') ||
        imp.target.startsWith('designers/')
      ) {
        fail(4, f, `dotwork-ui imports ${imp.spec}`);
      }
      if (
        (imp.spec.startsWith('@dotwork/particle-host') ||
          imp.spec.startsWith('@dotwork/render-host') ||
          imp.spec.startsWith('@dotwork/stage-protocol')) &&
        !imp.typeOnly
      ) {
        fail(4, f, `dotwork-ui imports runtime from ${imp.spec} (type-only protocol imports allowed)`);
      }
    }
    for (const [label, re] of [
      ['fetch', /\bfetch\(/],
      ['storage', /\b(local|session)Storage\b|\bindexedDB\b/],
      ['clock', /\bDate\.now\(|new Date\(\s*\)|\bperformance\.now\(/],
      ['random', /\bMath\.random\(/],
    ]) {
      if (re.test(f.code)) fail(4, f, `dotwork-ui uses ${label}`);
    }
    if (f.rel.startsWith('libs/ui/src/primitives/')) {
      for (const imp of f.imports) {
        if (imp.target.startsWith('libs/ui/src/views/')) {
          fail(5, f, `primitive imports view ${imp.target}`);
        }
      }
    }
    // Wall 21 (Rare useEffect in dumb UI): libs/ui views must use pure useReducer + derived
    // render state; useEffect / useLayoutEffect is reserved strictly for audited DOM boundaries.
    if (f.rel.startsWith('libs/ui/src/')) {
      const UI_EFFECT_ALLOWLIST = new Set([
        'libs/ui/src/primitives/MetalMount.tsx', // React -> compiled Paperclip Metal mount boundary (used by live-bar)
      ]);
      if (!UI_EFFECT_ALLOWLIST.has(f.rel)) {
        for (const m of f.code.matchAll(/\buse(Layout)?Effect\b/g)) {
          fail(
            21,
            f,
            `uses ${m[0]} outside audited DOM-boundary allowlist (use useReducer + derived render state)`,
          );
        }
      }
      // Wall 21b (Wave 4 — Pure dumb UI views): zero network/storage/clipboard/URL/root-DOM scraping in libs/ui/src/.
      for (const [label, re] of [
        ['fetch()', /\bfetch\(/],
        ['localStorage/sessionStorage', /\b(?:local|session)Storage\b/],
        ['navigator.clipboard', /\bnavigator\.clipboard\b/],
        ['WebSocket', /\bnew\s+WebSocket\b/],
        ['window.location/history', /\bwindow\.(?:location|history)\b/],
        ['document.documentElement', /\bdocument\.documentElement\b/],
      ]) {
        if (re.test(f.code)) {
          fail(21, f, `libs/ui view touches ${label} (side effects & theme/host reads belong in Studio engines)`);
        }
      }
    }
  }

  // Walls 5–10 & 12 inside libs/studio/src/ and designers/dotwork-web/app/src/
  if (f.pkgRoot === 'libs/studio' || f.pkgRoot === 'designers/dotwork-web/app') {
    if (f.rel.endsWith('.css')) {
      fail(5, f, `${f.pkgRoot} has CSS of its own; all styling belongs in libs/ui`);
      continue;
    }

    const prefix = f.pkgRoot + '/src/';
    const isContainer = f.rel.startsWith(prefix + 'containers/');
    const isHooks = f.rel === prefix + 'app/hooks.ts';
    const isMain =
      f.rel === 'libs/studio/src/DotworkStudio.tsx' ||
      f.rel === 'libs/studio/src/studio/createStudioMachine.ts' ||
      f.rel === 'libs/studio/src/studio/studioRuntime.ts' ||
      f.rel === 'designers/dotwork-web/app/src/main.tsx';
    const isEngine = /^(libs\/studio|designers\/dotwork-web\/app)\/src\/domains\/[^/]+\/([a-zA-Z]*(hostPort|HostBridge|[Ee]ngine)|loader)\.ts$/.test(f.rel);
    const domainMatch = f.rel.match(/^(?:libs\/studio|designers\/dotwork-web\/app)\/src\/domains\/([^/]+)\//);
    const domainName = domainMatch ? domainMatch[1] : null;
    const isPureDomainFile =
      Boolean(domainName && !isEngine) ||
      (f.rel.startsWith(prefix + 'app/') && !isHooks);

    // Wall 5: single UI front door
    for (const imp of f.imports) {
      if (imp.target.startsWith('libs/ui/src/')) {
        fail(5, f, `deep import into dotwork-ui (${imp.spec}); use @dotwork/ui`);
      }
    }

    // Wall 6: no cross-domain sideways imports
    if (domainName) {
      for (const imp of f.imports) {
        const m = imp.target.match(/^(?:libs\/studio|designers\/dotwork-web\/app)\/src\/domains\/([^/]+)\//);
        if (m && m[1] !== domainName) {
          fail(6, f, `domain '${domainName}' imports sibling domain '${m[1]}' (${imp.spec})`);
        }
      }
    }

    // Wall 7: pure domain & app core files
    if (isPureDomainFile) {
      for (const [label, re] of [
        ['fetch', /\bfetch\(/],
        ['storage', /\b(local|session)Storage\b/],
        ['timer', /\bset(Timeout|Interval)\(|\brequestAnimationFrame\(/],
        ['DOM', /\bwindow\.|\bdocument\./],
        ['clock', /\bDate\.now\(|new Date\(\s*\)|\bperformance\.now\(/],
        ['random', /\bMath\.random\(|randomUUID/],
        ['async', /\basync\b|\bawait\b|\.then\(/],
      ]) {
        if (re.test(f.code)) fail(7, f, `pure core/domain file uses ${label}`);
      }
      for (const imp of f.imports) {
        if (imp.spec === 'react' || imp.spec.startsWith('@dotwork/ui')) {
          fail(7, f, `pure core/domain file imports UI (${imp.spec})`);
        }
      }
    }

    // Wall 8: Retired (legacy domains/*/reducer.ts banned by Wall 2; `.machine` contexts own all domain state).

    // Wall 9: stateless containers ONLY use machine hooks; no effects, no fetch, no engines
    if (!isContainer && !isHooks && /\b(useSelector|useDispatch|useDotwork|useStudio|useSend)\b/.test(f.code)) {
      fail(9, f, 'uses machine React hooks outside containers/');
    }
    if (/\buseDotwork\b/.test(f.code)) {
      fail(2, f, 'global `useDotwork` hook is retired in libs/studio (subscribe directly to per-context Tinkertank views)');
    }
    if (isContainer) {
      for (const m of f.code.matchAll(/\buse(State|Effect|LayoutEffect|Reducer)\b/g)) {
        fail(9, f, `container uses ${m[0]}`);
      }
      if (/\bfetch\(/.test(f.code)) fail(9, f, 'container calls fetch()');
      for (const [label, re] of [
        ['window/document listener', /\b(?:window|document)\.addEventListener\(/],
        ['localStorage/sessionStorage', /\b(?:local|session)Storage\b/],
        ['navigator.clipboard', /\bnavigator\.clipboard\b/],
        ['document.documentElement', /\bdocument\.documentElement\b/],
      ]) {
        if (re.test(f.code)) fail(9, f, `container touches ${label} (move into a domain engine)`);
      }
      for (const imp of f.imports) {
        if (
          /domains\/[^/]+\/(?:[a-zA-Z]*(?:hostPort|HostBridge|[Ee]ngine))\.ts$/.test(imp.target) ||
          /machines\/contexts\/[^/]+\.io\.ts$/.test(imp.target)
        ) {
          fail(9, f, `container imports side-effecting host adapter ${imp.target}`);
        }
      }
    }
    // Wall 9b (Wave 4): DotworkStudio composition root must not import UI views directly (containers own @dotwork/ui rendering).
    if (f.rel === 'libs/studio/src/DotworkStudio.tsx') {
      for (const imp of f.imports) {
        if (imp.spec === '@dotwork/ui' || imp.spec.startsWith('@dotwork/ui/')) {
          fail(9, f, 'DotworkStudio composition root imports @dotwork/ui directly (render views inside containers/)');
        }
      }
    }

    // Wall 10: host adapters own effects & truth of origin; createStudioRuntime only in composition roots
    if (!isMain && /\bcreateStudioRuntime\s*\(/.test(f.code)) {
      fail(10, f, 'calls createStudioRuntime() outside composition roots (createStudioMachine.ts / DotworkStudio.tsx / main.tsx)');
    }
    if (isEngine) {
      if (domainName !== 'window' && /dispatch\(\s*\{\s*type:\s*['"]ui\//.test(f.code)) {
        fail(10, f, 'non-window engine dispatches a ui/* event');
      }
      if (/\.catch\(\s*\(\s*\)\s*=>\s*(\{\s*\}|undefined|void 0)\s*\)|catch\s*(\([^)]*\))?\s*\{\s*\}/.test(f.code)) {
        fail(10, f, 'swallows error in empty catch (Unplug Rule 5)');
      }
      // Wall 12 (SRP & Truth-of-Origin): a domain host adapter may ONLY dispatch events in its own domain namespace
      if (/(?:hostPort|HostBridge|[Ee]ngine)\.ts$/.test(f.rel) && domainName) {
        for (const m of f.code.matchAll(/dispatch\(\s*\{[\s\S]{0,160}?\btype:\s*['"]([a-z]+)\/([A-Za-z]+)['"]/g)) {
          const ns = m[1];
          const allowed = ns === domainName || (domainName === 'window' && ns === 'ui');
          if (!allowed) {
            fail(12, f, `host adapter '${domainName}' dispatches '${ns}/${m[2]}' (must only dispatch '${domainName}/*')`);
          }
        }
      }
    }
  }
}

// Wall 11: Retired — legacy `domains/*/events.ts`, `app/events.ts`, and `DotworkEvent` are banned
// by Wall 2. Dead-wire enforcement is handled directly by Tinkertank Static Rule 3b + Wall 2c across
// all `.machine` contexts (`pub fact` emissions + `in` handlers/callers).

// Wall 2b & 2c: Zero `in command` pass-through escape hatches AND zero dead `pub fact` / `in` wires in `.machine` files
function stripRustCommentsAndCfgTest(raw) {
  // 1. Strip Rust line comments (`//`) and nested block comments (`/* ... */`) while preserving
  //    regular and raw string literals (`"..."`, `r#"..."#`).
  let noComments = '';
  let i = 0;
  const n = raw.length;
  while (i < n) {
    const ch = raw[i];
    const next = i + 1 < n ? raw[i + 1] : '';
    if (ch === '/' && next === '/') {
      i += 2;
      while (i < n && raw[i] !== '\n') i++;
      continue;
    }
    if (ch === '/' && next === '*') {
      let depth = 1;
      i += 2;
      while (i < n && depth > 0) {
        if (raw[i] === '/' && raw[i + 1] === '*') {
          depth++;
          i += 2;
        } else if (raw[i] === '*' && raw[i + 1] === '/') {
          depth--;
          i += 2;
        } else {
          if (raw[i] === '\n') noComments += '\n';
          i++;
        }
      }
      continue;
    }
    // Raw string literals `r"..."` / `r#"..."#` / `br#"..."#`
    if ((ch === 'r' || (ch === 'b' && next === 'r')) && (i === 0 || !/[A-Za-z0-9_]/.test(raw[i - 1]))) {
      let j = ch === 'b' ? i + 2 : i + 1;
      let hashes = 0;
      while (j < n && raw[j] === '#') {
        hashes++;
        j++;
      }
      if (j < n && raw[j] === '"') {
        j++;
        noComments += '""';
        while (j < n) {
          if (raw[j] === '"') {
            let h = 0;
            while (h < hashes && j + 1 + h < n && raw[j + 1 + h] === '#') h++;
            if (h === hashes) {
              j += 1 + hashes;
              break;
            }
          }
          if (raw[j] === '\n') noComments += '\n';
          j++;
        }
        i = j;
        continue;
      }
    }
    if (ch === '"') {
      i++;
      noComments += '""';
      while (i < n) {
        if (raw[i] === '\\') {
          i += 2;
          continue;
        }
        if (raw[i] === '"') {
          i++;
          break;
        }
        if (raw[i] === '\n') noComments += '\n';
        i++;
      }
      continue;
    }
    noComments += ch;
    i++;
  }

  // 2. Remove every `#[cfg(test)]` / `#[cfg(all(test, ...))]` attributed item via balanced brace
  //    scanning (so production code AFTER an inline `#[cfg(test)] mod tests { ... }` is preserved
  //    and comments or differently formatted test cfgs never skew Wall 2c!).
  const cfgTestRe = /#\[\s*cfg\s*\(\s*(?:test\b|all\s*\([^)]*\btest\b[^)]*\))\s*\)\s*\]/g;
  let out = '';
  let cursor = 0;
  cfgTestRe.lastIndex = 0;
  let m;
  while ((m = cfgTestRe.exec(noComments)) !== null) {
    if (m.index < cursor) continue;
    out += noComments.slice(cursor, m.index);
    let j = m.index + m[0].length;
    // Skip any stacked attributes (`#[allow(...)]`, etc.) before the attributed item.
    while (j < noComments.length) {
      while (j < noComments.length && /\s/.test(noComments[j])) j++;
      if (noComments[j] === '#' && noComments[j + 1] === '[') {
        let bracketDepth = 0;
        while (j < noComments.length) {
          if (noComments[j] === '[') bracketDepth++;
          else if (noComments[j] === ']') {
            bracketDepth--;
            if (bracketDepth === 0) {
              j++;
              break;
            }
          }
          j++;
        }
      } else {
        break;
      }
    }
    // Scan forward to either `;` (e.g. `mod tests;`) or the matching closing `}` of `{ ... }`.
    let braceDepth = 0;
    let sawBrace = false;
    while (j < noComments.length) {
      const c = noComments[j];
      if (c === '{') {
        braceDepth++;
        sawBrace = true;
      } else if (c === '}') {
        braceDepth--;
        if (sawBrace && braceDepth === 0) {
          j++;
          break;
        }
      } else if (c === ';' && !sawBrace) {
        j++;
        break;
      }
      j++;
    }
    cursor = j;
    cfgTestRe.lastIndex = cursor;
  }
  out += noComments.slice(cursor);
  return out;
}

const nonGenTsCorpus = all
  .filter(
    (f) =>
      /\.(ts|tsx)$/.test(f.rel) &&
      !f.rel.endsWith('.gen.ts') &&
      !f.rel.includes('/test/') &&
      !f.rel.includes('/__tests__/') &&
      !/\.(test|spec)\.(ts|tsx)$/.test(f.rel),
  )
  .map((f) =>
    stripCommentsPreservingStrings(f.code).replace(
      /'(?:\\.|[^'\\\r\n])*'|"(?:\\.|[^"\\\r\n])*"|`(?:\\.|[^`\\])*`/g,
      '""',
    ),
  )
  .join('\n');
// Wall 2c Rust corpus: strictly production `src/` files only (NEVER `tests/`, `*_gen.rs`, comments, or `#[cfg(test)]` items!)
const nonGenRustCorpus = walkFiles(join(root, 'libs', 'rust'))
  .filter((f) => {
    const r = relative(root, f).replace(/\\/g, '/');
    return r.endsWith('.rs') && !r.endsWith('_gen.rs') && r.includes('/src/') && !r.includes('/tests/');
  })
  .map((f) => stripRustCommentsAndCfgTest(readFileSync(f, 'utf8')))
  .join('\n');

for (const dir of ['libs', 'designers']) {
  for (const mFile of walkFiles(join(root, dir))) {
    if (!mFile.endsWith('.machine')) continue;
    const rel = relative(root, mFile);
    const isRustMachine = rel.startsWith('libs/rust/');
    const code = stripCommentsPreservingStrings(readFileSync(mFile, 'utf8'));
    if (/\bin\s+command\b/.test(code)) {
      fail(2, { rel }, '`.machine` uses forbidden `in command` pass-through escape hatch (declare typed input facts instead)');
    }
    for (const imp of code.matchAll(/\bfrom\s+["']([^"']+\.tsx)["']/g)) {
      fail(2, { rel }, `\`.machine\` imports React view module '${imp[1]}' (extract pure domain types to a .ts module instead)`);
    }
    if (basename(mFile) === 'types.machine') continue;

    // Wall 2c: every declared `pub fact` must be emitted; every declared `in` fact must be handled & called
    for (const m of code.matchAll(/^\s*pub\s+fact\s+(\w+)/gm)) {
      const pubName = m[1];
      if (!new RegExp(`\\bemit\\s+pub\\s+${pubName}\\b`).test(code)) {
        fail(2, { rel }, `dead pub fact '${pubName}' declared in .machine but never emitted via \`emit pub ${pubName}\``);
      }
    }
    const pkgSrcDir = join(dirname(mFile), '..', 'src');
    const railsDir = join(dirname(mFile), '..', 'rails');
    const mountsDir = join(dirname(mFile), '..', 'mounts');
    let bindingCorpus = '';
    if (existsSync(railsDir)) {
      for (const rf of readdirSync(railsDir)) {
        if (rf.endsWith('.rail')) {
          bindingCorpus += '\n' + readFileSync(join(railsDir, rf), 'utf8');
        }
      }
    }
    if (existsSync(mountsDir)) {
      for (const mf of readdirSync(mountsDir)) {
        if (mf.endsWith('.pcm')) {
          bindingCorpus += '\n' + readFileSync(join(mountsDir, mf), 'utf8');
        }
      }
    }
    const checkCallers = isRustMachine
      ? existsSync(pkgSrcDir) && nonGenRustCorpus.length > 0
      : existsSync(pkgSrcDir) && nonGenTsCorpus.length > 0;
    for (const m of code.matchAll(/^\s*in\s+(\w+)/gm)) {
      const inName = m[1];
      if (!new RegExp(`\\bon\\b[^\\n]*\\b${inName}\\b`).test(code)) {
        fail(2, { rel }, `dead input '${inName}' declared in .machine but never handled by any \`on\` transition or effect`);
      }
      if (isRustMachine) {
        const ctxMatch = code.match(/\bcontext\s+(\w+)/);
        const ctxName = ctxMatch ? ctxMatch[1] : '';
        const ctxPascal = ctxName ? ctxName.charAt(0).toUpperCase() + ctxName.slice(1) : '';
        const pascal = inName.charAt(0).toUpperCase() + inName.slice(1);
        const eventPrefix = ctxPascal ? `${ctxPascal}Event` : 'Event';
        const calledInRust = new RegExp(`\\b${eventPrefix}::${pascal}\\b`).test(nonGenRustCorpus);
        const calledInBinding = bindingCorpus.length > 0 && new RegExp(`->\\s*(?:[\\w]+\\.)?${inName}\\b`).test(bindingCorpus);
        if (checkCallers && !calledInRust && !calledInBinding) {
          fail(2, { rel }, `dead input '${inName}' declared in Rust .machine has zero production callers (\`${eventPrefix}::${pascal}\` in production Rust \`src/\` or \`-> ${inName}\` in .rail)`);
        }
      } else {
        const calledInTs = new RegExp(`\\.in\\.${inName}\\b`).test(nonGenTsCorpus);
        const calledInBinding = bindingCorpus.length > 0 && new RegExp(`->\\s*(?:[\\w]+\\.)?${inName}\\b`).test(bindingCorpus);
        if (checkCallers && !calledInTs && !calledInBinding) {
          fail(2, { rel }, `dead input '${inName}' declared in .machine has zero callers (\`.in.${inName}\` in TS/TSX or \`-> ${inName}\` in .pcm/.rail)`);
        }
      }
    }
  }
}

// Wall 2d: Real TypeScript AST state-ownership, post-await host fencing, and timer/hook wall
// Mechanically prevents AI agents from reintroducing hidden closure state, un-fenced post-await
// StageHost mutations, or untracked timers in composition/port/bridge/shell layers.
{
  const ALLOW_KINDS = '(?:io-handle|subscription-cleanup|derived-memo|scheduler)';
  const INLINE_ALLOW_RE = new RegExp(`@wall-allow:\\s*${ALLOW_KINDS}\\b`);
  const BLOCK_ALLOW_RE = new RegExp(`@wall-allow-block:\\s*${ALLOW_KINDS}\\b`);

  const isClosureGuarded = (rel) =>
    rel === 'libs/studio/src/studio/studioRuntime.ts' ||
    rel === 'libs/studio/src/studio/createStudioMachine.ts' ||
    rel === 'libs/studio/src/studio/editCommitController.ts' ||
    /^libs\/studio\/src\/domains\/[^/]+\/hostPort\.ts$/.test(rel) ||
    rel === 'libs/studio/src/domains/stage/stageHostBridge.ts' ||
    rel === 'libs/studio/src/session/hostBridge.ts' ||
    /^libs\/studio\/src\/machines\/contexts\/[^/]+\.io\.ts$/.test(rel) ||
    rel === 'designers/dotwork-desktop/src/machine/desktopRuntime.ts' ||
    rel === 'designers/dotwork-desktop/src/machine/desktopHost.ts' ||
    rel === 'designers/dotwork-desktop/src/machine/projectDrawerMachine.ts' ||
    /^designers\/dotwork-desktop\/src\/machines\/contexts\/[^/]+\.io\.ts$/.test(rel);

  const isTimerBanned = (rel) =>
    rel === 'libs/studio/src/DotworkStudio.tsx' ||
    rel === 'libs/studio/src/session/useHistoryReel.ts' ||
    rel === 'designers/dotwork-desktop/src/components/EmbedStudioView.tsx' ||
    rel === 'designers/dotwork-web/app/src/main.tsx' ||
    /\/src\/machines\/contexts\/[^/]+\.io\.ts$/.test(rel) ||
    /^libs\/studio\/src\/domains\/[^/]+\/hostPort\.ts$/.test(rel);

  const isPostAwaitHostGuarded = (rel) =>
    /^libs\/studio\/src\/domains\/[^/]+\/hostPort\.ts$/.test(rel) ||
    rel === 'libs/studio/src/studio/createStudioMachine.ts' ||
    rel === 'libs/studio/src/domains/stage/stageHostBridge.ts' ||
    rel === 'designers/dotwork-desktop/src/machine/desktopHost.ts' ||
    rel === 'designers/dotwork-desktop/src/machine/projectDrawerMachine.ts' ||
    /\/src\/machines\/contexts\/[^/]+\.io\.ts$/.test(rel);

  function hasWallAllow(lines, lineIdx) {
    if (INLINE_ALLOW_RE.test(lines[lineIdx] ?? '')) return true;
    if (INLINE_ALLOW_RE.test(lines[lineIdx - 1] ?? '')) return true;
    // Walk upwards through contiguous non-blank variable declarations / comment lines for `@wall-allow-block:`
    for (let i = lineIdx - 1; i >= 0; i--) {
      const trimmed = (lines[i] ?? '').trim();
      if (trimmed === '') return false;
      if (BLOCK_ALLOW_RE.test(trimmed)) return true;
      if (trimmed.startsWith('//')) continue;
      if (/^(?:let|const|var)\b/.test(trimmed)) continue;
      // Allow multi-line type/initializer continuations inside a contiguous declaration block
      if (/^[\w<>[\]{}|?:,.;()'"`\s=&!-]+$/.test(trimmed) && !/^(?:function|return|if|for|while|switch)\b/.test(trimmed)) {
        continue;
      }
      return false;
    }
    return false;
  }

  function isContainerMutatedNode(node, name) {
    if (
      ts.isCallExpression(node) &&
      ts.isPropertyAccessExpression(node.expression) &&
      ts.isIdentifier(node.expression.expression) &&
      node.expression.expression.text === name &&
      /^(?:set|add|delete|clear|push|pop|shift|unshift|splice)$/.test(node.expression.name.text)
    ) {
      return true;
    }
    const isMutTarget = (lhs) =>
      (ts.isPropertyAccessExpression(lhs) || ts.isElementAccessExpression(lhs)) &&
      ts.isIdentifier(lhs.expression) &&
      lhs.expression.text === name;
    if (
      ts.isBinaryExpression(node) &&
      node.operatorToken.kind >= ts.SyntaxKind.FirstAssignment &&
      node.operatorToken.kind <= ts.SyntaxKind.LastAssignment &&
      isMutTarget(node.left)
    ) {
      return true;
    }
    if (
      (ts.isPrefixUnaryExpression(node) || ts.isPostfixUnaryExpression(node)) &&
      (node.operator === ts.SyntaxKind.PlusPlusToken || node.operator === ts.SyntaxKind.MinusMinusToken) &&
      isMutTarget(node.operand)
    ) {
      return true;
    }
    if (ts.isDeleteExpression(node) && isMutTarget(node.expression)) {
      return true;
    }
    return false;
  }

  function isDirectIdentMutation(node, name) {
    if (
      ts.isBinaryExpression(node) &&
      node.operatorToken.kind >= ts.SyntaxKind.FirstAssignment &&
      node.operatorToken.kind <= ts.SyntaxKind.LastAssignment &&
      ts.isIdentifier(node.left) &&
      node.left.text === name
    ) {
      return true;
    }
    if (
      (ts.isPrefixUnaryExpression(node) || ts.isPostfixUnaryExpression(node)) &&
      (node.operator === ts.SyntaxKind.PlusPlusToken || node.operator === ts.SyntaxKind.MinusMinusToken) &&
      ts.isIdentifier(node.operand) &&
      node.operand.text === name
    ) {
      return true;
    }
    return false;
  }

  function isVariableMutatedInInnerScope(declNode, scopeBody) {
    const name = declNode.name.text;
    const isLetOrVar = (declNode.parent.flags & ts.NodeFlags.Const) === 0;
    let capturedAndMutated = false;
    function scan(node, inInnerFn) {
      if (capturedAndMutated) return;
      if (node === declNode) return;
      if (
        ts.isArrowFunction(node) ||
        ts.isFunctionExpression(node) ||
        ts.isFunctionDeclaration(node) ||
        ts.isMethodDeclaration(node)
      ) {
        ts.forEachChild(node, (c) => scan(c, true));
        return;
      }
      if (inInnerFn) {
        if (isLetOrVar && (isDirectIdentMutation(node, name) || isContainerMutatedNode(node, name))) {
          capturedAndMutated = true;
          return;
        }
        if (!isLetOrVar && isContainerMutatedNode(node, name)) {
          capturedAndMutated = true;
          return;
        }
      }
      ts.forEachChild(node, (c) => scan(c, inInnerFn));
    }
    ts.forEachChild(scopeBody, (c) => scan(c, false));
    return capturedAndMutated;
  }

  function isModuleMutatedCollection(declNode, sf) {
    const name = declNode.name.text;
    let mutated = false;
    function scan(node) {
      if (mutated) return;
      if (isContainerMutatedNode(node, name)) {
        mutated = true;
        return;
      }
      ts.forEachChild(node, scan);
    }
    ts.forEachChild(sf, scan);
    return mutated;
  }

  for (const f of all) {
    if (!/\.(ts|tsx)$/.test(f.rel) || f.rel.endsWith('.gen.ts') || f.rel.includes('/test/')) continue;
    const checkClosure = isClosureGuarded(f.rel);
    const checkTimers = isTimerBanned(f.rel);
    const checkPostAwait = isPostAwaitHostGuarded(f.rel);
    const checkDesignerReactState =
      (f.rel.startsWith('designers/dotwork-web/app/src/') ||
        f.rel.startsWith('designers/dotwork-desktop/src/')) &&
      f.rel !== 'designers/dotwork-desktop/src/machine/hooks.ts';
    const checkDirectAuthoring =
      f.rel === 'libs/studio/src/domains/designer/hostPort.ts' ||
      f.rel === 'libs/studio/src/session/wsSessionSync.ts' ||
      f.rel === 'libs/studio/src/DotworkStudio.tsx';
    if (!checkClosure && !checkTimers && !checkPostAwait && !checkDesignerReactState && !checkDirectAuthoring) {
      continue;
    }

    const lines = f.text.split('\n');
    const sf = ts.createSourceFile(
      f.rel,
      f.text,
      ts.ScriptTarget.Latest,
      true,
      f.rel.endsWith('.tsx') ? ts.ScriptKind.TSX : ts.ScriptKind.TS,
    );

    const visit = (node, scopeBody) => {
      if (checkClosure && ts.isVariableStatement(node)) {
        const list = node.declarationList;
        const isLet = (list.flags & ts.NodeFlags.Let) !== 0;
        const isVar = (list.flags & ts.NodeFlags.Const) === 0 && !isLet;
        for (const decl of list.declarations) {
          if (!ts.isIdentifier(decl.name)) continue;
          const isMutableCollection =
            decl.initializer &&
            ((ts.isNewExpression(decl.initializer) &&
              ts.isIdentifier(decl.initializer.expression) &&
              /^(?:Map|Set|WeakMap|WeakSet)$/.test(decl.initializer.expression.text)) ||
              ts.isArrayLiteralExpression(decl.initializer) ||
              ts.isObjectLiteralExpression(decl.initializer));
          if (!isLet && !isVar && !isMutableCollection) continue;
          const line = sf.getLineAndCharacterOfPosition(decl.getStart(sf)).line;
          if (scopeBody === sf) {
            if (isLet || isVar || isModuleMutatedCollection(decl, sf)) {
              fail(
                2,
                f,
                `line ${line + 1}: module-level mutable state '${decl.name.text}' is forbidden in machine runtime/port/bridge files (own state in a .machine context)`,
              );
            }
          } else if (isVariableMutatedInInnerScope(decl, scopeBody)) {
            if (!hasWallAllow(lines, line)) {
              fail(
                2,
                f,
                `line ${line + 1}: unannotated mutable closure '${decl.name.text}' in guarded runtime/port/bridge (move domain state to .machine or explicitly audit with \`// @wall-allow: io-handle|subscription-cleanup|derived-memo|scheduler\`)`,
              );
            }
          }
        }
      }

      if (checkDirectAuthoring && ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)) {
        const method = node.expression.name.text;
        if (
          (method === 'setControl' ||
            method === 'setParam' ||
            method === 'setSlotAsset' ||
            method === 'fireCue') &&
          node.expression.expression.getText(sf).includes('authoring')
        ) {
          const line = sf.getLineAndCharacterOfPosition(node.getStart(sf)).line;
          const allowTransactionalCapture =
            f.rel === 'libs/studio/src/session/wsSessionSync.ts' && hasWallAllow(lines, line);
          if (!allowTransactionalCapture) {
            fail(
              2,
              f,
              `line ${line + 1}: ${f.rel} directly mutates StageHost.authoring.${method}() (must route through a typed proposal validated by stage.machine)`,
            );
          }
        }
      }

      if (checkTimers && ts.isCallExpression(node)) {
        const fnName = ts.isIdentifier(node.expression)
          ? node.expression.text
          : ts.isPropertyAccessExpression(node.expression)
            ? node.expression.name.text
            : null;
        if (fnName === 'setTimeout' || fnName === 'setInterval') {
          const line = sf.getLineAndCharacterOfPosition(node.getStart(sf)).line;
          if (!hasWallAllow(lines, line)) {
            fail(
              2,
              f,
              `line ${line + 1}: raw \`${fnName}()\` is forbidden here (use a state-scoped \`after\` timer in a .machine context)`,
            );
          }
        }
      }

      if (checkDesignerReactState && ts.isCallExpression(node)) {
        const fnName = ts.isIdentifier(node.expression)
          ? node.expression.text
          : ts.isPropertyAccessExpression(node.expression)
            ? node.expression.name.text
            : null;
        if (fnName === 'useState' || fnName === 'useReducer') {
          const line = sf.getLineAndCharacterOfPosition(node.getStart(sf)).line;
          fail(
            2,
            f,
            `line ${line + 1}: raw React \`${fnName}()\` is forbidden in designer shells (own shell state in a .machine context)`,
          );
        }
      }

      if (
        checkPostAwait &&
        (ts.isFunctionDeclaration(node) ||
          ts.isFunctionExpression(node) ||
          ts.isArrowFunction(node) ||
          ts.isMethodDeclaration(node)) &&
        node.modifiers?.some((m) => m.kind === ts.SyntaxKind.AsyncKeyword) &&
        node.body
      ) {
        let firstAwaitPos = -1;
        const findFirstAwait = (n) => {
          if (firstAwaitPos >= 0) return;
          if (n !== node && ts.isFunctionLike(n)) return;
          if (ts.isAwaitExpression(n)) {
            firstAwaitPos = n.getStart(sf);
            return;
          }
          ts.forEachChild(n, findFirstAwait);
        };
        findFirstAwait(node.body);

        if (firstAwaitPos >= 0) {
          const checkPostAwaitNode = (n) => {
            if (n !== node && ts.isFunctionLike(n)) return;
            if (n.getStart(sf) > firstAwaitPos) {
              // Ban post-await getStageHost() / getActiveHost() / getHost() calls
              if (
                ts.isCallExpression(n) &&
                ((ts.isIdentifier(n.expression) &&
                  (n.expression.text === 'getActiveHost' ||
                    n.expression.text === 'getStageHost' ||
                    n.expression.text === 'getHost')) ||
                  (ts.isPropertyAccessExpression(n.expression) &&
                    (n.expression.name.text === 'getActiveHost' ||
                      n.expression.name.text === 'getStageHost' ||
                      n.expression.name.text === 'getHost')))
              ) {
                const line = sf.getLineAndCharacterOfPosition(n.getStart(sf)).line;
                fail(
                  2,
                  f,
                  `line ${line + 1}: post-await \`${n.expression.getText(sf)}()\` re-acquisition risks mutating a replacement host (capture host/generation before await or route proposal through .machine)`,
                );
              }
              // Ban post-await `activeHtmlHost` reads except strict identity fences (`activeHtmlHost === ...` / `!== ...`)
              if (ts.isIdentifier(n) && n.text === 'activeHtmlHost') {
                const p = n.parent;
                const isIdentityFence =
                  ts.isBinaryExpression(p) &&
                  (p.operatorToken.kind === ts.SyntaxKind.EqualsEqualsEqualsToken ||
                    p.operatorToken.kind === ts.SyntaxKind.ExclamationEqualsEqualsToken);
                if (!isIdentityFence) {
                  const line = sf.getLineAndCharacterOfPosition(n.getStart(sf)).line;
                  fail(
                    2,
                    f,
                    `line ${line + 1}: post-await \`activeHtmlHost\` access risks mutating a replacement host (capture targetHost before await and fence by identity)`,
                  );
                }
              }
            }
            ts.forEachChild(n, checkPostAwaitNode);
          };
          checkPostAwaitNode(node.body);
        }
      }

      const nextScope = ts.isBlock(node) && ts.isFunctionLike(node.parent) ? node : scopeBody;
      ts.forEachChild(node, (c) => visit(c, nextScope));
    };

    visit(sf, sf);
  }
}

// Wall 24b: Example engine View/Model purity — view `engine.ts` has zero global keyboard listeners,
// AudioContext, or setInterval; leaf `model.ts` imports neither `./engine` nor `./controller`.
for (const engFile of walkFiles(join(root, 'examples'))) {
  const rel = relative(root, engFile);
  if (!/\/engines\/[^/]+\/(engine|model)\.ts$/.test(rel)) continue;
  const text = readFileSync(engFile, 'utf8');
  const code = stripCommentsPreservingStrings(text);
  if (rel.endsWith('/engine.ts')) {
    if (/window\.addEventListener\(\s*['"](keydown|keyup)['"]/.test(code)) {
      fail(24, { rel }, 'engine.ts registers global keyboard listeners (move gameplay input to controller.ts via WebEngineController)');
    }
    if (/\b(AudioContext|webkitAudioContext)\b/.test(code)) {
      fail(24, { rel }, 'engine.ts instantiates AudioContext (move audio strictly into Preview-only controller.ts)');
    }
    if (/\bsetInterval\s*\(/.test(code)) {
      fail(24, { rel }, 'engine.ts uses setInterval (drive simulation strictly through WebEngineController.step)');
    }
  } else if (rel.endsWith('/model.ts')) {
    if (/from\s+['"]\.\/(engine|controller)(?:\.ts)?['"]/.test(code)) {
      fail(24, { rel }, 'model.ts must stay a pure leaf module (must not import ./engine or ./controller)');
    }
  }
}

// Wall 26: Studio UI visual craft & DOM hygiene invariants:
// 26a: Zero raw pictographic UI emoji in Studio Paperclip sources (`libs/ui/src/studio-ui.dotproj/pc/*.pc`)
//      or mounted widgets (`libs/ui/src/widgets/*.ts`) — use SVG components from `kit-icons.pc` instead.
// 26b: Zero duplicate static literal `data-testid: "..."` attributes inside any single `.pc` component.
const UI_EMOJI_RE = /[\u{1F300}-\u{1FAFF}\u{2600}-\u{26FF}]/u;
const WALL26_ALLOW_RE = /@wall-allow:\s*\S+/;
const hasWall26Allow = (lines, idx) =>
  WALL26_ALLOW_RE.test(lines[idx] ?? '') || WALL26_ALLOW_RE.test(lines[idx - 1] ?? '');

const studioPcDir = join(root, 'libs/ui/src/studio-ui.dotproj/pc');
const studioPcFiles = existsSync(studioPcDir)
  ? readdirSync(studioPcDir)
      .filter((name) => name.endsWith('.pc'))
      .map((name) => join(studioPcDir, name))
  : [];
for (const pcFile of studioPcFiles) {
  const rel = relative(root, pcFile);
  const text = readFileSync(pcFile, 'utf8');
  const lines = text.split('\n');
  for (let i = 0; i < lines.length; i++) {
    const lineNoComment = lines[i].replace(/\/\/.*$/, '');
    const hit = lineNoComment.match(UI_EMOJI_RE);
    if (hit && !hasWall26Allow(lines, i)) {
      fail(
        26,
        { rel },
        `line ${i + 1}: raw UI emoji '${hit[0]}' is forbidden in Studio .pc sources (use kit-icons.pc SVG components)`,
      );
    }
  }
  const stripped = stripCommentsPreservingStrings(text);
  const compParts = stripped.split(/^(?:public\s+)?component\s+([A-Za-z0-9_]+)/m);
  for (let idx = 1; idx < compParts.length; idx += 2) {
    const compName = compParts[idx];
    const body = compParts[idx + 1] ?? '';
    const seen = new Map();
    for (const m of body.matchAll(/data-testid\s*:\s*"([^"]+)"/g)) {
      const id = m[1];
      seen.set(id, (seen.get(id) ?? 0) + 1);
    }
    for (const [id, count] of seen) {
      if (count > 1) {
        fail(
          26,
          { rel },
          `component ${compName} duplicates static data-testid "${id}" (${count}x) — bind dynamic testId props so only one active element carries it`,
        );
      }
    }
  }
}
const uiWidgetsDir = join(root, 'libs/ui/src/widgets');
for (const wFile of walkFiles(uiWidgetsDir)) {
  if (!wFile.endsWith('.ts')) continue;
  const rel = relative(root, wFile);
  const text = readFileSync(wFile, 'utf8');
  const lines = text.split('\n');
  for (let i = 0; i < lines.length; i++) {
    const lineNoComment = lines[i].replace(/\/\/.*$/, '');
    const hit = lineNoComment.match(UI_EMOJI_RE);
    if (hit && !hasWall26Allow(lines, i)) {
      fail(
        26,
        { rel },
        `line ${i + 1}: raw UI emoji '${hit[0]}' is forbidden in Studio widgets (use inline SVG icons instead)`,
      );
    }
  }
}

// Wall 27: Pure Paperclip (`.pc`) styling for Web Studio & Tauri Desktop:
// 27a: `libs/ui/src/styles/` may only hold `live-bar-overlays.css` for standalone Shadow DOM
//      `live-bar.js` — zero handwritten Studio or Desktop CSS files.
// 27b: `libs/ui/src/styles.css` (Studio & Desktop entrypoint) may only `@import` compiled `*.pc.css` files
//      and must not define `.dw-*` component classes (browser root reset only, <= 40 lines).
// 27c: Studio `.pc` components must not attach legacy `class: "dw-..."` hooks — author styles in `.pc`.
const ALLOWED_LEGACY_UI_STYLES = new Set(['live-bar-overlays.css']);
const uiStylesDir = join(root, 'libs/ui/src/styles');
if (existsSync(uiStylesDir)) {
  for (const name of readdirSync(uiStylesDir)) {
    if (!name.endsWith('.css')) continue;
    if (!ALLOWED_LEGACY_UI_STYLES.has(name)) {
      fail(
        27,
        { rel: `libs/ui/src/styles/${name}` },
        'handwritten Studio CSS file is forbidden (author all Web Studio styles in Paperclip `.pc`)',
      );
    }
  }
}
const uiStylesEntry = join(root, 'libs/ui/src/styles.css');
if (existsSync(uiStylesEntry)) {
  const entryText = readFileSync(uiStylesEntry, 'utf8');
  const entryNoComments = entryText.replace(/\/\*[\s\S]*?\*\//g, '');
  for (const m of entryNoComments.matchAll(/@import\s+['"]([^'"]+)['"]/g)) {
    const spec = m[1];
    if (!spec.endsWith('.pc.css')) {
      fail(
        27,
        { rel: 'libs/ui/src/styles.css' },
        `Web Studio styles.css imports handwritten stylesheet '${spec}' (only compiled *.pc.css imports allowed)`,
      );
    }
  }
  const dwClassHit = entryNoComments.match(/\.dw-[a-zA-Z0-9_-]+/);
  if (dwClassHit) {
    fail(
      27,
      { rel: 'libs/ui/src/styles.css' },
      `Web Studio styles.css defines component class '${dwClassHit[0]}' (move into Paperclip .pc)`,
    );
  }
}
for (const pcFile of studioPcFiles) {
  const rel = relative(root, pcFile);
  const text = readFileSync(pcFile, 'utf8');
  const stripped = stripCommentsPreservingStrings(text);
  const legacyClassHit = stripped.match(/\bclass\s*:\s*"[^"]*\bdw-[a-zA-Z0-9_-]+/);
  if (legacyClassHit) {
    fail(
      27,
      { rel },
      `Studio .pc file references legacy handwritten class (${legacyClassHit[0]}") — author styles natively in .pc`,
    );
  }
}

// Wall 29 (Phase 5 — Atomic InstalledWorkspace, Organ 2 disk_tx Ownership & Two-Class Preview Separation):
// Enforces:
// 1. `libs/rust/dotwork-server/src/sessions/disk_tx.rs` MUST NOT be reintroduced (all 2PC host
//    journal & crash recovery lives in Organ 2 `dotwork-workspace-store`).
// 2. `legacy_installed_mut_escape_hatch` MUST NOT exist in production `dotwork-server/src/`.
// 3. Retired `set_preview_png_silent` (which mutated Merkle `live_docs` on runtime viewport
//    heartbeats) MUST NOT be reintroduced — Class B runtime captures live in `PreviewCache`.
// 4. Direct `s.designs.push(` bypasses in `sessions/export.rs` MUST stay routed through
//    `crate::mutation::execute_design_catalog_import` (with `#[cfg(test)]` files exempted).
{
  const legacyDiskTx = join(root, 'libs/rust/dotwork-server/src/sessions/disk_tx.rs');
  if (existsSync(legacyDiskTx)) {
    fail(
      29,
      { rel: 'libs/rust/dotwork-server/src/sessions/disk_tx.rs' },
      'retired sessions/disk_tx.rs must not exist (2PC host journal & recovery belong in Organ 2 dotwork-workspace-store)',
    );
  }
  for (const f of all) {
    if (!f.rel.startsWith('libs/rust/dotwork-server/src/') || !f.rel.endsWith('.rs')) continue;
    // Explicit #[cfg(test)] harness exemption (e.g. sessions/tests.rs)
    if (f.rel.endsWith('/tests.rs') || f.rel.includes('/tests/')) continue;
    const stripped = stripCommentsPreservingStrings(f.text);
    // Strip inline `#[cfg(test)] mod tests { ... }` tail if present.
    const prodCode = stripped.split(/#\[\s*cfg\s*\(\s*test\s*\)\s*\]/)[0];
    if (/\blegacy_installed_mut_escape_hatch\b/.test(prodCode)) {
      fail(
        29,
        f,
        'retired Phase 4 escape hatch `legacy_installed_mut_escape_hatch` is forbidden under Wall 29',
      );
    }
    if (/\bset_preview_png_silent\b/.test(prodCode)) {
      fail(
        29,
        f,
        'retired `set_preview_png_silent` is forbidden (Class B runtime captures must use Organ 6 PreviewCache, never mutating Merkle live_docs)',
      );
    }
    if (f.rel === 'libs/rust/dotwork-server/src/sessions/export.rs' && /\bs\.designs\.push\s*\(/.test(prodCode)) {
      fail(
        29,
        f,
        'direct `s.designs.push(...)` bypass in sessions/export.rs is forbidden (route through crate::mutation::execute_design_catalog_import)',
      );
    }
    if (
      f.rel === 'libs/rust/dotwork-server/src/sessions/room_commands.rs' &&
      /\bs\.(?:active_design_id|designs|title)\s*=/.test(prodCode)
    ) {
      fail(
        29,
        f,
        'direct `s.{title,active_design_id,designs} =` bypass in sessions/room_commands.rs is forbidden (route through crate::mutation::apply_*_via_installed)',
      );
    }
    if (
      f.rel === 'libs/rust/dotwork-server/src/history_engine/persist.rs' &&
      /\bfn\s+write_head_atomic\b/.test(prodCode)
    ) {
      fail(
        29,
        f,
        'duplicate CAS head writer `fn write_head_atomic` in history_engine/persist.rs is forbidden (route through Organ 2 dotwork_workspace_store::publish_cas_locked_with_healer)',
      );
    }
  }
}

// Wall 30 (Phase 6 — 27-Surface Privacy Projection Boundary):
// Enforces that production adapters (`session_routes/`, `mcp/`, `live_views.rs`, `channel_routes.rs`,
// `sessions/presence.rs`, `sessions/history.rs`, `sessions/live_draft_read.rs`) never bypass
// `crate::projection::{ReaderAuthorizedGraphView, SessionProjection}` with raw `.refs().clone()`,
// raw `&obs.staging.proposals`, raw `staging: s.staging.clone()`, retired `summarize_active_takes`,
// or public-cache headers on private exploration artifacts.
{
  for (const f of all) {
    if (!f.rel.startsWith('libs/rust/dotwork-server/src/') || !f.rel.endsWith('.rs')) continue;
    if (f.rel.endsWith('/tests.rs') || f.rel.includes('/tests/')) continue;
    if (
      f.rel.startsWith('libs/rust/dotwork-server/src/projection/') ||
      f.rel.startsWith('libs/rust/dotwork-server/src/mutation/') ||
      f.rel.startsWith('libs/rust/dotwork-server/src/history_engine/')
    ) {
      continue;
    }
    const stripped = stripCommentsPreservingStrings(f.text);
    const prodCode = stripped.split(/#\[\s*cfg\s*\(\s*test\s*\)\s*\]/)[0];
    if (/&obs\.staging\.proposals\b/.test(prodCode)) {
      fail(
        30,
        f,
        'raw `&obs.staging.proposals` access is forbidden under Wall 30 (project through SessionProjection / public_only_projection)',
      );
    }
    if (/\bsummarize_active_takes\s*\(/.test(prodCode)) {
      fail(
        30,
        f,
        'retired unprojected `summarize_active_takes(...)` is forbidden under Wall 30 (use SessionProjection::active_takes_and_refs)',
      );
    }
    if (f.rel === 'libs/rust/dotwork-server/src/sessions/presence.rs' && /\bstaging\s*:\s*s\.staging\.clone\s*\(\s*\)/.test(prodCode)) {
      fail(
        30,
        f,
        'raw `staging: s.staging.clone()` in observe_for_window leaks private proposals (use SessionProjection::staging)',
      );
    }
    const isRouteOrMcpAdapter =
      f.rel.startsWith('libs/rust/dotwork-server/src/session_routes/') ||
      f.rel.startsWith('libs/rust/dotwork-server/src/mcp/') ||
      f.rel === 'libs/rust/dotwork-server/src/live_views.rs' ||
      f.rel === 'libs/rust/dotwork-server/src/channel_routes.rs';
    if (isRouteOrMcpAdapter) {
      if (/\.refs\s*\(\s*\)\s*\.clone\s*\(\s*\)/.test(prodCode)) {
        fail(
          30,
          f,
          'raw `.refs().clone()` in route/MCP adapter bypasses ReaderAuthorizedGraphView (Wall 30)',
        );
      }
      if (/\bh\.beats\s*\(\s*\)/.test(prodCode) || /\.history\s*\(\s*\)\s*\.beats\s*\(\s*\)/.test(prodCode)) {
        fail(
          30,
          f,
          'raw unprojected `.beats()` access in route/MCP adapter bypasses ReaderAuthorizedGraphView (Wall 30)',
        );
      }
      if (
        f.rel === 'libs/rust/dotwork-server/src/session_routes/sources_and_pc.rs' &&
        /fn\s+get_exploration_artifact[\s\S]{0,900}max-age=/.test(prodCode)
      ) {
        fail(
          30,
          f,
          'get_exploration_artifact must emit `Cache-Control: private, no-store` via cache_control_for_artifact(false) (Wall 30)',
        );
      }
      if (
        f.rel === 'libs/rust/dotwork-server/src/session_routes/ws_routes.rs' &&
        /serde_json::to_string\s*\(\s*&ev\s*\)/.test(prodCode)
      ) {
        fail(
          30,
          f,
          'raw `serde_json::to_string(&ev)` in ws_routes.rs leaks unprojected SessionEvents (project via project_event_for_public / project_event_for_reader — Wall 30)',
        );
      }
      if (
        f.rel === 'libs/rust/dotwork-server/src/channel_routes.rs' &&
        /"payload"\s*:\s*event\.payload\b/.test(prodCode)
      ) {
        fail(
          30,
          f,
          'raw `"payload": event.payload` in channel_routes.rs leaks unprojected channel events (project via project_event_for_reader — Wall 30)',
        );
      }
    }
    if (f.rel === 'libs/rust/dotwork-server/src/sessions/history.rs' && /\.refs\s*\(\s*\)\s*\.clone\s*\(\s*\)/.test(prodCode)) {
      fail(
        30,
        f,
        'raw `.refs().clone()` in sessions/history.rs leaks private/hidden refs (use SessionProjection::active_takes_and_refs)',
      );
    }
  }
}

// Wall 31 (Phase 7 — Incremental Shrink-Only LOC Ratchet across Decomposed Server & Client Organs):
// Locks hard line-count ceilings on physically decomposed organ modules so monoliths
// (`sessions/mod.rs` 6,074 LOC, `sessions/live_draft.rs` 5,926 LOC, `libs/vite/src/index.ts` 1,727 LOC)
// can never silently regrow.
{
  const RETIRED_MONOLITHS = [
    ['libs/rust/dotwork-server/src/sessions/live_draft.rs', 'sessions/live_draft/{mod,read,hydrate,disk,keep}.rs'],
    ['libs/rust/dotwork-server/src/sessions/pc_live.rs', 'sessions/pc_live/{mod,compile,disk_watch,graph_ops,streaming,engines_and_code}.rs'],
    ['libs/rust/dotwork-server/src/sessions/room_commands.rs', 'sessions/room_commands/{mod,threads,dispatch,mutations}.rs'],
    ['libs/rust/dotwork-server/src/session_routes/sources_and_pc.rs', 'session_routes/sources_and_pc/{mod,pc_routes,draft_routes,surface_and_standards,room_and_exploration}.rs'],
    ['libs/rust/dotwork-server/src/channel_routes.rs', 'channel_routes/{mod,driver,commands,http}.rs'],
  ];
  for (const [rel, replacement] of RETIRED_MONOLITHS) {
    if (existsSync(join(root, rel))) {
      fail(31, { rel }, `retired monolith ${rel} must not be reintroduced (use ${replacement})`);
    }
  }
  const WALL_31_LOC_CEILINGS = {
    'libs/rust/dotwork-server/src/sessions/mod.rs': 1500,
    'libs/rust/dotwork-server/src/sessions/types.rs': 1250,
    'libs/rust/dotwork-server/src/sessions/open.rs': 1250,
    'libs/rust/dotwork-server/src/sessions/disk_sync.rs': 1600,
    'libs/rust/dotwork-server/src/sessions/snapshot.rs': 1000,
    'libs/rust/dotwork-server/src/sessions/live_draft/mod.rs': 1300,
    'libs/rust/dotwork-server/src/sessions/live_draft/read.rs': 750,
    'libs/rust/dotwork-server/src/sessions/live_draft/hydrate.rs': 1100,
    'libs/rust/dotwork-server/src/sessions/live_draft/disk.rs': 1700,
    'libs/rust/dotwork-server/src/sessions/live_draft/keep.rs': 1850,
    'libs/rust/dotwork-server/src/sessions/pc_live/mod.rs': 400,
    'libs/rust/dotwork-server/src/sessions/pc_live/compile.rs': 1100,
    'libs/rust/dotwork-server/src/sessions/pc_live/disk_watch.rs': 1120,
    'libs/rust/dotwork-server/src/sessions/pc_live/graph_ops.rs': 1050,
    'libs/rust/dotwork-server/src/sessions/pc_live/streaming.rs': 900,
    'libs/rust/dotwork-server/src/sessions/pc_live/engines_and_code.rs': 560,
    'libs/rust/dotwork-server/src/sessions/room_commands/mod.rs': 50,
    'libs/rust/dotwork-server/src/sessions/room_commands/threads.rs': 650,
    'libs/rust/dotwork-server/src/sessions/room_commands/dispatch.rs': 800,
    'libs/rust/dotwork-server/src/sessions/room_commands/mutations.rs': 920,
    'libs/rust/dotwork-server/src/session_routes/sources_and_pc/mod.rs': 200,
    'libs/rust/dotwork-server/src/session_routes/sources_and_pc/draft_routes.rs': 560,
    'libs/rust/dotwork-server/src/session_routes/sources_and_pc/pc_routes.rs': 750,
    'libs/rust/dotwork-server/src/session_routes/sources_and_pc/surface_and_standards.rs': 860,
    'libs/rust/dotwork-server/src/session_routes/sources_and_pc/room_and_exploration.rs': 900,
    'libs/rust/dotwork-server/src/channel_routes/mod.rs': 450,
    'libs/rust/dotwork-server/src/channel_routes/http.rs': 460,
    'libs/rust/dotwork-server/src/channel_routes/driver.rs': 750,
    'libs/rust/dotwork-server/src/channel_routes/commands.rs': 1120,
    'libs/rust/dotwork-server/src/history_engine/store.rs': 4060,
    'libs/rust/dotwork-server/src/history_engine/persist.rs': 1150,
    'libs/rust/dotwork-server/src/projection/surfaces.rs': 350,
    'libs/rust/dotwork-server/src/projection/outbox.rs': 450,
    'libs/rust/dotwork-server/src/projection/graph_view.rs': 150,
    'libs/rust/dotwork-server/src/mutation/coordinator.rs': 450,
    'libs/rust/dotwork-server/src/mutation/planners.rs': 450,
    'libs/vite/src/index.ts': 560,
    'libs/vite/src/hmrRouter.ts': 500,
    'libs/vite/src/overlayBridge.ts': 380,
    'libs/vite/src/htmlInjector.ts': 300,
    'libs/vite/src/moduleCompiler.ts': 280,
    'libs/vite/src/depGraph.ts': 150,
    'libs/vite/src/stage.ts': 520,
    'libs/bundler-core/src/sseTransport.ts': 200,
    'libs/live-bar/src/liveBarState.ts': 150,
    'libs/live-bar/src/LiveDesignBarApp.ts': 2560,
    'libs/studio/src/session/stagingProjector.ts': 340,
  };
  const isFullServerRepo = existsSync(join(root, 'libs/rust/dotwork-server/Cargo.toml'));
  for (const [relPath, maxLoc] of Object.entries(WALL_31_LOC_CEILINGS)) {
    const absPath = join(root, relPath);
    if (!existsSync(absPath)) {
      if (isFullServerRepo) {
        fail(
          31,
          { rel: relPath },
          'registered Wall 31 organ module is missing (update WALL_31_LOC_CEILINGS explicitly when refactoring file layout)',
        );
      }
      continue;
    }
    const loc = readFileSync(absPath, 'utf8').split('\n').length;
    if (loc > maxLoc) {
      fail(
        31,
        { rel: relPath },
        `exceeds Wall 31 shrink-only LOC ceiling (${loc} > ${maxLoc} LOC) — keep organ modules decomposed`,
      );
    }
  }
}

if (broken.length > 0) {
  console.error(
    `The walls are broken in ${broken.length} place${broken.length === 1 ? '' : 's'}:\n` +
      broken.map((b) => '  ' + b).join('\n'),
  );
  process.exit(1);
}

console.log(`The walls hold: ${all.length} files checked across ${TARGET_ROOTS.length} web packages (walls 1–27, 29–31).`);

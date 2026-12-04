// Mechanical wall enforcer for Dotwork architecture (modeled on Unplug's scripts/check-walls.mjs).
// Run: node scripts/check-walls.mjs

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { dirname, join, relative, resolve } from 'node:path';

const root = resolve(import.meta.dirname, '..');

const TARGET_ROOTS = [
  'packages/machine',
  'packages/stage-protocol',
  'packages/particle-shapes',
  'packages/particle-host',
  'packages/render-host',
  'packages/dotwork-ui',
  'apps/dotwork',
];

function walkFiles(dir) {
  if (!existsSync(dir)) return [];
  return readdirSync(dir).flatMap((name) => {
    if (name === 'node_modules' || name === 'dist' || name === '.git') return [];
    const full = join(dir, name);
    if (statSync(full).isDirectory()) return walkFiles(full);
    return /\.(ts|tsx|js|mjs|cjs|css)$/.test(name) ? [full] : [];
  });
}

function parseFile(path) {
  const rel = relative(root, path);
  const text = readFileSync(path, 'utf8');
  const code = text.replace(/\/\/.*$/gm, '').replace(/\/\*[\s\S]*?\*\//g, '');
  const imports = [];
  const re = /^\s*(import|export)\s+(type\s+)?[^'"]*?from\s+['"]([^'"]+)['"]|^\s*import\s+['"]([^'"]+)['"]|import\(\s*['"]([^'"]+)['"]\s*\)/gm;
  for (const m of text.matchAll(re)) {
    const spec = m[3] ?? m[4] ?? m[5];
    const typeOnly = Boolean(m[2]);
    const target = spec.startsWith('.') ? relative(root, resolve(dirname(path), spec)) : spec;
    imports.push({ spec, target, typeOnly });
  }
  const pkgRoot = TARGET_ROOTS.find((r) => rel.startsWith(r + '/')) ?? null;
  return { rel, text, code, imports, pkgRoot };
}

const all = TARGET_ROOTS.flatMap((r) => walkFiles(join(root, r))).map(parseFile);
const broken = [];
const fail = (wall, file, why) => broken.push(`wall ${wall}  ${file.rel}: ${why}`);

const isSrc = (f) => f.pkgRoot && f.rel.startsWith(f.pkgRoot + '/src/');

for (const f of all) {
  if (!isSrc(f)) continue;

  // Wall 1: packages/particle-shapes is standalone / repo-extractable
  if (f.pkgRoot === 'packages/particle-shapes') {
    for (const imp of f.imports) {
      if (
        imp.spec.startsWith('@dotwork/') ||
        imp.spec.startsWith('@findinglight/') ||
        imp.target.startsWith('apps/') ||
        (imp.target.startsWith('packages/') && !imp.target.startsWith('packages/particle-shapes/'))
      ) {
        fail(1, f, `particle-shapes imports ${imp.spec} (must stand alone)`);
      }
    }
  }

  // Wall 2: packages/machine is generic; immer ONLY in packages/machine
  if (f.pkgRoot === 'packages/machine') {
    for (const imp of f.imports) {
      if (
        imp.spec.startsWith('@dotwork/') ||
        imp.spec.startsWith('@findinglight/') ||
        imp.target.startsWith('apps/') ||
        (imp.target.startsWith('packages/') && !imp.target.startsWith('packages/machine/'))
      ) {
        fail(2, f, `machine imports ${imp.spec} (must be generic)`);
      }
    }
  } else {
    for (const imp of f.imports) {
      if (imp.spec === 'immer') {
        fail(2, f, 'imports immer outside packages/machine');
      }
    }
  }

  // Wall 3: stage-protocol is zero-dependency neutral contract; ONLY particle-host may import particle-shapes;
  // particle-host and render-host are production-pure and render-host does not depend on particle-host
  if (f.pkgRoot === 'packages/stage-protocol') {
    for (const imp of f.imports) {
      if (
        imp.spec.startsWith('@dotwork/') ||
        imp.spec.startsWith('@findinglight/') ||
        imp.spec === 'react' ||
        imp.spec === 'react-dom' ||
        imp.target.startsWith('apps/') ||
        (imp.target.startsWith('packages/') && !imp.target.startsWith('packages/stage-protocol/'))
      ) {
        fail(3, f, `stage-protocol imports ${imp.spec} (must remain zero-dependency wire contract)`);
      }
    }
  } else if (f.pkgRoot === 'packages/particle-host' || f.pkgRoot === 'packages/render-host') {
    for (const imp of f.imports) {
      const badPkg =
        imp.spec === 'react' ||
        imp.spec === 'react-dom' ||
        imp.spec.startsWith('@dotwork/machine') ||
        imp.spec.startsWith('@dotwork/ui') ||
        imp.target.startsWith('apps/');
      if (badPkg) fail(3, f, `${f.pkgRoot.replace('packages/', '')} imports ${imp.spec} (must stay production-pure)`);
      if (
        f.pkgRoot === 'packages/render-host' &&
        (imp.spec.startsWith('@dotwork/particle-shapes') ||
          imp.target.startsWith('packages/particle-shapes/') ||
          imp.spec.startsWith('@dotwork/particle-host') ||
          imp.target.startsWith('packages/particle-host/'))
      ) {
        fail(3, f, `render-host imports ${imp.spec} (must depend only on @dotwork/stage-protocol)`);
      }
    }
  } else if (f.pkgRoot !== 'packages/particle-shapes') {
    for (const imp of f.imports) {
      if (imp.spec.startsWith('@dotwork/particle-shapes') || imp.target.startsWith('packages/particle-shapes/')) {
        fail(3, f, `imports particle-shapes directly (${imp.spec}); go through @dotwork/particle-host`);
      }
    }
  }

  // Wall 4 & 5: packages/dotwork-ui is pure, dumb, and primitives never import views
  if (f.pkgRoot === 'packages/dotwork-ui' && !f.rel.endsWith('.css')) {
    for (const imp of f.imports) {
      if (imp.spec.startsWith('@dotwork/machine') || imp.target.startsWith('apps/')) {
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
    if (f.rel.startsWith('packages/dotwork-ui/src/primitives/')) {
      for (const imp of f.imports) {
        if (imp.target.startsWith('packages/dotwork-ui/src/views/')) {
          fail(5, f, `primitive imports view ${imp.target}`);
        }
      }
    }
  }

  // Walls 5–10 inside apps/dotwork/src/
  if (f.pkgRoot === 'apps/dotwork') {
    if (f.rel.endsWith('.css')) {
      fail(5, f, 'apps/dotwork has CSS of its own; all styling belongs in packages/dotwork-ui');
      continue;
    }

    const isContainer = f.rel.startsWith('apps/dotwork/src/containers/');
    const isHooks = f.rel === 'apps/dotwork/src/app/hooks.ts';
    const isMain = f.rel === 'apps/dotwork/src/main.tsx';
    const isEngine = /^apps\/dotwork\/src\/domains\/[^/]+\/(engine|loader)\.ts$/.test(f.rel);
    const domainMatch = f.rel.match(/^apps\/dotwork\/src\/domains\/([^/]+)\//);
    const domainName = domainMatch ? domainMatch[1] : null;
    const isPureDomainFile =
      Boolean(domainName && !isEngine) ||
      (f.rel.startsWith('apps/dotwork/src/app/') && !isHooks);

    // Wall 5: single UI front door
    for (const imp of f.imports) {
      if (imp.target.startsWith('packages/dotwork-ui/src/')) {
        fail(5, f, `deep import into dotwork-ui (${imp.spec}); use @dotwork/ui`);
      }
    }

    // Wall 6: no cross-domain sideways imports
    if (domainName) {
      for (const imp of f.imports) {
        const m = imp.target.match(/^apps\/dotwork\/src\/domains\/([^/]+)\//);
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

    // Wall 8: one writer per top-level state key in domain reducers (assignments, deletes, array mutators, Object.assign)
    if (domainName && f.rel === `apps/dotwork/src/domains/${domainName}/reducer.ts`) {
      for (const line of f.code.split('\n')) {
        for (const m of line.matchAll(/\bdraft\.([a-zA-Z]+)\b/g)) {
          const target = m[1];
          if (target === domainName) continue;
          const mutates =
            new RegExp(`\\bdraft\\.${target}(\\.[\\w.]+|\\[[^\\]]+\\])*\\s*(=[^=]|\\+\\+|--)`).test(line) ||
            new RegExp(`\\bdelete\\s+draft\\.${target}\\b`).test(line) ||
            new RegExp(`\\bdraft\\.${target}(\\.[\\w.]+)*\\.(push|pop|shift|unshift|splice|sort|reverse)\\(`).test(line) ||
            new RegExp(`Object\\.assign\\(\\s*draft\\.${target}\\b`).test(line);
          if (mutates) {
            fail(8, f, `reducer for '${domainName}' mutates draft.${target}`);
          }
        }
      }
    }

    // Wall 9: stateless containers ONLY use machine hooks; no effects, no fetch, no engines
    if (!isContainer && !isHooks && /\b(useSelector|useDispatch|useDotwork|useSend)\b/.test(f.code)) {
      fail(9, f, 'uses machine React hooks outside apps/dotwork/src/containers/');
    }
    if (isContainer) {
      for (const m of f.code.matchAll(/\buse(Effect|LayoutEffect|Reducer)\b/g)) {
        fail(9, f, `container uses ${m[0]}`);
      }
      if (/\bfetch\(/.test(f.code)) fail(9, f, 'container calls fetch()');
      for (const imp of f.imports) {
        if (/domains\/[^/]+\/engine\.ts$/.test(imp.target)) {
          fail(9, f, `container imports engine ${imp.target}`);
        }
      }
    }

    // Wall 10: engines own effects & truth of origin; one createMachine in main.tsx
    if (!isMain && /\bcreateMachine\(/.test(f.code)) {
      fail(10, f, 'calls createMachine() outside apps/dotwork/src/main.tsx');
    }
    if (isEngine) {
      if (domainName !== 'window' && /dispatch\(\s*\{\s*type:\s*['"]ui\//.test(f.code)) {
        fail(10, f, 'non-window engine dispatches a ui/* event');
      }
      if (/\.catch\(\s*\(\s*\)\s*=>\s*(\{\s*\}|undefined|void 0)\s*\)|catch\s*(\([^)]*\))?\s*\{\s*\}/.test(f.code)) {
        fail(10, f, 'swallows error in empty catch (Unplug Rule 5)');
      }
      // Wall 12 (SRP & Truth-of-Origin): an engine may ONLY dispatch events in its own domain namespace
      // (window engine may also dispatch ui/* for physical keyboard acts)
      if (f.rel.endsWith('/engine.ts') && domainName) {
        for (const m of f.code.matchAll(/dispatch\(\s*\{[\s\S]{0,160}?\btype:\s*['"]([a-z]+)\/([A-Za-z]+)['"]/g)) {
          const ns = m[1];
          const allowed = ns === domainName || (domainName === 'window' && ns === 'ui');
          if (!allowed) {
            fail(12, f, `engine '${domainName}' dispatches '${ns}/${m[2]}' (must only dispatch '${domainName}/*')`);
          }
        }
      }
    }
  }
}

// Wall 11 (Unplug loop.md Rule 3): every event declared in domains/*/events.ts has a dispatcher AND a reader
const dotworkSrc = all.filter((f) => f.pkgRoot === 'apps/dotwork' && isSrc(f));
const eventFiles = dotworkSrc.filter((f) => /domains\/[^/]+\/events\.ts$/.test(f.rel));
const dispatchSources = dotworkSrc.filter(
  (f) => !/domains\/[^/]+\/(events|reducer)\.ts$/.test(f.rel) && f.rel !== 'apps/dotwork/src/app/events.ts',
);
const eventReaders = dotworkSrc.filter((f) => /domains\/[^/]+\/(reducer|engine)\.ts$/.test(f.rel));

for (const ef of eventFiles) {
  const types = [...new Set([...ef.code.matchAll(/\btype:\s*'([a-z]+\/[A-Za-z]+)'/g)].map((m) => m[1]))];
  for (const t of types) {
    const quoted = `'${t}'`;
    const dispatched = dispatchSources.some((f) =>
      f.code.split('\n').some((line) => /\btype:/.test(line) && line.includes(quoted)),
    );
    const read = eventReaders.some((f) =>
      new RegExp(`(case|===|==)\\s*${quoted.replace('/', '\\/')}`).test(f.code),
    );
    if (!dispatched) fail(11, ef, `event ${t} is declared but never dispatched anywhere in src/`);
    if (!read) fail(11, ef, `event ${t} is declared but never read by any reducer or engine`);
  }
}

if (broken.length > 0) {
  console.error(
    `The walls are broken in ${broken.length} place${broken.length === 1 ? '' : 's'}:\n` +
      broken.map((b) => '  ' + b).join('\n'),
  );
  process.exit(1);
}

console.log(`The walls hold: ${all.length} files checked across ${TARGET_ROOTS.length} packages/apps (walls 1–12).`);

#!/usr/bin/env node
/**
 * Prism UI `catalog/catalog.json` -> Paperclip declaration-only `.pc` generator.
 *
 * Emits zero-runtime, declaration-only Paperclip components (`component` + `script(...)`,
 * no `render` block) for 100% of the cataloged parts in `fourthplaces/prism-ui`:
 *   - Maps `entry: "root"` -> `@fourthplaces/prism-ui`, `entry: "charts"` -> `@fourthplaces/prism-ui/charts`
 *   - Uses `styleMode: "wrapper"` (zero wrapper unless outer `style` is applied at call site)
 *   - Tags React Aria collection items with `provenanceMode: "attr"` (never wrapped in `<span>`)
 *   - Tags headless trigger/provider components with `provenanceMode: "none"`
 *   - Maps `slots` with `kind: "text"` -> typed `string` props (with `@inline` on primary text)
 *   - Maps `slots` with `kind: "parts" | "any"` -> `prop <name>?: slot` (with `@accepts` & `@reveal`)
 *   - Maps scalar/enum/icon/array design props into Paperclip's Portable TypeScript-Lite Core
 *     (zero `any`); omits host-only `webOnly` / `action` / `logic` / `render` / hyphenated `aria-*`
 *     props since callers get full native `Partial<React.ComponentProps<typeof Comp>>` via named
 *     instance prop bags.
 *
 * Usage:
 *   node scripts/prism-catalog-to-pc.mjs <path/to/catalog.json> --out <path/to/prism.pc>
 */
import fs from 'node:fs';
import path from 'node:path';

const REACT_ARIA_COLLECTION_ITEMS = new Set([
  'SelectItem',
  'ComboBoxItem',
  'ComboBoxSection',
  'MenuItem',
  'MenuSection',
  'MenuSeparator',
  'ListBoxItem',
  'MultiSelectItem',
  'MultiSelectSection',
  'BoxSelectItem',
  'SegmentedControlItem',
  'Tab',
  'TabList',
  'TabPanel',
  'DocumentTab',
  'DocumentTabList',
  'TreeRow',
  'TreeHighlight',
  'Breadcrumb',
  'ButtonGroupItem',
  'CarouselItem',
  'FilterChip',
  'ToolbarGroup',
  'ToolbarSeparator',
  'Radio',
]);

const HEADLESS_PROVIDERS = new Set([
  'DialogTrigger',
  'PopoverTrigger',
  'MenuTrigger',
  'TooltipTrigger',
  'KeyCommandsProvider',
  'PrismTheme',
]);

const TRAPS_FOCUS_PARTS = new Set([
  'Button',
  'ButtonLink',
  'IconButton',
  'CloseButton',
  'CopyButton',
  'LinkButton',
  'SocialButton',
  'Badge',
  'Chip',
  'FilterChip',
  'DeltaChip',
  'CitationPill',
  'Status',
  'Kbd',
  'Tag',
]);

const OVERLAY_REVEAL_MAP = {
  Dialog: { prop: 'isOpen', value: true },
  AlertDialog: { prop: 'isOpen', value: true },
  Drawer: { prop: 'isOpen', value: true },
  Popover: { prop: 'isOpen', value: true },
  SettingsModal: { prop: 'isOpen', value: true },
  CommandMenu: { prop: 'isOpen', value: true },
};

const DESIGN_ROLES = new Set(['content', 'config', 'state', 'data']);

function isSafeIdent(name) {
  return typeof name === 'string' && /^[A-Za-z_][A-Za-z0-9_]*$/.test(name);
}

function escapeDoc(str) {
  return String(str ?? '')
    .replace(/\*\//g, '* /')
    .replace(/\r?\n+/g, ' ')
    .trim();
}

function formatStringLiteral(s) {
  return JSON.stringify(String(s));
}

function stripPrismPrefix(id) {
  return String(id).replace(/^prism\//, '');
}

/**
 * Map a Prism catalog prop into Paperclip's Portable Core `(typeExpr, defaultExpr, whereClause)`
 * or return `null` for host-runtime-only types (`Set`, `Iterable`, `Date`, `Key`, `Intl`, etc.)
 * which stay strongly typed on `props.<namedInstance>` (`Partial<React.ComponentProps<typeof Comp>>`).
 */
function mapPropType(pr) {
  const role = pr.role;
  if (!DESIGN_ROLES.has(role)) return null;
  if (!isSafeIdent(pr.name)) return null;

  const rawType = String(pr.type ?? '').trim();
  const options = Array.isArray(pr.options) ? pr.options : null;
  const hasDefault = pr.default !== undefined && pr.default !== null;

  // 1. IconComponent (`kind: "icon"`)
  if (pr.kind === 'icon' || rawType === 'IconComponent' || rawType === 'IconComponent | null') {
    return {
      pcType: 'asset',
      pcDefault: null,
      where: null,
      extraTag: '@control("icon")',
    };
  }

  // 2. String-literal enum options
  if (options && options.length > 0 && options.every((o) => typeof o === 'string')) {
    const dedup = [...new Set(options)];
    const pcType = dedup.map(formatStringLiteral).join(' | ');
    const pcDefault =
      hasDefault && typeof pr.default === 'string' && dedup.includes(pr.default)
        ? formatStringLiteral(pr.default)
        : null;
    return { pcType, pcDefault, where: null, extraTag: null };
  }

  // 3. Integer options (e.g. headingLevel: [1, 2, 3, 4, 5, 6])
  if (options && options.length > 0 && options.every((o) => Number.isInteger(o))) {
    const min = Math.min(...options);
    const max = Math.max(...options);
    const pcDefault =
      hasDefault && Number.isInteger(pr.default) && options.includes(pr.default)
        ? String(pr.default)
        : null;
    return { pcType: 'int', pcDefault, where: `where { min: ${min}, max: ${max}, step: 1 }`, extraTag: null };
  }

  // 4. Primitives & Portable Core arrays/tuples
  if (rawType === 'boolean') {
    return {
      pcType: 'bool',
      pcDefault: hasDefault && typeof pr.default === 'boolean' ? String(pr.default) : null,
      where: null,
      extraTag: null,
    };
  }
  if (rawType === 'string' || rawType === 'string | null') {
    return {
      pcType: 'string',
      pcDefault: hasDefault && typeof pr.default === 'string' ? formatStringLiteral(pr.default) : null,
      where: null,
      extraTag: null,
    };
  }
  if (rawType === 'number' || rawType === 'number | null') {
    return {
      pcType: 'number',
      pcDefault: hasDefault && typeof pr.default === 'number' && Number.isFinite(pr.default) ? String(pr.default) : null,
      where: null,
      extraTag: null,
    };
  }
  if (rawType === 'string[]' || rawType === 'readonly string[]') {
    return { pcType: 'string[]', pcDefault: null, where: null, extraTag: null };
  }
  if (rawType === 'number[]' || rawType === 'readonly number[]') {
    return { pcType: 'number[]', pcDefault: null, where: null, extraTag: null };
  }
  if (rawType === '[number, number]') {
    return { pcType: '[number, number]', pcDefault: null, where: null, extraTag: null };
  }
  if (rawType === '[string, string]' || rawType === 'readonly [start: string, end: string]') {
    return { pcType: '[string, string]', pcDefault: null, where: null, extraTag: null };
  }

  // Host-opaque types (Date, Set, Iterable, Key, Intl.NumberFormatOptions, complex generics)
  // are intentionally omitted from `.pc` and remain 100% natively typed on `props.<instance>`.
  return null;
}

export function generatePrismPc(catalog) {
  const parts = Array.isArray(catalog.parts) ? catalog.parts : [];
  const version = catalog.version ?? 'unknown';
  const library = catalog.library ?? '@fourthplaces/prism-ui';

  const lines = [
    `// Auto-generated from ${library} v${version} catalog.json (${parts.length} parts).`,
    '// Declaration-only Paperclip interface: zero runtime files emitted; caller sites emit direct ES imports.',
    'target html',
    '',
  ];

  const stats = {
    totalParts: parts.length,
    rootParts: 0,
    chartParts: 0,
    emittedProps: 0,
    emittedTextSlots: 0,
    emittedPartSlots: 0,
    skippedHostProps: 0,
    attrProvenanceParts: 0,
    headlessParts: 0,
  };

  const sortedParts = [...parts].sort((a, b) => a.name.localeCompare(b.name));

  for (const part of sortedParts) {
    const name = part.name;
    if (!isSafeIdent(name)) continue;

    const pkgSrc = part.entry === 'charts' ? `${library}/charts` : library;
    if (part.entry === 'charts') stats.chartParts++;
    else stats.rootParts++;

    const provenanceMode = HEADLESS_PROVIDERS.has(name)
      ? 'none'
      : REACT_ARIA_COLLECTION_ITEMS.has(name)
        ? 'attr'
        : 'wrapper';
    if (provenanceMode === 'attr') stats.attrProvenanceParts++;
    if (provenanceMode === 'none') stats.headlessParts++;

    const slots = Array.isArray(part.slots) ? part.slots : [];
    const primaryTextSlot = slots.find((s) => s.kind === 'text' && isSafeIdent(s.name));

    const docTags = [];
    if (part.summary) docTags.push(escapeDoc(part.summary));
    if (part.area) docTags.push(`@group("${escapeDoc(part.area)}")`);
    if (part.status === 'deprecated') docTags.push('@deprecated');
    if (TRAPS_FOCUS_PARTS.has(name)) docTags.push('@trapsFocus');
    if (primaryTextSlot) docTags.push(`@treeLabel(${primaryTextSlot.name})`);
    if (Array.isArray(part.placement?.parents) && part.placement.parents.length > 0) {
      const parents = part.placement.parents.map(stripPrismPrefix).filter(isSafeIdent);
      if (parents.length > 0) docTags.push(`@parent(${parents.join(', ')})`);
    }
    docTags.push('@editableStyleGroups("layout", "spacing", "sizing")');

    lines.push(`/** ${docTags.join(' ')} */`);
    lines.push(`public component ${name} {`);

    const scriptArgs = [
      `src: ${formatStringLiteral(pkgSrc)}`,
      `target: "react"`,
      `name: ${formatStringLiteral(name)}`,
      `styleMode: "wrapper"`,
    ];
    if (provenanceMode !== 'wrapper') {
      scriptArgs.push(`provenanceMode: ${formatStringLiteral(provenanceMode)}`);
    }
    lines.push(`  script(${scriptArgs.join(', ')})`);

    const emittedNames = new Set();

    // 1. Emit text slots as typed string props (with @inline on the primary text slot)
    let inlineAssigned = false;
    for (const sl of slots) {
      if (!isSafeIdent(sl.name) || emittedNames.has(sl.name)) continue;
      if (sl.kind === 'text') {
        emittedNames.add(sl.name);
        stats.emittedTextSlots++;
        const tags = [];
        if (sl.doc) tags.push(escapeDoc(sl.doc));
        if (!inlineAssigned) {
          tags.push('@inline');
          inlineAssigned = true;
        }
        if (tags.length > 0) lines.push(`  /** ${tags.join(' ')} */`);
        const opt = sl.isRequired ? '' : '?';
        lines.push(`  prop ${sl.name}${opt}: string`);
      }
    }

    // 2. Emit design-relevant props (content, config, state, portable data)
    for (const pr of part.props ?? []) {
      if (!isSafeIdent(pr.name) || emittedNames.has(pr.name)) {
        stats.skippedHostProps++;
        continue;
      }
      const mapped = mapPropType(pr);
      if (!mapped) {
        stats.skippedHostProps++;
        continue;
      }
      emittedNames.add(pr.name);
      stats.emittedProps++;
      const tags = [];
      if (pr.doc) tags.push(escapeDoc(pr.doc));
      if (pr.role === 'state') tags.push('@state');
      if (mapped.extraTag) tags.push(mapped.extraTag);
      if (tags.length > 0) lines.push(`  /** ${tags.join(' ')} */`);

      const opt = pr.isRequired && mapped.pcDefault === null ? '' : '?';
      const defPart = mapped.pcDefault !== null ? ` = ${mapped.pcDefault}` : '';
      const wherePart = mapped.where ? ` ${mapped.where}` : '';
      lines.push(`  prop ${pr.name}${opt}: ${mapped.pcType}${defPart}${wherePart}`);
    }

    // 3. Emit part/any slots as `prop <name>?: slot`
    const overlayReveal = OVERLAY_REVEAL_MAP[name];
    for (const sl of slots) {
      if (!isSafeIdent(sl.name) || emittedNames.has(sl.name)) continue;
      if (sl.kind !== 'text') {
        emittedNames.add(sl.name);
        stats.emittedPartSlots++;
        const tags = [];
        if (sl.doc) tags.push(escapeDoc(sl.doc));
        if (Array.isArray(sl.accepts) && sl.accepts.length > 0) {
          const accepts = sl.accepts.map(stripPrismPrefix).filter(isSafeIdent);
          if (accepts.length > 0) tags.push(`@accepts(${accepts.join(', ')})`);
        }
        if (overlayReveal && (sl.name === 'children' || sl.name === 'footer')) {
          tags.push(`@reveal(ancestor: ${name}, prop: ${overlayReveal.prop}, value: ${overlayReveal.value})`);
        }
        if (tags.length > 0) lines.push(`  /** ${tags.join(' ')} */`);
        lines.push(`  prop ${sl.name}?: slot`);
      }
    }

    lines.push('}');
    lines.push('');
  }

  return { source: lines.join('\n'), stats };
}

function camelTokenName(group, key) {
  if (group === 'space' && /^s[0-9H]/.test(key)) return key;
  return `${group}${key.charAt(0).toUpperCase()}${key.slice(1)}`;
}

export function generatePrismScaleTokensPc(tokensJson) {
  const lines = [
    '// Auto-generated Prism UI v1.0 scale tokens from tokens/tokens.json (W3C DTCG 2025.10).',
    '// Target-agnostic (`target any`): usable in Web CSS, SwiftUI, and Jetpack Compose.',
    '',
  ];
  let count = 0;
  const groups = [
    'space',
    'radius',
    'font',
    'text',
    'control',
    'touchTarget',
    'layout',
    'fieldWidth',
    'motion',
    'cornerShape',
  ];

  const emitEntry = (group, key, entry) => {
    if (!entry || typeof entry !== 'object' || key.startsWith('$')) return;
    if (!('$value' in entry)) {
      for (const [subKey, subVal] of Object.entries(entry)) {
        if (!subKey.startsWith('$')) {
          emitEntry(group, `${key}${subKey.charAt(0).toUpperCase()}${subKey.slice(1)}`, subVal);
        }
      }
      return;
    }
    const type = entry.$type;
    const val = entry.$value;
    const name = camelTokenName(group, key);
    if (!isSafeIdent(name)) return;

    let pcVal = null;
    if (type === 'dimension' && val && typeof val === 'object' && typeof val.value === 'number') {
      pcVal = `${val.value}${val.unit ?? 'px'}`;
    } else if (type === 'duration' && val && typeof val === 'object' && typeof val.value === 'number') {
      pcVal = `${val.value}${val.unit ?? 'ms'}`;
    } else if (type === 'fontWeight' && typeof val === 'number') {
      pcVal = String(val);
    } else if (type === 'number' && typeof val === 'number') {
      pcVal = String(val);
    } else if (type === 'fontFamily' && Array.isArray(val) && val.length > 0) {
      const stack = val
        .map((f) => (/\s/.test(String(f)) ? `"${String(f)}"` : String(f)))
        .join(', ');
      pcVal = JSON.stringify(stack);
    } else if (type === 'cubicBezier' && Array.isArray(val) && val.length === 4) {
      pcVal = JSON.stringify(`cubic-bezier(${val.join(', ')})`);
    }

    if (pcVal !== null) {
      if (entry.$description) {
        lines.push(`/** ${escapeDoc(entry.$description)} */`);
      }
      lines.push(`public token ${name} = ${pcVal}`);
      count++;
    }
  };

  for (const group of groups) {
    const section = tokensJson[group];
    if (!section || typeof section !== 'object') continue;
    lines.push(`// ── ${group} ──`);
    for (const [k, v] of Object.entries(section)) {
      emitEntry(group, k, v);
    }
    lines.push('');
  }

  return { source: lines.join('\n'), count };
}

function main() {
  const args = process.argv.slice(2);
  let inputPath = null;
  let outPath = null;
  let tokensJsonPath = null;
  let tokensOutPath = null;
  for (let i = 0; i < args.length; i++) {
    if (args[i] === '--out' && args[i + 1]) {
      outPath = args[++i];
    } else if (args[i] === '--tokens-json' && args[i + 1]) {
      tokensJsonPath = args[++i];
    } else if (args[i] === '--tokens-out' && args[i + 1]) {
      tokensOutPath = args[++i];
    } else if (!args[i].startsWith('-')) {
      inputPath = args[i];
    }
  }
  if (!inputPath && !tokensJsonPath) {
    console.error(
      'Usage: node scripts/prism-catalog-to-pc.mjs <catalog.json> [--out prism.pc] [--tokens-json tokens.json --tokens-out prism-scales.pc]',
    );
    process.exit(1);
  }
  if (inputPath) {
    const raw = fs.readFileSync(inputPath, 'utf8');
    const catalog = JSON.parse(raw);
    const { source, stats } = generatePrismPc(catalog);
    if (outPath) {
      fs.mkdirSync(path.dirname(path.resolve(outPath)), { recursive: true });
      fs.writeFileSync(outPath, source, 'utf8');
      console.log(
        `Wrote ${outPath} (${stats.totalParts} parts: ${stats.rootParts} root, ${stats.chartParts} charts; ` +
          `${stats.emittedProps} props, ${stats.emittedTextSlots} text slots, ${stats.emittedPartSlots} part slots; ` +
          `${stats.attrProvenanceParts} attr-provenance, ${stats.headlessParts} headless; ` +
          `${stats.skippedHostProps} host-only props delegated to named-instance bags).`,
      );
    } else {
      process.stdout.write(source);
    }
  }
  if (tokensJsonPath) {
    const rawTok = fs.readFileSync(tokensJsonPath, 'utf8');
    const { source, count } = generatePrismScaleTokensPc(JSON.parse(rawTok));
    if (tokensOutPath) {
      fs.mkdirSync(path.dirname(path.resolve(tokensOutPath)), { recursive: true });
      fs.writeFileSync(tokensOutPath, source, 'utf8');
      console.log(`Wrote ${tokensOutPath} (${count} Prism v1.0 scale tokens).`);
    } else {
      process.stdout.write(source);
    }
  }
}

if (import.meta.url === `file://${process.argv[1]}`) {
  main();
}

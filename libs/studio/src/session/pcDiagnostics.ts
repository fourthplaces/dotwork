import type {
  InspectorControlDiagnostic,
  InspectorControlSpec,
  InspectorSection,
  PcDiagnosticItem,
} from '@dotwork/stage-protocol';
import type { InspectorDiagnosticEntry } from '@dotwork/ui/metal';

function normalizeFile(path: string | null | undefined): string {
  return (path ?? '').trim().replace(/^\/+/, '').replace(/^pc\//, '');
}

function toKebabCase(name: string): string {
  return name.replace(/([a-z0-9])([A-Z])/g, '$1-$2').toLowerCase();
}

function toCamelCase(name: string): string {
  return name.replace(/-([a-z])/g, (_, c: string) => c.toUpperCase());
}

/**
 * Extract candidate property/prop/token names referenced inside a diagnostic message or hint.
 * Keeps full identifiers (`fullIds`) strictly separate from dotted leaf segments (`leafIds`)
 * so a bad token like `` `theme.color` `` or `` `theme.gap` `` never falsely highlights the
 * `color` or `gap` property row when used on a completely different property like `background`!
 */
function extractMentionedIdentifiers(diag: PcDiagnosticItem): {
  fullIds: Set<string>;
  leafIds: Set<string>;
} {
  const fullIds = new Set<string>();
  const leafIds = new Set<string>();
  const text = `${diag.message} ${diag.hint ?? ''}`;
  for (const match of text.matchAll(/[`'"]([#a-zA-Z_][a-zA-Z0-9_.:-]*)[`'"]/g)) {
    const raw = match[1]?.trim();
    if (!raw) continue;
    fullIds.add(raw);
    fullIds.add(raw.toLowerCase());
    fullIds.add(toKebabCase(raw));
    fullIds.add(toCamelCase(raw));
    if (raw.includes('.')) {
      const leaf = raw.split('.').pop();
      if (leaf) {
        leafIds.add(leaf);
        leafIds.add(leaf.toLowerCase());
      }
    }
  }
  return { fullIds, leafIds };
}

export function isPropDiagnosticCode(code: string): boolean {
  return /(?:^|[._-])(prop|props|arg|args|slot|slots|component)(?:$|[._-])/i.test(code);
}

function severityRank(sev: string): number {
  if (sev === 'error') return 0;
  if (sev === 'warning') return 1;
  return 2;
}

function toControlDiagnostic(diag: PcDiagnosticItem): InspectorControlDiagnostic {
  return {
    severity: diag.severity === 'error' ? 'error' : 'warning',
    code: diag.code,
    message: diag.message,
    hint: diag.hint ?? null,
  };
}

const GENERIC_CSS_TOKENS = new Set([
  'px',
  'rem',
  'em',
  'vh',
  'vw',
  'deg',
  'auto',
  'none',
  'normal',
  'solid',
  'left',
  'right',
  'center',
  'block',
  'flex',
  'grid',
  'true',
  'false',
]);

function matchStyleDiagnosticIndexed(
  property: string,
  displayValue: string,
  nodeDiagnostics: PcDiagnosticItem[],
  excludeIndices?: Set<number>,
): { diagnostic: InspectorControlDiagnostic; index: number } | null {
  if (nodeDiagnostics.length === 0) return null;
  const propKeys = new Set([
    property,
    property.toLowerCase(),
    toKebabCase(property),
    toCamelCase(property),
  ]);
  const valTrimmed = displayValue.trim();
  const valBare = valTrimmed.replace(/^var\(([^)]+)\)$/, '$1').trim();
  const valEligible =
    valBare.length >= 4 && !GENERIC_CSS_TOKENS.has(valBare.toLowerCase()) && !/^\d+(?:\.\d+)?$/.test(valBare);

  const matches: Array<{ diag: PcDiagnosticItem; index: number }> = [];
  for (let i = 0; i < nodeDiagnostics.length; i += 1) {
    if (excludeIndices?.has(i)) continue;
    const d = nodeDiagnostics[i]!;
    if (d.severity !== 'error' && d.severity !== 'warning') continue;
    const { fullIds, leafIds } = extractMentionedIdentifiers(d);
    // Property keys match ONLY full identifiers (never dotted leaf segments like `theme.color` -> `color`).
    let propHit = false;
    for (const key of propKeys) {
      if (fullIds.has(key)) {
        propHit = true;
        break;
      }
    }
    // Value matching allows full IDs, dotted leaf tokens (for `var(theme.accent)`), or exact `var(...)`.
    const valHit =
      valEligible &&
      (fullIds.has(valBare) ||
        fullIds.has(valBare.toLowerCase()) ||
        leafIds.has(valBare) ||
        leafIds.has(valBare.toLowerCase()) ||
        (valTrimmed.startsWith('var(') && d.message.includes(valTrimmed)));
    if (propHit || valHit) {
      matches.push({ diag: d, index: i });
    }
  }
  if (matches.length === 0) return null;
  matches.sort((a, b) => severityRank(a.diag.severity) - severityRank(b.diag.severity));
  return { diagnostic: toControlDiagnostic(matches[0]!.diag), index: matches[0]!.index };
}

/**
 * Match a node-scoped diagnostic to a specific style declaration (`property`, `displayValue`)
 * so offending property rows highlight inline in red/amber without noisy false positives.
 */
export function matchStyleDiagnostic(
  property: string,
  displayValue: string,
  nodeDiagnostics: PcDiagnosticItem[],
): InspectorControlDiagnostic | null {
  return matchStyleDiagnosticIndexed(property, displayValue, nodeDiagnostics)?.diagnostic ?? null;
}

/**
 * Match a node-scoped diagnostic to a specific attribute/prop row (`attrName`, `displayValue`).
 */
export function matchAttrDiagnostic(
  attrName: string,
  displayValue: string,
  nodeDiagnostics: PcDiagnosticItem[],
): InspectorControlDiagnostic | null {
  return matchStyleDiagnostic(attrName, displayValue, nodeDiagnostics);
}

function controlKeyNames(control: InspectorControlSpec): string[] {
  const id = control.id;
  const out = new Set<string>();
  const stripPrefixes = ['pc.html.', 'pc.style.', 'pc.prop.', 'pc.arg.', 'style.', 'prop.'];
  let bare = id;
  for (const p of stripPrefixes) {
    if (bare.startsWith(p)) {
      bare = bare.slice(p.length);
      break;
    }
  }
  out.add(bare);
  out.add(bare.toLowerCase());
  out.add(toKebabCase(bare));
  out.add(toCamelCase(bare));
  return [...out];
}

function controlDisplayValue(control: InspectorControlSpec): string {
  if ('value' in control) {
    const v = control.value;
    if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') {
      return String(v);
    }
  }
  return '';
}

/**
 * Attach node-scoped Paperclip diagnostics onto matching controls inside structured Inspector
 * sections so offending fields highlight in red/amber with inline hints.
 * Consumes each diagnostic at most once so a single diagnostic never paints multiple controls.
 */
export function attachDiagnosticsToSections(
  sections: InspectorSection[],
  nodeDiagnostics: PcDiagnosticItem[],
): InspectorSection[] {
  if (sections.length === 0 || nodeDiagnostics.length === 0) return sections;
  const actionable = nodeDiagnostics.filter(
    (d) => d.severity === 'error' || d.severity === 'warning',
  );
  if (actionable.length === 0) return sections;

  const consumed = new Set<number>();
  let anyChanged = false;
  const nextSections = sections.map((sec) => {
    let secChanged = false;
    const nextControls = sec.controls.map((ctrl) => {
      if (ctrl.diagnostic) return ctrl;
      const keys = controlKeyNames(ctrl);
      const valStr = controlDisplayValue(ctrl);
      let best: { diagnostic: InspectorControlDiagnostic; index: number } | null = null;
      for (const k of keys) {
        const hit = matchStyleDiagnosticIndexed(k, valStr, actionable, consumed);
        if (
          hit &&
          (!best || (best.diagnostic.severity !== 'error' && hit.diagnostic.severity === 'error'))
        ) {
          best = hit;
        }
      }
      if (!best) return ctrl;
      consumed.add(best.index);
      secChanged = true;
      anyChanged = true;
      return { ...ctrl, diagnostic: best.diagnostic };
    });
    return secChanged ? { ...sec, controls: nextControls } : sec;
  });
  return anyChanged ? nextSections : sections;
}

/**
 * Build the prioritized, deduplicated list of diagnostics for the top-of-inspector
 * Webflow-style Diagnostics Banner: selected-node errors/warnings first, followed by active-file
 * errors/warnings, followed by any remaining workspace errors.
 */
export function collectInspectorDiagnostics(
  workspaceDiagnostics: PcDiagnosticItem[],
  activeEntryFile: string | null | undefined,
  nodeDiagnostics: PcDiagnosticItem[],
): InspectorDiagnosticEntry[] {
  const activeNorm = normalizeFile(activeEntryFile);
  const seen = new Set<string>();
  const entries: Array<InspectorDiagnosticEntry & { rank: number }> = [];

  const push = (d: PcDiagnosticItem, isNodeScoped: boolean, bucketRank: number) => {
    if (d.severity !== 'error' && d.severity !== 'warning') return;
    const rawFile = (d.file ?? '').trim() || (activeEntryFile ?? '').trim() || 'file.pc';
    const fileNorm = normalizeFile(d.file) || activeNorm || 'file.pc';
    const dedupeKey = `${fileNorm}:${d.line}:${d.col}:${d.code}:${d.message}`;
    if (seen.has(dedupeKey)) return;
    seen.add(dedupeKey);
    entries.push({
      id: dedupeKey,
      severity: d.severity === 'error' ? 'error' : 'warning',
      file: fileNorm,
      rawFile,
      line: d.line,
      col: d.col,
      code: d.code,
      message: d.message,
      hint: d.hint ?? null,
      isNodeScoped,
      rank: bucketRank * 10 + severityRank(d.severity),
    });
  };

  // 1. Selected node diagnostics (highest priority)
  for (const d of nodeDiagnostics) {
    push(d, true, 0);
  }
  // 2. Active file diagnostics (strict normalized path match — never basename collision)
  for (const d of workspaceDiagnostics) {
    const f = normalizeFile(d.file);
    if (!activeNorm || f === activeNorm) {
      push(d, false, 1);
    }
  }
  // 3. Cross-file workspace errors (never hide blocking errors in imported files!)
  for (const d of workspaceDiagnostics) {
    if (d.severity === 'error') {
      push(d, false, 2);
    }
  }

  entries.sort((a, b) => a.rank - b.rank || a.file.localeCompare(b.file) || a.line - b.line);
  return entries.map(({ rank: _rank, ...rest }) => rest);
}

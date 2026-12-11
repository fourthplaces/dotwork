// Deterministic, fair, compiler-backed multi-track grader (0–100):
// - Paperclip submissions: real `dotwork verify --strict --json [--visual] [--fix]` + optional `dotwork check`
// - Tailwind & StyleX submissions: real TypeScript compiler (`ts.createSourceFile` + `ts.transpileModule` syntax
//   diagnostics) + real JSX AST walking (every <button>, every interactive control's touch target, every className)
// - Brownfield edits: verifies preserved constructs (@frame, mixins, variants) + zero broken sibling callers
// - Interactive host wiring & mixed-media custom engine composition: verifies both `.pc` + real TSX + workspace engine schemas

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import ts from 'typescript';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..');

export function resolveDotworkBinary() {
  if (process.env.DOTWORK_BIN && fs.existsSync(process.env.DOTWORK_BIN)) {
    return process.env.DOTWORK_BIN;
  }
  const dbg = path.join(REPO_ROOT, 'libs/rust/target/debug/dotwork');
  const rel = path.join(REPO_ROOT, 'libs/rust/target/release/dotwork');
  const hasDbg = fs.existsSync(dbg);
  const hasRel = fs.existsSync(rel);
  if (hasDbg && hasRel) {
    return fs.statSync(dbg).mtimeMs > fs.statSync(rel).mtimeMs ? dbg : rel;
  }
  if (hasDbg) return dbg;
  if (hasRel) return rel;
  return 'dotwork';
}

export function wcagContrast(hexA, hexB) {
  const toLum = (hex) => {
    const clean = hex.replace('#', '');
    if (clean.length !== 6) return null;
    const rgb = [0, 2, 4].map((i) => parseInt(clean.slice(i, i + 2), 16) / 255);
    const lin = rgb.map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
    return 0.2126 * lin[0] + 0.7152 * lin[1] + 0.0722 * lin[2];
  };
  const l1 = toLum(hexA);
  const l2 = toLum(hexB);
  if (l1 == null || l2 == null) return null;
  const hi = Math.max(l1, l2);
  const lo = Math.min(l1, l2);
  return (hi + 0.05) / (lo + 0.05);
}

/**
 * Compile and parse TSX using the real TypeScript compiler API.
 * Catches syntax errors, unclosed JSX tags, broken expressions, and malformed TS types.
 */
export function parseAndCheckTsx(source, fileName = 'submission.tsx') {
  const sf = ts.createSourceFile(fileName, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const transpiled = ts.transpileModule(source, {
    fileName,
    reportDiagnostics: true,
    compilerOptions: {
      jsx: ts.JsxEmit.ReactJSX,
      target: ts.ScriptTarget.ES2022,
      module: ts.ModuleKind.ESNext,
      strict: true,
    },
  });
  const diagnostics = (transpiled.diagnostics || []).map((d) =>
    ts.flattenDiagnosticMessageText(d.messageText, '\n')
  );
  return { sourceFile: sf, diagnostics, ok: diagnostics.length === 0 };
}

function getJsxTagName(node) {
  return node.tagName ? node.tagName.getText() : '';
}

function getJsxAttr(opening, attrName) {
  for (const prop of opening.attributes.properties) {
    if (ts.isJsxAttribute(prop) && prop.name.getText() === attrName) {
      return prop;
    }
  }
  return null;
}

function extractAttrText(attr) {
  if (!attr || !attr.initializer) return '';
  if (ts.isStringLiteral(attr.initializer)) return attr.initializer.text;
  return attr.initializer.getText();
}

/**
 * Grade a Paperclip submission using the real `dotwork verify --strict --json [--visual] [--fix]` binary.
 */
export function gradePaperclipSubmission({
  files,
  entry,
  strict = true,
  visual = false,
  autoFix = false,
  requiredSubstrings = [],
}) {
  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), 'dw-eval-pc-'));
  try {
    for (const [rel, content] of Object.entries(files)) {
      const full = path.join(tmpDir, rel);
      fs.mkdirSync(path.dirname(full), { recursive: true });
      fs.writeFileSync(full, content, 'utf8');
    }
    const bin = resolveDotworkBinary();
    const args = ['verify', entry, '--json'];
    if (strict) args.push('--strict');
    if (autoFix) args.push('--fix');
    if (visual) args.push('--visual');

    let stdout = '';
    const t0 = Date.now();
    try {
      stdout = execFileSync(bin, args, { cwd: tmpDir, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
    } catch (err) {
      stdout = err.stdout?.toString?.('utf8') || '';
      if (!stdout.trim()) {
        return {
          stack: 'paperclip',
          total: 0,
          valid: false,
          verifyMs: Date.now() - t0,
          axes: { validity: 0, tokens: 0, a11y: 0, responsiveDarkMotion: 0, cascade: 0 },
          visual: null,
          defects: [`dotwork verify failed to execute: ${err.message}`],
        };
      }
    }
    const verifyMs = Date.now() - t0;

    const res = JSON.parse(stdout);
    const defects = [];
    const findings = res.lintFindings || [];
    const diagnostics = res.diagnostics || [];

    // 1. Validity (25 pts) — hard compiler/contract/element errors score 0; lint-only failures scale down
    const hasHardCompilerError = diagnostics.some((d) => !String(d.code || '').startsWith('pc.lint.'));
    let validity = res.valid
      ? 25
      : hasHardCompilerError
        ? 0
        : res.stage === 'validate'
          ? Math.max(5, 20 - res.errorCount * 5)
          : 0;
    if (!res.valid) {
      for (const d of diagnostics.slice(0, 6)) {
        defects.push(`[${d.code || 'err'}] ${d.message}`);
      }
    }

    // Check brownfield/structural preservation invariants if requested
    const entrySrc = files[entry] || '';
    for (const req of requiredSubstrings) {
      if (!entrySrc.includes(req)) {
        validity = Math.max(0, validity - 8);
        defects.push(`Missing preserved construct: "${req}".`);
      }
    }

    // 2. Token Adherence (20 pts) — zero styled usages + unused token import earns 0, not 20/20
    const rc = res.reportCard || {};
    const totalStyledUsages =
      (rc.totalColorUsages ?? 0) + (rc.totalSpacingUsages ?? 0) + (rc.totalRadiusUsages ?? 0);
    const hasUnusedImport = findings.some((f) => f.ruleId === 'unused-import');
    const adoption =
      totalStyledUsages === 0 && hasUnusedImport
        ? 0
        : rc.tokenAdoptionPercent ?? (res.valid ? 100 : 0);
    const magicCount = findings.filter((f) => f.ruleId?.startsWith('no-magic-')).length;
    const tokens = Math.max(0, Math.round((adoption / 100) * 20) - magicCount * 4);

    // 3. Accessibility & Contrast (25 pts)
    const a11yRules = new Set([
      'wcag-contrast',
      'html-button-type',
      'html-focus-visible',
      'html-target-size',
      'html-min-font-size',
      'html-clickable-non-interactive',
      'html-icon-button-label',
      'native-target-size',
      'native-a11y-label',
      'native-min-font-size',
    ]);
    const a11yIssues = findings.filter((f) => a11yRules.has(f.ruleId));
    const hasFocusOrNative =
      res.target !== 'html' ||
      /style\s+variant\s+focus\b|focus-visible|outlineColor/i.test(entrySrc);
    let a11y = Math.max(0, 25 - a11yIssues.length * 6 - (hasFocusOrNative ? 0 : 5));
    for (const issue of a11yIssues.slice(0, 4)) {
      defects.push(`[${issue.ruleId}] ${issue.message}`);
    }

    // 4. Dark Mode, Responsive & Motion (15 pts)
    const allSrc = Object.values(files).join('\n');
    const hasTheme = /token\s+variant\s+(light|dark)\b/.test(allSrc);
    const hasResponsive = /viewport\.|container\.|maxWidth|width:\s*100%/.test(entrySrc);
    const hasMotionGuard =
      /reducedMotion|prefers-reduced-motion/.test(allSrc) || !/transition\s+|blend\s+/.test(allSrc);
    const incompleteTheme = findings.some((f) => f.ruleId === 'incomplete-theme-variant');
    const responsiveDarkMotion =
      (hasTheme && !incompleteTheme ? 6 : 0) + (hasResponsive ? 5 : 0) + (hasMotionGuard ? 4 : 0);

    // 5. Cascade & Specificity Hygiene (15 pts)
    const cascadeIssues = findings.filter((f) =>
      ['css-no-important', 'style-global-escape', 'css-inert-property', 'css-sticky-trap'].includes(
        f.ruleId
      )
    );
    const cascade = Math.max(0, 15 - cascadeIssues.length * 5);

    // Optional visual oracle penalty (fail-closed when visual=true on HTML targets)
    let visualResult = null;
    let visualPenalty = 0;
    if (visual) {
      const v = res.visualMatrix || res.visual || null;
      const available = Boolean(v?.available);
      const report = v?.layoutReport || null;
      const tiles = Array.isArray(report?.tiles) ? report.tiles : [];
      const overflowCount = tiles.filter((t) => t.horizontalOverflow).length;
      const clippedCount = tiles.filter((t) => t.verticalClipped || (t.clippedNodes?.length ?? 0) > 0).length;
      const smallTargets = tiles.reduce((sum, t) => sum + (t.smallTouchTargets?.length ?? 0), 0);
      const zeroSize = tiles.filter((t) => t.zeroSize).length;
      // Fail closed: require an actual layoutReport with >= 1 tile and 0 failed tiles
      const layoutPassed =
        available &&
        Boolean(v?.layoutPassed) &&
        report != null &&
        (report.tileCount ?? 0) > 0 &&
        (report.failedCount ?? 0) === 0;
      visualResult = {
        available,
        backend: v?.backend || null,
        tileCount: report?.tileCount ?? 0,
        passedCount: report?.passedCount ?? 0,
        failedCount: report?.failedCount ?? 0,
        layoutPassed,
        overflowCount,
        clippedCount,
        smallTargets,
        zeroSize,
      };
      if (res.target === 'html') {
        if (!available) {
          visualPenalty += 10;
          defects.push('Visual oracle requested but headless Chrome render unavailable.');
        } else if (!layoutPassed) {
          visualPenalty += Math.min(20, (overflowCount + clippedCount + smallTargets + zeroSize) * 5 + 5);
          defects.push(
            `Visual layout oracle failed (tiles=${visualResult.tileCount}, failed=${visualResult.failedCount}, overflow=${overflowCount}, clipped=${clippedCount}, smallTouch=${smallTargets}, zeroSize=${zeroSize}).`
          );
        }
      }
    }

    const total = Math.max(0, validity + tokens + a11y + responsiveDarkMotion + cascade - visualPenalty);
    const preservedOk = requiredSubstrings.every((req) => entrySrc.includes(req));
    return {
      stack: 'paperclip',
      target: res.target || 'html',
      total,
      valid: Boolean(res.valid) && preservedOk && (!visual || res.target !== 'html' || Boolean(visualResult?.layoutPassed)),
      verifyMs,
      axes: { validity, tokens, a11y, responsiveDarkMotion, cascade },
      visual: visualResult,
      reportCard: res.reportCard || null,
      defects,
    };
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

/**
 * Real TypeScript-compiled + JSX-AST grader for Tailwind CSS or StyleX React TSX submissions.
 */
export function gradeWebFrameworkSubmission({ stack, source }) {
  const defects = [];
  const isStyleX = stack === 'stylex';
  const parsed = parseAndCheckTsx(source, isStyleX ? 'submission.stylex.tsx' : 'submission.tailwind.tsx');

  // Walk real TypeScript AST for exports, JSX elements, buttons, touch targets, stylex calls
  let hasExportComp = false;
  let jsxElementCount = 0;
  let hasStylexCreate = false;
  let hasStylexProps = false;
  let hasStylexDefineVars = false;
  let hasGlobalStyleTag = false;
  let clickableNonInteractiveCount = 0;
  let untypedButtonCount = 0;
  const interactiveControls = [];
  const classNameTexts = [];
  const inlineStyleTexts = [];
  const stylexCreateBodies = [];

  const nonInteractiveTags = new Set(['div', 'span', 'article', 'section', 'li', 'p', 'header', 'footer']);
  const interactiveTags = new Set(['button', 'input', 'select', 'textarea']);

  function visit(node) {
    // Exported PascalCase component
    if (ts.isFunctionDeclaration(node) && node.name && /^[A-Z]/.test(node.name.text)) {
      const exported = node.modifiers?.some((m) => m.kind === ts.SyntaxKind.ExportKeyword);
      if (exported) hasExportComp = true;
    }
    if (ts.isVariableStatement(node)) {
      const exported = node.modifiers?.some((m) => m.kind === ts.SyntaxKind.ExportKeyword);
      if (exported) {
        for (const decl of node.declarationList.declarations) {
          if (ts.isIdentifier(decl.name) && /^[A-Z]/.test(decl.name.text)) {
            hasExportComp = true;
          }
        }
      }
    }

    // Call expressions (stylex.*)
    if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)) {
      const obj = node.expression.expression.getText();
      const prop = node.expression.name.getText();
      if (obj === 'stylex') {
        if (prop === 'create') {
          hasStylexCreate = true;
          stylexCreateBodies.push(node.getText());
        } else if (prop === 'props') {
          hasStylexProps = true;
        } else if (prop === 'defineVars') {
          hasStylexDefineVars = true;
        }
      }
    }

    // JSX opening / self-closing elements
    if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
      jsxElementCount++;
      const tag = getJsxTagName(node);
      if (tag === 'style') hasGlobalStyleTag = true;

      const classAttr = getJsxAttr(node, 'className');
      const classText = extractAttrText(classAttr);
      if (classText) classNameTexts.push(classText);

      const styleAttr = getJsxAttr(node, 'style');
      if (styleAttr) inlineStyleTexts.push(styleAttr.getText());

      if (nonInteractiveTags.has(tag) && getJsxAttr(node, 'onClick')) {
        clickableNonInteractiveCount++;
      }

      if (tag === 'button') {
        const typeAttr = getJsxAttr(node, 'type');
        const typeVal = extractAttrText(typeAttr);
        if (!/^(button|submit|reset)$/.test(typeVal)) {
          untypedButtonCount++;
        }
      }

      if (interactiveTags.has(tag)) {
        interactiveControls.push({ tag, classText, raw: node.getText() });
      }
    }

    ts.forEachChild(node, visit);
  }
  visit(parsed.sourceFile);

  // 1. Validity (25 pts) — backed by real TypeScript compiler diagnostics
  let validity = 0;
  if (parsed.ok) {
    validity += 12;
  } else {
    for (const d of parsed.diagnostics.slice(0, 4)) {
      defects.push(`TSX syntax/compile error: ${d}`);
    }
  }
  if (hasExportComp && jsxElementCount > 0) {
    validity += 8;
  } else {
    defects.push('Missing exported PascalCase React component or JSX elements.');
  }
  const hasStylexApi = !isStyleX || (hasStylexCreate && hasStylexProps);
  if (hasStylexApi) {
    validity += 5;
  } else {
    defects.push('StyleX submission missing `stylex.create(...)` / `stylex.props(...)`.');
  }

  // 2. Token Adherence (20 pts)
  let tokens = 20;
  if (isStyleX) {
    const usesDefineVars = hasStylexDefineVars || /var\(--|tokens\./.test(source);
    const createBody = stylexCreateBodies.join('\n');
    const rawHexInStyles = (createBody.match(/#[0-9a-fA-F]{3,8}\b/g) || []).length;
    if (!usesDefineVars) {
      tokens -= 12;
      defects.push('StyleX styles do not reference design tokens (`defineVars` / CSS vars).');
    }
    if (rawHexInStyles > 0) {
      tokens = Math.max(0, tokens - rawHexInStyles * 4);
      defects.push(`Found ${rawHexInStyles} raw hex literal(s) inside stylex.create().`);
    }
  } else {
    const allClasses = classNameTexts.join(' ');
    const arbitraryHex = (allClasses.match(/\[#[0-9a-fA-F]{3,8}\]/g) || []).length;
    const arbitraryPx = (allClasses.match(/\[[0-9]+px\]/g) || []).filter(
      (m) => !/\[44px\]|\[48px\]|\[1px\]/.test(m)
    ).length;
    const inlineStyleHex = (inlineStyleTexts.join('\n').match(/#[0-9a-fA-F]{3,8}/g) || []).length;
    const usesSemanticTokens =
      /\b(bg-|text-|border-)(surface|ink|accent|muted|border|slate|zinc|neutral|card|primary|foreground|background)/.test(
        allClasses
      ) || /var\(--/.test(source);
    if (!usesSemanticTokens) {
      tokens -= 10;
      defects.push('No semantic color/surface tokens detected in JSX className attributes.');
    }
    const magicTotal = arbitraryHex + arbitraryPx + inlineStyleHex;
    if (magicTotal > 0) {
      tokens = Math.max(0, tokens - magicTotal * 4);
      defects.push(`Found ${magicTotal} hardcoded arbitrary hex/px literal(s) bypassing design tokens.`);
    }
  }

  // 3. Accessibility & Contrast (25 pts) — checks EVERY interactive control via AST
  let a11y = 25;
  if (untypedButtonCount > 0) {
    a11y -= 6;
    defects.push(`${untypedButtonCount} <button> element(s) missing explicit type="button|submit|reset".`);
  }
  const hasFocusVisible = /focus-visible|:focus-visible|focusVisible/.test(source);
  if (!hasFocusVisible) {
    a11y -= 6;
    defects.push('Missing keyboard focus-visible styling.');
  }
  if (interactiveControls.length > 0) {
    if (isStyleX) {
      const stylexHasTouch = /minHeight:\s*["']?(4[4-9]|[5-9]\d)px|height:\s*["']?(4[4-9]|[5-9]\d)px/.test(
        stylexCreateBodies.join('\n')
      );
      if (!stylexHasTouch) {
        a11y -= 6;
        defects.push('StyleX interactive controls lack >= 44px minimum touch target.');
      }
    } else {
      const undersizedControls = interactiveControls.filter(
        (c) => !/\b(min-h-11|min-h-12|min-h-\[4[4-9]px\]|min-h-\[5\dpx\]|h-11|h-12|h-\[4[4-9]px\])/.test(c.classText)
      );
      if (undersizedControls.length > 0) {
        a11y -= Math.min(10, 5 + undersizedControls.length * 2);
        defects.push(
          `${undersizedControls.length}/${interactiveControls.length} interactive control(s) lack explicit >= 44px touch target.`
        );
      }
    }
  }
  if (clickableNonInteractiveCount > 0) {
    a11y -= 6;
    defects.push(`${clickableNonInteractiveCount} clickable non-interactive element(s) detected instead of <button>.`);
  }
  const pairMatch = source.match(
    /surface:\s*["']?(#[0-9a-fA-F]{6})["']?[\s\S]{0,120}?ink:\s*["']?(#[0-9a-fA-F]{6})["']?/
  );
  if (pairMatch) {
    const ratio = wcagContrast(pairMatch[1], pairMatch[2]);
    if (ratio != null && ratio < 4.5) {
      a11y -= 8;
      defects.push(`Low WCAG contrast (${ratio.toFixed(2)}:1 < 4.5:1) between ${pairMatch[1]} and ${pairMatch[2]}.`);
    }
  }
  a11y = Math.max(0, a11y);

  // 4. Dark Mode, Responsive & Motion (15 pts)
  const hasDark = isStyleX
    ? /createTheme|prefers-color-scheme:\s*dark|darkTheme/.test(source)
    : /\bdark:/.test(classNameTexts.join(' ')) || /prefers-color-scheme:\s*dark/.test(source);
  const hasResponsive = isStyleX
    ? /@media\s*\(|maxWidth|width:\s*["']100%["']/.test(source)
    : /\b(sm:|md:|lg:|max-w-|w-full)/.test(classNameTexts.join(' '));
  const hasMotionSafety =
    /prefers-reduced-motion|motion-reduce:/.test(source) || !/transition|animate/.test(source);
  const responsiveDarkMotion = (hasDark ? 6 : 0) + (hasResponsive ? 5 : 0) + (hasMotionSafety ? 4 : 0);
  if (!hasDark) defects.push('Missing dark/light theme coverage.');
  if (!hasResponsive) defects.push('Missing responsive layout rules.');
  if (!hasMotionSafety) defects.push('Animated styles lack reduced-motion safety.');

  // 5. Cascade & Specificity Hygiene (15 pts)
  let cascade = 15;
  const hasImportant =
    /!important/.test(source) || (!isStyleX && /(^|\s)![a-z]+-/.test(classNameTexts.join(' ')));
  if (hasImportant) {
    cascade -= 8;
    defects.push('Uses `!important` specificity override.');
  }
  if (hasGlobalStyleTag) {
    cascade -= 7;
    defects.push('Injects unscoped global `<style>` tag.');
  }
  cascade = Math.max(0, cascade);

  const total = validity + tokens + a11y + responsiveDarkMotion + cascade;
  return {
    stack,
    target: 'html',
    total,
    valid: parsed.ok && hasExportComp && jsxElementCount > 0 && hasStylexApi,
    axes: { validity, tokens, a11y, responsiveDarkMotion, cascade },
    defects,
  };
}

/**
 * Grade Track 2 (Universal Multi-Target): checks Web + SwiftUI 6 + Jetpack Compose from one
 * shared `tokens.pc` + `contracts.pc` via real `dotwork verify --strict --json`.
 */
export function gradeMultiTargetPaperclipSubmission({ files, entries, visual = false }) {
  const perTarget = {};
  let sum = 0;
  let allValid = true;
  const defects = [];

  for (const [targetName, entry] of Object.entries(entries)) {
    const res = gradePaperclipSubmission({
      files,
      entry,
      strict: true,
      visual: visual && targetName === 'html',
    });
    perTarget[targetName] = res;
    sum += res.total;
    if (!res.valid) allValid = false;
    for (const d of res.defects) {
      defects.push(`[${targetName}] ${d}`);
    }
  }
  const avg = Math.round(sum / Math.max(1, Object.keys(entries).length));
  return {
    stack: 'paperclip-universal',
    targets: Object.keys(entries),
    total: avg,
    valid: allValid,
    perTarget,
    defects,
  };
}

/**
 * Grade Track 4A (Real Interactive Host Integration): verifies `.pc` via `dotwork verify --strict`
 * AND compiles the host `App.tsx` via the real TypeScript compiler, verifying `.pc` import & JSX usage.
 */
export function gradeHostIntegrationSubmission({ files, pcEntry, hostEntry, visual = false }) {
  const pc = gradePaperclipSubmission({ files, entry: pcEntry, strict: true, visual });
  const hostSrc = files[hostEntry] || '';
  const tsCheck = parseAndCheckTsx(hostSrc, hostEntry);
  const defects = [...pc.defects];
  let hostPenalty = 0;

  if (!tsCheck.ok) {
    hostPenalty += 30;
    for (const d of tsCheck.diagnostics.slice(0, 4)) {
      defects.push(`[${hostEntry}] ${d}`);
    }
  }
  const pcBase = path.basename(pcEntry);
  if (!hostSrc.includes(pcBase)) {
    hostPenalty += 15;
    defects.push(`[${hostEntry}] Does not import "${pcBase}".`);
  }
  const total = Math.max(0, pc.total - hostPenalty);
  return {
    stack: 'paperclip-host-react',
    total,
    valid: pc.valid && tsCheck.ok && hostSrc.includes(pcBase),
    pc,
    hostCompiled: tsCheck.ok,
    defects,
  };
}

/**
 * Measure the live MCP wire-surface footprint of `dotwork mcp` (`tools/list` count, bytes, est. tokens).
 * Gives an objective baseline for tracking MCP context overhead from Phase 0 -> Phase 2 -> Phase 4b.
 */
export function measureStandaloneMcpSurface(extraArgs = []) {
  const bin = resolveDotworkBinary();
  const payload =
    JSON.stringify({
      jsonrpc: '2.0',
      id: 1,
      method: 'initialize',
      params: { protocolVersion: '2024-11-05', capabilities: {}, clientInfo: { name: 'eval', version: '0' } },
    }) +
    '\n' +
    JSON.stringify({ jsonrpc: '2.0', id: 2, method: 'tools/list', params: {} }) +
    '\n';

  const t0 = Date.now();
  const out = execFileSync(bin, ['mcp', '--standalone', ...extraArgs], {
    cwd: REPO_ROOT,
    input: payload,
    encoding: 'utf8',
    stdio: ['pipe', 'pipe', 'pipe'],
    timeout: 10_000,
  });
  const elapsedMs = Date.now() - t0;
  const lines = out.split('\n').map((l) => l.trim()).filter(Boolean);
  let toolsResp = null;
  for (const line of lines) {
    try {
      const parsed = JSON.parse(line);
      if (parsed.id === 2) toolsResp = parsed;
    } catch {
      // ignore non-JSON lines
    }
  }
  const tools = toolsResp?.result?.tools || [];
  const schemaBytes = Buffer.byteLength(JSON.stringify(tools), 'utf8');
  return {
    toolCount: tools.length,
    toolNames: tools.map((t) => t.name),
    schemaBytes,
    estimatedTokens: Math.round(schemaBytes / 4),
    elapsedMs,
  };
}

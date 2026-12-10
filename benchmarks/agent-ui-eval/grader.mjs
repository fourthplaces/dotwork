// Fair, deterministic 5-axis UI grader (0–100) for Paperclip, Tailwind CSS, and StyleX.
// - Paperclip submissions are verified with the real `dotwork verify --strict --json` binary.
// - Tailwind and StyleX submissions receive equal credit for their idiomatic token systems
//   (Tailwind semantic theme classes / CSS vars; StyleX `stylex.defineVars()` tokens).

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, '..', '..');

export function resolveDotworkBinary() {
  const candidates = [
    process.env.DOTWORK_BIN,
    path.join(REPO_ROOT, 'libs/rust/target/debug/dotwork'),
    path.join(REPO_ROOT, 'libs/rust/target/release/dotwork'),
    'dotwork',
  ].filter(Boolean);
  for (const cand of candidates) {
    if (cand === 'dotwork' || fs.existsSync(cand)) {
      return cand;
    }
  }
  return 'dotwork';
}

// Compute WCAG 2.1 contrast ratio between two `#rrggbb` hex colors.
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

function balancedDelimiters(src) {
  const stack = [];
  const pairs = { '{': '}', '(': ')', '[': ']' };
  const closers = new Set(['}', ')', ']']);
  let quote = null;
  let escape = false;
  for (let i = 0; i < src.length; i++) {
    const ch = src[i];
    if (quote) {
      if (escape) {
        escape = false;
      } else if (ch === '\\') {
        escape = true;
      } else if (ch === quote) {
        quote = null;
      }
      continue;
    }
    if (ch === '"' || ch === "'" || ch === '`') {
      quote = ch;
    } else if (pairs[ch]) {
      stack.push(pairs[ch]);
    } else if (closers.has(ch)) {
      if (stack.pop() !== ch) return false;
    }
  }
  return stack.length === 0 && quote === null;
}

/**
 * Grade a Paperclip submission using the real `dotwork verify --strict --json` binary.
 * `files` is a map `{ 'tokens.pc': '...', 'card.pc': '...' }`, and `entry` is the entry `.pc` path.
 */
export function gradePaperclipSubmission({ files, entry, strict = true }) {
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

    let stdout = '';
    try {
      stdout = execFileSync(bin, args, { cwd: tmpDir, encoding: 'utf8', stdio: ['ignore', 'pipe', 'pipe'] });
    } catch (err) {
      stdout = err.stdout?.toString?.('utf8') || '';
      if (!stdout.trim()) {
        return {
          stack: 'paperclip',
          total: 0,
          valid: false,
          axes: { validity: 0, tokens: 0, a11y: 0, responsiveDarkMotion: 0, cascade: 0 },
          defects: [`dotwork verify failed to execute: ${err.message}`],
        };
      }
    }

    const res = JSON.parse(stdout);
    const defects = [];
    const findings = res.lintFindings || [];
    const diagnostics = res.diagnostics || [];

    // 1. Validity (25 pts)
    let validity = res.valid ? 25 : res.stage === 'validate' ? Math.max(5, 20 - res.errorCount * 5) : 0;
    if (!res.valid) {
      for (const d of diagnostics.slice(0, 5)) {
        defects.push(`[${d.code}] ${d.message}`);
      }
    }

    // 2. Token Adherence (20 pts)
    const adoption = res.reportCard?.tokenAdoptionPercent ?? (res.valid ? 100 : 0);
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
    const entrySrc = files[entry] || '';
    const hasFocusOrNative =
      res.target !== 'html' ||
      /style\s+variant\s+focus\b|focus-visible|outlineColor/i.test(entrySrc);
    let a11y = Math.max(0, 25 - a11yIssues.length * 6 - (hasFocusOrNative ? 0 : 5));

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

    const total = validity + tokens + a11y + responsiveDarkMotion + cascade;
    return {
      stack: 'paperclip',
      target: res.target || 'html',
      total,
      valid: Boolean(res.valid),
      axes: { validity, tokens, a11y, responsiveDarkMotion, cascade },
      reportCard: res.reportCard || null,
      defects,
    };
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

/**
 * Fair deterministic grader for Tailwind CSS or StyleX React TSX submissions.
 */
export function gradeWebFrameworkSubmission({ stack, source }) {
  const defects = [];
  const isStyleX = stack === 'stylex';

  // 1. Validity (25 pts)
  const balanced = balancedDelimiters(source);
  const hasExportComp = /export\s+(default\s+)?(function|const)\s+[A-Z]/.test(source);
  const hasJsx = /<[a-zA-Z][\w.-]*[\s>]/.test(source);
  const hasStylexApi = !isStyleX || (/stylex\.create\s*\(/.test(source) && /stylex\.props\s*\(/.test(source));
  let validity = 0;
  if (balanced) validity += 10;
  else defects.push('Unbalanced delimiters or unterminated string literal.');
  if (hasExportComp && hasJsx) validity += 10;
  else defects.push('Missing exported React component or JSX return.');
  if (hasStylexApi) validity += 5;
  else defects.push('StyleX submission missing `stylex.create(...)` / `stylex.props(...)`.');

  // 2. Token Adherence (20 pts)
  let tokens = 20;
  if (isStyleX) {
    const usesDefineVars = /stylex\.defineVars|var\(--|tokens\./.test(source);
    const createBlocks = source.match(/stylex\.create\s*\([\s\S]*?\n\}\);?/g) || [];
    const createBody = createBlocks.join('\n');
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
    // Tailwind: arbitrary hex/px brackets count as magic drift; semantic theme classes & CSS vars earn full credit.
    const arbitraryHex = (source.match(/\[#[0-9a-fA-F]{3,8}\]/g) || []).length;
    const arbitraryPx = (source.match(/\[[0-9]+px\]/g) || []).filter((m) => !/\[44px\]|\[1px\]/.test(m)).length;
    const inlineStyleHex = (source.match(/style=\{\{[^}]*#[0-9a-fA-F]{3,8}/g) || []).length;
    const usesSemanticTokens =
      /\b(bg-|text-|border-)(surface|ink|accent|muted|border|slate|zinc|neutral|card|primary|foreground|background)/.test(
        source
      ) || /var\(--/.test(source);
    if (!usesSemanticTokens) {
      tokens -= 10;
      defects.push('No semantic color/surface tokens detected.');
    }
    const magicTotal = arbitraryHex + arbitraryPx + inlineStyleHex;
    if (magicTotal > 0) {
      tokens = Math.max(0, tokens - magicTotal * 4);
      defects.push(`Found ${magicTotal} hardcoded arbitrary hex/px literal(s) bypassing design tokens.`);
    }
  }

  // 3. Accessibility & Contrast (25 pts)
  let a11y = 25;
  const buttonMatches = source.match(/<button\b[^>]*>/g) || [];
  const untypedButtons = buttonMatches.filter((tag) => !/\btype\s*=\s*["'](button|submit|reset)["']/.test(tag));
  if (untypedButtons.length > 0) {
    a11y -= 6;
    defects.push(`${untypedButtons.length} <button> element(s) missing explicit type="button".`);
  }
  const hasFocusVisible = /focus-visible|:focus-visible|focusVisible/.test(source);
  if (!hasFocusVisible) {
    a11y -= 6;
    defects.push('Missing keyboard focus-visible styling.');
  }
  const hasTouchTarget = /min-h-11|min-h-\[44px\]|minHeight:\s*["']?44px|h-11|py-3/.test(source);
  if (!hasTouchTarget) {
    a11y -= 5;
    defects.push('Interactive controls lack >= 44px minimum touch target.');
  }
  const hasClickableDiv = /<div\b[^>]*onClick=/.test(source);
  if (hasClickableDiv) {
    a11y -= 6;
    defects.push('Clickable non-interactive <div> detected instead of <button>.');
  }
  // Optional contrast check when explicit surface/ink pair is declared in comments/tokens.
  const pairMatch = source.match(/surface:\s*["']?(#[0-9a-fA-F]{6})["']?[\s\S]{0,120}?ink:\s*["']?(#[0-9a-fA-F]{6})["']?/);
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
    : /\bdark:/.test(source) || /prefers-color-scheme:\s*dark/.test(source);
  const hasResponsive = isStyleX
    ? /@media\s*\(|maxWidth|width:\s*["']100%["']/.test(source)
    : /\b(sm:|md:|lg:|max-w-|w-full)/.test(source);
  const hasMotionSafety = /prefers-reduced-motion|motion-reduce:/.test(source) || !/transition|animate/.test(source);
  const responsiveDarkMotion = (hasDark ? 6 : 0) + (hasResponsive ? 5 : 0) + (hasMotionSafety ? 4 : 0);
  if (!hasDark) defects.push('Missing dark/light theme coverage.');
  if (!hasResponsive) defects.push('Missing responsive layout rules.');
  if (!hasMotionSafety) defects.push('Animated styles lack reduced-motion safety.');

  // 5. Cascade & Specificity Hygiene (15 pts)
  let cascade = 15;
  const hasImportant = /!important/.test(source) || (!isStyleX && /\s![a-z]+-/.test(source));
  if (hasImportant) {
    cascade -= 8;
    defects.push('Uses `!important` specificity override.');
  }
  if (/<style\b/.test(source)) {
    cascade -= 7;
    defects.push('Injects unscoped global `<style>` tag.');
  }
  cascade = Math.max(0, cascade);

  const total = validity + tokens + a11y + responsiveDarkMotion + cascade;
  return {
    stack,
    target: 'html',
    total,
    valid: balanced && hasExportComp && hasJsx && hasStylexApi,
    axes: { validity, tokens, a11y, responsiveDarkMotion, cascade },
    defects,
  };
}

/**
 * Grade Track 2 (Universal Multi-Target): checks Web + SwiftUI 6 + Jetpack Compose from one
 * shared `tokens.pc` + `contracts.pc` via real `dotwork verify --strict --json`.
 */
export function gradeMultiTargetPaperclipSubmission({ files, entries }) {
  const perTarget = {};
  let sum = 0;
  let allValid = true;
  const defects = [];

  for (const [targetName, entry] of Object.entries(entries)) {
    const res = gradePaperclipSubmission({ files, entry, strict: true });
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

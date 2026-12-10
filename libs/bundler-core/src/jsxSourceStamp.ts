/**
 * Lightweight dev-only JSX opening-tag stamper.
 *
 * Appends `data-dw-src="<relFile>:<line>"` onto hand-written intrinsic HTML/SVG JSX tags
 * (e.g. `<div>`, `<button>`, `<header>`) that do not already declare `data-dw-src` or
 * `data-pc-node`. Strictly dev-only so production builds ship zero provenance attributes.
 */

const INTRINSIC_TAG_RE = /<([a-z][a-zA-Z0-9-]*)(?=[\s/>])/g;

function isInsideCommentOrString(src: string, idx: number): boolean {
  // Fast line-local check for `//` comments or backtick/string lines; we also skip tags
  // preceded by word/identifier/comparison characters like `a < b` or `Array<string>`.
  const prev = idx > 0 ? src[idx - 1] : '';
  if (/[a-zA-Z0-9_$)\]}]/.test(prev)) {
    return true;
  }
  const lineStart = src.lastIndexOf('\n', idx - 1) + 1;
  const beforeOnLine = src.slice(lineStart, idx);
  if (beforeOnLine.includes('//')) {
    return true;
  }
  return false;
}

function findTagClose(src: string, start: number): number {
  let i = start;
  let braceDepth = 0;
  let quote: '' | '"' | "'" | '`' = '';
  while (i < src.length) {
    const ch = src[i]!;
    if (quote) {
      if (ch === '\\') {
        i += 2;
        continue;
      }
      if (ch === quote) quote = '';
      i += 1;
      continue;
    }
    if (ch === '"' || ch === "'" || ch === '`') {
      quote = ch;
      i += 1;
      continue;
    }
    if (ch === '{') {
      braceDepth += 1;
      i += 1;
      continue;
    }
    if (ch === '}') {
      if (braceDepth > 0) braceDepth -= 1;
      i += 1;
      continue;
    }
    if (braceDepth === 0 && ch === '>') {
      return i;
    }
    i += 1;
  }
  return -1;
}

function countLineAt(src: string, index: number): number {
  let line = 1;
  for (let i = 0; i < index; i += 1) {
    if (src.charCodeAt(i) === 10) line += 1;
  }
  return line;
}

export function stampJsxSourceAttributes(code: string, relFile: string): string {
  if (!code || !relFile) return code;
  const cleanFile = relFile.replace(/\\/g, '/').replace(/^\/+/, '');
  const edits: Array<{ at: number; insert: string }> = [];

  INTRINSIC_TAG_RE.lastIndex = 0;
  let m: RegExpExecArray | null;
  while ((m = INTRINSIC_TAG_RE.exec(code)) !== null) {
    const tagStart = m.index;
    const tagName = m[1]!;
    if (isInsideCommentOrString(code, tagStart)) {
      continue;
    }
    // Skip TypeScript generic types like `useState<string>()` or `Record<string, number>`.
    const afterNameIdx = tagStart + 1 + tagName.length;
    const closeIdx = findTagClose(code, afterNameIdx);
    if (closeIdx === -1) continue;

    const tagBody = code.slice(afterNameIdx, closeIdx);
    // Heuristic: skip `<tag>` that looks like a TS type argument (contains `=>`, `|`, `,` outside braces/quotes).
    if (tagBody.length === 0) {
      // Check if immediately followed by `(` or `,` or `;` or `)` (e.g. `foo<div` doesn't happen, `<string>(` does).
      const afterClose = code.slice(closeIdx + 1, closeIdx + 4).trimStart();
      if (
        afterClose.startsWith('(') &&
        !/^(div|span|p|a|button|section|article|main|header|footer|nav|aside|ul|ol|li|form|label|h[1-6]|table|tr|td|th|svg|g|path|img|input|textarea|select|dialog)$/.test(
          tagName,
        )
      ) {
        continue;
      }
    }
    if (tagBody.includes('data-dw-src') || tagBody.includes('data-pc-id')) {
      continue;
    }

    const line = countLineAt(code, tagStart);
    const insertAt = closeIdx > afterNameIdx && code[closeIdx - 1] === '/' ? closeIdx - 1 : closeIdx;
    edits.push({
      at: insertAt,
      insert: ` data-dw-src="${cleanFile}:${line}"`,
    });
  }

  if (edits.length === 0) return code;
  let out = code;
  for (let i = edits.length - 1; i >= 0; i -= 1) {
    const { at, insert } = edits[i]!;
    out = out.slice(0, at) + insert + out.slice(at);
  }
  return out;
}

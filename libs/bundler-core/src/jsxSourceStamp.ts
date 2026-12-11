/**
 * AST-backed dev-only JSX opening-tag stamper.
 *
 * Appends `data-dw-src="<relFile>:<line>"` onto hand-written intrinsic HTML/SVG JSX tags
 * (e.g. `<div>`, `<button>`, `<header>`) that do not already declare `data-dw-src` or
 * `data-pc-id`. Strictly dev-only so production builds ship zero provenance attributes.
 *
 * Uses the TypeScript compiler AST (`ts.createSourceFile`) when `typescript` is available
 * in the Node module graph (zero regex false positives on generics, comments, or template
 * strings), with a defensive fallback scanner for bare-JS environments.
 */
import { createRequire } from 'node:module';

interface TsLike {
  ScriptTarget: { Latest: number };
  ScriptKind: { TSX: number; JSX: number };
  SyntaxKind: {
    JsxOpeningElement: number;
    JsxSelfClosingElement: number;
    JsxAttribute: number;
    Identifier: number;
  };
  createSourceFile(
    fileName: string,
    sourceText: string,
    languageVersion: number,
    setParentNodes?: boolean,
    scriptKind?: number,
  ): TsSourceFileLike;
  forEachChild(node: TsNodeLike, cb: (child: TsNodeLike) => void): void;
}

interface TsSourceFileLike extends TsNodeLike {
  getLineAndCharacterOfPosition(pos: number): { line: number; character: number };
}

interface TsNodeLike {
  kind: number;
  pos: number;
  end: number;
  getStart?(sourceFile?: TsSourceFileLike): number;
  tagName?: { kind: number; text?: string; getText?(sf: TsSourceFileLike): string };
  attributes?: {
    properties?: Array<{
      kind: number;
      name?: { text?: string; getText?(sf: TsSourceFileLike): string };
    }>;
  };
}

let cachedTs: TsLike | null | undefined;

function loadTypeScript(): TsLike | null {
  if (cachedTs !== undefined) return cachedTs;
  try {
    const req = createRequire(import.meta.url);
    cachedTs = req('typescript') as TsLike;
  } catch {
    cachedTs = null;
  }
  return cachedTs;
}

function stampWithTsAst(ts: TsLike, code: string, cleanFile: string): string {
  const kind = cleanFile.endsWith('.jsx') ? ts.ScriptKind.JSX : ts.ScriptKind.TSX;
  const sf = ts.createSourceFile(cleanFile, code, ts.ScriptTarget.Latest, true, kind);
  const edits: Array<{ at: number; insert: string }> = [];

  const visit = (node: TsNodeLike) => {
    const isOpening = node.kind === ts.SyntaxKind.JsxOpeningElement;
    const isSelfClosing = node.kind === ts.SyntaxKind.JsxSelfClosingElement;
    if ((isOpening || isSelfClosing) && node.tagName) {
      const tagName =
        node.tagName.kind === ts.SyntaxKind.Identifier
          ? (node.tagName.text ?? '')
          : (node.tagName.getText?.(sf) ?? '');
      // Only stamp intrinsic lowercase HTML/SVG elements (not PascalCase React components).
      if (/^[a-z][a-zA-Z0-9-]*$/.test(tagName)) {
        const props = node.attributes?.properties ?? [];
        const alreadyStamped = props.some((p) => {
          if (p.kind !== ts.SyntaxKind.JsxAttribute || !p.name) return false;
          const attrName = p.name.text ?? p.name.getText?.(sf) ?? '';
          return attrName === 'data-dw-src' || attrName === 'data-pc-id';
        });
        if (!alreadyStamped) {
          const startPos = node.getStart ? node.getStart(sf) : node.pos;
          const { line } = sf.getLineAndCharacterOfPosition(startPos);
          // Insert right before `/>` (self-closing) or `>` (opening).
          const insertAt = isSelfClosing ? node.end - 2 : node.end - 1;
          if (insertAt > startPos && insertAt <= code.length) {
            edits.push({
              at: insertAt,
              insert: ` data-dw-src="${cleanFile}:${line + 1}"`,
            });
          }
        }
      }
    }
    ts.forEachChild(node, visit);
  };

  visit(sf);
  if (edits.length === 0) return code;
  edits.sort((a, b) => b.at - a.at);
  let out = code;
  for (const { at, insert } of edits) {
    out = out.slice(0, at) + insert + out.slice(at);
  }
  return out;
}

const INTRINSIC_TAG_RE = /<([a-z][a-zA-Z0-9-]*)(?=[\s/>])/g;

function isInsideCommentOrString(src: string, idx: number): boolean {
  const prev = idx > 0 ? src[idx - 1] : '';
  if (/[a-zA-Z0-9_$)\]}]/.test(prev)) return true;
  const lineStart = src.lastIndexOf('\n', idx - 1) + 1;
  const beforeOnLine = src.slice(lineStart, idx);
  return beforeOnLine.includes('//');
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
    if (braceDepth === 0 && ch === '>') return i;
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

function stampFallbackScanner(code: string, cleanFile: string): string {
  const edits: Array<{ at: number; insert: string }> = [];
  INTRINSIC_TAG_RE.lastIndex = 0;
  let m: RegExpExecArray | null;
  while ((m = INTRINSIC_TAG_RE.exec(code)) !== null) {
    const tagStart = m.index;
    const tagName = m[1]!;
    if (isInsideCommentOrString(code, tagStart)) continue;
    const afterNameIdx = tagStart + 1 + tagName.length;
    const closeIdx = findTagClose(code, afterNameIdx);
    if (closeIdx === -1) continue;
    const tagBody = code.slice(afterNameIdx, closeIdx);
    if (tagBody.length === 0) {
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
    if (tagBody.includes('data-dw-src') || tagBody.includes('data-pc-id')) continue;
    const line = countLineAt(code, tagStart);
    const insertAt = closeIdx > afterNameIdx && code[closeIdx - 1] === '/' ? closeIdx - 1 : closeIdx;
    edits.push({ at: insertAt, insert: ` data-dw-src="${cleanFile}:${line}"` });
  }
  if (edits.length === 0) return code;
  let out = code;
  for (let i = edits.length - 1; i >= 0; i -= 1) {
    const { at, insert } = edits[i]!;
    out = out.slice(0, at) + insert + out.slice(at);
  }
  return out;
}

export function stampJsxSourceAttributes(code: string, relFile: string): string {
  if (!code || !relFile) return code;
  const cleanFile = relFile.replace(/\\/g, '/').replace(/^\/+/, '');
  const ts = loadTypeScript();
  if (ts) {
    try {
      return stampWithTsAst(ts, code, cleanFile);
    } catch {
      return stampFallbackScanner(code, cleanFile);
    }
  }
  return stampFallbackScanner(code, cleanFile);
}

// Vite production-build plugin that strips test-only `schemas: { ... }` blocks from
// Tinkertank-generated `*.gen.ts` RuntimeSpec modules.
//
// `libs/studio/src/machines/runtime.ts` never reads `spec.schemas` at runtime — only
// `testing.ts` (`autoVerifyContext` chaos fuzzing) consumes it. Removing those metadata tables
// during production builds is 100% lossless and eliminates ~300–500 kB raw of dead fuzzing data.

/**
 * Strips the top-level `  schemas: { ... },` property from a Tinkertank-generated `*.gen.ts`
 * source string using a string/comment-aware balanced-brace scan (zero regex guesswork).
 */
export function stripGeneratedMachineSchemas(code) {
  const marker = '\n  schemas: {';
  const start = code.indexOf(marker);
  if (start === -1) return code;

  const openBrace = start + marker.length - 1; // points at `{`
  let depth = 0;
  let i = openBrace;
  let inSingle = false;
  let inDouble = false;
  let inTemplate = false;
  let inLineComment = false;
  let inBlockComment = false;

  while (i < code.length) {
    const ch = code[i];
    const next = code[i + 1];

    if (inLineComment) {
      if (ch === '\n') inLineComment = false;
      i += 1;
      continue;
    }
    if (inBlockComment) {
      if (ch === '*' && next === '/') {
        inBlockComment = false;
        i += 2;
        continue;
      }
      i += 1;
      continue;
    }
    if (inSingle) {
      if (ch === '\\') {
        i += 2;
        continue;
      }
      if (ch === "'") inSingle = false;
      i += 1;
      continue;
    }
    if (inDouble) {
      if (ch === '\\') {
        i += 2;
        continue;
      }
      if (ch === '"') inDouble = false;
      i += 1;
      continue;
    }
    if (inTemplate) {
      if (ch === '\\') {
        i += 2;
        continue;
      }
      if (ch === '`') inTemplate = false;
      i += 1;
      continue;
    }

    if (ch === '/' && next === '/') {
      inLineComment = true;
      i += 2;
      continue;
    }
    if (ch === '/' && next === '*') {
      inBlockComment = true;
      i += 2;
      continue;
    }
    if (ch === "'") {
      inSingle = true;
      i += 1;
      continue;
    }
    if (ch === '"') {
      inDouble = true;
      i += 1;
      continue;
    }
    if (ch === '`') {
      inTemplate = true;
      i += 1;
      continue;
    }

    if (ch === '{') {
      depth += 1;
    } else if (ch === '}') {
      depth -= 1;
      if (depth === 0) {
        let end = i + 1;
        if (code[end] === ',') end += 1;
        return code.slice(0, start) + code.slice(end);
      }
    }
    i += 1;
  }

  return code;
}

export function stripMachineSchemasPlugin() {
  return {
    name: 'dotwork-strip-machine-schemas',
    apply: 'build',
    enforce: 'pre',
    transform(code, id) {
      const cleanId = id.split('?', 1)[0];
      if (!cleanId.endsWith('.gen.ts')) return null;
      const stripped = stripGeneratedMachineSchemas(code);
      if (stripped === code) return null;
      return { code: stripped, map: null };
    },
  };
}

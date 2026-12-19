import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const HERE = path.dirname(fileURLToPath(import.meta.url));
const STUDIO_ROOT = path.resolve(HERE, '..');
const MACHINES_DIR = path.join(STUDIO_ROOT, 'machines');
const RUNTIME_DIR = path.join(STUDIO_ROOT, 'src', 'runtime');

test('Studio runtime bus listeners only subscribe to real declared .machine pub facts', () => {
  const declared = new Set<string>();
  const contextNames = new Set<string>();

  for (const file of fs.readdirSync(MACHINES_DIR)) {
    if (!file.endsWith('.machine')) continue;
    const text = fs.readFileSync(path.join(MACHINES_DIR, file), 'utf8');
    const ctxMatch = /\bcontext\s+(\w+)/.exec(text);
    if (!ctxMatch) continue;
    const ctxName = ctxMatch[1]!;
    contextNames.add(ctxName);
    for (const m of text.matchAll(/\bpub\s+fact\s+(\w+)/g)) {
      declared.add(`${ctxName}/${m[1]!}`);
    }
  }

  assert.ok(declared.size > 50, `expected >50 declared pub facts, got ${declared.size}`);

  const mismatches: string[] = [];
  for (const file of fs.readdirSync(RUNTIME_DIR)) {
    if (!file.endsWith('.ts')) continue;
    const full = path.join(RUNTIME_DIR, file);
    const lines = fs.readFileSync(full, 'utf8').split('\n');
    lines.forEach((line, idx) => {
      for (const m of line.matchAll(/['"]([a-zA-Z0-9_]+)\/([a-zA-Z0-9_]+)['"]/g)) {
        const ctx = m[1]!;
        const fact = m[2]!;
        if (!contextNames.has(ctx)) continue;
        const fq = `${ctx}/${fact}`;
        if (!declared.has(fq)) {
          mismatches.push(`${file}:${idx + 1} subscribes to undeclared pub fact "${fq}"`);
        }
      }
    });
  }

  assert.deepEqual(
    mismatches,
    [],
    `Found dead MachineGroup bus fact subscriptions:\n${mismatches.join('\n')}`,
  );
});

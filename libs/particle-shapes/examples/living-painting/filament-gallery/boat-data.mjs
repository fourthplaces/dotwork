// Node only. Reads the boat book's recovered paintings from <artdir>/layers. Each sheet is comments
// then `const NAME = {json};`, and is parsed as data: nothing in it is ever executed.
import { readFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

const BOOK = new URL('../../finding-light/boat-and-waves.book.json', import.meta.url);
const WANTED = [
  'starry.sky', 'starry.clouds', 'starry.wave_far', 'starry.wave_mid', 'starry.wave_near',
  'boat.v135', 'boat.v180', 'bird.starry', 'bird_side.starry',
];
// Comments (and blank space) ahead of the declaration.
const LEAD = /^(?:\s|\/\/[^\n]*(?:\n|$)|\/\*[\s\S]*?\*\/)*/;

function readSheet(path, name) {
  const source = readFileSync(path, 'utf8').replace(/^﻿/, '').replace(LEAD, '');
  const head = /^const\s+([A-Za-z_$][\w$]*)\s*=\s*/.exec(source);
  if (head?.[1] !== name) throw new Error(`${path}: expected "const ${name} = {...};"`);
  const literal = source.slice(head[0].length).trimEnd().replace(/;$/, '');
  try {
    return JSON.parse(literal);
  } catch (error) {
    throw new Error(`${path}: ${name} is not plain JSON (${error.message})`);
  }
}

/**
 * The nine paintings the boat book names.
 * @param {string} artdir Holds layers/paintings-*.js.
 * @returns {Record<string, unknown>} Full dot-name (`starry.sky`) to paint data.
 */
export function readBoatPaintings(artdir) {
  const { paintings } = JSON.parse(readFileSync(BOOK, 'utf8')).book;
  const sheets = new Map();
  return Object.fromEntries(WANTED.map((full) => {
    const [group, short] = full.split('.');
    if (!sheets.has(group)) {
      const { file, kept } = paintings[group];
      sheets.set(group, readSheet(join(resolve(artdir), file), kept));
    }
    const sheet = sheets.get(group);
    if (!Object.hasOwn(sheet, short)) throw new Error(`No painting "${full}" in ${paintings[group].file}`);
    return [full, sheet[short]];
  }));
}

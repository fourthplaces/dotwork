// Where uploaded files live: PDFs, sketches, and later recordings.
// On this machine they are files in a folder. When the Studio is hosted, a second
// implementation of `Storage` will keep them in S3-style object storage instead;
// nothing else needs to change, because the database only ever holds a file's key.
import { mkdir, readFile, writeFile } from 'node:fs/promises';
import { dirname, join, normalize } from 'node:path';

export interface Storage {
  put(key: string, bytes: Uint8Array): Promise<void>;
  get(key: string): Promise<Uint8Array | null>;
}

const TYPES: Record<string, string> = { png: 'image/png', jpg: 'image/jpeg', pdf: 'application/pdf', mp3: 'audio/mpeg', m4a: 'audio/mp4', mp4: 'audio/mp4', wav: 'audio/wav', aac: 'audio/aac', ogg: 'audio/ogg', webm: 'audio/webm' };
export function typeOf(key: string): string { return TYPES[key.split('.').pop()!.toLowerCase()] || 'application/octet-stream'; }

export function diskStorage(dir: string): Storage {
  const path = (key: string) => {
    const p = normalize(join(dir, key));
    if (!p.startsWith(normalize(dir))) throw new Error('Bad file key');
    return p;
  };
  return {
    async put(key, bytes) { const p = path(key); await mkdir(dirname(p), { recursive: true }); await writeFile(p, bytes); },
    async get(key) { try { return new Uint8Array(await readFile(path(key))); } catch { return null; } },
  };
}

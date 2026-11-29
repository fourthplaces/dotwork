// A backup is everything the Studio holds, in one zip file: data.json (folders, pages, pictures,
// history, settings) and the files they point to (recordings and sketches). Restoring one replaces
// what a Studio holds with what the backup holds. It is how pages move from one machine to another.
import { crc32, inflateRawSync } from 'node:zlib';
import type { Db } from './db.ts';
import type { Storage } from './storage.ts';

// in the order they must go back in: what is pointed to before what points to it
const TABLES = ['folder', 'page', 'marker', 'shape', 'source', 'message', 'revision', 'setting'] as const;
type Rows = Record<string, unknown>[];
interface Data { v: 3; madeAt: string; folder: Rows; page: Rows; marker: Rows; shape: Rows; source: Rows; message: Rows; revision: Rows; setting: Rows; }

// ---------- zip, files stored as they are (recordings are already compressed) ----------
function zip(files: { name: string; bytes: Uint8Array }[]): Buffer {
  const parts: Buffer[] = [], index: Buffer[] = [];
  let at = 0;
  for (const f of files) {
    const name = Buffer.from(f.name), sum = crc32(f.bytes), size = f.bytes.length;
    const head = Buffer.alloc(30);
    head.writeUInt32LE(0x04034b50, 0); head.writeUInt16LE(20, 4); head.writeUInt16LE(0x0800, 6); head.writeUInt32LE(sum, 14); head.writeUInt32LE(size, 18); head.writeUInt32LE(size, 22); head.writeUInt16LE(name.length, 26);
    const entry = Buffer.alloc(46);
    entry.writeUInt32LE(0x02014b50, 0); entry.writeUInt16LE(20, 4); entry.writeUInt16LE(20, 6); entry.writeUInt16LE(0x0800, 8); entry.writeUInt32LE(sum, 16); entry.writeUInt32LE(size, 20); entry.writeUInt32LE(size, 24); entry.writeUInt16LE(name.length, 28); entry.writeUInt32LE(at, 42);
    parts.push(head, name, Buffer.from(f.bytes)); index.push(entry, name);
    at += 30 + name.length + size;
  }
  const dir = Buffer.concat(index), end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0); end.writeUInt16LE(files.length, 8); end.writeUInt16LE(files.length, 10); end.writeUInt32LE(dir.length, 12); end.writeUInt32LE(at, 16);
  return Buffer.concat([...parts, dir, end]);
}
function unzip(buf: Buffer): Map<string, Buffer> {
  let end = buf.length - 22;
  while (end >= 0 && buf.readUInt32LE(end) !== 0x06054b50) end--;
  if (end < 0) throw new Error('That file is not a backup.');
  const out = new Map<string, Buffer>();
  let at = buf.readUInt32LE(end + 16);
  for (let i = 0, n = buf.readUInt16LE(end + 10); i < n; i++) {
    const method = buf.readUInt16LE(at + 10), packed = buf.readUInt32LE(at + 20), nameLen = buf.readUInt16LE(at + 28), skip = buf.readUInt16LE(at + 30) + buf.readUInt16LE(at + 32), from = buf.readUInt32LE(at + 42);
    const name = buf.subarray(at + 46, at + 46 + nameLen).toString();
    const start = from + 30 + buf.readUInt16LE(from + 26) + buf.readUInt16LE(from + 28), raw = buf.subarray(start, start + packed);
    if (!name.endsWith('/')) out.set(name, method === 8 ? inflateRawSync(raw) : Buffer.from(raw));
    at += 46 + nameLen + skip;
  }
  return out;
}

/** Every file the data points to: recordings (now and in history) and sketches. */
function keysIn(data: Data): string[] {
  const keys = new Set<string>();
  for (const p of data.page) if (p.audio_key) keys.add(String(p.audio_key));
  for (const p of data.source) keys.add(String(p.file_key));
  for (const r of data.revision) { const s = typeof r.state === 'string' ? JSON.parse(r.state) : (r.state as any); if (s?.audioKey) keys.add(s.audioKey); }
  return [...keys];
}

export async function makeBackup(db: Db, storage: Storage): Promise<Buffer> {
  const data = { v: 3, madeAt: new Date().toISOString() } as Data;
  for (const t of TABLES) data[t] = (await db.query(`select * from ${t}`)).rows;
  const files = [{ name: 'data.json', bytes: Buffer.from(JSON.stringify(data, null, 1)) as Uint8Array }];
  for (const key of keysIn(data)) { const bytes = await storage.get(key); if (bytes) files.push({ name: 'files/' + key, bytes }); }
  return zip(files);
}

/** Replaces everything with what the backup holds. Nothing is touched unless the whole backup reads cleanly. */
export async function restoreBackup(db: Db, storage: Storage, bytes: Buffer): Promise<{ pages: number; folders: number; files: number }> {
  const held = unzip(bytes), json = held.get('data.json');
  if (!json) throw new Error('That file is not a backup.');
  const data = JSON.parse(json.toString()) as Data;
  if ((data as any).v === 1 || (data as any).v === 2) throw new Error('That backup was made before marks were kept in the text. It cannot be put back into this version; nothing was changed.');
  if (data.v !== 3 || !TABLES.every((t) => Array.isArray(data[t]))) throw new Error('That backup was made by a version this cannot read.');
  const keys = keysIn(data), missing = keys.filter((k) => !held.has('files/' + k));
  if (missing.length) throw new Error(`The backup is missing ${missing.length} of its files, so nothing was changed.`);

  for (const key of keys) await storage.put(key, held.get('files/' + key)!);
  // a folder's parent goes in before the folder
  const folders = [...data.folder].sort((a, b) => Number(!!a.parent_id) - Number(!!b.parent_id));
  await db.all(async (db) => {
    for (const t of [...TABLES].reverse()) await db.query(`delete from ${t}`);
    for (const t of TABLES) {
      const rows = t === 'folder' ? folders : data[t];
      for (const row of rows) {
        const cols = Object.keys(row).filter((c) => /^[a-z_]+$/.test(c));
        const values = cols.map((c) => (row[c] !== null && typeof row[c] === 'object' ? JSON.stringify(row[c]) : row[c]));
        await db.query(`insert into ${t} (${cols.map((c) => '"' + c + '"').join(', ')}) values (${cols.map((_, i) => '$' + (i + 1)).join(', ')})`, values);
      }
    }
  });
  return { pages: data.page.length, folders: data.folder.length, files: keys.length };
}

// ZIP `.dotwork` entries through fflate: the directory is listed without decoding anything, and each
// entry (stored, as dotwork-export writes them, or deflated) is decoded only when asked. Integrity is
// the asset's sha256 and declared size, checked by the container; here only names and shape.

import { unzipSync } from 'fflate';

export interface ZipEntry {
  name: string;
  size: number;
  compressedSize: number;
  compression: number;
}

/** True when `bytes` start like a ZIP (`PK\x03\x04`, or an empty archive's `PK\x05\x06`). */
export function isZip(bytes: Uint8Array): boolean {
  return (
    bytes.length >= 4 &&
    bytes[0] === 0x50 &&
    bytes[1] === 0x4b &&
    ((bytes[2] === 0x03 && bytes[3] === 0x04) || (bytes[2] === 0x05 && bytes[3] === 0x06))
  );
}

/** dotwork-export `is_safe_entry_path`: relative, `/`-separated, no empty/`.`/`..` step, `\`, `:` or control. */
export function isSafeEntryPath(path: string): boolean {
  return (
    path.length > 0 &&
    !path.startsWith('/') &&
    !path.includes('\\') &&
    !path.includes(':') &&
    !/[\u0000-\u001f\u007f-\u009f]/.test(path) &&
    path.split('/').every((part) => part !== '' && part !== '.' && part !== '..')
  );
}

export class ZipArchive {
  readonly entries: ReadonlyMap<string, ZipEntry>;

  constructor(readonly bytes: Uint8Array, maxEntries = 10_000) {
    const entries = new Map<string, ZipEntry>();
    unzipSync(bytes, {
      filter: (file) => {
        if (file.name.endsWith('/')) return false;
        if (!isSafeEntryPath(file.name)) throw new Error(`ZIP entry "${file.name}" isn't a path inside the bundle.`);
        if (entries.has(file.name)) throw new Error(`ZIP entry "${file.name}" appears twice.`);
        if (entries.size >= maxEntries) throw new Error(`The ZIP has more than ${maxEntries} entries.`);
        entries.set(file.name, {
          name: file.name,
          size: file.originalSize,
          compressedSize: file.size,
          compression: file.compression,
        });
        return false;
      },
    });
    this.entries = entries;
  }

  /** One entry's bytes, decoded now. */
  read(name: string): Uint8Array {
    const entry = this.entries.get(name);
    if (!entry) throw new Error(`The ZIP has no entry "${name}".`);
    const out = unzipSync(this.bytes, { filter: (file) => file.name === name })[name];
    if (!out || out.length !== entry.size) throw new Error(`ZIP entry "${name}" doesn't read as ${entry.size} bytes.`);
    return out;
  }
}

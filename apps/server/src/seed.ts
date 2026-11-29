// Puts the pages the Reader started with into an empty database.
// These three are visible although they have no recordings yet: the one exception to the
// rule that a page needs a recording to be visible, kept so the Reader is not empty.
import { readFile } from 'node:fs/promises';
import type { Library, Page } from '@dotwork/content';
import type { Db } from './db.ts';

const here = new URL('../seed/', import.meta.url);
const json = async <T>(name: string) => JSON.parse(await readFile(new URL(name, here), 'utf8')) as T;

export async function seed(db: Db): Promise<boolean> {
  const { rows } = await db.query<{ n: string }>('select count(*) as n from page');
  if (Number(rows[0].n) > 0) return false;
  const lib = await json<Library>('library.json');
  const home = await json<Page>(`pages/${lib.home}.json`);
  await db.query('insert into page (id, title, visible, is_home, lines) values ($1, $2, true, true, $3)', [home.id, home.title, JSON.stringify(home.lines)]);
  for (let ci = 0; ci < lib.collections.length; ci++) {
    const col = lib.collections[ci];
    await db.query('insert into folder (id, title, position, visible) values ($1, $2, $3, true)', [col.id, col.title, ci]);
    let pos = 0;
    for (const ch of col.chapters) for (const ref of ch.pages) {
      const pg = await json<Page>(`pages/${ref.id}.json`);
      await db.query('insert into page (id, folder_id, title, position, visible, lines) values ($1, $2, $3, $4, true, $5)', [pg.id, col.id, pg.title, pos++, JSON.stringify(pg.lines)]);
    }
  }
  return true;
}

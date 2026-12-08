// Writes what the runtime's old upgrade (`upgradeLegacyModuleJson` in the checked-in
// libs/render-host/wasm/pkg-studio build) makes of every module under libs/render-host/assets/modules,
// one file per module folder in tests/golden/upgrade/, and what `upgradeProjectJson` makes of
// examples/examples.dotwork-board in tests/golden/project/examples.json. tests/upgrade_goldens.rs compares
// `upgrade_legacy_module_json` and `upgrade_project_json` against these files.
//
//   node libs/rust/dotwork-schema/tests/golden/upgrade_goldens.mjs
//
// Run it again only when a module.json changes; the outputs are the old upgrade's, so they don't change
// with this crate. Reads only inside the repository; no network.

import { mkdirSync, readdirSync, readFileSync, writeFileSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

const renderHost = new URL('../../../../render-host/', import.meta.url);
const { initSync, upgradeLegacyModuleJson, upgradeProjectJson } = await import(new URL('wasm/pkg-studio/runtime_wasm.js', renderHost));
initSync({ module: readFileSync(new URL('wasm/pkg-studio/runtime_wasm_bg.wasm', renderHost)) });

const modules = new URL('assets/modules/', renderHost);
const out = new URL('upgrade/', import.meta.url);
mkdirSync(out, { recursive: true });

const folders = readdirSync(modules, { withFileTypes: true })
  .filter((entry) => entry.isDirectory() && existsSync(new URL(`${entry.name}/module.json`, modules)))
  .map((entry) => entry.name)
  .sort();

let failed = 0;
for (const folder of folders) {
  const raw = readFileSync(new URL(`${folder}/module.json`, modules), 'utf8');
  const target = new URL(`${folder}.json`, out);
  try {
    // Written exactly as the old upgrade returned it: going through JSON.parse would round integers
    // past 2^53 and change number text.
    const upgraded = upgradeLegacyModuleJson(raw);
    JSON.parse(upgraded);
    writeFileSync(target, upgraded.endsWith('\n') ? upgraded : `${upgraded}\n`);
    console.log(`wrote ${fileURLToPath(target)}`);
  } catch (error) {
    failed += 1;
    console.error(`${folder}: the old upgrade refused it: ${error}`);
  }
}
console.log(`${folders.length - failed} of ${folders.length} modules`);

// And `upgradeProjectJson` on the example board, into tests/golden/project/examples.json.
const projects = new URL('project/', import.meta.url);
mkdirSync(projects, { recursive: true });
const board = new URL('../../../../../examples/examples.dotwork-board', import.meta.url);
try {
  const upgraded = upgradeProjectJson(readFileSync(board, 'utf8'));
  JSON.parse(upgraded);
  const target = new URL('examples.json', projects);
  writeFileSync(target, upgraded.endsWith('\n') ? upgraded : `${upgraded}\n`);
  console.log(`wrote ${fileURLToPath(target)}`);
} catch (error) {
  failed += 1;
  console.error(`examples.dotwork-board: the old project upgrade refused it: ${error}`);
}
process.exit(failed === 0 && folders.length > 0 ? 0 : 1);

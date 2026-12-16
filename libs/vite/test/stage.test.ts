import assert from 'node:assert/strict';
import test from 'node:test';
import {
  dotworkBuild,
  dotworkServe,
  renderStageEntryModule,
  renderStageHtml,
  resolveStageEntryViteUrl,
  sanitizeComponentName,
  sanitizeStageEntryPath,
  VIRTUAL_STAGE_BRIDGE_ID,
  VIRTUAL_STAGE_ENTRY_ID,
} from '../src/index.ts';

test('sanitizeStageEntryPath and sanitizeComponentName reject traversal and unsafe inputs', () => {
  assert.equal(sanitizeStageEntryPath('screens/SignalsWorkbench.pc'), 'screens/SignalsWorkbench.pc');
  assert.equal(sanitizeStageEntryPath('/button.pc'), 'button.pc');
  assert.equal(sanitizeStageEntryPath('../secret.pc'), null);
  assert.equal(sanitizeStageEntryPath('screens/foo.tsx'), null);
  assert.equal(sanitizeStageEntryPath('javascript:alert(1).pc'), null);

  assert.equal(sanitizeComponentName('SignalsWorkbench'), 'SignalsWorkbench');
  assert.equal(sanitizeComponentName('Bad;Name()'), null);
});

test('resolveStageEntryViteUrl resolves in-root and out-of-root .pc files safely', () => {
  assert.equal(
    resolveStageEntryViteUrl('/repo/app', '/repo/app/pc', 'screens/Home.pc'),
    '/pc/screens/Home.pc',
  );
  assert.equal(
    resolveStageEntryViteUrl('/repo/app', '/repo/design/pc', 'screens/Home.pc'),
    '/@fs/repo/design/pc/screens/Home.pc',
  );
  assert.equal(resolveStageEntryViteUrl('/repo/app', '/repo/app/pc', '../../etc/passwd.pc'), null);
});

test('renderStageHtml and renderStageEntryModule wire single-source bridge, wrapper, and error boundary', () => {
  const html = renderStageHtml('Prism Stage');
  assert.match(html, /<div id="dw-stage-root"><\/div>/);
  assert.match(html, /src="\/@vite\/client"/);
  assert.match(html, /src="\/@dotwork\/stage-entry\.tsx"/);

  const mod = renderStageEntryModule({
    pcDirVitePrefix: '/pc',
    wrapperModuleId: '/src/dotwork-stage.tsx',
    extraImports: ['@fourthplaces/prism-ui/fonts.css'],
  });
  assert.match(mod, /attachDomCanvasBridge/);
  assert.match(mod, /import \* as UserStageWrapperModule from "\/src\/dotwork-stage\.tsx"/);
  assert.match(mod, /import "@fourthplaces\/prism-ui\/fonts\.css"/);
  assert.match(mod, /PcStageErrorBoundary/);
  assert.match(mod, /dotwork:hmr-settled/);
  assert.match(mod, /onPatchNodeOverrides/);
  assert.match(mod, /onSelectNode/);
  assert.match(mod, /__dwVariants/);
});

test('dotworkServe resolves virtual stage modules while dotworkBuild emits zero stage artifacts', async () => {
  const servePlugin = dotworkServe({
    stage: {
      wrapper: './src/dotwork-stage.tsx',
    },
  });
  assert.equal(servePlugin.resolveId?.(VIRTUAL_STAGE_ENTRY_ID), VIRTUAL_STAGE_ENTRY_ID);
  assert.equal(servePlugin.resolveId?.(VIRTUAL_STAGE_BRIDGE_ID), VIRTUAL_STAGE_BRIDGE_ID);
  const bridgeSrc = await servePlugin.load?.(VIRTUAL_STAGE_BRIDGE_ID);
  assert.equal(
    bridgeSrc,
    "export { attachDomCanvasBridge, computeRevealOverrides } from '@dotwork/code-runtime';\n",
  );

  const disabledServe = dotworkServe({ stage: false });
  assert.equal(disabledServe.resolveId?.(VIRTUAL_STAGE_ENTRY_ID), null);

  // Production build plugin MUST NOT resolve or bundle stage modules (zero prod bytes!)
  const buildPlugin = dotworkBuild({});
  assert.equal(buildPlugin.resolveId?.(VIRTUAL_STAGE_ENTRY_ID), null);
  assert.equal(buildPlugin.resolveId?.(VIRTUAL_STAGE_BRIDGE_ID), null);
});

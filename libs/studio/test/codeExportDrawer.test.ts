import assert from 'node:assert/strict';
import test from 'node:test';
import {
  RenderEngineRegistry,
  type EngineExportFormat,
  type RenderEnginePlugin,
  type StageHost,
} from '@dotwork/stage-protocol';
import { createStudioCommandRegistry } from '../src/commands/registry.ts';
import {
  formatByteCount,
  formatExportArtifactMeta,
  resolveDefaultFormatId,
  resolveExportFormats,
} from '../src/domains/export/exportCatalog.ts';
import { createCodeExportDrawerContext } from '../src/machines/contexts/codeExportDrawer.gen.ts';
import { codeExportDrawerPure } from '../src/machines/contexts/codeExportDrawer.pure.ts';
import { createMachineGroup } from '../src/machines/runtime.ts';
import type { DotworkSessionClient } from '../src/session/client.ts';
import {
  createCodeExportDrawerController,
  type CodeExportDownloadPayload,
} from '../src/session/codeExportDrawerController.ts';
import { createStudioRuntime } from '../src/studio/studioRuntime.ts';

test('resolveExportFormats composes engine-declared formats first, deduplicates, and leaves zero dead ends offline', () => {
  // 1. Custom engine (e.g. Lottie) with declared exportFormats + live session
  const lottieFormats: readonly EngineExportFormat[] = [
    { id: 'lottie-json', label: 'Lottie JSON', filename: 'rocket.json', mimeType: 'application/json', language: 'json' },
    { id: 'dotlottie', label: '.lottie Archive', filename: 'rocket.lottie', mimeType: 'application/zip', binary: true },
    { id: 'react-tsx', label: 'React TSX', filename: 'Rocket.tsx', mimeType: 'text/typescript', language: 'tsx' },
  ];
  const customList = resolveExportFormats({
    engineExportFormats: lottieFormats,
    hasSessionClient: true,
    activePcPath: 'pc/rocket.pc',
    projectTitle: 'Rocket',
  });
  assert.equal(customList[0]?.id, 'engine:lottie-json');
  assert.equal(customList[1]?.id, 'engine:dotlottie');
  assert.equal(customList[2]?.id, 'engine:react-tsx');
  // Deduplicated: `pc:react` ("React TSX") must NOT duplicate the engine's `React TSX`
  assert.equal(customList.filter((f) => f.label === 'React TSX').length, 1);
  assert.ok(customList.some((f) => f.id === 'pc:swiftui'));
  assert.ok(customList.some((f) => f.id === 'pc:compose'));
  assert.ok(customList.some((f) => f.id === 'pc:source'));
  assert.ok(customList.some((f) => f.id === 'bundle:dotwork'));
  assert.ok(customList.some((f) => f.id === 'frame:png'));

  // 2. HTML `.pc` session without engine overrides -> React TSX is default
  const htmlList = resolveExportFormats({
    engineExportFormats: null,
    hasSessionClient: true,
    activePcPath: 'screens/home.pc',
    projectTitle: 'Home',
  });
  assert.equal(htmlList[0]?.id, 'pc:react');
  assert.equal(resolveDefaultFormatId(htmlList, 'pc:swiftui'), 'pc:swiftui');
  assert.equal(resolveDefaultFormatId(htmlList, 'missing'), 'pc:react');

  // 3. Offline Brushwork/Skin project (no server session) -> Scene JSON + PNG Snapshot (zero dead ends)
  const offlineList = resolveExportFormats({
    engineExportFormats: null,
    hasSessionClient: false,
    hasBookDocument: true,
    projectTitle: 'Drift Study',
  });
  assert.deepEqual(
    offlineList.map((f) => f.id),
    ['book:json', 'frame:png'],
  );

  assert.equal(formatByteCount(512), '512 B');
  assert.equal(formatByteCount(2048), '2.0 KB');
  assert.ok(formatExportArtifactMeta({ filename: 'app.tsx', text: 'a\nb\nc' }).includes('3 lines'));
});

test('codeExportDrawer.machine enforces loading/readyText/readyBinary/error statechart and Air Rail signal gates', () => {
  const group = createMachineGroup();
  const emitted: Array<{ fact: string; payload: Record<string, unknown> }> = [];
  group.bus.subscribe((fact, payload) => emitted.push({ fact, payload }));

  const ctx = createCodeExportDrawerContext({
    pure: codeExportDrawerPure,
    group,
    enforceProperties: true,
  });

  assert.equal(ctx.getSnapshot().flow.state, 'closed');
  assert.equal(ctx.views.ui().open, false);

  // Open enters open.loading (copy & download disabled by statechart!) and emits cedFormatRequested
  ctx.in.opened({
    title: 'Code & Export',
    subtitle: 'screens/home.pc',
    formats: [
      { id: 'pc:react', label: 'React TSX', filename: 'home.pc.tsx', binary: false },
      { id: 'bundle:dotwork', label: '.dotwork', filename: 'home.dotwork', binary: true },
    ],
    activeFormatId: 'pc:react',
  });
  assert.equal(ctx.getSnapshot().flow.state, 'open.loading');
  assert.equal(ctx.canAccept('copyClicked'), false);
  assert.equal(ctx.canAccept('downloadClicked'), false);
  assert.equal(emitted.at(-1)?.fact, 'codeExportDrawer/cedFormatRequested');
  assert.equal(emitted.at(-1)?.payload.emitFormatId, 'pc:react');

  // Load multi-file text artifact -> open.readyText (enables copy + download + file switching)
  ctx.in.artifactLoaded({
    formatId: 'pc:react',
    files: [
      { filename: 'home.pc.tsx', language: 'tsx', code: 'export function Home() {}' },
      { filename: 'home.pc.css', language: 'css', code: '.home { display: flex; }' },
    ],
    activeFilename: 'home.pc.tsx',
    isBinary: false,
    binarySummary: '',
    metaText: 'home.pc.tsx · 1 line · 25 B',
  });
  assert.equal(ctx.getSnapshot().flow.state, 'open.readyText');
  assert.equal(ctx.canAccept('copyClicked'), true);
  assert.equal(ctx.canAccept('downloadClicked'), true);
  assert.equal(ctx.views.ui().hasMultipleFiles, true);
  assert.equal(ctx.views.ui().codeText, 'export function Home() {}');

  // Copy emits active file code and flips copied -> true
  ctx.in.copyClicked();
  assert.equal(ctx.views.ui().copied, true);
  assert.equal(ctx.views.ui().copyLabel, 'Copied');
  assert.equal(emitted.at(-1)?.fact, 'codeExportDrawer/cedCopyRequested');
  assert.equal(emitted.at(-1)?.payload.emitText, 'export function Home() {}');

  // Switching sub-file updates codeText and resets copied
  ctx.in.fileClicked({ filename: 'home.pc.css' });
  assert.equal(ctx.views.ui().activeFilename, 'home.pc.css');
  assert.equal(ctx.views.ui().codeText, '.home { display: flex; }');
  assert.equal(ctx.views.ui().copied, false);

  // Switch to binary format -> open.readyBinary disables copyClicked and keeps downloadClicked enabled!
  ctx.in.formatClicked({ id: 'bundle:dotwork' });
  assert.equal(ctx.getSnapshot().flow.state, 'open.loading');
  ctx.in.artifactLoaded({
    formatId: 'bundle:dotwork',
    files: [],
    activeFilename: 'home.dotwork',
    isBinary: true,
    binarySummary: 'Portable bundle',
    metaText: 'home.dotwork · Ready to export',
  });
  assert.equal(ctx.getSnapshot().flow.state, 'open.readyBinary');
  assert.equal(ctx.canAccept('copyClicked'), false);
  assert.equal(ctx.canAccept('downloadClicked'), true);

  ctx.in.downloadClicked();
  assert.equal(emitted.at(-1)?.fact, 'codeExportDrawer/cedDownloadRequested');
  assert.equal(emitted.at(-1)?.payload.emitFormatId, 'bundle:dotwork');

  // Closing emits cedClosed and clears error text
  ctx.in.closed();
  assert.equal(ctx.getSnapshot().flow.state, 'closed');
  assert.equal(emitted.at(-1)?.fact, 'codeExportDrawer/cedClosed');

  ctx.dispose();
  group.dispose();
});

test('createCodeExportDrawerController wires engine exportArtifact, multi-target PC codegen, .dotwork, and PNG end-to-end', async () => {
  const studio = createStudioRuntime({
    autoStartHostEffects: false,
    seed: {
      projects: [
        {
          id: 'proj-lottie',
          title: 'Rocket Motion',
          collectionTitle: 'Test',
          bookId: null,
          sceneIndex: 0,
          defaultLook: 'brushed',
          pipeline: {},
          targetId: 'custom/lottie',
          surfaceKind: 'canvas',
          pcPath: 'pc/rocket.pc',
        },
      ],
      openProjectId: 'proj-lottie',
    },
  });

  const registry = new RenderEngineRegistry();
  const fakePlugin = {
    targetId: 'custom/lottie',
    capabilities: { surfaceKind: 'canvas', authoring: { canSelect: true } },
    exportFormats: [
      { id: 'lottie-json', label: 'Lottie JSON', filename: 'rocket.json', mimeType: 'application/json', language: 'json' },
      { id: 'dotlottie', label: '.lottie Archive', filename: 'rocket.lottie', mimeType: 'application/zip', binary: true },
    ],
    createHost: () => ({ send() {}, dispose() {} }) as unknown as StageHost,
  } as unknown as RenderEnginePlugin;
  registry.register(fakePlugin);

  const mockHost = {
    send() {},
    dispose() {},
    authoring: {
      exportArtifact(formatId: string) {
        if (formatId === 'lottie-json') {
          return {
            filename: 'rocket.json',
            mimeType: 'application/json',
            language: 'json',
            text: '{"v":"5.12.0","nm":"Rocket"}',
          };
        }
        if (formatId === 'dotlottie') {
          return {
            filename: 'rocket.lottie',
            mimeType: 'application/zip',
            bytes: new Uint8Array([80, 75, 3, 4]),
            text: 'Lottie archive manifest',
          };
        }
        return null;
      },
    },
  } as unknown as StageHost;

  const mockClient = {
    async compilePcTarget(target: string) {
      if (target === 'react') {
        return {
          entry: 'rocket.pc',
          target: 'react',
          files: [
            { filename: 'rocket.pc.tsx', language: 'tsx', code: 'export function Rocket() { return null; }' },
            { filename: 'rocket.pc.css', language: 'css', code: '.rocket { width: 200px; }' },
          ],
          emittedComponents: ['Rocket'],
          diagnostics: [],
        };
      }
      if (target === 'swiftui') {
        return {
          entry: 'rocket.pc',
          target: 'swiftui',
          files: [{ filename: 'Rocket.swift', language: 'swift', code: 'struct Rocket: View {}' }],
          emittedComponents: ['Rocket'],
          diagnostics: [],
        };
      }
      return null;
    },
    async readPcFile() {
      return 'target custom/lottie\npublic component Rocket {}';
    },
  } as unknown as DotworkSessionClient;

  const downloads: CodeExportDownloadPayload[] = [];
  const drawer = createCodeExportDrawerController({
    studio,
    engineRegistry: registry,
    getSessionClient: () => mockClient,
    getHost: () => mockHost,
    getActivePcPath: () => 'pc/rocket.pc',
    exportDotwork: async () => ({
      filename: 'rocket.dotwork',
      skinHash: 'abc',
      bytes: new Uint8Array([1, 2, 3, 4, 5]),
    }),
    capturePreviewPngAsync: async () => 'data:image/png;base64,iVBORw0KGgo=',
    onDownload: (payload) => downloads.push(payload),
  });

  // 1. Open defaults to engine's primary format (`Lottie JSON`)
  assert.equal(drawer.open(), true);
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(drawer.getSnapshot().activeFilename, 'rocket.json');
  assert.equal(drawer.getSnapshot().codeText, '{"v":"5.12.0","nm":"Rocket"}');

  // 2. Download Lottie JSON
  drawer.ctx.in.downloadClicked();
  assert.equal(downloads.at(-1)?.filename, 'rocket.json');
  assert.equal(downloads.at(-1)?.text, '{"v":"5.12.0","nm":"Rocket"}');

  // 3. Switch to binary `.lottie Archive` & download bytes
  drawer.ctx.in.formatClicked({ id: 'engine:dotlottie' });
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(drawer.getSnapshot().isBinary, true);
  drawer.ctx.in.downloadClicked();
  assert.equal(downloads.at(-1)?.filename, 'rocket.lottie');
  assert.equal(downloads.at(-1)?.bytes?.byteLength, 4);

  // 4. Switch to `React TSX` multi-file codegen -> check 2 files & switch to CSS
  drawer.ctx.in.formatClicked({ id: 'pc:react' });
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(drawer.getSnapshot().hasMultipleFiles, true);
  assert.equal(drawer.getSnapshot().files.length, 2);
  drawer.ctx.in.fileClicked({ filename: 'rocket.pc.css' });
  assert.equal(drawer.getSnapshot().codeText, '.rocket { width: 200px; }');

  // 5. Switch to `.dotwork` bundle & download binary
  drawer.ctx.in.formatClicked({ id: 'bundle:dotwork' });
  await new Promise((r) => setTimeout(r, 10));
  drawer.ctx.in.downloadClicked();
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(downloads.at(-1)?.filename, 'rocket.dotwork');
  assert.equal(downloads.at(-1)?.bytes?.byteLength, 5);

  // 6. Switch to `PNG Snapshot` & download captured PNG bytes
  drawer.ctx.in.formatClicked({ id: 'frame:png' });
  await new Promise((r) => setTimeout(r, 10));
  drawer.ctx.in.downloadClicked();
  assert.equal(downloads.at(-1)?.filename, 'rocket.png');
  assert.ok((downloads.at(-1)?.bytes?.byteLength ?? 0) > 0);

  // 7. Verify `view.code_export` (`Mod+Shift+E`) is registered in CommandRegistry
  const cmds = createStudioCommandRegistry();
  const cmd = cmds.get('view.code_export');
  assert.ok(cmd);
  assert.equal(cmd.shortcut, 'Mod+Shift+E');

  drawer.dispose();
  studio.dispose();
});

test('P1-09 + P2-06: offline Scene JSON exports projected authored book (including local edits) and calls onBeforeOpen', async () => {
  const studio = createStudioRuntime();
  const book = {
    version: 1,
    title: 'Offline Export',
    scenes: [
      {
        id: 's0',
        name: 'Scene 1',
        holds: {
          'hold-a': { label: 'Hold A', points: [[0.2, 0.2]] },
          'hold-b': { label: 'Hold B', points: [[0.5, 0.5]] },
        },
      },
    ],
  };
  studio.actions.appOpened({
    projectId: 'p-off-export',
    projects: [
      {
        id: 'p-off-export',
        title: 'Offline Export',
        collectionTitle: 'Test',
        bookId: null,
        sceneIndex: 0,
        engine: 'particle',
        targetId: 'dotwork/brushwork',
        defaultLook: 'brushed',
        pipeline: {},
      },
    ],
  });
  studio.contexts.stage.in.bookLoaded({
    projectId: 'p-off-export',
    openProjectId: 'p-off-export',
    project: {
      id: 'p-off-export',
      title: 'Offline Export',
      defaultLook: 'brushed',
      targetId: 'dotwork/brushwork',
    },
    branchId: 'crafted',
    book: book as never,
    sceneIndex: 0,
  });

  // Hide hold-b locally (committed local authoring edit outside raw baseBook)
  studio.actions.toggleEntityVisibility('hold-b');

  let beforeOpenCalls = 0;
  const drawer = createCodeExportDrawerController({
    studio,
    engineRegistry: new RenderEngineRegistry(),
    getSessionClient: () => null,
    getHost: () => null,
    getActivePcPath: () => null,
    exportDotwork: async () => null,
    capturePreviewPngAsync: async () => null,
    onBeforeOpen: () => {
      beforeOpenCalls += 1;
    },
  });

  assert.equal(drawer.open('book:json'), true);
  assert.equal(beforeOpenCalls, 1);
  await new Promise((r) => setTimeout(r, 10));
  const exported = JSON.parse(drawer.getSnapshot().codeText) as {
    scenes: Array<{ holds: Record<string, unknown> }>;
  };
  assert.ok('hold-a' in exported.scenes[0]!.holds, 'hold-a must remain in exported JSON');
  assert.ok(
    !('hold-b' in exported.scenes[0]!.holds),
    'P1-09: hidden hold-b must be omitted from offline Scene JSON export',
  );

  drawer.dispose();
  studio.dispose();
});

test('codeExportDrawerController decodes URI-encoded SVG fallback frames without throwing and preserves SVG mime/extension', async () => {
  const studio = createStudioRuntime();
  studio.actions.appOpened({
    projectId: 'p-svg-fallback',
    projects: [
      {
        id: 'p-svg-fallback',
        title: 'Card Page',
        collectionTitle: 'Test',
        bookId: null,
        sceneIndex: 0,
        engine: 'html',
        targetId: 'html',
        surfaceKind: 'dom',
        pcPath: 'card.pc',
        defaultLook: 'brushed',
        pipeline: {},
      },
    ],
  });

  const downloads: CodeExportDownloadPayload[] = [];
  const rawSvg = '<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><rect width="64" height="64"/></svg>';
  const drawer = createCodeExportDrawerController({
    studio,
    engineRegistry: new RenderEngineRegistry(),
    getSessionClient: () => null,
    getHost: () => null,
    getActivePcPath: () => 'card.pc',
    exportDotwork: async () => null,
    capturePreviewPngAsync: async () => `data:image/svg+xml;charset=utf-8,${encodeURIComponent(rawSvg)}`,
    onDownload: (payload) => downloads.push(payload),
  });

  assert.equal(drawer.open('frame:png'), true);
  await new Promise((r) => setTimeout(r, 15));
  const snap = drawer.getSnapshot();
  assert.equal(snap.isBinary, true);
  assert.ok(snap.activeFilename.endsWith('.svg'), `expected .svg fallback filename, got ${snap.activeFilename}`);
  assert.ok(snap.binarySummary.includes('SVG fallback'), `expected SVG fallback summary, got ${snap.binarySummary}`);

  drawer.ctx.in.downloadClicked();
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(downloads.length, 1);
  assert.equal(downloads[0]!.mimeType, 'image/svg+xml');
  assert.ok(downloads[0]!.filename.endsWith('.svg'));
  const decoded = new TextDecoder().decode(downloads[0]!.bytes);
  assert.equal(decoded, rawSvg);

  drawer.dispose();
  studio.dispose();
});

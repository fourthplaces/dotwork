import assert from 'node:assert/strict';
import test from 'node:test';
import {
  formatPcSourceId,
  parsePcSourceId,
  resolveEditorHandoffUrl,
  type LiveHitTarget,
  type PcSourceMap,
} from '../src/index.ts';

test('formatPcSourceId and parsePcSourceId round-trip canonical <file>#<ast_id> keys', () => {
  const key = formatPcSourceId('/kit/buttons.pc', 'el_42');
  assert.equal(key, 'kit/buttons.pc#el_42');
  assert.deepEqual(parsePcSourceId(key), {
    file: 'kit/buttons.pc',
    nodeId: 'el_42',
  });
  assert.deepEqual(parsePcSourceId(null), {});
  assert.deepEqual(parsePcSourceId('kit/buttons.pc'), { file: 'kit/buttons.pc' });
});

test('LiveHitTarget accommodates Paperclip, SwiftUI/Compose, custom engine sub-layers, and fallbacks', () => {
  const engineHit: LiveHitTarget = {
    pcId: 'app/canvas.pc#mount_hero',
    instId: 'app/page.pc#inst_1',
    layerId: 'brush_stroke_sky',
    layerLabel: 'Sky Wash',
    engineKind: 'dotwork/brushwork',
    rect: { x: 24, y: 40, width: 320, height: 180 },
  };
  const sm: PcSourceMap = {
    version: 1,
    files: ['app/canvas.pc'],
    nodes: {
      'app/canvas.pc#mount_hero': {
        id: 'app/canvas.pc#mount_hero',
        nodeId: 'mount_hero',
        file: 'app/canvas.pc',
        component: 'HeroCanvas',
        layerName: 'HeroCanvas',
        isMeaningfulLayer: true,
        kind: 'element',
        tag: 'Mount',
        span: { start: 0, end: 24, startLine: 4, startCol: 3, endLine: 4, endCol: 27 },
        styleMixins: ['kit/styles.pc#cardChrome'],
        expression: 'Mount heroBrushwork {}',
      },
    },
    styleMixinReuseCounts: { 'kit/styles.pc#cardChrome': 7 },
  };
  assert.equal(sm.nodes[engineHit.pcId!]?.layerName, 'HeroCanvas');
  assert.deepEqual(sm.nodes[engineHit.pcId!]?.styleMixins, ['kit/styles.pc#cardChrome']);
  assert.equal(sm.styleMixinReuseCounts?.['kit/styles.pc#cardChrome'], 7);
  assert.equal(engineHit.layerId, 'brush_stroke_sky');
});

test('resolveEditorHandoffUrl fills target tokens and trims empty params cleanly', () => {
  const tpl = 'http://127.0.0.1:8651/studio/?session={sessionId}&file={file}#node={nodeId}';
  assert.equal(
    resolveEditorHandoffUrl(tpl, {
      sessionId: 'sess_1',
      file: 'kit/buttons.pc',
      nodeId: 'el_9',
    }),
    'http://127.0.0.1:8651/studio/?session=sess_1&file=kit%2Fbuttons.pc#node=el_9',
  );
  assert.equal(
    resolveEditorHandoffUrl(tpl, { sessionId: 'sess_1' }),
    'http://127.0.0.1:8651/studio/?session=sess_1',
  );
  assert.equal(
    resolveEditorHandoffUrl('dotwork://open?session={sessionId}&pcId={pcId}', {
      sessionId: 'sess_1',
      pcId: 'app/chat.pc#el_2',
    }),
    'dotwork://open?session=sess_1&pcId=app%2Fchat.pc%23el_2',
  );
});

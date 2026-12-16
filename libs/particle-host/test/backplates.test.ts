import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { createFakeStageHost } from '../src/fake.ts';
import type { BookDocument, RendererFact } from '../src/protocol.ts';

describe('@dotwork/particle-host backplates contract', () => {
  it('accepts hybrid BookDocument with painted backplates alongside particle holds', () => {
    const host = createFakeStageHost();
    const facts: RendererFact[] = [];
    host.subscribe((f) => facts.push(f));

    const pixels = new Uint8Array(4 * 4 * 4).fill(200);
    const hybridBook: BookDocument = {
      name: 'Hybrid Multiplane Tree',
      backplates: [
        {
          id: 'sky',
          label: 'Dawn Sky',
          role: 'sky',
          imageUrl: '/layered/test/layer_0_sky.png',
          pixels,
          width: 4,
          height: 4,
          depth: 0.52,
          size: 1.12,
          parallax: [0.003, 0.0007],
          parallaxDuration: 15,
          drift: [0.0038, -0.0003],
          wrap: true,
          opacity: 1,
          visible: true,
        },
      ],
      entities: {
        maple_foliage: {
          label: 'Maple Foliage',
          dots: 14000,
          forms: { living: { painting: { shape: 'ball', colours: ['#b83228', '#f2b844'] } } },
        },
      },
      scenes: [
        {
          name: 'layered_living',
          holds: {
            maple_foliage: { as: 'living', at: [0, 0], size: 1.08, depth: -0.11 },
          },
        },
      ],
    };

    host.send({ kind: 'mount', width: 1280, height: 800, dpr: 2 });
    host.send({ kind: 'setDocument', document: hybridBook, sceneIndex: 0 });

    const setDocCmd = host.commands.find((c) => c.kind === 'setDocument');
    assert.ok(setDocCmd && setDocCmd.kind === 'setDocument');
    const sentBook = setDocCmd.document as BookDocument;
    assert.equal(sentBook.backplates?.length, 1);
    assert.equal(sentBook.backplates?.[0].role, 'sky');
    assert.equal(sentBook.backplates?.[0].pixels?.byteLength, 64);

    host.emit({
      kind: 'documentLoaded',
      sceneIndex: 0,
      entities: [
        {
          id: 'sky',
          name: 'Dawn Sky',
          color: '#8ec5e8',
          dots: 0,
          indent: 0,
          bodyShape: null,
          at: [0, 0],
          size: 1.12,
          isBackdrop: true,
          renderMode: 'plane',
          role: 'sky',
          depth: 0.52,
          normRect: { x: 0.02, y: 0.02, width: 0.96, height: 0.96 },
        },
      ],
      rects: { sky: { x: 0.02, y: 0.02, width: 0.96, height: 0.96 } },
      palette: [],
      instanceCount: 14000,
    });
    const loaded = facts.find((f) => f.kind === 'documentLoaded');
    assert.ok(loaded && loaded.kind === 'documentLoaded');
    assert.equal((loaded.entities[0] as { renderMode?: string }).renderMode, 'plane');
    host.dispose();
  });
});

import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import type { HtmlCssOutput } from '@dotwork/html-host';
import {
  buildDraftPickForState,
  computeStepDelayMs,
  deriveBeatMagnitudes,
  resolveRefLineage,
  stepTapeTo,
} from '../src/domains/history/tapePlayer.ts';
import type { HistoryBeat, PatchTapeWindow } from '../src/domains/history/types.ts';

function fakeOutput(label: string): HtmlCssOutput {
  return {
    components: [],
    frames: [],
    rules: [],
    fonts: [],
    documentVariants: [label],
  } as unknown as HtmlCssOutput;
}

function makeBeat(id: string, parentId: string | null): HistoryBeat {
  return {
    id,
    parentId,
    rev: 1,
    atMs: 1000,
    author: 'tester',
    by: 'designer',
    kind: parentId ? 'edit' : 'initial',
    label: id,
    renderOk: true,
    ops: [],
    treeSha256: `sha-${id}`,
  };
}

describe('history tapePlayer', () => {
  it('walks DAG parentId ancestry cleanly for parallel Takes without mixing branches', () => {
    const beats: HistoryBeat[] = [
      makeBeat('b0', null),
      makeBeat('b1', 'b0'),
      makeBeat('b2-main', 'b1'),
      makeBeat('b3-take-a', 'b1'),
      makeBeat('b4-take-a', 'b3-take-a'),
      makeBeat('b5-take-b', 'b0'),
    ];
    assert.deepEqual(resolveRefLineage(beats, 'b2-main'), ['b0', 'b1', 'b2-main']);
    assert.deepEqual(resolveRefLineage(beats, 'b4-take-a'), [
      'b0',
      'b1',
      'b3-take-a',
      'b4-take-a',
    ]);
    assert.deepEqual(resolveRefLineage(beats, 'b5-take-b'), ['b0', 'b5-take-b']);
  });

  it('steps incrementally forward and backward with exact fwd/rev patches and changedVirtIds', () => {
    const tape: PatchTapeWindow = {
      canvasPath: 'app.pc',
      beatIds: ['b0', 'b1', 'b2'],
      initialBeatId: 'b0',
      initialOutput: fakeOutput('b0'),
      steps: [
        {
          kind: 'incremental',
          fromBeatId: 'b0',
          toBeatId: 'b1',
          fwd: [{ kind: 'setText', frame: 0, path: [0], value: 'v1' } as never],
          rev: [{ kind: 'setText', frame: 0, path: [0], value: 'v0' } as never],
          changedVirtIds: ['btn-1'],
          visualMagnitude: 2,
        },
        {
          kind: 'incremental',
          fromBeatId: 'b1',
          toBeatId: 'b2',
          fwd: [{ kind: 'setText', frame: 0, path: [1], value: 'v2' } as never],
          rev: [{ kind: 'setText', frame: 0, path: [1], value: 'v1' } as never],
          changedVirtIds: ['hero-1'],
          visualMagnitude: 8,
        },
      ],
    };

    const fwd = stepTapeTo(0, 2, tape);
    assert.equal(fwd.finalIndex, 2);
    assert.equal(fwd.commands.length, 2);
    assert.deepEqual(fwd.commands[0], {
      kind: 'applyPatches',
      patches: [{ kind: 'setText', frame: 0, path: [0], value: 'v1' }],
    });
    assert.deepEqual(fwd.commands[1], {
      kind: 'applyPatches',
      patches: [{ kind: 'setText', frame: 0, path: [1], value: 'v2' }],
    });
    assert.deepEqual(fwd.changedVirtIds, ['btn-1', 'hero-1']);

    const rev = stepTapeTo(2, 0, tape);
    assert.equal(rev.finalIndex, 0);
    assert.equal(rev.commands.length, 2);
    assert.deepEqual(rev.commands[0], {
      kind: 'applyPatches',
      patches: [{ kind: 'setText', frame: 0, path: [1], value: 'v1' }],
    });
    assert.deepEqual(rev.commands[1], {
      kind: 'applyPatches',
      patches: [{ kind: 'setText', frame: 0, path: [0], value: 'v0' }],
    });
  });

  it('elides redundant incremental patches before the last snapshot when jumping across a boundary', () => {
    const out2 = fakeOutput('b2');
    const tape: PatchTapeWindow = {
      canvasPath: 'app.pc',
      beatIds: ['b0', 'b1', 'b2', 'b3'],
      initialBeatId: 'b0',
      initialOutput: fakeOutput('b0'),
      steps: [
        {
          kind: 'incremental',
          fromBeatId: 'b0',
          toBeatId: 'b1',
          fwd: [{ kind: 'setText', frame: 0, path: [0], value: 'v1' } as never],
          rev: [{ kind: 'setText', frame: 0, path: [0], value: 'v0' } as never],
          changedVirtIds: ['old-el'],
          visualMagnitude: 2,
        },
        {
          kind: 'snapshot',
          fromBeatId: 'b1',
          toBeatId: 'b2',
          fromOutput: fakeOutput('b1'),
          toOutput: out2,
          visualMagnitude: 20,
        },
        {
          kind: 'incremental',
          fromBeatId: 'b2',
          toBeatId: 'b3',
          fwd: [{ kind: 'setText', frame: 0, path: [0], value: 'v3' } as never],
          rev: [{ kind: 'setText', frame: 0, path: [0], value: 'v2' } as never],
          changedVirtIds: ['new-el'],
          visualMagnitude: 3,
        },
      ],
    };

    const res = stepTapeTo(0, 3, tape);
    assert.equal(res.commands.length, 2);
    assert.deepEqual(res.commands[0], { kind: 'applyPayload', payload: out2 });
    assert.deepEqual(res.commands[1], {
      kind: 'applyPatches',
      patches: [{ kind: 'setText', frame: 0, path: [0], value: 'v3' }],
    });
    assert.deepEqual(res.changedVirtIds, ['new-el']);
  });

  it('paces playback smoothly by visualMagnitude and speed', () => {
    const tiny = computeStepDelayMs(
      {
        kind: 'incremental',
        fromBeatId: 'a',
        toBeatId: 'b',
        fwd: [],
        rev: [],
        visualMagnitude: 1,
      },
      1,
    );
    const big = computeStepDelayMs(
      {
        kind: 'incremental',
        fromBeatId: 'a',
        toBeatId: 'b',
        fwd: [],
        rev: [],
        visualMagnitude: 20,
      },
      1,
    );
    const bigFast = computeStepDelayMs(
      {
        kind: 'incremental',
        fromBeatId: 'a',
        toBeatId: 'b',
        fwd: [],
        rev: [],
        visualMagnitude: 20,
      },
      2,
    );
    assert.ok(big > tiny * 2);
    assert.ok(bigFast < big);
  });

  it('derives per-beat visual magnitudes and builds accurate DraftPick scopes', () => {
    const tape: PatchTapeWindow = {
      canvasPath: 'app.pc',
      beatIds: ['b0', 'b1', 'b2'],
      initialBeatId: 'b0',
      initialOutput: null,
      steps: [
        { kind: 'incremental', fromBeatId: 'b0', toBeatId: 'b1', fwd: [], rev: [], visualMagnitude: 4 },
        { kind: 'incremental', fromBeatId: 'b1', toBeatId: 'b2', fwd: [], rev: [], visualMagnitude: 12 },
      ],
    };
    assert.deepEqual(deriveBeatMagnitudes(['b0', 'b1', 'b2'], tape), [0, 4, 12]);

    const elemPick = buildDraftPickForState({
      beatId: 'b1',
      canvasPath: 'app.pc',
      elementScope: { file: 'app.pc', elementId: 'el-cta', label: 'Primary CTA', beatIds: ['b0', 'b1'] },
      strategy: { kind: 'detach', preserveHeadProps: true },
    });
    assert.deepEqual(elemPick, {
      beatId: 'b1',
      scope: {
        kind: 'element',
        file: 'app.pc',
        elementId: 'el-cta',
        strategy: { kind: 'detach', preserveHeadProps: true },
      },
    });

    const fullPick = buildDraftPickForState({
      beatId: 'b1',
      canvasPath: 'app.pc',
      elementScope: null,
      strategy: { kind: 'upstream', includeSharedTokens: false },
    });
    assert.deepEqual(fullPick, {
      beatId: 'b1',
      scope: { kind: 'fullGraph' },
    });

    const viewPick = buildDraftPickForState({
      beatId: 'b1',
      canvasPath: 'app.pc',
      elementScope: null,
      strategy: { kind: 'upstream', includeSharedTokens: false },
      fullGraph: false,
    });
    assert.deepEqual(viewPick, {
      beatId: 'b1',
      scope: { kind: 'view', path: 'app.pc', includeDependencies: true },
    });
  });
});

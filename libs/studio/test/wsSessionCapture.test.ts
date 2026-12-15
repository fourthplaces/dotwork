import assert from 'node:assert/strict';
import { describe, it } from 'node:test';

import type { RendererCommand, StageHost } from '@dotwork/stage-protocol';
import { attachStudioSessionWs, type StudioSessionWsDeps } from '../src/session/wsSessionSync.ts';
import type { CapturePlan, CapturedFramePayload } from '../src/session/types.ts';

type CaptureHandler = (req: {
  requestId: string;
  plan: CapturePlan;
  reportProgress: (c: number, t: number) => void;
}) => Promise<CapturedFramePayload[]>;

describe('wsSessionSync transactional capture & authoritative captureFrame', () => {
  it('never falls back to scraping a visible blank canvas when host.captureFrame explicitly returns null', async () => {
    let capturedHandler: CaptureHandler | null = null;
    let canvasReadCalled = false;

    const fakeCanvas = {
      style: { display: 'block' },
      width: 400,
      height: 300,
      clientWidth: 400,
      clientHeight: 300,
      toDataURL() {
        canvasReadCalled = true;
        return 'data:image/png;base64,BLANK';
      },
    } as unknown as HTMLCanvasElement;

    const host: StageHost = {
      send() {},
      subscribe() {
        return () => {};
      },
      async captureFrame() {
        return null;
      },
      dispose() {},
    };

    const origRaf = globalThis.requestAnimationFrame;
    globalThis.requestAnimationFrame = ((cb: FrameRequestCallback) => {
      cb(0);
      return 1;
    }) as typeof requestAnimationFrame;

    try {
      const disconnect = attachStudioSessionWs({
        sessionClient: {
          connectLiveSocket(handlers: { onCaptureRequest: typeof capturedHandler }) {
            capturedHandler = handlers.onCaptureRequest;
            return () => {};
          },
        } as unknown as StudioSessionWsDeps['sessionClient'],
        getHost: () => host,
        getState: () =>
          ({
            stage: {
              playing: true,
              timelineTimeSeconds: 1.5,
              sceneIndex: 0,
              renderBoardsByProject: {},
              playtest: { activeSceneIndex: 0, scenes: [{ id: 'S1', name: 'S1' }], drivers: [] },
            },
            session: { doodlesDimmed: true, doodleStrokes: [], activePcPath: null },
            canvas: { size: { width: 400, height: 300 }, transform: { x: 0, y: 0, scale: 1 } },
          }) as unknown as ReturnType<StudioSessionWsDeps['getState']>,
        getProject: () => ({ id: 'proj-1' }) as ReturnType<StudioSessionWsDeps['getProject']>,
        findActiveCanvas: () => fakeCanvas,
        getPreviewBaseline: () => null,
        setPreviewBaseline: () => {},
        dispatch: () => {},
      } as unknown as StudioSessionWsDeps);

      const runCapture = capturedHandler as CaptureHandler | null;
      assert.ok(runCapture);
      const frames = await runCapture({
        requestId: 'r1',
        plan: { kind: 'single' },
        reportProgress: () => {},
      });
      assert.equal(frames.length, 0, 'unready native host returning null must produce 0 frames');
      assert.equal(canvasReadCalled, false, 'must NEVER scrape DOM canvas when host.captureFrame returned null');
      disconnect();
    } finally {
      globalThis.requestAnimationFrame = origRaf;
    }
  });

  it('restores scene, time, drivers, and playback transactionally after single(atSecs), filmstrip, and driverSweep', async () => {
    let capturedHandler: CaptureHandler | null = null;

    const commands: RendererCommand[] = [];
    const controls: Array<[string, unknown]> = [];
    const previewEvents: string[] = [];
    const orderedEvents: string[] = [];
    const captureTimes: Array<number | undefined> = [];
    let currentPlaying = true;

    const host: StageHost = {
      send(cmd) {
        commands.push(cmd);
        if (cmd.kind === 'seek') orderedEvents.push(`seek:${cmd.timeSeconds}`);
        if (cmd.kind === 'setPlaying') orderedEvents.push(`playing:${cmd.playing}`);
        if (cmd.kind === 'setDriver') orderedEvents.push(`driver:${cmd.driver}=${cmd.value}`);
      },
      subscribe() {
        return () => {};
      },
      async captureFrame(opts) {
        captureTimes.push(opts?.time);
        return { dataUrl: 'data:image/png;base64,OK', width: 320, height: 240, format: 'png' };
      },
      authoring: {
        setControl(id, value) {
          controls.push([id, value]);
          orderedEvents.push(`control:${id}=${value}`);
        },
        setParam(id, value) {
          controls.push([id, value]);
          orderedEvents.push(`param:${id}=${value}`);
        },
        previewControl(id, value) {
          previewEvents.push(`preview:${id}=${value}`);
          return id.startsWith('style.') || id.startsWith('entity.') || id.startsWith('role.');
        },
        clearPreviewControl() {
          previewEvents.push('clearPreview');
        },
      },
      dispose() {},
    };

    const origRaf = globalThis.requestAnimationFrame;
    globalThis.requestAnimationFrame = ((cb: FrameRequestCallback) => {
      cb(0);
      return 1;
    }) as typeof requestAnimationFrame;

    try {
      const disconnect = attachStudioSessionWs({
        sessionClient: {
          connectLiveSocket(handlers: { onCaptureRequest: typeof capturedHandler }) {
            capturedHandler = handlers.onCaptureRequest;
            return () => {};
          },
        } as unknown as StudioSessionWsDeps['sessionClient'],
        getHost: () => host,
        getState: () =>
          ({
            stage: {
              playing: currentPlaying,
              timelineTimeSeconds: 2.5,
              sceneIndex: 0,
              renderBoardsByProject: {},
              renderInspectorSections: [
                {
                  id: 'sec',
                  title: 'Params',
                  controls: [{ id: 'customParam', label: 'Custom', kind: 'number', value: 10 }],
                },
              ],
              playtest: {
                activeSceneIndex: 0,
                scenes: [
                  { id: 'S1', name: 'S1' },
                  { id: 'S2', name: 'S2' },
                ],
                drivers: [{ id: 'scroll', value: 0.35 }],
              },
            },
            session: { doodlesDimmed: true, doodleStrokes: [], activePcPath: null },
            canvas: { size: { width: 320, height: 240 }, transform: { x: 0, y: 0, scale: 1 } },
          }) as unknown as ReturnType<StudioSessionWsDeps['getState']>,
        getProject: () => ({ id: 'proj-1' }) as ReturnType<StudioSessionWsDeps['getProject']>,
        findActiveCanvas: () => null,
        getPreviewBaseline: () => null,
        setPreviewBaseline: () => {},
        dispatch: () => {},
      } as unknown as StudioSessionWsDeps);

      // 1. single(atSecs: 9) with previewPatch uses previewControl + clears it + restores durable param & scene!
      const runCapture = capturedHandler as CaptureHandler | null;
      assert.ok(runCapture);
      commands.length = 0;
      orderedEvents.length = 0;
      previewEvents.length = 0;
      const singleFrames = await runCapture({
        requestId: 'r-single',
        plan: {
          kind: 'single',
          atSecs: 9,
          previewPatch: { setScene: 'S2', setParams: { 'style.grain': 0.9, customParam: 42 } },
        },
        reportProgress: () => {},
      });
      assert.equal(singleFrames.length, 1);
      assert.deepEqual(captureTimes, [9]);
      assert.ok(previewEvents.includes('preview:style.grain=0.9'));
      assert.equal(previewEvents[previewEvents.length - 1], 'clearPreview');
      assert.ok(orderedEvents.includes('param:customParam=10'), 'durable param must restore to 10');
      assert.equal(orderedEvents[orderedEvents.length - 1], 'control:render.scene=S1');

      // 2. Paused filmstrip (`playing: false`) restores `seek(2.5)` BEFORE `render.scene=S1` so scene settles!
      currentPlaying = false;
      commands.length = 0;
      controls.length = 0;
      orderedEvents.length = 0;
      await runCapture({
        requestId: 'r-film',
        plan: { kind: 'filmstrip', fromState: 'S1', toState: 'S2', times: [0, 1] },
        reportProgress: () => {},
      });
      const restoreSeekIdx = orderedEvents.lastIndexOf('seek:2.5');
      const restoreSceneIdx = orderedEvents.lastIndexOf('control:render.scene=S1');
      assert.ok(restoreSeekIdx >= 0 && restoreSceneIdx > restoreSeekIdx, 'seek must run BEFORE render.scene restore');
      assert.equal(orderedEvents[orderedEvents.length - 1], 'playing:false');

      // 3. driverSweep restores scroll=0.35 and playing=true!
      currentPlaying = true;
      commands.length = 0;
      await runCapture({
        requestId: 'r-sweep',
        plan: { kind: 'driverSweep', driver: 'scroll', samples: [0, 1] },
        reportProgress: () => {},
      });
      const lastDriver = [...commands].reverse().find((c) => c.kind === 'setDriver');
      assert.deepEqual(lastDriver, { kind: 'setDriver', driver: 'scroll', value: 0.35 });
      const lastPlay2 = [...commands].reverse().find((c) => c.kind === 'setPlaying');
      assert.deepEqual(lastPlay2, { kind: 'setPlaying', playing: true });

      // 4. simulateInput restores pointer drivers, seek time, and playing state!
      orderedEvents.length = 0;
      await runCapture({
        requestId: 'r-sim',
        plan: {
          kind: 'simulateInput',
          steps: [{ action: 'click', x: 0.5, y: 0.5 }],
        },
        reportProgress: () => {},
      });
      assert.ok(orderedEvents.includes('driver:pointerDown=false'));
      assert.ok(orderedEvents.includes('seek:2.5'));
      assert.equal(orderedEvents[orderedEvents.length - 1], 'playing:true');

      // 5. setRoles & targeted entity previewPatch restore cleanly; untargeted entity.* rejects fail-closed!
      orderedEvents.length = 0;
      previewEvents.length = 0;
      await runCapture({
        requestId: 'r-role-entity',
        plan: {
          kind: 'single',
          previewPatch: {
            setRoles: { accent: '#ff0000' },
            setParams: { 'entity.hero.x': 0.25 },
          },
        },
        reportProgress: () => {},
      });
      assert.ok(previewEvents.includes('preview:entity.x=0.25'));
      assert.ok(previewEvents.includes('preview:role.accent=#ff0000'));
      assert.equal(previewEvents[previewEvents.length - 1], 'clearPreview');
      assert.ok(
        !orderedEvents.includes('control:role.accent='),
        'transactional role preview must NOT clobber pre-existing durable roles via durable setControl',
      );

      await assert.rejects(
        () =>
          runCapture({
            requestId: 'r-bad-entity',
            plan: {
              kind: 'single',
              previewPatch: { setParams: { 'entity.x': 0.5 } },
            },
            reportProgress: () => {},
          }),
        /entity\.<entityId>\.<field>/,
        'untargeted entity.* previewPatch must fail closed instead of being silently ignored',
      );

      disconnect();
    } finally {
      globalThis.requestAnimationFrame = origRaf;
    }
  });
});

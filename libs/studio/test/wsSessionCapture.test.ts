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
    const captureTimes: Array<number | undefined> = [];

    const host: StageHost = {
      send(cmd) {
        commands.push(cmd);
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
              playing: true,
              timelineTimeSeconds: 2.5,
              sceneIndex: 0,
              renderBoardsByProject: {},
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

      // 1. single(atSecs: 9) uses host.captureFrame({ time: 9 }) with ZERO seek/setPlaying mutations!
      const runCapture = capturedHandler as CaptureHandler | null;
      assert.ok(runCapture);
      commands.length = 0;
      const singleFrames = await runCapture({
        requestId: 'r-single',
        plan: { kind: 'single', atSecs: 9 },
        reportProgress: () => {},
      });
      assert.equal(singleFrames.length, 1);
      assert.deepEqual(captureTimes, [9]);
      assert.equal(commands.length, 0, 'timed single capture must not mutate playing or seek');

      // 2. filmstrip restores S1, seek(2.5), and playing=true!
      commands.length = 0;
      controls.length = 0;
      await runCapture({
        requestId: 'r-film',
        plan: { kind: 'filmstrip', fromState: 'S1', toState: 'S2', times: [0, 1] },
        reportProgress: () => {},
      });
      assert.deepEqual(controls[controls.length - 1], ['render.scene', 'S1']);
      const lastSeek = [...commands].reverse().find((c) => c.kind === 'seek');
      assert.deepEqual(lastSeek, { kind: 'seek', timeSeconds: 2.5 });
      const lastPlay = [...commands].reverse().find((c) => c.kind === 'setPlaying');
      assert.deepEqual(lastPlay, { kind: 'setPlaying', playing: true });

      // 3. driverSweep restores scroll=0.35 and playing=true!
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

      disconnect();
    } finally {
      globalThis.requestAnimationFrame = origRaf;
    }
  });
});

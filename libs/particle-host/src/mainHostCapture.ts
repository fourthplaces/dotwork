// Frame, PNG output, and filmstrip capture orchestration extracted cleanly from `mainHost.ts`.

import type { CompiledBook } from '@dotwork/particle-shapes';
import type { BookDocument, RendererFact } from './protocol.ts';
import type { ParticleSurfaceSlot } from './hostHelpers.ts';
import type { PortableBrushworkRenderer } from './portableStageHost.ts';

export interface MainHostCaptureContext {
  getBook(): BookDocument | null;
  getCompiled(): CompiledBook | null;
  getActiveSurface(): ParticleSurfaceSlot | null;
  getActiveNativeRenderer(): PortableBrushworkRenderer | null;
  getFallbackCanvas(): HTMLCanvasElement;
  getActiveEngineMode(): 'rust-wasm-gpu' | 'js-fallback';
  getFallbackInFlight(): Promise<boolean> | null;
  getTick(): number;
  getDpr(): number;
  isPlaying(): boolean;
  isCalm(): boolean;
  getNativeStoryboardProgress(): number | null;
  getNativeTransitionWindow(): {
    from: number;
    to: number;
    durationSecs: number;
    sampling: boolean;
  } | null;
  resolveNativeTransitionBetween(
    timeSecs: number,
  ): { from: number; to: number; progress: number } | undefined;
  setNativeSnapNextFrame(snap: boolean): void;
  paintSurface(slot: ParticleSurfaceSlot): number;
  emit(fact: RendererFact): void;
}

export function handleCaptureOutputCommand(
  ctx: MainHostCaptureContext,
  cmd: { requestId: string; format: 'png' },
): void {
  const slot = ctx.getActiveSurface();
  const nativeRenderer = ctx.getActiveNativeRenderer();
  const book = ctx.getBook();
  if (ctx.getActiveEngineMode() === 'rust-wasm-gpu') {
    if (!slot || !nativeRenderer?.isReady()) {
      ctx.emit({ kind: 'exportFailed', requestId: cmd.requestId, message: 'Native GPU renderer is not ready.' });
      return;
    }
    const timeSecs = ctx.getTick() / 60;
    const sb = ctx.getNativeStoryboardProgress();
    const transitionBetween = sb === null ? ctx.resolveNativeTransitionBetween(timeSecs) : undefined;
    const isLiveUnpaused = ctx.isPlaying() && !ctx.isCalm() && sb === null && !transitionBetween;
    const dataUrl = nativeRenderer.capturePngDataUrl({
      timeSecs,
      dtSecs: 0,
      widthCss: slot.width,
      heightCss: slot.height,
      dpr: ctx.getDpr(),
      sceneIndex: slot.sceneIndex,
      sceneName: book?.scenes?.[slot.sceneIndex]?.name,
      playing: isLiveUnpaused,
      calm: ctx.isCalm(),
      snapToScene: !isLiveUnpaused && !transitionBetween,
      storyboardProgress: sb ?? undefined,
      transitionBetween,
    });
    if (dataUrl) {
      ctx.emit({ kind: 'outputCaptured', requestId: cmd.requestId, format: 'png', dataUrl });
    } else {
      ctx.emit({ kind: 'exportFailed', requestId: cmd.requestId, message: 'Failed to capture native PNG.' });
    }
    return;
  }
  const targetCanvas = slot?.canvas ?? ctx.getFallbackCanvas();
  if (
    ctx.getFallbackInFlight() ||
    !ctx.getCompiled() ||
    !slot?.painter ||
    !slot?.show ||
    !targetCanvas ||
    targetCanvas.style?.display === 'none'
  ) {
    ctx.emit({ kind: 'exportFailed', requestId: cmd.requestId, message: 'Canvas is not mounted.' });
    return;
  }
  try {
    if (slot) ctx.paintSurface(slot);
    ctx.emit({
      kind: 'outputCaptured',
      requestId: cmd.requestId,
      format: cmd.format,
      dataUrl: targetCanvas.toDataURL('image/png'),
    });
  } catch (err) {
    ctx.emit({
      kind: 'exportFailed',
      requestId: cmd.requestId,
      message: err instanceof Error ? err.message : 'Failed to capture PNG.',
    });
  }
}

export function handleCaptureFramesCommand(
  ctx: MainHostCaptureContext,
  cmd: { requestId: string; times: readonly number[] },
): void {
  const slot = ctx.getActiveSurface();
  const book = ctx.getBook();
  if (ctx.getActiveEngineMode() === 'rust-wasm-gpu') {
    const initialRenderer = ctx.getActiveNativeRenderer();
    if (!slot || !initialRenderer?.isReady()) {
      ctx.emit({ kind: 'exportFailed', requestId: cmd.requestId, message: 'Native GPU renderer is not ready.' });
      return;
    }
    const baseTime = ctx.getTick() / 60;
    const frames: string[] = [];
    const tw = ctx.getNativeTransitionWindow();
    for (const sec of cmd.times) {
      const curRenderer = ctx.getActiveNativeRenderer();
      if (!curRenderer?.isReady()) {
        ctx.emit({
          kind: 'exportFailed',
          requestId: cmd.requestId,
          message: 'Native GPU renderer lost during frame capture.',
        });
        return;
      }
      const tSecs = baseTime + sec;
      const transitionBetween = tw?.sampling
        ? {
            from: tw.from,
            to: tw.to,
            progress: Math.max(0, Math.min(1, Math.max(0, tSecs) / Math.max(0.05, tw.durationSecs))),
          }
        : undefined;
      const url = curRenderer.capturePngDataUrl({
        timeSecs: tSecs,
        dtSecs: 0,
        widthCss: slot.width,
        heightCss: slot.height,
        dpr: ctx.getDpr(),
        sceneIndex: slot.sceneIndex,
        sceneName: book?.scenes?.[slot.sceneIndex]?.name,
        playing: false,
        calm: false,
        snapToScene: !transitionBetween,
        transitionBetween,
      });
      const postRenderer = ctx.getActiveNativeRenderer();
      if (!postRenderer?.isReady() || !url) {
        if (postRenderer?.isReady()) {
          ctx.setNativeSnapNextFrame(!ctx.isPlaying() || ctx.isCalm());
          ctx.paintSurface(slot);
        }
        ctx.emit({
          kind: 'exportFailed',
          requestId: cmd.requestId,
          message: 'Failed to capture native frame.',
        });
        return;
      }
      frames.push(url);
    }
    ctx.setNativeSnapNextFrame(!ctx.isPlaying() || ctx.isCalm());
    ctx.paintSurface(slot);
    ctx.emit({ kind: 'framesCaptured', requestId: cmd.requestId, frames });
    return;
  }
  const targetCanvas = slot?.canvas ?? ctx.getFallbackCanvas();
  if (
    ctx.getFallbackInFlight() ||
    !ctx.getCompiled() ||
    !slot?.show ||
    !slot.painter ||
    !targetCanvas ||
    targetCanvas.style?.display === 'none'
  ) {
    ctx.emit({ kind: 'exportFailed', requestId: cmd.requestId, message: 'Canvas is not ready for frame capture.' });
    return;
  }
  const baseTick = ctx.getTick();
  const frames: string[] = [];
  const tmp = document.createElement('canvas');
  tmp.width = 640;
  tmp.height = 400;
  const ctx2d = tmp.getContext('2d');
  for (const sec of cmd.times) {
    const targetTick = baseTick + Math.round(sec * 60);
    slot.painter.setClock?.(targetTick / 60);
    slot.painter.paint(slot.show.at(targetTick));
    if (ctx2d) {
      ctx2d.drawImage(targetCanvas, 0, 0, 640, 400);
      frames.push(tmp.toDataURL('image/jpeg', 0.8));
    }
  }
  slot.painter.setClock?.(baseTick / 60);
  slot.painter.paint(slot.show.at(baseTick));
  ctx.emit({ kind: 'framesCaptured', requestId: cmd.requestId, frames });
}

export async function captureHostFrame(
  ctx: MainHostCaptureContext,
  opts?: {
    width?: number;
    height?: number;
    format?: 'png' | 'webp' | 'svg';
    time?: number;
  },
): Promise<{ dataUrl: string; width: number; height: number; format: 'png' } | null> {
  const inflight = ctx.getFallbackInFlight();
  if (inflight) {
    await inflight;
  }
  const slot = ctx.getActiveSurface();
  const hasExplicitTime = typeof opts?.time === 'number' && Number.isFinite(opts.time);
  const captureTimeSecs = hasExplicitTime ? Math.max(0, opts!.time!) : ctx.getTick() / 60;
  if (ctx.getActiveEngineMode() === 'rust-wasm-gpu') {
    const nativeRenderer = ctx.getActiveNativeRenderer();
    if (!slot || !nativeRenderer?.isReady()) {
      return null;
    }
    const book = ctx.getBook();
    const capW = opts?.width ?? slot.width;
    const capH = opts?.height ?? slot.height;
    const sb = ctx.getNativeStoryboardProgress();
    const useStoryboard = !hasExplicitTime && sb !== null;
    const tw = ctx.getNativeTransitionWindow();
    const transitionBetween = !useStoryboard
      ? hasExplicitTime && tw?.sampling
        ? {
            from: tw.from,
            to: tw.to,
            progress: Math.max(0, Math.min(1, Math.max(0, captureTimeSecs) / Math.max(0.05, tw.durationSecs))),
          }
        : ctx.resolveNativeTransitionBetween(captureTimeSecs)
      : undefined;
    const isLiveUnpaused = !hasExplicitTime && !useStoryboard && !transitionBetween && ctx.isPlaying() && !ctx.isCalm();
    const dataUrl = nativeRenderer.capturePngDataUrl({
      timeSecs: captureTimeSecs,
      dtSecs: 0,
      widthCss: capW,
      heightCss: capH,
      dpr: ctx.getDpr(),
      sceneIndex: slot.sceneIndex,
      sceneName: book?.scenes?.[slot.sceneIndex]?.name,
      playing: isLiveUnpaused,
      calm: hasExplicitTime ? false : ctx.isCalm(),
      snapToScene: !isLiveUnpaused && !transitionBetween,
      storyboardProgress: useStoryboard ? sb! : undefined,
      transitionBetween,
    });
    const curRenderer = ctx.getActiveNativeRenderer();
    const nc = curRenderer?.getCanvas() ?? null;
    const outW = nc?.width ?? Math.round(capW * ctx.getDpr());
    const outH = nc?.height ?? Math.round(capH * ctx.getDpr());
    if (curRenderer?.isReady() && (capW !== slot.width || capH !== slot.height || hasExplicitTime)) {
      ctx.setNativeSnapNextFrame(!ctx.isPlaying() || ctx.isCalm());
      ctx.paintSurface(slot);
    }
    if (!dataUrl || !nc) return null;
    return {
      dataUrl,
      width: outW,
      height: outH,
      format: 'png' as const,
    };
  }
  const targetCanvas = slot?.canvas ?? ctx.getFallbackCanvas();
  if (
    ctx.getFallbackInFlight() ||
    !ctx.getCompiled() ||
    !slot?.painter ||
    !slot?.show ||
    !targetCanvas ||
    targetCanvas.style?.display === 'none' ||
    targetCanvas.width === 0 ||
    targetCanvas.height === 0
  ) {
    return null;
  }
  try {
    ctx.paintSurface(slot);
    return {
      dataUrl: targetCanvas.toDataURL('image/png'),
      width: targetCanvas.width,
      height: targetCanvas.height,
      format: 'png' as const,
    };
  } catch {
    return null;
  }
}

// Preview-only playback & interactive host bridge controller for `custom/lottie`.
// Strictly decoupled from Design mode: manages smooth 60fps frame playback, scoped Preview
// keyboard controls (Space play/pause, Left/Right step, 1-4 markers, R reset), and live
// CustomEvent sync with host Paperclip HTML SPAs (file upload, scrubbing, recolor, JSON export).

import type {
  WebEngineController,
  WebEngineInput,
  WebEngineScene,
  WebEngineViewport,
} from '@dotwork/engine-kit';
import {
  clamp,
  decodeBase64Bytes,
  exportLottieJson,
  parseLottieJson,
  resolveFrameForTime,
  unpackDotLottie,
  type LottieDirection,
  type LottieEngineState,
  type LottieLoopMode,
} from './model.ts';

export interface LottiePreviewRuntime {
  elapsedSeconds: number;
  currentFrame: number;
  playing: boolean;
  speed: number;
  loopMode: LottieLoopMode;
  direction: LottieDirection;
  marker: string;
  telemetryAccum: number;
  disposed?: boolean;
  disposeListener?: () => void;
}

export interface LottieControlMessage {
  action?:
    | 'play'
    | 'pause'
    | 'togglePlay'
    | 'seekProgress'
    | 'seekFrame'
    | 'setSpeed'
    | 'setLoopMode'
    | 'setDirection'
    | 'setMarker'
    | 'setPreset'
    | 'loadJson'
    | 'loadDotLottieBase64'
    | 'setColorOverride'
    | 'resetColors'
    | 'toggleLayerVisibility'
    | 'requestExport'
    | 'requestTelemetry'
    | 'reset';
  progress?: number;
  frame?: number;
  speed?: number;
  loopMode?: LottieLoopMode;
  direction?: LottieDirection;
  marker?: string;
  preset?: string;
  json?: unknown;
  name?: string;
  base64?: string;
  fromColor?: string;
  toColor?: string;
  layerKey?: string;
  visible?: boolean;
}

function emitTelemetry(runtime: LottiePreviewRuntime, state: LottieEngineState): void {
  if (typeof window === 'undefined') return;
  const compiled = state.compiled;
  const doc = compiled.json;
  const span = Math.max(1, doc.op - doc.ip);
  const progress = clamp((runtime.currentFrame - doc.ip) / span, 0, 1);
  window.dispatchEvent(
    new CustomEvent('dotwork:lottie-telemetry', {
      detail: {
        name: state.customName ?? doc.nm ?? compiled.playback.src,
        src: state.customJson ? `custom:${state.customName ?? doc.nm ?? 'uploaded'}` : compiled.playback.src,
        playing: runtime.playing,
        frame: Math.round(runtime.currentFrame * 10) / 10,
        inFrame: doc.ip,
        outFrame: doc.op,
        fps: doc.fr,
        width: doc.w,
        height: doc.h,
        durationSeconds: compiled.durationSeconds,
        progress,
        speed: runtime.speed,
        loopMode: runtime.loopMode,
        direction: runtime.direction,
        marker: runtime.marker,
        markers: compiled.markers,
        layers: compiled.layers.map((l) => ({
          ...l,
          visible:
            state.runtimeHiddenLayers[l.name] === true ||
            state.runtimeHiddenLayers[String(l.index)] === true
              ? false
              : l.visible,
        })),
        palette: compiled.palette,
        colorOverrides: { ...state.runtimeColorOverrides },
        presets: Object.keys(state.loadedPresets),
      },
    }),
  );
}

export const lottieController: WebEngineController<LottieEngineState, LottiePreviewRuntime> = {
  create(_scene: WebEngineScene, state: LottieEngineState): LottiePreviewRuntime {
    const pb = state.compiled.playback;
    const runtime: LottiePreviewRuntime = {
      elapsedSeconds: 0,
      currentFrame: state.compiled.json.ip,
      playing: state.runtimePlayingOverride ?? pb.playing,
      speed: state.runtimeSpeedOverride ?? pb.speed,
      loopMode: state.runtimeLoopOverride ?? pb.loopMode,
      direction: state.runtimeDirectionOverride ?? pb.direction,
      marker: state.runtimeMarkerOverride ?? pb.marker,
      telemetryAccum: 0,
    };

    if (typeof window !== 'undefined') {
      const onControl = (ev: Event) => {
        const detail = (ev as CustomEvent<LottieControlMessage>).detail;
        if (!detail || typeof detail !== 'object') return;
        const doc = state.compiled.json;
        const span = Math.max(1, doc.op - doc.ip);

        switch (detail.action) {
          case 'play':
            runtime.playing = true;
            state.runtimePlayingOverride = true;
            break;
          case 'pause':
            runtime.playing = false;
            state.runtimePlayingOverride = false;
            break;
          case 'togglePlay':
            runtime.playing = !runtime.playing;
            state.runtimePlayingOverride = runtime.playing;
            break;
          case 'seekProgress': {
            const p = clamp(Number(detail.progress) || 0, 0, 1);
            runtime.currentFrame = doc.ip + p * span;
            runtime.elapsedSeconds = (p * span) / Math.max(1, doc.fr * Math.max(0.05, Math.abs(runtime.speed)));
            state.runtimeProgressOverride = p;
            state.lastFrame = runtime.currentFrame;
            break;
          }
          case 'seekFrame': {
            const f = clamp(Number(detail.frame) || doc.ip, doc.ip, doc.op);
            runtime.currentFrame = f;
            const p = clamp((f - doc.ip) / span, 0, 1);
            runtime.elapsedSeconds = (p * span) / Math.max(1, doc.fr * Math.max(0.05, Math.abs(runtime.speed)));
            state.runtimeProgressOverride = p;
            state.lastFrame = f;
            break;
          }
          case 'setSpeed': {
            const sp = clamp(Number(detail.speed) || 1, 0.1, 4);
            runtime.speed = sp;
            state.runtimeSpeedOverride = sp;
            break;
          }
          case 'setLoopMode': {
            if (detail.loopMode === 'loop' || detail.loopMode === 'bounce' || detail.loopMode === 'once') {
              runtime.loopMode = detail.loopMode;
              state.runtimeLoopOverride = detail.loopMode;
            }
            break;
          }
          case 'setDirection': {
            if (detail.direction === 'forward' || detail.direction === 'reverse') {
              runtime.direction = detail.direction;
              state.runtimeDirectionOverride = detail.direction;
            }
            break;
          }
          case 'setMarker': {
            runtime.marker = typeof detail.marker === 'string' ? detail.marker : '';
            state.runtimeMarkerOverride = runtime.marker;
            runtime.elapsedSeconds = 0;
            break;
          }
          case 'setPreset': {
            const preset = typeof detail.preset === 'string' ? detail.preset : '';
            if (preset === 'procedural') {
              state.customJson = null;
              state.customName = 'Vibe .pc';
              state.activeSrc = 'procedural';
              state.runtimeSrcOverride = 'procedural';
              state.loadedPackEntries = [];
            } else if (state.loadedPresets[preset]) {
              state.customJson = state.loadedPresets[preset]!;
              state.customName = state.loadedPresets[preset]!.nm ?? preset;
              state.activeSrc = preset;
              state.runtimeSrcOverride = preset;
              state.loadedPackEntries = [];
            }
            state.runtimeColorOverrides = {};
            state.runtimeHiddenLayers = {};
            runtime.marker = '';
            state.runtimeMarkerOverride = '';
            runtime.elapsedSeconds = 0;
            state.sceneKey = '';
            state.invalidate?.();
            break;
          }
          case 'loadJson': {
            const parsed = parseLottieJson(detail.json);
            if (parsed) {
              state.customJson = parsed;
              state.customName = detail.name || parsed.nm || 'Imported Lottie';
              state.runtimeSrcOverride = null;
              state.loadedPackEntries = [];
              state.runtimeColorOverrides = {};
              state.runtimeHiddenLayers = {};
              runtime.marker = '';
              state.runtimeMarkerOverride = '';
              runtime.elapsedSeconds = 0;
              runtime.playing = true;
              state.sceneKey = '';
              state.invalidate?.();
            }
            break;
          }
          case 'loadDotLottieBase64': {
            if (typeof detail.base64 === 'string' && detail.base64.length > 0) {
              let bytes: Uint8Array;
              try {
                bytes = decodeBase64Bytes(detail.base64);
              } catch {
                break;
              }
              void unpackDotLottie(bytes)
                .then((entries) => {
                  if (runtime.disposed) return;
                  const first = entries[0];
                  if (!first) return;
                  state.loadedPackEntries = entries;
                  state.customJson = first.data;
                  state.customName = detail.name || first.name || 'Imported .lottie';
                  state.runtimeSrcOverride = null;
                  state.runtimeColorOverrides = {};
                  state.runtimeHiddenLayers = {};
                  runtime.marker = '';
                  state.runtimeMarkerOverride = '';
                  runtime.elapsedSeconds = 0;
                  runtime.playing = true;
                  state.sceneKey = '';
                  state.invalidate?.();
                  emitTelemetry(runtime, state);
                })
                .catch(() => {
                  // Ignore malformed uploaded .lottie archives
                });
            }
            break;
          }
          case 'setColorOverride': {
            if (typeof detail.fromColor === 'string' && typeof detail.toColor === 'string') {
              state.runtimeColorOverrides[detail.fromColor.toLowerCase()] = detail.toColor;
            }
            break;
          }
          case 'resetColors': {
            state.runtimeColorOverrides = {};
            break;
          }
          case 'toggleLayerVisibility': {
            if (typeof detail.layerKey === 'string' && detail.layerKey) {
              const currentlyHidden = state.runtimeHiddenLayers[detail.layerKey] === true;
              const nextHidden =
                typeof detail.visible === 'boolean' ? !detail.visible : !currentlyHidden;
              if (nextHidden) state.runtimeHiddenLayers[detail.layerKey] = true;
              else delete state.runtimeHiddenLayers[detail.layerKey];
            }
            break;
          }
          case 'requestExport': {
            const jsonText = exportLottieJson(
              state.compiled,
              state.runtimeColorOverrides,
              state.runtimeHiddenLayers,
            );
            const filename = `${(state.customName ?? state.compiled.json.nm ?? 'animation')
              .toLowerCase()
              .replace(/[^a-z0-9_-]+/g, '-')}.json`;
            window.dispatchEvent(
              new CustomEvent('dotwork:lottie-export', {
                detail: { filename, json: jsonText },
              }),
            );
            break;
          }
          case 'reset': {
            runtime.elapsedSeconds = 0;
            runtime.playing = true;
            state.runtimeColorOverrides = {};
            state.runtimeHiddenLayers = {};
            state.runtimeProgressOverride = null;
            break;
          }
          case 'requestTelemetry':
            break;
        }
        state.invalidate?.();
        emitTelemetry(runtime, state);
      };
      window.addEventListener('dotwork:lottie-control', onControl);
      runtime.disposeListener = () => {
        window.removeEventListener('dotwork:lottie-control', onControl);
      };
    }

    emitTelemetry(runtime, state);
    return runtime;
  },

  onSceneUpdate(runtime: LottiePreviewRuntime, _scene: WebEngineScene, state: LottieEngineState): void {
    const pb = state.compiled.playback;
    if (state.runtimePlayingOverride === null) runtime.playing = pb.playing;
    if (state.runtimeSpeedOverride === null) runtime.speed = pb.speed;
    if (state.runtimeLoopOverride === null) runtime.loopMode = pb.loopMode;
    if (state.runtimeDirectionOverride === null) runtime.direction = pb.direction;
    if (state.runtimeMarkerOverride === null) runtime.marker = pb.marker;
    emitTelemetry(runtime, state);
  },

  step(
    runtime: LottiePreviewRuntime,
    _scene: WebEngineScene,
    state: LottieEngineState,
    dt: number,
    input: WebEngineInput,
    _viewport: WebEngineViewport,
  ): void {
    const doc = state.compiled.json;
    const span = Math.max(1, doc.op - doc.ip);

    // Sync marker cue changes triggered externally (e.g. Top Bar cue pills / onFireCue)
    const desiredMarker =
      state.runtimeMarkerOverride !== null
        ? state.runtimeMarkerOverride
        : state.compiled.playback.marker;
    if (desiredMarker !== runtime.marker) {
      runtime.marker = desiredMarker;
      runtime.elapsedSeconds = 0;
    }

    // Scoped Preview keyboard shortcuts
    if (input.justPressed.has('Space')) {
      runtime.playing = !runtime.playing;
      state.runtimePlayingOverride = runtime.playing;
    }
    if (input.justPressed.has('KeyR') || input.justPressed.has('Home') || input.justPressed.has('Digit0')) {
      runtime.elapsedSeconds = 0;
      runtime.currentFrame = doc.ip;
    }
    const stepDelta = input.keys.has('ShiftLeft') || input.keys.has('ShiftRight') ? 10 : 1;
    if (input.justPressed.has('ArrowRight')) {
      runtime.playing = false;
      runtime.currentFrame = clamp(runtime.currentFrame + stepDelta, doc.ip, doc.op);
    } else if (input.justPressed.has('ArrowLeft')) {
      runtime.playing = false;
      runtime.currentFrame = clamp(runtime.currentFrame - stepDelta, doc.ip, doc.op);
    }
    // Number keys 1..4 jump to named Lottie markers
    const markers = state.compiled.markers;
    for (let mIdx = 0; mIdx < Math.min(4, markers.length); mIdx += 1) {
      if (input.justPressed.has(`Digit${mIdx + 1}`)) {
        runtime.marker = markers[mIdx]!.cm;
        state.runtimeMarkerOverride = runtime.marker;
        runtime.elapsedSeconds = 0;
        runtime.playing = true;
      }
    }

    if (runtime.playing) {
      runtime.elapsedSeconds += dt;
      const resolved = resolveFrameForTime(doc, runtime.elapsedSeconds, {
        speed: runtime.speed,
        loopMode: runtime.loopMode,
        direction: runtime.direction,
        marker: runtime.marker,
      });
      runtime.currentFrame = resolved.frame;
      const reachedEnd =
        runtime.direction === 'reverse'
          ? runtime.elapsedSeconds > 0 && resolved.progress <= 0.001
          : resolved.progress >= 0.999;
      if (runtime.loopMode === 'once' && reachedEnd) {
        runtime.playing = false;
      }
    } else {
      runtime.currentFrame = clamp(runtime.currentFrame, doc.ip, doc.op);
      const frac = clamp((runtime.currentFrame - doc.ip) / span, 0, 1);
      runtime.elapsedSeconds = (frac * span) / Math.max(1, doc.fr * Math.max(0.05, Math.abs(runtime.speed)));
    }

    state.lastFrame = runtime.currentFrame;

    // Emit smooth ~15Hz telemetry updates to any host Studio SPA
    runtime.telemetryAccum += dt;
    if (runtime.telemetryAccum >= 0.066) {
      runtime.telemetryAccum = 0;
      emitTelemetry(runtime, state);
    }
  },

  dispose(runtime: LottiePreviewRuntime): void {
    runtime.disposed = true;
    runtime.disposeListener?.();
    runtime.disposeListener = undefined;
  },
};

// React bindings for @dotwork/player: `<DotworkCanvas>` and `useDotwork`. Uses `createElement`
// (not JSX) so it compiles as plain `.ts` without a JSX transform.

import { createElement, useEffect, useRef, useState, useMemo, type ReactElement } from 'react';
export {
  DotworkSurface,
  type DotworkSurfaceEngineModule,
  type DotworkSurfaceProps,
} from './surface.ts';
import { createPlayer, type DotworkPlayer, type PlayerOptions } from './player.ts';
import { containerStyle, posterStyle, parseAspect } from './layout.ts';
import { posterOf } from './container.ts';
import { bindScrollDriver } from './scroll.ts';
import type {
  CalmSetting, CueEvent, DotworkSource, Fit, ParamInput, PlayerInterface,
  PlayerStateEvent, SlotInput, TransitionInput, DriverInput,
} from './types.ts';

export interface DotworkCanvasProps {
  src: DotworkSource;
  fit?: Fit;
  aspect?: number | string | null;
  calm?: CalmSetting;
  playing?: boolean;
  maxDpr?: number;
  physicalScale?: number | 'auto';
  pauseWhenOffscreen?: boolean;
  stopAtPass?: string | null;
  transparent?: boolean;
  interactive?: boolean;
  /** Bind scroll progress (`0..1`) directly to the player's driver with zero React re-renders. */
  scrollTarget?: { current: Element | null } | Element | string | 'viewport' | null;
  /** Critically damped spring smoothing for `scrollTarget` (default `{ smooth: 0.14, driver: 'scroll' }`). */
  scrollSpring?: { smooth?: number; driver?: string };
  params?: Record<string, ParamInput>;
  roles?: Record<string, string>;
  slots?: Record<string, SlotInput>;
  drivers?: Record<string, DriverInput>;
  scene?: string;
  transition?: TransitionInput | null;
  readerWasm?: unknown;
  className?: string;
  style?: Record<string, string | number>;
  onReady?: (iface: PlayerInterface) => void;
  onCue?: (event: CueEvent) => void;
  onScene?: (event: PlayerStateEvent) => void;
  onError?: (error: unknown) => void;
}

/**
 * React component that renders a `.dotwork` artwork. SSR-safe: the server render emits a
 * sized container with the poster `<img>` (zero layout shift); the client hydrates and boots
 * the engine.
 */
export function DotworkCanvas(props: DotworkCanvasProps): ReactElement {
  const containerRef = useRef<HTMLDivElement>(null);
  const playerRef = useRef<DotworkPlayer | null>(null);
  const aspect = parseAspect(props.aspect);

  // Create / dispose on src change
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const player = createPlayer(props.src, {
      fit: props.fit ?? 'cover',
      aspect: props.aspect,
      calm: props.calm ?? 'auto',
      playing: props.playing ?? true,
      maxDpr: props.maxDpr,
      physicalScale: props.physicalScale,
      pauseWhenOffscreen: props.pauseWhenOffscreen,
      stopAtPass: props.stopAtPass,
      transparent: props.transparent,
      readerWasm: props.readerWasm,
    });
    playerRef.current = player;
    // Prevent noisy unhandledRejection when errors are delivered through `onError` or disposed early.
    player.ready.catch(() => {});
    player.mounted.catch(() => {});
    container.appendChild(player.element);

    if (props.onReady) player.on('ready', props.onReady);
    if (props.onCue) player.on('cue', props.onCue);
    if (props.onScene) player.on('scene', props.onScene);
    if (props.onError) {
      player.on('error', props.onError);
    } else {
      player.on('error', (err) => {
        console.error('[dotwork/player]', err);
      });
    }

    return () => {
      player.dispose();
      playerRef.current = null;
      player.element.remove();
    };
    // Only recreate on src change
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [props.src]);

  // Apply param/role/slot/driver/scene changes
  useEffect(() => {
    const p = playerRef.current;
    if (!p) return;
    if (props.params) for (const [k, v] of Object.entries(props.params)) p.setParam(k, v);
    if (props.roles) for (const [k, v] of Object.entries(props.roles)) p.setRole(k, v);
    if (props.slots) for (const [k, v] of Object.entries(props.slots)) p.setSlot(k, v);
    if (props.drivers) for (const [k, v] of Object.entries(props.drivers)) p.setDriver(k, v);
    if (props.scene) p.goToScene(props.scene, props.transition);
  }, [props.params, props.roles, props.slots, props.drivers, props.scene, props.transition]);

  // Apply playing / calm / fit / stopAtPass
  useEffect(() => { playerRef.current?.setPlaying(props.playing ?? true); }, [props.playing]);
  useEffect(() => { playerRef.current?.setCalm(props.calm ?? 'auto'); }, [props.calm]);
  useEffect(() => { playerRef.current?.setFit(props.fit ?? 'cover'); }, [props.fit]);
  useEffect(() => { playerRef.current?.setStopAtPass(props.stopAtPass ?? null); }, [props.stopAtPass]);

  // Zero-re-render scroll driver binding
  useEffect(() => {
    const p = playerRef.current;
    if (!p || !props.scrollTarget) return;
    const rawTarget = props.scrollTarget;
    const isViewport = rawTarget === 'viewport';
    const targetEl = isViewport
      ? null
      : typeof rawTarget === 'string'
        ? rawTarget
        : 'current' in rawTarget
          ? rawTarget.current
          : rawTarget;
    return bindScrollDriver(p, {
      mode: isViewport ? 'viewport' : 'element',
      target: targetEl,
      smooth: props.scrollSpring?.smooth ?? 0.14,
      driver: props.scrollSpring?.driver ?? 'scroll',
    });
  }, [props.src, props.scrollTarget, props.scrollSpring?.smooth, props.scrollSpring?.driver]);

  // Optional tap cue on click
  useEffect(() => {
    const el = containerRef.current;
    if (!el || !props.interactive) return;
    const onClick = () => playerRef.current?.fireCue('tap');
    el.addEventListener('click', onClick);
    return () => el.removeEventListener('click', onClick);
  }, [props.interactive]);

  // SSR poster
  const poster = useMemo(() => {
    try { return posterOf(props.src); } catch { return null; }
  }, [props.src]);

  // Derive aspect from poster dimensions when the host didn't supply one (zero CLS for SSR).
  const effectiveAspect = aspect ?? (poster?.width && poster?.height ? poster.width / poster.height : null);

  const cStyle = containerStyle(effectiveAspect);
  const style: Record<string, string | number> = { ...cStyle, ...(props.style ?? {}) };

  const children: ReactElement[] = [];
  if (poster) {
    children.push(
      createElement('img', {
        key: 'poster',
        src: poster.src,
        alt: '',
        style: posterStyle(props.fit ?? 'cover'),
        width: poster.width ?? undefined,
        height: poster.height ?? undefined,
      }),
    );
  }

  return createElement(
    'div',
    { ref: containerRef, className: props.className, style },
    ...children,
  );
}

/** Hook that creates a player and returns `[player, iface]`. Attach `player.element` yourself. */
export function useDotwork(
  src: DotworkSource | null,
  opts: PlayerOptions = {},
): [DotworkPlayer | null, PlayerInterface | null] {
  const [iface, setIface] = useState<PlayerInterface | null>(null);
  const playerRef = useRef<DotworkPlayer | null>(null);

  useEffect(() => {
    if (!src) return;
    const player = createPlayer(src, opts);
    playerRef.current = player;
    player.on('ready', setIface);
    return () => {
      player.dispose();
      playerRef.current = null;
      setIface(null);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [src]);

  return [playerRef.current, iface];
}

// SSR-safe React `<DotworkSurface />` component for custom mixed-media Paperclip renderers.
// Uses `createElement` (no JSX) so it compiles as plain `.ts`, emits pure semantic HTML on the
// server (zero `window`/WebGL/WebGPU during SSR), supports `forwardRef`, and delegates its entire
// guarded mount / shallow-diff sync / disposal lifecycle to `@dotwork/code-runtime`'s canonical
// `mountCustomEngineSurface()`.

import {
  createElement,
  forwardRef,
  useCallback,
  useEffect,
  useRef,
  type CSSProperties,
  type ReactElement,
  type ReactNode,
} from 'react';
import {
  mountCustomEngineSurface,
  type CustomEngineModule,
  type MountedCustomEngineSurface,
} from '@dotwork/code-runtime';

export type DotworkSurfaceEngineModule = CustomEngineModule;

export interface DotworkSurfaceProps {
  /** Custom `defineWebEngine()` / `defineShaderEngine()` plugin, ESM module object, or lazy loader. */
  engine: DotworkSurfaceEngineModule;
  /** Typed mount params forwarded to the custom engine (`scene.params`). */
  params?: Record<string, unknown>;
  /** Optional live CSS token map (e.g. `{ accent: 'var(--dw-accent)' }`). */
  tokens?: Record<string, string>;
  /** Active variant flags or values (`scene.variants`). */
  variants?: Record<string, boolean | string>;
  /** Continuous numeric driver inputs (`scene.drivers`). */
  drivers?: Record<string, number>;
  /** Runtime stage mode (defaults to `'preview'` in consumer apps). */
  mode?: 'design' | 'preview';
  /** Whether continuous animation is playing (default `true`). */
  playing?: boolean;
  /** Optional className applied to the outer wrapper element. */
  className?: string;
  /** Optional inline styles applied to the outer wrapper element. */
  style?: CSSProperties;
  /** Real semantic HTML/React children rendered untouched in Layer 1 (`content`). */
  children?: ReactNode;
  /** Scoped per-instance semantic event callback invoked by `frame.ui.emit(event, detail)`. */
  onSurfaceEvent?: (event: string, detail?: unknown) => void;
  /** Optional error callback when the custom engine throws or fails shader compilation. */
  onError?: (error: unknown) => void;
}

/**
 * SSR-safe, ref-forwarding mixed-media surface wrapper for custom `defineWebEngine()` and
 * `defineShaderEngine()` renderers.
 */
export const DotworkSurface = forwardRef<HTMLDivElement, DotworkSurfaceProps>(
  function DotworkSurface(props, forwardedRef): ReactElement {
    const hostRef = useRef<HTMLDivElement | null>(null);
    const surfaceRef = useRef<MountedCustomEngineSurface | null>(null);
    const onEventRef = useRef(props.onSurfaceEvent);
    const onErrorRef = useRef(props.onError);
    onEventRef.current = props.onSurfaceEvent;
    onErrorRef.current = props.onError;

    const setRefs = useCallback(
      (el: HTMLDivElement | null) => {
        hostRef.current = el;
        if (typeof forwardedRef === 'function') {
          forwardedRef(el);
        } else if (forwardedRef && 'current' in forwardedRef) {
          forwardedRef.current = el;
        }
      },
      [forwardedRef],
    );

    const mode = props.mode ?? 'preview';
    const playing = props.playing ?? true;

    // Mount / dispose guarded engine host on `engine` identity change
    useEffect(() => {
      const container = hostRef.current;
      if (!container) return;

      const surface = mountCustomEngineSurface(container, props.engine, {
        params: props.params,
        tokens: props.tokens,
        variants: props.variants,
        drivers: props.drivers,
        mode,
        playing,
        onSurfaceEvent: (event, detail) => onEventRef.current?.(event, detail),
        onError: (err) => {
          if (onErrorRef.current) onErrorRef.current(err);
          else console.error('[dotwork/surface]', err);
        },
      });
      surfaceRef.current = surface;

      return () => {
        surface.dispose();
        if (surfaceRef.current === surface) {
          surfaceRef.current = null;
        }
      };
      // Only recreate host when the engine module identity changes
      // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [props.engine]);

    // Shallow-diff sync reactive props through the canonical surface handle
    useEffect(() => {
      surfaceRef.current?.update({
        params: props.params,
        tokens: props.tokens,
        variants: props.variants,
        drivers: props.drivers,
        mode,
        playing,
      });
    }, [props.params, props.tokens, props.variants, props.drivers, mode, playing]);

    const wrapperStyle: CSSProperties = {
      position: 'relative',
      ...(props.style ?? {}),
    };

    return createElement(
      'div',
      {
        ref: setRefs,
        'data-dw-wrapper': 'true',
        className: props.className,
        style: wrapperStyle,
      },
      props.children !== undefined && props.children !== null
        ? createElement(
            'div',
            {
              'data-dw-layer': 'content',
              style: { position: 'relative', zIndex: 1 },
            },
            props.children,
          )
        : null,
    );
  },
);

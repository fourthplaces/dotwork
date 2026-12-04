// `<dotwork-canvas>`: a custom element that wraps `createPlayer`. Supports declarative
// scroll-binding (`scroll-bind="viewport"`, `scroll-smooth="0.14"`, `scroll-target="#story"`),
// CSS custom-property color roles (`roles="ink:var(--art-ink);accent:var(--art-accent)"`),
// interactive tap cues (`interactive`), scenes (`scene`), and `stop-at-pass`.
// Registered as a side effect (`import '@dotwork/player/element'` or `dotwork-player.js`).

import { createPlayer, type DotworkPlayer, type PlayerOptions } from './player.ts';
import { containerStyle, applyStyle, parseAspect } from './layout.ts';
import { bindScrollDriver } from './scroll.ts';
import type { Fit, CalmSetting, ParamInput, TransitionInput } from './types.ts';

const OBSERVED = [
  'src',
  'fit',
  'aspect',
  'calm',
  'playing',
  'max-dpr',
  'adaptive-dpr',
  'scroll-bind',
  'scroll-smooth',
  'scroll-target',
  'scroll-driver',
  'interactive',
  'scene',
  'roles',
  'stop-at-pass',
  'pause-when-offscreen',
] as const;

export class DotworkCanvasElement extends HTMLElement {
  static observedAttributes = [...OBSERVED];

  private player: (DotworkPlayer & { element: HTMLElement }) | null = null;
  private root: ShadowRoot;
  private wrapper: HTMLDivElement;
  private unbindScroll: (() => void) | null = null;
  private onClick = () => {
    if (this.isInteractive()) {
      this.player?.fireCue('tap');
    }
  };

  constructor() {
    super();
    this.root = this.attachShadow({ mode: 'open' });
    const style = document.createElement('style');
    style.textContent = ':host{display:block;position:relative;}[part="container"]{position:relative;display:block;overflow:hidden;width:100%;height:100%;}';
    this.root.appendChild(style);
    this.wrapper = document.createElement('div');
    this.wrapper.setAttribute('part', 'container');
    this.root.appendChild(this.wrapper);
  }

  connectedCallback() {
    this.wrapper.addEventListener('click', this.onClick);
    this.maybeCreate();
  }

  disconnectedCallback() {
    this.wrapper.removeEventListener('click', this.onClick);
    this.dispose();
  }

  attributeChangedCallback(name: string, _old: string | null, value: string | null) {
    if (name === 'src' || name === 'pause-when-offscreen') {
      this.dispose();
      this.maybeCreate();
      return;
    }
    if (!this.player) return;

    if (name === 'fit') this.player.setFit((value ?? 'cover') as Fit);
    else if (name === 'calm') this.player.setCalm(parseCalmAttr(value));
    else if (name === 'playing') this.player.setPlaying(value !== 'false');
    else if (name === 'scene' && value) this.player.goToScene(value);
    else if (name === 'roles') this.applyRolesAttr(value);
    else if (name === 'stop-at-pass') this.player.setStopAtPass(value || null);
    else if (name === 'interactive') this.updateInteractiveCursor();
    else if (
      name === 'scroll-bind' ||
      name === 'scroll-smooth' ||
      name === 'scroll-target' ||
      name === 'scroll-driver'
    ) {
      this.setupScrollBind();
    }
  }

  private maybeCreate() {
    const src = this.getAttribute('src');
    if (!src || this.player) return;

    const aspect = parseAspect(this.getAttribute('aspect'));
    applyStyle(this.wrapper, containerStyle(aspect));
    if (!aspect) {
      this.wrapper.style.height = '100%';
    }

    const opts: PlayerOptions = {
      fit: (this.getAttribute('fit') ?? 'cover') as Fit,
      aspect: this.getAttribute('aspect'),
      calm: parseCalmAttr(this.getAttribute('calm')),
      playing: this.getAttribute('playing') !== 'false',
      maxDpr: Number(this.getAttribute('max-dpr')) || 2,
      adaptiveDpr: this.hasAttribute('adaptive-dpr') && this.getAttribute('adaptive-dpr') !== 'false',
      pauseWhenOffscreen: this.getAttribute('pause-when-offscreen') !== 'false',
      stopAtPass: this.getAttribute('stop-at-pass') || null,
    };

    this.player = createPlayer(src, opts);
    this.wrapper.appendChild(this.player.element);
    this.updateInteractiveCursor();

    this.applyRolesAttr(this.getAttribute('roles'));
    const scene = this.getAttribute('scene');
    if (scene) this.player.goToScene(scene);
    this.setupScrollBind();

    this.player.on('ready', (iface) => {
      this.dispatchEvent(new CustomEvent('dotwork-ready', { detail: iface, bubbles: true }));
    });
    this.player.mounted.then(() => {
      if (!this.player) return;
      this.dispatchEvent(new CustomEvent('dotwork-mounted', { detail: { backend: this.player.backend }, bubbles: true }));
    }).catch(() => {});
    this.player.on('error', (err) => {
      this.dispatchEvent(new CustomEvent('dotwork-error', { detail: err, bubbles: true }));
    });
    this.player.on('cue', (ev) => {
      this.dispatchEvent(new CustomEvent('dotwork-cue', { detail: ev, bubbles: true }));
    });
    this.player.on('scene', (ev) => {
      this.dispatchEvent(new CustomEvent('dotwork-scene', { detail: ev, bubbles: true }));
    });
  }

  private isInteractive(): boolean {
    const attr = this.getAttribute('interactive');
    return attr !== null && attr !== 'false';
  }

  private updateInteractiveCursor() {
    this.wrapper.style.cursor = this.isInteractive() ? 'pointer' : '';
  }

  private applyRolesAttr(raw: string | null) {
    if (!raw || !this.player) return;
    const trimmed = raw.trim();
    if (!trimmed) return;
    if (trimmed.startsWith('{')) {
      try {
        const parsed = JSON.parse(trimmed) as Record<string, string>;
        for (const [role, color] of Object.entries(parsed)) {
          if (typeof color === 'string') this.player.setRole(role, color);
        }
      } catch {
        // Ignore malformed JSON roles attribute
      }
      return;
    }
    for (const part of trimmed.split(';')) {
      const idx = part.indexOf(':');
      if (idx <= 0) continue;
      const role = part.slice(0, idx).trim();
      const color = part.slice(idx + 1).trim();
      if (role && color) this.player.setRole(role, color);
    }
  }

  private setupScrollBind() {
    this.unbindScroll?.();
    this.unbindScroll = null;
    if (!this.player) return;

    const bind = this.getAttribute('scroll-bind');
    const target = this.getAttribute('scroll-target');
    if (!bind && !target) return;

    const mode: 'viewport' | 'element' =
      bind === 'element' || (bind !== 'viewport' && !!target) ? 'element' : 'viewport';
    const smoothRaw = this.getAttribute('scroll-smooth');
    const smooth = smoothRaw !== null && smoothRaw !== '' ? Number(smoothRaw) : 0.14;
    const driver = this.getAttribute('scroll-driver') || 'scroll';

    this.unbindScroll = bindScrollDriver(this.player, {
      mode,
      target: target || (mode === 'element' ? this : null),
      driver,
      smooth: Number.isFinite(smooth) ? smooth : 0.24,
      onProgress: (value, velocity) => {
        this.player?.setScrollActivity(Math.abs(velocity) > 0.12);
        this.dispatchEvent(new CustomEvent('dotwork-scroll', { detail: { value, velocity, driver }, bubbles: true }));
      },
    });
  }

  private dispose() {
    this.unbindScroll?.();
    this.unbindScroll = null;
    this.player?.dispose();
    this.player = null;
    this.wrapper.innerHTML = '';
  }

  /** The underlying player instance, if the element is connected and has a `src`. */
  getPlayer(): DotworkPlayer | null {
    return this.player;
  }

  // Convenience pass-throughs for script callers
  setParam(id: string, value: ParamInput) { this.player?.setParam(id, value); }
  setRole(role: string, color: string) { this.player?.setRole(role, color); }
  goToScene(id: string, transition?: TransitionInput | null) { this.player?.goToScene(id, transition); }
  fireCue(id: string) { this.player?.fireCue(id); }
  setDriver(id: string, value: number) { this.player?.setDriver(id, value); }
  setStopAtPass(passId: string | null) { this.player?.setStopAtPass(passId); }
}

function parseCalmAttr(value: string | null): CalmSetting {
  if (value === 'true') return true;
  if (value === 'false') return false;
  return 'auto';
}

/** Register the element if it isn't already. */
export function defineElement(tag = 'dotwork-canvas') {
  if (typeof customElements !== 'undefined' && !customElements.get(tag)) {
    customElements.define(tag, DotworkCanvasElement);
  }
}

defineElement();

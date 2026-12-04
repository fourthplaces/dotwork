// `<dotwork-canvas>`: a custom element that wraps `createPlayer`. Attributes map to player options
// and controls; the element's shadow DOM holds the player's container. Registered as a side effect
// (`import '@dotwork/player/element'`), or auto-registered by `import '@dotwork/player/embed'`.

import { createPlayer, type DotworkPlayer, type PlayerOptions } from './player.ts';
import { containerStyle, applyStyle, parseAspect } from './layout.ts';
import type { Fit, CalmSetting } from './types.ts';

const OBSERVED = ['src', 'fit', 'aspect', 'calm', 'playing', 'max-dpr'] as const;

export class DotworkCanvasElement extends HTMLElement {
  static observedAttributes = [...OBSERVED];

  private player: (DotworkPlayer & { element: HTMLElement }) | null = null;
  private root: ShadowRoot;
  private wrapper: HTMLDivElement;

  constructor() {
    super();
    this.root = this.attachShadow({ mode: 'open' });
    this.wrapper = document.createElement('div');
    this.wrapper.setAttribute('part', 'container');
    this.root.appendChild(this.wrapper);
  }

  connectedCallback() {
    this.maybeCreate();
  }

  disconnectedCallback() {
    this.dispose();
  }

  attributeChangedCallback(name: string, _old: string | null, value: string | null) {
    if (name === 'src') {
      this.dispose();
      this.maybeCreate();
    } else if (this.player) {
      if (name === 'fit') this.player.setFit((value ?? 'cover') as Fit);
      else if (name === 'calm') this.player.setCalm(value === 'true' ? true : value === 'false' ? false : 'auto');
      else if (name === 'playing') this.player.setPlaying(value !== 'false');
    }
  }

  private maybeCreate() {
    const src = this.getAttribute('src');
    if (!src || this.player) return;

    // SSR poster: show immediately while the engine boots
    const aspect = parseAspect(this.getAttribute('aspect'));
    applyStyle(this.wrapper, containerStyle(aspect));

    const opts: PlayerOptions = {
      fit: (this.getAttribute('fit') ?? 'cover') as Fit,
      aspect: this.getAttribute('aspect'),
      calm: parseCalmAttr(this.getAttribute('calm')),
      playing: this.getAttribute('playing') !== 'false',
      maxDpr: Number(this.getAttribute('max-dpr')) || 2,
    };

    this.player = createPlayer(src, opts);
    this.wrapper.appendChild(this.player.element);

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

  private dispose() {
    this.player?.dispose();
    this.player = null;
    this.wrapper.innerHTML = '';
  }

  /** The underlying player instance, if the element is connected and has a `src`. */
  getPlayer(): DotworkPlayer | null {
    return this.player;
  }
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

import React from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { LiveDesignBarApp } from './LiveDesignBarApp.tsx';

// Injected at bundle time by `scripts/build-live-bar.mjs` from `@dotwork/ui/styles.css`.
declare const __DOTWORK_LIVE_BAR_CSS__: string;

const TAG_NAME = 'dotwork-design-bar';

class DotworkDesignBarElement extends HTMLElement {
  private root: Root | null = null;
  private shadow: ShadowRoot;

  constructor() {
    super();
    this.shadow = this.attachShadow({ mode: 'open' });
  }

  connectedCallback() {
    if (this.root) return;
    const style = document.createElement('style');
    style.textContent = `:host { all: initial; position: fixed; inset: 0; z-index: 2147483647; pointer-events: none; }\n.dw-toast { right: auto !important; left: 50% !important; bottom: 64px !important; transform: translateX(-50%) !important; }\n${
      typeof __DOTWORK_LIVE_BAR_CSS__ === 'string' ? __DOTWORK_LIVE_BAR_CSS__ : ''
    }`;
    const mount = document.createElement('div');
    mount.setAttribute('data-theme', 'dark');
    this.shadow.appendChild(style);
    this.shadow.appendChild(mount);

    this.root = createRoot(mount);
    this.root.render(React.createElement(LiveDesignBarApp, { hostElement: this }));
  }

  disconnectedCallback() {
    this.root?.unmount();
    this.root = null;
  }
}

export function mountDotworkLiveBar(): HTMLElement | null {
  if (typeof window === 'undefined' || typeof document === 'undefined') return null;
  if (!customElements.get(TAG_NAME)) {
    customElements.define(TAG_NAME, DotworkDesignBarElement);
  }
  const existing = document.querySelector(TAG_NAME) as HTMLElement | null;
  if (existing) return existing;
  const el = document.createElement(TAG_NAME);
  (document.body ?? document.documentElement).appendChild(el);
  return el;
}

if (typeof window !== 'undefined' && typeof document !== 'undefined') {
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => mountDotworkLiveBar(), { once: true });
  } else {
    mountDotworkLiveBar();
  }
}

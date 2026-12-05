/**
 * Portable zero-DOM Brushwork behavior (`target: "behavior"` -> bundled into `behavior.js`).
 * Runs identically in web `@dotwork/code-runtime` AND Apple `JavaScriptCore` on iOS Metal.
 */

export interface OrbBehaviorWorld {
  setParam: (name: string, value: number | string | boolean) => void;
  setVariant: (name: string, active: boolean) => void;
  setHold: (name: string, active: boolean) => void;
  fireCue: (name: string, payload?: Record<string, unknown>) => void;
  snapThread: (id: string, x: number, y: number) => void;
  getParam: (name: string) => number | string | boolean | undefined;
}

export interface OrbBehaviorInput {
  time: number;
  pointerX?: number;
  pointerY?: number;
  pointerDown?: boolean;
}

let tension = 0;
let snapped = false;

export function onTick(world: OrbBehaviorWorld, input: OrbBehaviorInput, dt: number): void {
  const px = input.pointerX ?? 0.5;
  const py = input.pointerY ?? 0.5;
  const dx = px - 0.5;
  const dy = py - 0.5;
  const dist = Math.sqrt(dx * dx + dy * dy);

  if (input.pointerDown) {
    tension = Math.min(1, tension + dt * 2.2);
    world.setHold('pulling', true);
    world.setParam('drift', Math.round((0.25 + dist * 0.9) * 1000) / 1000);
    world.setParam('pullX', Math.round(px * 1000) / 1000);
    world.setParam('pullY', Math.round(py * 1000) / 1000);

    if (dist > 0.36 && !snapped) {
      snapped = true;
      world.snapThread('magnetic-core', px, py);
      world.fireCue('threadSnap', { tension, x: px, y: py });
      world.setVariant('snapped', true);
    }
  } else {
    tension = Math.max(0, tension - dt * 3.0);
    world.setHold('pulling', false);
    if (snapped && tension < 0.05) {
      snapped = false;
      world.setVariant('snapped', false);
    }
    const calmDrift = 0.25 + Math.sin(input.time * 0.8) * 0.08;
    world.setParam('drift', Math.round(calmDrift * 1000) / 1000);
  }
}

export function onEvent(world: OrbBehaviorWorld, event: string): void {
  if (event === 'reset') {
    tension = 0;
    snapped = false;
    world.setVariant('snapped', false);
    world.setHold('pulling', false);
    world.setParam('drift', 0.25);
  }
}

// Frames of a picture in motion, for the companion to look at. They come from the same engine the
// Reader uses, played through faster than it happens on a canvas of its own, off to the side.
import { createPicture } from '@dotwork/particles';

export interface Frame { label: string; image: string }

/** Written behaviours of the scene last played that did not compile in this browser. */
export let lastProblems: string[] = [];

/** Plays a scene from arriving to leaving and gives frames of it at the moments that matter. Empty if the picture cannot be drawn here. */
export function framesOf(scene: unknown): Frame[] {
  lastProblems = [];
  if (!scene || !(scene as { layers?: unknown[] }).layers?.length) return [];
  const holder = document.createElement('div');
  holder.style.cssText = 'position:fixed;left:-3000px;top:0;width:420px;height:420px;pointer-events:none';
  const canvas = document.createElement('canvas');
  canvas.style.cssText = 'width:420px;height:420px;display:block';
  holder.appendChild(canvas); document.body.appendChild(holder);
  let picture: ReturnType<typeof createPicture> = null;
  try {
    picture = createPicture({ canvas, center: true, frame: () => ({ field: 1, stage: 0, picture: 'it' }) as never, onTap: () => {} });
    if (!picture) return [];
    picture.setScenes([{ id: 'it', scene }]);
    lastProblems = picture.problems('it').map((p) => `Layer ${p.layer}: ${p.problem}`);
    return picture.capture('it', { field: 1, stage: 0 } as never);
  } catch { return []; } finally { picture?.destroy(); holder.remove(); }
}

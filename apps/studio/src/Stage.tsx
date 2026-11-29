// The live particle picture, as the Reader draws it.
import { createPicture, type Picture } from '@dotwork/particles';
import { useEffect, useRef, useState } from 'react';
import type { Cue } from './api.ts';

export function Stage({ cue, scenes, center }: { cue: Cue; /** The animations there are, each under its id. The cue names the one that is on. */ scenes: { id: string; scene: unknown }[]; center?: boolean }) {
  const holder = useRef<HTMLDivElement>(null);
  const picture = useRef<Picture | null>(null);
  const now = useRef(cue);
  now.current = cue;
  const [works, setWorks] = useState(true);
  useEffect(() => {
    // a canvas of its own each time: once a picture lets go of a canvas, that canvas cannot draw again
    const canvas = document.createElement('canvas');
    canvas.setAttribute('aria-hidden', 'true');
    holder.current!.appendChild(canvas);
    try { picture.current = createPicture({ canvas, center, frame: () => now.current as any, onTap: () => {} }); } catch { picture.current = null; }
    setWorks(!!picture.current);
    // the picture sizes itself when the window changes; tell it when only its own space has
    const watch = new ResizeObserver(() => window.dispatchEvent(new Event('resize')));
    watch.observe(holder.current!);
    return () => { watch.disconnect(); picture.current?.destroy(); picture.current = null; canvas.remove(); };
  }, []);
  // a sign that the pictures changed: everything about them but the points themselves, which only change by being replaced
  const key = JSON.stringify(scenes, (k, v) => (k === 'points' && Array.isArray(v) ? v.length : v));
  useEffect(() => { picture.current?.setScenes(scenes); }, [scenes, key, works]);
  return (
    <>
      <div className="stage" ref={holder} />
      {!works && <p className="nogl">The picture cannot be drawn in this browser.</p>}
    </>
  );
}

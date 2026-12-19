// Minimal Wall-25b non-declarative leaf externs for threads & chat:
// 1. `createDoodlePreviewSvgExtern`: read-only SVG stroke/arrow vector preview leaf.
// 2. `createThreadFileAttachExtern`: native `<input type="file">` picker trigger.
// All thread & chat chrome, attachment chips, prompt cards, galleries, filmstrips,
// reactions, proposals, and message bubbles are declarative `.pc` + `.machine` + `.pcm`.

import type { ThreadViewDoodleStroke } from '../models.ts';

const SVG_NS = 'http://www.w3.org/2000/svg';

export interface DoodlePreviewLeafData {
  strokes: readonly ThreadViewDoodleStroke[];
}

export function createDoodlePreviewSvgExtern() {
  return (initialData: unknown) => {
    const host = document.createElement('div');
    host.style.display = 'contents';
    let lastSig = '';

    const render = (raw: unknown) => {
      const data =
        raw && typeof raw === 'object' && 'strokes' in raw
          ? (raw as DoodlePreviewLeafData)
          : null;
      const strokes = data?.strokes ?? [];
      const sig = strokes.length === 0 ? '' : JSON.stringify(strokes);
      if (sig === lastSig) return;
      lastSig = sig;

      if (strokes.length === 0) {
        host.replaceChildren();
        return;
      }

      let minX = Infinity;
      let minY = Infinity;
      let maxX = -Infinity;
      let maxY = -Infinity;
      for (const st of strokes) {
        for (const [px, py] of st.points) {
          if (px < minX) minX = px;
          if (py < minY) minY = py;
          if (px > maxX) maxX = px;
          if (py > maxY) maxY = py;
        }
      }
      const pad = 16;
      const vbX = Number.isFinite(minX) ? minX - pad : 0;
      const vbY = Number.isFinite(minY) ? minY - pad : 0;
      const vbW = Number.isFinite(maxX) ? Math.max(80, maxX - minX + pad * 2) : 200;
      const vbH = Number.isFinite(maxY) ? Math.max(54, maxY - minY + pad * 2) : 100;

      const svg = document.createElementNS(SVG_NS, 'svg');
      svg.setAttribute('viewBox', `${vbX} ${vbY} ${vbW} ${vbH}`);
      svg.style.width = '100%';
      svg.style.height = '92px';
      svg.style.display = 'block';

      for (const st of strokes) {
        if (st.points.length === 0) continue;
        const g = document.createElementNS(SVG_NS, 'g');
        const poly = document.createElementNS(SVG_NS, 'polyline');
        poly.setAttribute('points', st.points.map(([x, y]) => `${x},${y}`).join(' '));
        poly.setAttribute('fill', 'none');
        poly.setAttribute('stroke', st.color);
        poly.setAttribute('stroke-width', String(Math.max(2, st.width)));
        poly.setAttribute('stroke-linecap', 'round');
        poly.setAttribute('stroke-linejoin', 'round');
        if (st.kind === 'arrow') poly.setAttribute('stroke-dasharray', '8 5');
        g.appendChild(poly);
        if (st.kind === 'arrow' && st.points.length >= 2) {
          const last = st.points[st.points.length - 1]!;
          const prev = st.points[Math.max(0, st.points.length - 2)]!;
          const angle = Math.atan2(last[1] - prev[1], last[0] - prev[0]);
          const headSz = Math.max(8, st.width * 3.2);
          const ax1 = last[0] - headSz * Math.cos(angle - Math.PI / 6);
          const ay1 = last[1] - headSz * Math.sin(angle - Math.PI / 6);
          const ax2 = last[0] - headSz * Math.cos(angle + Math.PI / 6);
          const ay2 = last[1] - headSz * Math.sin(angle + Math.PI / 6);
          const tri = document.createElementNS(SVG_NS, 'polygon');
          tri.setAttribute('points', `${last[0]},${last[1]} ${ax1},${ay1} ${ax2},${ay2}`);
          tri.setAttribute('fill', st.color);
          g.appendChild(tri);
        }
        svg.appendChild(g);
      }
      host.replaceChildren(svg);
    };

    render(initialData);
    return {
      root: host,
      update(nextData: unknown) {
        render(nextData);
      },
      destroy() {
        host.replaceChildren();
        host.remove();
      },
    };
  };
}

export function createThreadFileAttachExtern(
  getOnUploadFile: () => ((file: File) => void) | undefined,
  getOnAddAttachment?: () => ((file: { name: string; url: string; kind: string }) => void) | undefined,
) {
  return (initialEnabled: unknown) => {
    const label = document.createElement('label');
    Object.assign(label.style, {
      display: initialEnabled ? 'inline-flex' : 'none',
      alignItems: 'center',
      justifyContent: 'center',
      width: '26px',
      height: '26px',
      borderRadius: '6px',
      border: '1px solid var(--dw-borderHairline, rgba(255,255,255,0.08))',
      background: 'var(--dw-bgWell, rgba(255,255,255,0.045))',
      color: 'var(--dw-inkMuted, var(--dw-muted))',
      cursor: 'pointer',
      flexShrink: '0',
    });
    label.setAttribute('title', 'Attach reference image or file');
    label.setAttribute('aria-label', 'Attach reference image or file');
    label.setAttribute('data-testid', 'thread-attach-file-btn');

    const svg = document.createElementNS(SVG_NS, 'svg');
    svg.setAttribute('width', '13');
    svg.setAttribute('height', '13');
    svg.setAttribute('viewBox', '0 0 16 16');
    svg.setAttribute('fill', 'none');
    svg.setAttribute('stroke', 'currentColor');
    svg.setAttribute('stroke-width', '1.6');
    svg.setAttribute('stroke-linecap', 'round');
    svg.setAttribute('stroke-linejoin', 'round');
    const path = document.createElementNS(SVG_NS, 'path');
    path.setAttribute('d', 'M8 3.25v9.5M3.25 8h9.5');
    svg.appendChild(path);

    const inp = document.createElement('input');
    inp.type = 'file';
    inp.multiple = true;
    inp.accept =
      'image/png,image/jpeg,image/webp,image/gif,application/pdf,text/plain,text/markdown,application/json';
    inp.style.display = 'none';

    const onChange = () => {
      const files = inp.files;
      if (files && files.length > 0) {
        const upload = getOnUploadFile();
        const addAtt = getOnAddAttachment?.();
        Array.from(files).forEach((file) => {
          if (upload) {
            upload(file);
            return;
          }
          if (addAtt) {
            const reader = new FileReader();
            reader.onload = () => {
              if (typeof reader.result === 'string') {
                addAtt({
                  name: file.name,
                  url: reader.result,
                  kind: file.type.includes('pdf') ? 'pdf' : 'image',
                });
              }
            };
            reader.readAsDataURL(file);
          }
        });
      }
      inp.value = '';
    };
    inp.addEventListener('change', onChange);
    label.append(svg, inp);

    return {
      root: label,
      update(enabled: unknown) {
        label.style.display = enabled ? 'inline-flex' : 'none';
      },
      destroy() {
        inp.removeEventListener('change', onChange);
        label.remove();
      },
    };
  };
}

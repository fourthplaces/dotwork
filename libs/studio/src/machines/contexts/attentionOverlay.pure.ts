import { defineAttentionOverlayPure } from './attentionOverlay.gen.ts';

export const attentionOverlayPure = defineAttentionOverlayPure({
  flow: {
    active: {
      synced: (_st, ev, data) => {
        data.halo = ev.halo ?? null;
        data.edgeArrow = ev.edgeArrow ?? null;
      },
      centerClicked: (_st, _ev, next) => next.stay(),
      cycleClicked: (_st, _ev, next) => next.stay(),
      dismissClicked: (_st, _ev, next) => next.stay(),
    },
  },
  views: {
    ui: (_st, d) => {
      const a = d.edgeArrow;
      const h = d.halo;
      return {
        arrowX: a ? `${Math.round(a.x)}px` : '0px',
        arrowY: a ? `${Math.round(a.y)}px` : '0px',
        arrowAngleDeg: a ? Math.round(a.angleDeg) : 0,
        authorColor: a?.authorColor || h?.authorColor || '#38bdf8',
        arrowText: a ? `${a.authorName} · ${a.label}` : '',
        haloX: h ? `${Math.round(h.x - 4)}px` : '0px',
        haloY: h ? `${Math.round(h.y - 4)}px` : '0px',
        haloW: h ? `${Math.round(h.width + 8)}px` : '0px',
        haloH: h ? `${Math.round(h.height + 8)}px` : '0px',
        haloAuthor: h ? h.authorName : '',
        haloLabel: h ? `· ${h.label}` : '',
        instanceText: h ? `${h.instanceIndex + 1}/${h.instanceCount} ›` : '',
        showEdgeArrow: Boolean(a),
        showHalo: !a && Boolean(h),
        isGhost: Boolean(h?.hiddenGhost),
        hasMultipleInstances: Boolean(h && h.instanceCount > 1),
      };
    },
  },
});

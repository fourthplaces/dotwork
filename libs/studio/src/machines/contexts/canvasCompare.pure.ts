import { defineCanvasComparePure } from './canvasCompare.gen.ts';

export const canvasComparePure = defineCanvasComparePure({
  flow: {
    idle: {
      availabilitySynced(_st, ev, data) {
        data.canCompare = ev.canCompare;
        data.beforeLabel = ev.beforeLabel.trim() || 'Previous edit';
        data.loading = false;
      },
      holdStarted(_st, _ev, next, data) {
        if (!data.canCompare) return next.stay();
        data.triggerKind = 'hold';
        data.loading = true;
        data.lastError = null;
        return next.active();
      },
      toggleClicked(_st, _ev, next, data) {
        if (!data.canCompare) return next.stay();
        data.triggerKind = 'toggle';
        data.loading = true;
        data.lastError = null;
        return next.active();
      },
    },
    active: {
      availabilitySynced(_st, ev, next, data) {
        data.canCompare = ev.canCompare;
        if (!ev.canCompare) {
          data.loading = false;
          return next.idle();
        }
        if (data.loading && ev.beforeLabel.trim()) {
          data.beforeLabel = ev.beforeLabel.trim();
        }
        return next.stay();
      },
      compareLoaded(_st, ev, data) {
        data.loading = false;
        if (ev.beforeLabel.trim()) {
          data.beforeLabel = ev.beforeLabel.trim();
        }
      },
      compareFailed(_st, ev, next, data) {
        data.loading = false;
        data.lastError = ev.error;
        return next.idle();
      },
      holdEnded(_st, _ev, next, data) {
        if (data.triggerKind !== 'hold') return next.stay();
        data.loading = false;
        return next.idle();
      },
      toggleClicked(_st, _ev, next, data) {
        data.loading = false;
        return next.idle();
      },
      dismissed(_st, _ev, next, data) {
        data.loading = false;
        return next.idle();
      },
    },
    properties: {
      'idle state always clears loading': (_before, after) =>
        after.flow.state !== 'idle' || after.flowData.loading === false,
      'active state always requires canCompare': (_before, after) =>
        after.flow.state !== 'active' || after.flowData.canCompare === true,
    },
  },
  views: {
    ui(state, d) {
      const comparing = state.state === 'active';
      const loading = comparing && d.loading;
      const beforeLabel = d.beforeLabel || 'Previous edit';
      return {
        canCompare: d.canCompare,
        comparing,
        loading,
        triggerKind: d.triggerKind,
        beforeLabel,
        bannerText: loading ? 'Loading previous…' : beforeLabel,
        buttonTitle: comparing
          ? 'Return to Live (Esc or Click)'
          : 'Compare Before / After (Hold \\ or Click)',
      };
    },
  },
});

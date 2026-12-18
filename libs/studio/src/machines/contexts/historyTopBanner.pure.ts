import { defineHistoryTopBannerPure } from './historyTopBanner.gen.ts';

export const historyTopBannerPure = defineHistoryTopBannerPure({
  flow: {
    ready: {
      synced(_st, ev, data) {
        data.activeRef = ev.activeRef;
        data.availableRefs = ev.availableRefs;
        data.elementScopeLabel = ev.elementScopeLabel;
        data.canClearElementScope = ev.canClearElementScope;
        data.selectedTargetLabel = ev.selectedTargetLabel;
        data.canStartElementScope = ev.canStartElementScope;
        data.liveUpdatesBehind = ev.liveUpdatesBehind;
        data.placingComment = ev.placingComment;
        data.canComment = ev.canComment;
      },
      refSelected(_st, ev, next, data) {
        data.emitRef = ev.value || data.activeRef;
        return next.stay();
      },
      clearScopeClicked(_st, _ev, next) {
        return next.stay();
      },
      startScopeClicked(_st, _ev, next) {
        return next.stay();
      },
      refreshLiveClicked(_st, _ev, next) {
        return next.stay();
      },
      commentClicked(_st, _ev, next) {
        return next.stay();
      },
      exitClicked(_st, _ev, next) {
        return next.stay();
      },
    },
  },
  views: {
    ui(_st, data) {
      const hasMultipleRefs = data.availableRefs.length > 1;
      const hasElementScope = Boolean(data.elementScopeLabel);
      const canIsolate = !hasElementScope && Boolean(data.selectedTargetLabel) && data.canStartElementScope;
      return {
        activeRef: data.activeRef,
        scopeChipText: data.elementScopeLabel ? `Element: ${data.elementScopeLabel}` : '',
        isolateBtnText: data.selectedTargetLabel ? `Isolate: ${data.selectedTargetLabel}` : '',
        isolateTitle: data.selectedTargetLabel
          ? `Scrub timeline for only "${data.selectedTargetLabel}"`
          : '',
        liveBehindText: data.liveUpdatesBehind > 0 ? `Live +${data.liveUpdatesBehind}` : '',
        hasMultipleRefs,
        hasElementScope,
        canClearScope: hasElementScope && data.canClearElementScope,
        canIsolate,
        hasLiveBehind: data.liveUpdatesBehind > 0,
        showComment: data.canComment,
        placingComment: data.placingComment,
        refs: hasMultipleRefs
          ? data.availableRefs.map((refName) => ({
              id: refName,
              label: refName,
              value: refName,
            }))
          : [],
      };
    },
  },
});

import { defineStageDockTraysPure } from './stageDockTrays.gen.ts';

export const stageDockTraysPure = defineStageDockTraysPure({
  flow: {
    ready: {
      synced(_st, ev, data) {
        data.hasProgress = ev.hasProgress;
        data.progressTitle = ev.progressTitle;
        data.progressTargetId = ev.progressTargetId;
        data.progressDetail = ev.progressDetail;
        data.progressFraction = ev.progressFraction;
        data.proposals = ev.proposals;
        data.showKeep = ev.showKeep;
        data.canDismissAll = ev.canDismissAll;
      },
      progressDismissed(_st, _ev, next) {
        return next.stay();
      },
      proposalHovered(_st, ev, next, data) {
        data.emitId = ev.id;
        return next.stay();
      },
      proposalClicked(_st, ev, next, data) {
        data.emitId = ev.id;
        return next.stay();
      },
      proposalDismissed(_st, ev, next, data) {
        data.emitId = ev.id;
        return next.stay();
      },
      keepClicked(_st, _ev, next) {
        return next.stay();
      },
      dismissAllClicked(_st, _ev, next) {
        return next.stay();
      },
    },
  },
  views: {
    ui(_st, data) {
      const hasProposals = data.proposals.length > 0;
      const pct = Math.round(Math.max(0, Math.min(1, data.progressFraction)) * 100);
      return {
        visible: data.hasProgress || hasProposals,
        hasProgress: data.hasProgress,
        hasProgressDetail: Boolean(data.progressDetail),
        progressDone: data.progressFraction >= 1,
        progressTitle: data.progressTitle,
        progressTargetId: data.progressTargetId,
        progressDetail: data.progressDetail,
        progressPct: pct,
        hasProposals,
        showKeep: hasProposals && data.showKeep,
        canDismissAll: hasProposals && data.canDismissAll,
        proposals: data.proposals,
      };
    },
  },
});

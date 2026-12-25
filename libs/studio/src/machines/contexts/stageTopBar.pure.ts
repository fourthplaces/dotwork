import { defineStageTopBarPure } from './stageTopBar.gen.ts';

export const stageTopBarPure = defineStageTopBarPure({
  flow: {
    active: {
      synced: (_st, ev, data) => {
        data.previewMode = ev.previewMode;
        data.barMode = ev.barMode;
        data.followPaused = ev.followPaused;
        data.followPrefix = ev.followPrefix;
        data.followName = ev.followName;
        data.followFile = ev.followFile ?? null;
        data.followInitials = ev.followInitials;
        data.followAvatarBg = ev.followAvatarBg;
        data.followAvatarInk = ev.followAvatarInk;
        data.followAvatarBorder = ev.followAvatarBorder;
        data.followStopLabel = ev.followStopLabel;
        data.drillText = ev.drillText;
        data.drillOpenLabel = ev.drillOpenLabel ?? null;
        data.tourProgress = ev.tourProgress;
        data.tourLabel = ev.tourLabel;
        data.backLabel = ev.backLabel ?? null;
        data.showBreadcrumb = ev.showBreadcrumb;
        data.projectTitle = ev.projectTitle;
        data.activePageLabel = ev.activePageLabel ?? null;
        data.breadcrumbTitle = ev.breadcrumbTitle;
        data.modes = ev.modes;
        data.playtestPills = ev.playtestPills;
        data.showHistory = ev.showHistory;
        data.historyTitle = ev.historyTitle;
        data.historyCursor = ev.historyCursor;
        data.historyTotal = ev.historyTotal;
        data.historyItems = ev.historyItems;
        data.takesCount = ev.takesCount;
        data.takesTitle = ev.takesTitle;
        data.canCompare = ev.canCompare;
        data.comparing = ev.comparing;
        data.compareLoading = ev.compareLoading;
        data.compareLabel = ev.compareLabel;
        data.compareTitle = ev.compareTitle;
        data.codeExportOpen = ev.codeExportOpen;
        data.variationsOpen = ev.variationsOpen;
        data.hasStagedVariations = ev.hasStagedVariations;
        data.studioTheme = ev.studioTheme;
        data.studioDensity = ev.studioDensity;
        data.openPopover = ev.openPopover;
        data.openPeerId = ev.openPeerId ?? null;
        data.peers = ev.peers;
      },
      scrimClicked: (_st, _ev, next) => next.stay(),
      followResumeClicked: (_st, _ev, next) => next.stay(),
      followStopClicked: (_st, _ev, next) => next.stay(),
      drillExitClicked: (_st, _ev, next) => next.stay(),
      drillOpenSourceClicked: (_st, _ev, next) => next.stay(),
      tourPrevClicked: (_st, _ev, next, data) => {
        data.emitDelta = -1;
        return next.stay();
      },
      tourNextClicked: (_st, _ev, next, data) => {
        data.emitDelta = 1;
        return next.stay();
      },
      tourDoneClicked: (_st, _ev, next) => next.stay(),
      backClicked: (_st, _ev, next) => next.stay(),
      modeClicked: (_st, ev, next, data) => {
        data.emitModeId = ev.id;
        return next.stay();
      },
      playtestTriggerClicked: (_st, _ev, next) => next.stay(),
      playtestPillClicked: (_st, ev, next, data) => {
        data.emitPillId = ev.id;
        return next.stay();
      },
      historyToggleClicked: (_st, _ev, next) => next.stay(),
      historySliderInput: (_st, ev, next, data) => {
        const parsed = Number(ev.value);
        data.emitStep = Number.isFinite(parsed) && parsed >= 0 ? Math.round(parsed) : 0;
        return next.stay();
      },
      historyOriginalClicked: (_st, _ev, next, data) => {
        data.emitStep = 0;
        return next.stay();
      },
      historyRowClicked: (_st, ev, next, data) => {
        const hit = data.historyItems.find((h) => h.id === ev.id);
        data.emitStep = hit ? hit.step : 0;
        return next.stay();
      },
      takesClicked: (_st, _ev, next) => next.stay(),
      compareToggleClicked: (_st, _ev, next) => next.stay(),
      compareDismissClicked: (_st, _ev, next) => next.stay(),
      codeExportClicked: (_st, _ev, next) => next.stay(),
      variationsClicked: (_st, _ev, next) => next.stay(),
      selfAvatarClicked: (_st, _ev, next, data) => {
        data.emitPeerId = '__self__';
        return next.stay();
      },
      themeDarkClicked: (_st, _ev, next, data) => {
        data.emitTheme = 'dark';
        return next.stay();
      },
      themeLightClicked: (_st, _ev, next, data) => {
        data.emitTheme = 'light';
        return next.stay();
      },
      themeAtelierClicked: (_st, _ev, next, data) => {
        data.emitTheme = 'atelier';
        return next.stay();
      },
      densityDefaultClicked: (_st, _ev, next, data) => {
        data.emitDensity = 'default';
        return next.stay();
      },
      densityCompactClicked: (_st, _ev, next, data) => {
        data.emitDensity = 'compact';
        return next.stay();
      },
      peerAvatarClicked: (_st, ev, next, data) => {
        data.emitPeerId = ev.id;
        return next.stay();
      },
      peerFollowClicked: (_st, ev, next, data) => {
        data.emitPeerId = ev.id;
        return next.stay();
      },
    },
  },
  views: {
    ui: (_st, d) => {
      const activePill = d.playtestPills.find((p) => p.active) ?? d.playtestPills[0] ?? null;
      const openPeerId = d.openPopover === 'peer' ? d.openPeerId : null;
      return {
        hidden: d.previewMode,
        hasOpenPopover: d.openPopover !== 'none',
        showFollow: d.barMode === 'follow',
        followPaused: d.followPaused,
        hasFollowFile: Boolean(d.followFile),
        showWorkshop: d.barMode === 'workshop',
        showDrill: d.barMode === 'drill',
        showDrillOpenSource: Boolean(d.drillOpenLabel),
        showTour: d.barMode === 'tour',
        showDefault: d.barMode === 'default',
        showBack: Boolean(d.backLabel),
        showBreadcrumb: d.showBreadcrumb,
        hasActivePage: Boolean(d.activePageLabel),
        showModes: d.modes.length > 1,
        showPlaytest: d.barMode === 'default' && d.playtestPills.length >= 2 && Boolean(activePill),
        playtestOpen: d.openPopover === 'state',
        playtestFlashing: Boolean(activePill?.flashing),
        showHistory: d.showHistory,
        historyOpen: d.openPopover === 'history',
        historyAtOriginal: d.historyCursor === 0,
        showTakes: d.takesCount > 0,
        canCompare: d.canCompare,
        comparing: d.comparing,
        compareLoading: d.compareLoading,
        codeExportOpen: d.codeExportOpen,
        variationsOpen: d.variationsOpen,
        hasStagedVariations: d.hasStagedVariations,
        selfMenuOpen: openPeerId === '__self__',
        themeDark: d.studioTheme === 'dark',
        themeLight: d.studioTheme === 'light',
        themeAtelier: d.studioTheme === 'atelier',
        densityDefault: d.studioDensity === 'default',
        densityCompact: d.studioDensity === 'compact',

        followPrefix: d.followPrefix,
        followName: d.followName,
        followFile: d.followFile ?? '',
        followInitials: d.followInitials,
        followAvatarBg: d.followAvatarBg,
        followAvatarInk: d.followAvatarInk,
        followAvatarBorder: d.followAvatarBorder,
        followStopLabel: d.followStopLabel,

        drillText: d.drillText,
        drillOpenLabel: d.drillOpenLabel ?? '',

        tourProgress: d.tourProgress,
        tourLabel: d.tourLabel ? `· ${d.tourLabel}` : '',

        backLabel: d.backLabel ? `← ${d.backLabel}` : '',
        projectTitle: d.projectTitle,
        activePageLabel: d.activePageLabel ?? '',
        breadcrumbTitle: d.breadcrumbTitle,

        playtestActiveLabel: activePill?.label ?? '',
        historyTitle: d.historyTitle,
        historyCountText: `${d.historyCursor}/${d.historyTotal}`,
        historyCursorStr: String(d.historyCursor),
        historyMaxStr: String(d.historyTotal),
        takesLabel: `${d.takesCount} ${d.takesCount === 1 ? 'Take' : 'Takes'}`,
        takesTitle: d.takesTitle,
        compareLabel: d.compareLabel,
        compareTitle: d.compareTitle,

        modes: d.modes.map((m) => ({
          id: m.id,
          label: m.label,
          titleText: m.id === 'preview' ? 'Interactive Preview Mode (⌘P)' : m.id === 'design' ? 'Design Mode (⌘P)' : m.label,
          testId: m.id === 'preview' ? 'stage-preview-btn' : m.id === 'design' ? 'stage-design-btn' : `stage-mode-${m.id}`,
          active: m.active,
          isDesign: m.id === 'design',
          isPreview: m.id === 'preview',
          isCustom: m.id !== 'design' && m.id !== 'preview',
        })),
        playtestPills: d.playtestPills.map((p) => ({
          id: p.id,
          label: p.label,
          testId: `playtest-pill-${p.id}`,
          active: p.active,
        })),
        historyItems: d.historyItems.map((item) => ({
          id: item.id,
          stepText: String(item.step),
          label: item.label,
          active: d.historyCursor === item.step,
          future: item.step > d.historyCursor,
        })),
        peers: d.peers.map((peer) => {
          const hasFile = Boolean(peer.fileText);
          const hasScope = Boolean(peer.scopeText && peer.scopeText !== peer.fileText);
          return {
            id: peer.id,
            name: peer.name,
            initials: peer.initials,
            kindLabel: peer.isAgent ? 'Agent' : 'Human',
            statusText: peer.statusText,
            fileText: peer.fileText ?? '',
            scopeText: peer.scopeText ?? '',
            followBtnLabel: peer.isFollowing ? `Stop following ${peer.name}` : `Follow ${peer.name}`,
            avatarTitle: peer.isFollowing
              ? `Following ${peer.name} · ${peer.statusText} (click for options)`
              : `${peer.name}${peer.isAgent ? ' (Agent)' : ''} · ${peer.statusText} (click to follow)`,
            avatarTestId: `presence-avatar-${peer.id}`,
            popoverTestId: `presence-popover-${peer.id}`,
            followTestId: `presence-follow-btn-${peer.id}`,
            bgColor: peer.bgColor,
            inkColor: peer.inkColor,
            borderColor: peer.borderColor,
            isAgent: peer.isAgent,
            isFollowing: peer.isFollowing,
            menuOpen: openPeerId === peer.id,
            hasFile,
            hasScope,
            hasMeta: hasFile || hasScope,
          };
        }),
      };
    },
  },
});

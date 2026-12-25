import {
  defineVariationsGalleryPure,
  type VariationsGalleryFlowData,
  type VgTileInput,
} from './variationsGallery.gen.ts';

function toTileRows(tiles: readonly VgTileInput[]) {
  return tiles.map((t) => {
    const isRunning = t.status === 'queued' || t.status === 'running';
    const isReady = t.status === 'ready';
    const isFailed = t.status === 'failed';
    const isExploration = t.origin === 'exploration';
    return {
      id: t.id,
      slot: t.slot,
      label: t.label,
      subtitle: t.subtitle,
      previewUrl: t.previewUrl,
      hasPreviewImage: t.hasPreviewImage,
      isRunning,
      isReady,
      isFailed,
      isExploration,
      canFavorite: isExploration && isReady,
      previewing: t.previewing,
      favorited: t.favorited,
      canRetry: t.canRetry,
      canDismiss: t.canDismiss,
      errorText: t.errorText,
      hasCheckpointA: isReady && Boolean(t.checkpointARef && t.checkpointALabel),
      checkpointARef: t.checkpointARef,
      checkpointALabel: t.checkpointALabel,
      hasCheckpointB: isReady && Boolean(t.checkpointBRef && t.checkpointBLabel),
      checkpointBRef: t.checkpointBRef,
      checkpointBLabel: t.checkpointBLabel,
      previewLabel: t.previewing ? 'Live Preview' : 'Preview',
      keepLabel: isExploration ? 'Keep (1× Undo)' : 'Keep',
    };
  });
}

function startCheckpointRoll(
  data: VariationsGalleryFlowData,
  tileId: string,
  which: 'A' | 'B',
): boolean {
  if (!data.canRoll) return false;
  const hit = data.tiles.find((t) => t.id === tileId);
  if (!hit) return false;
  const cpRef = which === 'A' ? hit.checkpointARef : hit.checkpointBRef;
  if (!cpRef) return false;
  data.errorText = '';
  data.statusText = `Exploring ${data.count} directions…`;
  data.emitInstruction = data.instruction.trim();
  data.emitCount = data.count;
  data.emitBaseTileId = hit.id;
  data.emitLockCheckpoint = cpRef;
  return true;
}

function prepareTileRetry(data: VariationsGalleryFlowData, tileId: string): boolean {
  const hit = data.tiles.find((t) => t.id === tileId);
  if (!hit) return false;
  data.errorText = '';
  data.statusText = `Retrying direction ${hit.slot + 1}…`;
  data.emitSlot = hit.slot;
  return true;
}

function applyTilesSync(
  currentState: string,
  ev: { tiles: ReadonlyArray<VgTileInput>; allSettled: boolean; statusText: string },
  next: {
    'open.ready': () => unknown;
    'open.running': () => unknown;
    'open.idle': () => unknown;
    stay: () => unknown;
  },
  data: VariationsGalleryFlowData,
) {
  data.tiles = [...ev.tiles];
  data.statusText = ev.statusText;
  if (ev.tiles.length === 0) {
    return next['open.idle']();
  }
  if (ev.allSettled) {
    return next['open.ready']();
  }
  return currentState === 'open.running' ? next.stay() : next['open.running']();
}

export const variationsGalleryPure = defineVariationsGalleryPure({
  flow: {
    closed: {
      opened(_st, ev, next, data) {
        data.targetBadge = ev.targetBadge || 'Studio';
        data.canRoll = ev.canRoll;
        data.tiles = [...ev.tiles];
        data.errorText = '';
        if (ev.tiles.length > 0) {
          const hasPending = ev.tiles.some(
            (t) => t.status === 'queued' || t.status === 'running',
          );
          const readyCount = ev.tiles.filter((t) => t.status === 'ready').length;
          if (hasPending) {
            data.statusText = `Synthesizing directions (${readyCount}/${ev.tiles.length} ready)…`;
            return next['open.running']();
          }
          data.statusText = `${readyCount} of ${ev.tiles.length} ${ev.tiles.length === 1 ? 'direction' : 'directions'} ready`;
          return next['open.ready']();
        }
        if (ev.autoRoll && ev.canRoll) {
          data.statusText = `Exploring ${data.count} directions…`;
          data.emitInstruction = data.instruction.trim();
          data.emitCount = data.count;
          data.emitBaseTileId = '';
          data.emitLockCheckpoint = '';
          return next['open.starting']();
        }
        data.statusText = ev.canRoll
          ? `Click Roll ${data.count} Directions to compare live options side-by-side.`
          : 'Connect a Studio session or ask AI for variations to compare directions side-by-side.';
        return next['open.idle']();
      },
    },
    open: {
      closed(_st, _ev, next, data) {
        data.errorText = '';
        return next.closed();
      },
      instructionChanged(_st, ev, data) {
        data.instruction = ev.value;
      },
      count2Clicked(_st, _ev, data) {
        data.count = 2;
      },
      count3Clicked(_st, _ev, data) {
        data.count = 3;
      },
      count4Clicked(_st, _ev, data) {
        data.count = 4;
      },
      rollClicked(_st, _ev, next, data) {
        if (!data.canRoll) return next.stay();
        data.errorText = '';
        data.statusText = `Exploring ${data.count} directions…`;
        data.emitInstruction = data.instruction.trim();
        data.emitCount = data.count;
        data.emitBaseTileId = '';
        data.emitLockCheckpoint = '';
        return next['open.starting']();
      },
      dismissAllClicked(_st, _ev, next, data) {
        data.tiles = [];
        data.errorText = '';
        data.statusText = data.canRoll
          ? `Click Roll ${data.count} Directions to explore fresh options.`
          : 'Variations cleared.';
        return next['open.idle']();
      },
    },
    'open.idle': {
      tilesSynced(st, ev, next, data) {
        return applyTilesSync(st.state, ev, next, data) as ReturnType<typeof next.stay>;
      },
    },
    'open.starting': {
      rollStarted(_st, _ev, next) {
        return next['open.running']();
      },
      rollFailed(_st, ev, next, data) {
        data.errorText = ev.error || 'Failed to explore directions.';
        data.statusText = '';
        return next['open.error']();
      },
    },
    'open.running': {
      'after:450ms': (_st, _ev, next) => next['open.running'](),
      tilesSynced(st, ev, next, data) {
        return applyTilesSync(st.state, ev, next, data) as ReturnType<typeof next.stay>;
      },
      rollFailed(_st, ev, next, data) {
        data.errorText = ev.error || 'Failed to explore directions.';
        data.statusText = '';
        return next['open.error']();
      },
      tilePreviewClicked(_st, ev, next, data) {
        data.emitTileId = ev.id;
        return next.stay();
      },
      tileFavoriteClicked(_st, ev, next, data) {
        data.emitTileId = ev.id;
        return next.stay();
      },
      tileKeepClicked(_st, ev, next, data) {
        const hit = data.tiles.find((t) => t.id === ev.id && t.status === 'ready');
        if (!hit) return next.stay();
        data.emitTileId = hit.id;
        data.statusText = `Applying "${hit.label}"…`;
        return next['open.promoting']();
      },
      tileCheckpointAClicked(_st, ev, next, data) {
        return startCheckpointRoll(data, ev.id, 'A') ? next['open.starting']() : next.stay();
      },
      tileCheckpointBClicked(_st, ev, next, data) {
        return startCheckpointRoll(data, ev.id, 'B') ? next['open.starting']() : next.stay();
      },
      tileRetryClicked(_st, ev, next, data) {
        return prepareTileRetry(data, ev.id) ? next['open.starting']() : next.stay();
      },
      tileDismissClicked(_st, ev, next, data) {
        data.emitTileId = ev.id;
        return next.stay();
      },
    },
    'open.ready': {
      tilesSynced(st, ev, next, data) {
        return applyTilesSync(st.state, ev, next, data) as ReturnType<typeof next.stay>;
      },
      tilePreviewClicked(_st, ev, next, data) {
        data.emitTileId = ev.id;
        return next.stay();
      },
      tileFavoriteClicked(_st, ev, next, data) {
        data.emitTileId = ev.id;
        return next.stay();
      },
      tileKeepClicked(_st, ev, next, data) {
        const hit = data.tiles.find((t) => t.id === ev.id && t.status === 'ready');
        if (!hit) return next.stay();
        data.emitTileId = hit.id;
        data.statusText = `Applying "${hit.label}"…`;
        return next['open.promoting']();
      },
      tileCheckpointAClicked(_st, ev, next, data) {
        return startCheckpointRoll(data, ev.id, 'A') ? next['open.starting']() : next.stay();
      },
      tileCheckpointBClicked(_st, ev, next, data) {
        return startCheckpointRoll(data, ev.id, 'B') ? next['open.starting']() : next.stay();
      },
      tileRetryClicked(_st, ev, next, data) {
        return prepareTileRetry(data, ev.id) ? next['open.starting']() : next.stay();
      },
      tileDismissClicked(_st, ev, next, data) {
        data.emitTileId = ev.id;
        return next.stay();
      },
    },
    'open.promoting': {
      promotionSettled(_st, ev, next, data) {
        if (ev.ok) {
          data.errorText = '';
          data.tiles = [];
          return next.closed();
        }
        data.errorText = ev.error || 'Failed to apply selected direction.';
        data.statusText = '';
        return next['open.error']();
      },
    },
    'open.error': {
      tilesSynced(st, ev, next, data) {
        return applyTilesSync(st.state, ev, next, data) as ReturnType<typeof next.stay>;
      },
      tilePreviewClicked(_st, ev, next, data) {
        data.emitTileId = ev.id;
        return next.stay();
      },
      tileFavoriteClicked(_st, ev, next, data) {
        data.emitTileId = ev.id;
        return next.stay();
      },
      tileKeepClicked(_st, ev, next, data) {
        const hit = data.tiles.find((t) => t.id === ev.id && t.status === 'ready');
        if (!hit) return next.stay();
        data.emitTileId = hit.id;
        data.statusText = `Applying "${hit.label}"…`;
        return next['open.promoting']();
      },
      tileRetryClicked(_st, ev, next, data) {
        return prepareTileRetry(data, ev.id) ? next['open.starting']() : next.stay();
      },
      tileDismissClicked(_st, ev, next, data) {
        data.emitTileId = ev.id;
        return next.stay();
      },
    },
    properties: {
      'closed state always clears error text': (_before, after) =>
        after.flow.state !== 'closed' || after.flowData.errorText === '',
      'count is always bounded between 2 and 4': (_before, after) =>
        after.flowData.count >= 2 && after.flowData.count <= 4,
    },
  },
  views: {
    ui(state, d) {
      const open = state.state !== 'closed';
      const running = state.state === 'open.starting' || state.state === 'open.running';
      const promoting = state.state === 'open.promoting';
      const hasError = state.state === 'open.error' && Boolean(d.errorText);
      const count = d.count;
      return {
        open,
        running,
        promoting,
        hasError,
        hasTiles: d.tiles.length > 0,
        canRoll: d.canRoll && !promoting,
        showDismissAll: d.tiles.length > 0 && !promoting,
        count2: count === 2,
        count3: count === 3,
        count4: count === 4,
        title: `Try ${count} Directions`,
        targetBadge: d.targetBadge,
        instruction: d.instruction,
        statusText: d.statusText,
        errorText: d.errorText,
        rollBtnLabel: running
          ? `Rolling ${count}…`
          : d.tiles.length > 0
            ? `Roll ${count} More`
            : `Roll ${count} Directions`,
        tiles: toTileRows(d.tiles),
      };
    },
  },
});

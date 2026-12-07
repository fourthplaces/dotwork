// Board screen containers: a Dotwork board, look or bundle opened from the workspace gallery.
// Stateless: they read the machine and send designer acts; engines do the rest.

import {
  ActivityDrawer,
  BoardChrome,
  BoardDialsPanel,
  BoardGraphView,
  BoardSidebar,
  BoardStageView,
  type BoardCanvasCard,
} from '@dotwork/ui';
import type { InspectorControlValue } from '@dotwork/stage-protocol';
import { useDotwork, useSend } from '../app/hooks.ts';
import {
  activityRows,
  canvasSubtitle,
  dialSections,
  graphModel,
  KIND_LABEL,
  logRows,
  summaryRows,
} from '../domains/board/view.ts';
import { lookKey } from '../domains/board/wire.ts';

type ElementProps = {
  onStageElement: (el: HTMLDivElement | null) => void;
  onArtworkElement: (canvasId: string, el: HTMLCanvasElement | null) => void;
};

function useDialHandlers() {
  const send = useSend();
  return {
    onChange: (targetId: string | null, controlId: string, value: InspectorControlValue) => {
      if (!targetId) return;
      if (value === '__reroll__') {
        send({ type: 'ui/boardDialsRolled', canvasId: targetId, dialIds: [controlId] });
        return;
      }
      if (typeof value === 'number' || typeof value === 'string' || typeof value === 'boolean') {
        send({ type: 'ui/boardDialChanged', canvasId: targetId, dialId: controlId, value });
      }
    },
    onToggleLock: (targetId: string | null, controlId: string, locked: boolean) => {
      if (targetId) send({ type: 'ui/boardDialLockToggled', canvasId: targetId, dialId: controlId, locked });
    },
  };
}

function BoardChromeBar() {
  const send = useSend();
  const view = useDotwork((s) => s.board.view);
  const zoom = useDotwork((s) => s.board.transform.z);
  const drawerOpen = useDotwork((s) => s.board.drawer.open);
  const live = useDotwork((s) => Boolean(s.board.open?.live));
  const dirty = useDotwork((s) => s.board.dirty);
  const saving = useDotwork((s) => s.board.saving);
  const lastExternal = useDotwork((s) => s.board.lastExternal);
  const canGraph = useDotwork((s) => {
    const c = s.board.canvases.find((x) => x.id === s.board.selectedCanvasId);
    return Boolean(c && (c.graph || c.dials.length > 0));
  });
  return (
    <BoardChrome
      view={view}
      zoomPct={zoom * 100}
      drawerOpen={drawerOpen}
      live={live}
      dirty={dirty}
      saving={saving}
      canGraph={canGraph}
      externalNote={lastExternal ? `Updated outside the designer: ${lastExternal}` : null}
      onViewChange={(next) => send({ type: 'ui/boardViewToggled', view: next })}
      onZoomIn={() => send({ type: 'ui/canvasZoomStepped', direction: 'in' })}
      onZoomOut={() => send({ type: 'ui/canvasZoomStepped', direction: 'out' })}
      onFit={() => send({ type: 'ui/boardFitPressed' })}
      onToggleDrawer={() => send({ type: 'ui/boardDrawerToggled' })}
      onSave={() => send({ type: 'ui/boardSavePressed' })}
      onReload={() => send({ type: 'ui/boardReloadPressed' })}
    />
  );
}

function BoardDrawer() {
  const send = useSend();
  const board = useDotwork((s) => s.board);
  const logs = logRows(board);
  return (
    <ActivityDrawer
      open={board.drawer.open}
      tab={board.drawer.tab}
      activity={activityRows(board)}
      logs={logs.rows}
      logScope={logs.scope}
      live={Boolean(board.open?.live)}
      onTab={(tab) => send({ type: 'ui/boardDrawerTabSelected', tab })}
      onClose={() => send({ type: 'ui/boardDrawerToggled' })}
      onRevert={(entryId) => send({ type: 'ui/activityReverted', entryId })}
    />
  );
}

function BoardStageContainer(props: ElementProps) {
  const send = useSend();
  const board = useDotwork((s) => s.board);
  const leftPanelOpen = useDotwork((s) => s.workspace.leftPanelOpen);
  const rightPanelOpen = useDotwork((s) => s.workspace.rightPanelOpen);
  const cards: BoardCanvasCard[] = board.canvases
    .filter((c) => c.page === board.activePageId)
    .map((c) => ({
      id: c.id,
      title: c.title,
      x: c.x,
      y: c.y,
      width: c.width,
      height: c.height,
      selected: c.id === board.selectedCanvasId,
      isNew: c.isNew,
      status: c.status,
      error: c.error,
      live: Boolean(c.moduleId),
      artwork: c.artwork,
      artworkError: c.artworkError,
      lookLabel: lookKey(c.look) ?? c.url,
      thumbnailUrl: board.thumbnails[c.id] ?? null,
    }));
  const doc = board.open;
  const empty =
    doc && (doc.kind === 'dotwork' || doc.kind === 'skin' || doc.kind === 'brushwork')
      ? `${KIND_LABEL[doc.kind]} ${doc.title}: see the panel on the right.`
      : 'No canvases on this page.';
  return (
    <BoardStageView
      transform={board.transform}
      leftPanelOpen={leftPanelOpen}
      rightPanelOpen={rightPanelOpen}
      canvases={cards}
      loading={board.opening ? `Opening ${board.opening.title}…` : null}
      empty={doc ? empty : null}
      chrome={doc ? <BoardChromeBar /> : null}
      drawer={doc ? <BoardDrawer /> : null}
      onStageElement={props.onStageElement}
      onWheel={(payload) => send({ type: 'ui/canvasPanned', ...payload })}
      onPan={(dx, dy) => send({ type: 'ui/boardDragPanned', dx, dy })}
      onSelectCanvas={(canvasId) => send({ type: 'ui/boardCanvasSelected', canvasId })}
      onMoveCanvas={(canvasId, x, y, done) => send({ type: 'ui/boardCanvasDragged', canvasId, x, y, done })}
      onCanvasElement={props.onArtworkElement}
    />
  );
}

function BoardGraphContainer(props: ElementProps) {
  const board = useDotwork((s) => s.board);
  const leftPanelOpen = useDotwork((s) => s.workspace.leftPanelOpen);
  const rightPanelOpen = useDotwork((s) => s.workspace.rightPanelOpen);
  const handlers = useDialHandlers();
  const canvas = board.canvases.find((c) => c.id === board.selectedCanvasId) ?? null;
  const model = graphModel(canvas);
  return (
    <BoardGraphView
      canvasTitle={canvas?.title ?? 'No canvas selected'}
      source={model.source}
      columns={model.columns}
      wires={model.wires}
      leftPanelOpen={leftPanelOpen}
      rightPanelOpen={rightPanelOpen}
      previewCanvasId={canvas?.moduleId ? canvas.id : null}
      previewAspect={canvas ? canvas.width / Math.max(1, canvas.height) : 1}
      empty={canvas ? 'This canvas has no dials.' : 'Select a canvas to see its graph.'}
      chrome={<BoardChromeBar />}
      drawer={<BoardDrawer />}
      onStageElement={props.onStageElement}
      onCanvasElement={props.onArtworkElement}
      onChange={handlers.onChange}
      onToggleLock={handlers.onToggleLock}
    />
  );
}

function BoardLeft() {
  const send = useSend();
  const board = useDotwork((s) => s.board);
  const open = useDotwork((s) => s.workspace.leftPanelOpen);
  const doc = board.open;
  const title = doc?.title ?? board.opening?.title ?? 'Opening…';
  const kind = doc?.kind ?? board.opening?.kind ?? 'board';
  return (
    <BoardSidebar
      open={open}
      title={title}
      kindLabel={KIND_LABEL[kind]}
      loading={Boolean(board.opening)}
      pages={
        board.pages.length > 1 || kind === 'board'
          ? board.pages.map((p) => ({
              id: p.id,
              name: p.name,
              count: board.canvases.filter((c) => c.page === p.id).length,
              active: p.id === board.activePageId,
            }))
          : []
      }
      canvases={board.canvases
        .filter((c) => c.page === board.activePageId)
        .map((c) => ({
          id: c.id,
          title: c.title,
          subtitle: canvasSubtitle(c),
          thumbnailUrl: board.thumbnails[c.id] ?? null,
          status: c.status,
          error: c.error,
          isNew: c.isNew,
          selected: c.id === board.selectedCanvasId,
        }))}
      onSelectPage={(pageId) => send({ type: 'ui/boardPageSelected', pageId })}
      onSelectCanvas={(canvasId) => send({ type: 'ui/boardCanvasSelected', canvasId })}
      onToggleOpen={() => send({ type: 'ui/panelToggled', side: 'left' })}
      onBackHome={() => send({ type: 'ui/homePressed' })}
    />
  );
}

function BoardRight() {
  const send = useSend();
  const board = useDotwork((s) => s.board);
  const open = useDotwork((s) => s.workspace.rightPanelOpen);
  const handlers = useDialHandlers();
  const doc = board.open;
  const canvas = board.canvases.find((c) => c.id === board.selectedCanvasId) ?? null;
  const live = Boolean(doc?.live);
  return (
    <BoardDialsPanel
      open={open}
      title={canvas?.title ?? doc?.title ?? 'Dials'}
      subtitle={canvas ? canvasSubtitle(canvas) : doc && !doc.live ? doc.path : null}
      status={canvas?.status ?? null}
      error={canvas?.error ?? null}
      warnings={canvas?.warnings ?? []}
      problems={doc?.problems ?? []}
      sections={dialSections(canvas)}
      triggers={canvas?.triggers ?? []}
      canRoll={Boolean(canvas && canvas.dials.some((d) => !d.hidden && !canvas.locked.includes(d.id)))}
      live={live}
      summary={summaryRows(doc)}
      emptyText={doc ? (canvas ? 'This canvas has no dials.' : 'Select a canvas to see its dials.') : null}
      onRoll={() => canvas && send({ type: 'ui/boardDialsRolled', canvasId: canvas.id })}
      onReset={() => canvas && send({ type: 'ui/boardDialsReset', canvasId: canvas.id })}
      onReload={canvas && live ? () => send({ type: 'ui/boardCanvasReloaded', canvasId: canvas.id }) : undefined}
      onTrigger={(inputId) => canvas && send({ type: 'ui/boardInputTriggered', canvasId: canvas.id, inputId })}
      onChange={handlers.onChange}
      onToggleLock={handlers.onToggleLock}
      onToggleOpen={() => send({ type: 'ui/panelToggled', side: 'right' })}
    />
  );
}

export function BoardScreen(props: ElementProps) {
  const view = useDotwork((s) => (s.board.open ? s.board.view : 'board'));
  return (
    <>
      {view === 'graph' ? <BoardGraphContainer {...props} /> : <BoardStageContainer {...props} />}
      <BoardLeft />
      <BoardRight />
    </>
  );
}

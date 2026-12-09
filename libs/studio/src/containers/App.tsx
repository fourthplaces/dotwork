import { useState } from 'react';
import {
  HomeLibrary,
  StatusToast,
  StudioWorkspace,
  type LeftEngineOption,
  type LeftPcPageEntry,
  type LeftPcSearchSymbol,
  type SaveColorTokenRequest,
  type SaveColorTokenResult,
} from '@dotwork/ui';
import type {
  ComponentPreviewProvider,
  DropSource,
  DropTarget,
  RenderEngineRegistry,
  StageHost,
} from '@dotwork/stage-protocol';
import type {
  PcMutationOp,
  PcProjectIndex,
  PcRefactorResult,
  StudioRecentEdit,
} from '../session/types.ts';
import { useDotwork, useSend } from '../app/hooks.ts';
import { LeftPanel } from './LeftPanel.tsx';
import { RightPanel } from './RightPanel.tsx';
import { StageTopBar, type SessionOverlayAttentionActions } from './SessionOverlays.tsx';
import { Stage, StageBottomBar } from './Stage.tsx';
import { Modals } from './Modals.tsx';

export function App(props: {
  hideChat?: boolean;
  onCanvasMount: (canvas: HTMLCanvasElement | null) => void;
  onSurfaceMount?: (el: HTMLElement | null) => void;
  onBoardCanvasElement: (canvasId: string, el: HTMLCanvasElement | null) => void;
  onBackHome?: () => void;
  hideHome?: boolean;
  engines?: LeftEngineOption[];
  activeEngineId?: string | null;
  engineRegistry?: RenderEngineRegistry;
  sessionClient?: import('../session/client.ts').DotworkSessionClient | null;
  stageHost?: StageHost | null;
  previewProvider?: ComponentPreviewProvider | null;
  previewRevision?: number;
  activeDragSource?: DropSource | null;
  onComponentDragStart?: (source: DropSource) => void;
  onComponentDragEnd?: () => void;
  onDragActiveChange?: (dragging: boolean) => void;
  onDropTargetCommit?: (target: DropTarget, source: DropSource) => void;
  onSelectEngine?: (engineId: string) => void;
  onControlDragStateChange?: (controlId: string, dragging: boolean) => void;
  onPreviewVariation?: (variationId: string | null) => void;
  onKeepVariation?: (variationId: string, label: string) => void;
  onDismissVariations?: () => void;
  onCaptureFilmstrip?: () => void;
  onScrubFilmstripTime?: (timeSecs: number) => void;
  onPcLayerMutate?: (op: PcMutationOp | PcMutationOp[], label?: string) => void;
  onPcRefactor?: (
    op: Record<string, unknown>,
    options?: { dryRun?: boolean },
  ) => Promise<PcRefactorResult | null>;
  onOverridePcSlot?: (instanceId: string, slotName: string) => void;
  pcPages?: LeftPcPageEntry[];
  activePcPagePath?: string | null;
  pcSearchSymbols?: LeftPcSearchSymbol[];
  pcProjectIndex?: PcProjectIndex | null;
  focusFilesSearchNonce?: number;
  directPromptFocusNonce?: number;
  onSelectPcPage?: (path: string, focusComponent?: string, focusNodeId?: string) => void;
  onCreatePcPage?: (relPath: string) => void;
  onSaveColorToken?: (
    req: SaveColorTokenRequest,
  ) => Promise<SaveColorTokenResult | void> | SaveColorTokenResult | void;
  onSendFeedback?: (
    message: string,
    options?: { category?: string; fileGithubIssue?: boolean; contextText?: string },
  ) => Promise<{ id: string; githubIssueUrl?: string | null } | void> | void;
  resolveBlobUrl?: (sha256: string) => string;
  onRecordRecentEdit?: (entry: Omit<StudioRecentEdit, 'at'>) => void;
  attention?: SessionOverlayAttentionActions | null;
}) {
  const send = useSend();
  const screen = useDotwork((s) => s.workspace.screen);
  const previewMode = useDotwork((s) => s.workspace.previewMode);
  const projects = useDotwork((s) => s.workspace.projects);
  const thumbnails = useDotwork((s) => s.workspace.thumbnails);
  const notice = useDotwork((s) => s.store.notice);
  const [selectedCanvasToolId, setSelectedCanvasToolId] = useState<string>('select');

  return (
    <>
      {screen === 'home' && !props.hideHome ? (
        <HomeLibrary
          projects={projects.map((p) => {
            const thumb = thumbnails[p.id] ?? null;
            const ill = p.pipeline?.illustration ?? null;
            const sketch = p.pipeline?.sketch ?? null;
            const previewUrl = thumb ?? ill ?? sketch;
            const isSketchPreview = !thumb && !ill && Boolean(sketch);
            return {
              id: p.id,
              title: p.title,
              collectionTitle: p.collectionTitle,
              previewUrl,
              isSketchPreview,
              engineBadge: p.engineBadge,
            };
          })}
          workspace={[]}
          workspaceOpening={null}
          onOpenProject={(projectId) => send({ type: 'ui/projectOpened', projectId })}
          onOpenWorkspaceCard={() => {}}
          onNewProject={() => send({ type: 'ui/modalOpened', modal: 'newProject' })}
        />
      ) : (
        <StudioWorkspace
          previewMode={previewMode}
          topBar={
            <StageTopBar
              engineRegistry={props.engineRegistry}
              stageHost={props.stageHost}
              sessionClient={props.sessionClient}
              activePcPagePath={props.activePcPagePath}
              onSelectPcPage={props.onSelectPcPage}
              onRecordRecentEdit={props.onRecordRecentEdit}
              attention={props.attention}
            />
          }
          bottomDock={
            <StageBottomBar
              onCaptureFilmstrip={props.onCaptureFilmstrip}
              onScrubFilmstripTime={props.onScrubFilmstripTime}
              engineRegistry={props.engineRegistry}
              stageHost={props.stageHost}
              sessionClient={props.sessionClient}
              onPcLayerMutate={props.onPcLayerMutate}
              onRecordRecentEdit={props.onRecordRecentEdit}
              directPromptFocusNonce={props.directPromptFocusNonce}
              selectedCanvasToolId={selectedCanvasToolId}
              onSelectCanvasTool={setSelectedCanvasToolId}
              canMutateCanvas={Boolean(props.onPcLayerMutate)}
            />
          }
          stage={
            <Stage
              onCanvasMount={props.onCanvasMount}
              onSurfaceMount={props.onSurfaceMount}
              onBoardCanvasElement={props.onBoardCanvasElement}
              onCaptureFilmstrip={props.onCaptureFilmstrip}
              onScrubFilmstripTime={props.onScrubFilmstripTime}
              onPcLayerMutate={props.onPcLayerMutate}
              onSelectPcPage={props.onSelectPcPage}
              engineRegistry={props.engineRegistry}
              stageHost={props.stageHost}
              activeDragSource={props.activeDragSource}
              onDragActiveChange={props.onDragActiveChange}
              onDropTargetCommit={props.onDropTargetCommit}
              resolveBlobUrl={props.resolveBlobUrl}
              selectedCanvasToolId={selectedCanvasToolId}
              onSelectCanvasTool={setSelectedCanvasToolId}
            />
          }
          leftPanel={
            <LeftPanel
              onBackHome={props.onBackHome}
              hideHome={props.hideHome}
              engines={props.engines}
              activeEngineId={props.activeEngineId}
              engineRegistry={props.engineRegistry}
              previewProvider={props.previewProvider}
              previewRevision={props.previewRevision}
              onComponentDragStart={props.onComponentDragStart}
              onComponentDragEnd={props.onComponentDragEnd}
              onSelectEngine={props.onSelectEngine}
              onPcLayerMutate={props.onPcLayerMutate}
              onPcRefactor={props.onPcRefactor}
              pcPages={props.pcPages}
              activePcPagePath={props.activePcPagePath}
              pcSearchSymbols={props.pcSearchSymbols}
              focusFilesSearchNonce={props.focusFilesSearchNonce}
              onSelectPcPage={props.onSelectPcPage}
              onCreatePcPage={props.onCreatePcPage}
            />
          }
          rightPanel={
            <RightPanel
              hideChat={props.hideChat}
              onControlDragStateChange={props.onControlDragStateChange}
              onPreviewVariation={props.onPreviewVariation}
              onKeepVariation={props.onKeepVariation}
              onDismissVariations={props.onDismissVariations}
              onPcLayerMutate={props.onPcLayerMutate}
              onOverridePcSlot={props.onOverridePcSlot}
              pcProjectIndex={props.pcProjectIndex}
              activePcPagePath={props.activePcPagePath}
              onSelectPcPage={props.onSelectPcPage}
              onSaveColorToken={props.onSaveColorToken}
              onSendFeedback={props.onSendFeedback}
              resolveBlobUrl={props.resolveBlobUrl}
            />
          }
        />
      )}

      <Modals />

      {notice ? (
        <StatusToast
          kind={notice.kind}
          text={notice.text}
          onDismiss={() => send({ type: 'ui/noticeDismissed' })}
        />
      ) : null}
    </>
  );
}

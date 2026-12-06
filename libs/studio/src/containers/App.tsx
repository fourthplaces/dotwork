import {
  HomeLibrary,
  StatusToast,
  type ChatAgentStepItem,
  type LeftEngineOption,
  type LiveChatOptionsProps,
  type StageFilmstripFrame,
} from '@dotwork/ui';
import type { MotionFeelPreset } from '../session/motionChoreography.ts';
import { useDotwork, useSend } from '../app/hooks.ts';
import { workspaceCards } from '../domains/board/view.ts';
import { LeftPanel } from './LeftPanel.tsx';
import { RightPanel } from './RightPanel.tsx';
import { Stage } from './Stage.tsx';
import { Modals } from './Modals.tsx';
import { BoardScreen } from './Board.tsx';

export function App(props: {
  onCanvasMount: (canvas: HTMLCanvasElement | null) => void;
  onSurfaceMount?: (el: HTMLElement | null) => void;
  onBoardCanvasElement: (canvasId: string, el: HTMLCanvasElement | null) => void;
  onBoardStageElement: (el: HTMLDivElement | null) => void;
  onArtworkElement: (canvasId: string, el: HTMLCanvasElement | null) => void;
  onBackHome?: () => void;
  hideHome?: boolean;
  engines?: LeftEngineOption[];
  activeEngineId?: string | null;
  onSelectEngine?: (engineId: string) => void;
  onControlDragStateChange?: (controlId: string, dragging: boolean) => void;
  liveOptions?: LiveChatOptionsProps | null;
  liveAgentSteps?: ChatAgentStepItem[];
  sketchingPath?: boolean;
  gesturePath?: Array<[number, number]>;
  onToggleSketchPath?: () => void;
  onGesturePathChange?: (points: Array<[number, number]>) => void;
  onClearGesturePath?: () => void;
  filmstripFrames?: StageFilmstripFrame[];
  filmstripLoading?: boolean;
  onCaptureFilmstrip?: () => void;
  onScrubFilmstripTime?: (timeSecs: number) => void;
  onClearFilmstrip?: () => void;
  onApplyMotionPreset?: (preset: MotionFeelPreset) => void;
  onSendFeedback?: (
    message: string,
    options?: { category?: string; fileGithubIssue?: boolean; contextText?: string },
  ) => Promise<{ id: string; githubIssueUrl?: string | null } | void> | void;
}) {
  const send = useSend();
  const screen = useDotwork((s) => s.workspace.screen);
  const projects = useDotwork((s) => s.workspace.projects);
  const thumbnails = useDotwork((s) => s.workspace.thumbnails);
  const gallery = useDotwork((s) => s.board.gallery);
  const opening = useDotwork((s) => s.board.opening?.path ?? null);
  const storeNotice = useDotwork((s) => s.store.notice);
  const boardNotice = useDotwork((s) => s.board.notice);
  const notice = boardNotice ?? storeNotice;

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
          workspace={workspaceCards(gallery)}
          workspaceOpening={opening}
          onOpenProject={(projectId) => send({ type: 'ui/projectOpened', projectId })}
          onOpenWorkspaceCard={(card) => send({ type: 'ui/galleryCardOpened', path: card.path, kind: card.kind, title: card.title })}
          onNewProject={() => send({ type: 'ui/modalOpened', modal: 'newProject' })}
        />
      ) : screen === 'board' ? (
        <BoardScreen onStageElement={props.onBoardStageElement} onArtworkElement={props.onArtworkElement} />
      ) : (
        <>
          <Stage
            onCanvasMount={props.onCanvasMount}
            onSurfaceMount={props.onSurfaceMount}
            onBoardCanvasElement={props.onBoardCanvasElement}
            sketchingPath={props.sketchingPath}
            gesturePath={props.gesturePath}
            onToggleSketchPath={props.onToggleSketchPath}
            onGesturePathChange={props.onGesturePathChange}
            filmstripFrames={props.filmstripFrames}
            filmstripLoading={props.filmstripLoading}
            onCaptureFilmstrip={props.onCaptureFilmstrip}
            onScrubFilmstripTime={props.onScrubFilmstripTime}
            onClearFilmstrip={props.onClearFilmstrip}
          />
          <LeftPanel
            onBackHome={props.onBackHome}
            hideHome={props.hideHome}
            engines={props.engines}
            activeEngineId={props.activeEngineId}
            onSelectEngine={props.onSelectEngine}
          />
          <RightPanel
            onControlDragStateChange={props.onControlDragStateChange}
            liveOptions={props.liveOptions}
            liveAgentSteps={props.liveAgentSteps}
            activeGesturePathCount={props.gesturePath?.length ?? 0}
            onClearGesturePath={props.onClearGesturePath}
            onApplyMotionPreset={props.onApplyMotionPreset}
            onSendFeedback={props.onSendFeedback}
          />
        </>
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

import { HomeLibrary, StatusToast } from '@dotwork/ui';
import { useDotwork, useSend } from '../app/hooks.ts';
import { LeftPanel } from './LeftPanel.tsx';
import { RightPanel } from './RightPanel.tsx';
import { Stage } from './Stage.tsx';
import { Modals } from './Modals.tsx';

export function App(props: {
  onCanvasMount: (canvas: HTMLCanvasElement | null) => void;
  onBoardCanvasElement: (canvasId: string, el: HTMLCanvasElement | null) => void;
}) {
  const send = useSend();
  const screen = useDotwork((s) => s.workspace.screen);
  const projects = useDotwork((s) => s.workspace.projects);
  const thumbnails = useDotwork((s) => s.workspace.thumbnails);
  const notice = useDotwork((s) => s.store.notice);

  return (
    <>
      {screen === 'home' ? (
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
          onOpenProject={(projectId) => send({ type: 'ui/projectOpened', projectId })}
          onNewProject={() => send({ type: 'ui/modalOpened', modal: 'newProject' })}
        />
      ) : (
        <>
          <Stage
            onCanvasMount={props.onCanvasMount}
            onBoardCanvasElement={props.onBoardCanvasElement}
          />
          <LeftPanel />
          <RightPanel />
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

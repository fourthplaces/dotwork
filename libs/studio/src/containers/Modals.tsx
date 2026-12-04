import { DoodleOverlay, NewProjectModal } from '@dotwork/ui';
import { useDotwork, useSend } from '../app/hooks.ts';

export function Modals() {
  const send = useSend();
  const modals = useDotwork((s) => s.modals);
  const openProjectId = useDotwork((s) => s.workspace.openProjectId);

  return (
    <>
      {modals.doodle ? (
        <DoodleOverlay
          onSave={(title, dataUrl) =>
            send({ type: 'ui/doodleSaved', projectId: openProjectId, title, dataUrl })
          }
          onClose={() => send({ type: 'ui/modalClosed', modal: 'doodle' })}
        />
      ) : null}

      {modals.newProject ? (
        <NewProjectModal
          onSubmit={(title) => send({ type: 'ui/newProjectSubmitted', title })}
          onClose={() => send({ type: 'ui/modalClosed', modal: 'newProject' })}
        />
      ) : null}
    </>
  );
}

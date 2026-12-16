import { DoodleOverlay, NewProjectModal, ShortcutsModal } from '@dotwork/ui';
import { useDotwork, useSend } from '../app/hooks.ts';
import type { CommandRegistry } from '../commands/registry.ts';

export function Modals(props: {
  commandRegistry?: CommandRegistry;
  isMacPlatform?: boolean;
}) {
  const send = useSend();
  const modals = useDotwork((s) => s.modals);
  const openProjectId = useDotwork((s) => s.workspace.openProjectId);
  const fullState = useDotwork((s) => (s.modals.shortcuts ? s : null));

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

      {props.commandRegistry ? (
        <ShortcutsModal
          open={modals.shortcuts}
          commands={
            modals.shortcuts && fullState
              ? props.commandRegistry.list(fullState, props.isMacPlatform ?? true)
              : []
          }
          onClose={() => send({ type: 'ui/modalClosed', modal: 'shortcuts' })}
        />
      ) : null}
    </>
  );
}

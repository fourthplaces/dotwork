import { DoodleOverlay, NewProjectModal, ShortcutsModal } from '@dotwork/ui';
import { useDotwork, useModalsView, useStudio } from '../app/hooks.ts';
import type { CommandRegistry } from '../commands/registry.ts';

export function Modals(props: {
  commandRegistry?: CommandRegistry;
  isMacPlatform?: boolean;
}) {
  const studio = useStudio();
  const modals = useModalsView();
  const fullState = useDotwork((s) => (s.modals.shortcuts ? s : null));

  return (
    <>
      {modals.doodle ? (
        <DoodleOverlay
          onSave={(title, dataUrl) => studio.actions.saveDoodle({ title, dataUrl })}
          onClose={() => studio.contexts.studioShell.in.modalClosed({ modal: 'doodle' })}
        />
      ) : null}

      {modals.newProject ? (
        <NewProjectModal
          onSubmit={(title) => studio.actions.submitNewProject({ title })}
          onClose={() => studio.contexts.studioShell.in.modalClosed({ modal: 'newProject' })}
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
          onClose={() => studio.contexts.studioShell.in.modalClosed({ modal: 'shortcuts' })}
        />
      ) : null}
    </>
  );
}

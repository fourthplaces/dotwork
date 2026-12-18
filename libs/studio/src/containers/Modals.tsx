import { useCallback, useMemo, useRef } from 'react';
import {
  createDoodleCanvasExtern,
  MetalMount,
  mountStudioModalsView,
  type DoodleCanvasController,
} from '@dotwork/ui';
import { useModalsView, useStudio } from '../app/hooks.ts';
import type { CommandRegistry } from '../commands/registry.ts';
import { createMachineGroup, type MachineGroup } from '../machines/runtime.ts';
import {
  createStudioModalsContext,
  type StudioModalsContextHandle,
} from '../machines/contexts/studioModals.gen.ts';
import { studioModalsPure } from '../machines/contexts/studioModals.pure.ts';

export function Modals(props: {
  commandRegistry?: CommandRegistry;
  isMacPlatform?: boolean;
}) {
  const studio = useStudio();
  const modals = useModalsView();
  const doodleCtrlRef = useRef<DoodleCanvasController | null>(null);
  const groupRef = useRef<MachineGroup | null>(null);

  const anyOpen = modals.doodle || modals.newProject || (modals.shortcuts && Boolean(props.commandRegistry));

  const createRuntime = useCallback(() => {
    const group = createMachineGroup();
    const ctx = createStudioModalsContext({ pure: studioModalsPure, group });
    groupRef.current = group;
    return {
      ctx,
      dispose: () => {
        if (groupRef.current === group) groupRef.current = null;
        group.dispose();
      },
    };
  }, []);

  const mountOpts = useMemo(
    () => ({
      externs: {
        '@dotwork/ui/DoodleCanvas': createDoodleCanvasExtern((ctrl) => {
          doodleCtrlRef.current = ctrl;
        }),
      },
    }),
    [],
  );

  const onSync = useCallback(
    (ctx: StudioModalsContextHandle) => {
      const shortcutsOpen = modals.shortcuts && Boolean(props.commandRegistry);
      const commands = shortcutsOpen && props.commandRegistry
        ? props.commandRegistry.list(studio.getState(), props.isMacPlatform ?? true)
        : [];
      ctx.in.synced({
        doodleOpen: modals.doodle,
        newProjectOpen: modals.newProject,
        shortcutsOpen,
        commands,
      });
    },
    [modals.doodle, modals.newProject, modals.shortcuts, props.commandRegistry, props.isMacPlatform, studio],
  );

  const onConnect = useCallback(() => {
    const group = groupRef.current;
    if (!group) return;
    return group.bus.subscribe((fact, payload) => {
      if (fact === 'studioModals/smModalClosed') {
        const modal = payload.emitModal as 'doodle' | 'newProject' | 'shortcuts';
        studio.contexts.studioShell.in.modalClosed({ modal });
      } else if (fact === 'studioModals/smNewProjectSubmitted') {
        studio.actions.submitNewProject({ title: String(payload.emitTitle ?? '') });
      } else if (fact === 'studioModals/smDoodleSaveRequested') {
        const dataUrl = doodleCtrlRef.current?.toDataUrl() ?? '';
        studio.actions.saveDoodle({ title: String(payload.emitTitle ?? ''), dataUrl });
      }
    });
  }, [studio]);

  if (!anyOpen) return null;

  return (
    <MetalMount
      mount={mountStudioModalsView}
      createRuntime={createRuntime}
      opts={mountOpts}
      onSync={onSync}
      onConnect={onConnect}
    />
  );
}

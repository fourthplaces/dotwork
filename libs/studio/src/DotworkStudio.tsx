// Thin React host bridge for embedded Tauri Desktop (`designers/dotwork-desktop`).
// Delegates 100% of Dotwork Studio rendering, state, and lifecycle to zero-React `mountDotworkStudio`.

import { forwardRef, useEffect, useImperativeHandle, useRef } from 'react';
import {
  createBrushworkProject,
  createHtmlProject,
  createRenderProject,
  createTargetProject,
  type StudioProject,
} from './app/projectFactories.ts';
import { mountDotworkStudio, type MountedDotworkStudio } from './mountStudioApp.ts';
import type {
  DotworkStudioHandle,
  DotworkStudioProps,
  StudioSelectionContext,
} from './studio/studioTypes.ts';

export {
  createBrushworkProject,
  createHtmlProject,
  createRenderProject,
  createTargetProject,
  mountDotworkStudio,
  type DotworkStudioHandle,
  type DotworkStudioProps,
  type MountedDotworkStudio,
  type StudioProject,
  type StudioSelectionContext,
};

export const DotworkStudio = forwardRef<DotworkStudioHandle, DotworkStudioProps>(
  function DotworkStudio(props, ref) {
    const hostRef = useRef<HTMLDivElement | null>(null);
    const mountedRef = useRef<MountedDotworkStudio | null>(null);
    const latestPropsRef = useRef(props);
    latestPropsRef.current = props;

    // Remount only when the underlying project identity / session endpoint changes.
    useEffect(() => {
      const el = hostRef.current;
      if (!el) return;
      const mounted = mountDotworkStudio(el, latestPropsRef.current);
      mountedRef.current = mounted;
      return () => {
        if (mountedRef.current === mounted) mountedRef.current = null;
        mounted.dispose();
      };
    }, [
      props.project.id,
      props.project.renderModuleId,
      props.endpoint,
      props.capabilitiesEndpoint,
      props.bookLoader,
      props.initialSnapshot,
    ]);

    // Forward dynamic prop updates to the live zero-React Studio runtime.
    useEffect(() => {
      mountedRef.current?.update(props);
    }, [props]);

    useImperativeHandle(
      ref,
      () => ({
        capturePreviewPng: () => mountedRef.current?.capturePreviewPng() ?? null,
        capturePreviewPngAsync: async () =>
          (await mountedRef.current?.capturePreviewPngAsync?.()) ?? null,
        exportDotwork: async () => (await mountedRef.current?.exportDotwork()) ?? null,
        executeCommand: (commandId) => mountedRef.current?.executeCommand(commandId) ?? false,
        listCommands: () => mountedRef.current?.listCommands() ?? [],
        followPrincipal: (principalId) => mountedRef.current?.followPrincipal(principalId),
      }),
      [],
    );

    return <div ref={hostRef} style={{ width: '100%', height: '100%', display: 'flex' }} />;
  },
);

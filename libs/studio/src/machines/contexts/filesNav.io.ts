import type { PcRefactorResult } from '@dotwork/stage-protocol';
import type { LeftFileDeletePolicy } from '@dotwork/ui/metal';
import { defineFilesNavIo, type FilesNavPorts } from './filesNav.gen.ts';

export type FilesNavRefactorRequest =
  | { readonly op: 'renameFile'; readonly fromFile: string; readonly toFile: string }
  | { readonly op: 'deleteFile'; readonly file: string; readonly policy: LeftFileDeletePolicy };

export type FilesNavRefactorResult = PcRefactorResult & { readonly rev?: number };

export interface FilesNavRefactorOptions {
  readonly dryRun?: boolean;
  readonly expectedRev?: number;
  readonly policy?: 'rejectOnConflict';
  readonly signal?: AbortSignal;
}

export interface FilesNavRefactorPort {
  readonly refactor?: (
    req: FilesNavRefactorRequest,
    opts?: FilesNavRefactorOptions,
  ) => Promise<FilesNavRefactorResult | null | undefined>;
}

export interface FilesNavIoPorts extends FilesNavPorts {
  readonly refactorPort: FilesNavRefactorPort;
}

function errMsg(err: unknown, fallback: string): string {
  return err instanceof Error ? err.message : fallback;
}

export const filesNavIo = defineFilesNavIo<FilesNavIoPorts>({
  effects: {
    async previewRename(input, { refactorPort, signal, ok, fail }) {
      if (!refactorPort.refactor) {
        return fail('File refactoring is not available in this workspace.');
      }
      try {
        const preview = await refactorPort.refactor(
          { op: 'renameFile', fromFile: input.fromFile, toFile: input.toFile },
          { dryRun: true, signal },
        );
        if (!preview?.ok) {
          return fail(preview?.error?.trim() || 'Rename preview failed; rename aborted.');
        }
        return ok(
          typeof preview.rev === 'number' ? preview.rev : null,
          preview.impact?.sites?.length ?? 0,
          preview.changedFiles?.length ?? 0,
        );
      } catch (err) {
        return fail(errMsg(err, 'Rename preview failed.'));
      }
    },

    async previewDelete(input, { refactorPort, signal, ok, fail }) {
      if (!refactorPort.refactor) {
        return fail('File refactoring is not available in this workspace.');
      }
      try {
        const preview = await refactorPort.refactor(
          { op: 'deleteFile', file: input.fromFile, policy: 'detachAndInline' },
          { dryRun: true, signal },
        );
        if (!preview?.ok) {
          return fail(preview?.error?.trim() || 'Delete preview failed; deletion aborted.');
        }
        const rev = typeof preview.rev === 'number' ? preview.rev : null;
        const impactCount = preview.impact?.sites?.length ?? 0;
        const affectedFiles = preview.changedFiles?.length ?? 0;
        if (impactCount === 0) {
          return ok(rev, 0, 0, false, 0, 0);
        }
        if (signal.aborted) {
          return fail('Delete preview cancelled.');
        }
        // Always preview the cascadeDelete blast radius before allowing confirmRefactorCascade!
        let cascadeReady = false;
        let cascadeImpactCount = 0;
        let cascadeAffectedFiles = 0;
        try {
          const cascade = await refactorPort.refactor(
            { op: 'deleteFile', file: input.fromFile, policy: 'cascadeDelete' },
            { dryRun: true, signal },
          );
          if (cascade?.ok) {
            cascadeReady = true;
            cascadeImpactCount = cascade.impact?.sites?.length ?? 0;
            cascadeAffectedFiles = cascade.changedFiles?.length ?? 0;
          }
        } catch {
          cascadeReady = false;
        }
        return ok(rev, impactCount, affectedFiles, cascadeReady, cascadeImpactCount, cascadeAffectedFiles);
      } catch (err) {
        return fail(errMsg(err, 'Delete preview failed.'));
      }
    },

    async commitRefactor(input, { refactorPort, signal, data, ok, fail }) {
      if (!refactorPort.refactor) {
        return fail('File refactoring is not available in this workspace.');
      }
      const commitOpts: FilesNavRefactorOptions =
        data.refactorExpectedRev !== null
          ? { expectedRev: data.refactorExpectedRev, policy: 'rejectOnConflict', signal }
          : { signal };
      try {
        const res =
          input.kind === 'rename'
            ? await refactorPort.refactor(
                { op: 'renameFile', fromFile: input.fromFile, toFile: input.toFile },
                commitOpts,
              )
            : await refactorPort.refactor(
                {
                  op: 'deleteFile',
                  file: input.fromFile,
                  policy: (data.refactorDeletePolicy as LeftFileDeletePolicy) ?? 'detachAndInline',
                },
                commitOpts,
              );
        if (!res?.ok) {
          return fail(res?.error?.trim() || 'Refactor failed.');
        }
        return ok();
      } catch (err) {
        return fail(errMsg(err, 'Refactor failed.'));
      }
    },
  },
});

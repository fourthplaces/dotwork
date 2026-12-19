import {
  defineStudioModalsPure,
  type SmShortcutGroupView,
  type StudioModalsFlowData,
} from './studioModals.gen.ts';

function routeSynced<TClosed, TNew, TShort, TDoodle>(
  curState: string,
  ev: {
    readonly doodleOpen: boolean;
    readonly newProjectOpen: boolean;
    readonly shortcutsOpen: boolean;
    readonly commands: ReadonlyArray<{
      readonly id: string;
      readonly label: string;
      readonly category: string;
      readonly displayShortcut: string;
      readonly whenLabel?: string;
      readonly activeInContext?: boolean;
    }>;
  },
  data: StudioModalsFlowData,
  next: {
    readonly closed: () => TClosed;
    readonly newProject: () => TNew;
    readonly shortcuts: () => TShort;
    readonly doodle: () => TDoodle;
  },
): TClosed | TNew | TShort | TDoodle {
  data.commands = ev.commands;
  if (ev.doodleOpen) {
    if (curState !== 'doodle') {
      data.doodleTitle = 'Quick Sketch';
      data.doodleClearSeq += 1;
    }
    return next.doodle();
  }
  if (ev.newProjectOpen) {
    if (curState !== 'newProject') {
      data.newProjectDraft = '';
    }
    return next.newProject();
  }
  if (ev.shortcutsOpen) {
    return next.shortcuts();
  }
  return next.closed();
}

export const studioModalsPure = defineStudioModalsPure({
  flow: {
    closed: {
      synced(_st, ev, next, data) {
        return routeSynced('closed', ev, data, next);
      },
    },
    newProject: {
      synced(_st, ev, next, data) {
        return routeSynced('newProject', ev, data, next);
      },
      newProjectDraftChanged(_st, ev, data) {
        data.newProjectDraft = ev.value;
      },
      newProjectSubmitted(_st, ev, next, data) {
        const trimmed = (ev.value || data.newProjectDraft).trim();
        if (!trimmed) return next.stay();
        data.emitTitle = trimmed;
        data.newProjectDraft = '';
        return next.closed();
      },
      newProjectCreateClicked(_st, _ev, next, data) {
        const trimmed = data.newProjectDraft.trim();
        if (!trimmed) return next.stay();
        data.emitTitle = trimmed;
        data.newProjectDraft = '';
        return next.closed();
      },
      modalClosed(_st, _ev, next, data) {
        data.emitModal = 'newProject';
        data.newProjectDraft = '';
        return next.closed();
      },
    },
    shortcuts: {
      synced(_st, ev, next, data) {
        return routeSynced('shortcuts', ev, data, next);
      },
      modalClosed(_st, _ev, next, data) {
        data.emitModal = 'shortcuts';
        return next.closed();
      },
    },
    doodle: {
      synced(_st, ev, next, data) {
        return routeSynced('doodle', ev, data, next);
      },
      doodleTitleChanged(_st, ev, data) {
        data.doodleTitle = ev.value;
      },
      doodleClearPressed(_st, _ev, data) {
        data.doodleClearSeq += 1;
      },
      doodleSavePressed(_st, _ev, next, data) {
        data.emitTitle = data.doodleTitle.trim() || 'Doodle';
        return next.closed();
      },
      modalClosed(_st, _ev, next, data) {
        data.emitModal = 'doodle';
        return next.closed();
      },
    },
  },
  views: {
    ui(st, data) {
      const byCategory = new Map<string, SmShortcutGroupView['items'][number][]>();
      if (st.state === 'shortcuts') {
        for (const cmd of data.commands) {
          let list = byCategory.get(cmd.category);
          if (!list) {
            list = [];
            byCategory.set(cmd.category, list);
          }
          list.push({
            id: cmd.id,
            label: cmd.label,
            whenLabel: cmd.whenLabel ?? '',
            shortcut: cmd.displayShortcut,
            contextual: cmd.activeInContext === false,
            hasWhen: Boolean(cmd.whenLabel),
          });
        }
      }
      const shortcutGroups: SmShortcutGroupView[] = Array.from(byCategory.entries()).map(
        ([category, items]) => ({
          id: `cat:${category}`,
          category,
          items,
        }),
      );
      const kind =
        st.state === 'newProject'
          ? 'newProject'
          : st.state === 'shortcuts'
            ? 'shortcuts'
            : st.state === 'doodle'
              ? 'doodle'
              : 'none';
      return {
        activeKind: { kind },
        newProjectDraft: data.newProjectDraft,
        canCreateProject: data.newProjectDraft.trim().length > 0,
        doodleTitle: data.doodleTitle,
        doodleClearSeq: data.doodleClearSeq,
        shortcutGroups,
      };
    },
  },
});

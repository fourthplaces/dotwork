import { defineTransitionSectionPure } from './transitionSection.gen.ts';

export const transitionSectionPure = defineTransitionSectionPure({
  flow: {
    active: {
          synced: (_st, ev, data) => {
            data.title = ev.title || 'Transition';
            data.summary = ev.summary ?? null;
            data.sections = ev.sections;
            if (!data.initialized) {
              data.open = Boolean(ev.defaultOpen);
              data.initialized = true;
            }
          },
          toggleClicked: (_st, _ev, data) => {
            data.open = !data.open;
          },
    },
  },
  views: {
    ui: (_st, d) => {
      const summary = d.summary ?? '';
      return {
        title: d.title || 'Transition',
        summary,
        chevronText: d.open ? '▾' : '▸',
        visible: d.sections.length > 0,
        open: d.open,
        hasSummary: summary.length > 0,
        inherited: summary.startsWith('Inherit'),
        singleSection: d.sections.length === 1,
        sections: d.open ? d.sections : [],
      };
    },
  },
});

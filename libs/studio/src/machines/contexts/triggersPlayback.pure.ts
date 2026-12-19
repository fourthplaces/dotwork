import { defineTriggersPlaybackPure } from './triggersPlayback.gen.ts';

export const triggersPlaybackPure = defineTriggersPlaybackPure({
  flow: {
    active: {
          synced: (_st, ev, data) => {
            data.stateSections = ev.stateSections;
            data.drivers = ev.drivers;
            data.cues = ev.cues;
            data.crossingFlash = ev.crossingFlash;
            data.flashedCueId = ev.flashedCueId ?? null;
            if (!data.initialized) {
              data.open = ev.defaultOpen;
              data.initialized = true;
            }
          },
          toggleClicked: (_st, _ev, data) => {
            data.open = !data.open;
          },
          driverChanged: (_st, ev, next, data) => {
            const parsed = Number.parseFloat(ev.value);
            const clamped = Number.isFinite(parsed) ? Math.max(0, Math.min(1, parsed)) : 0;
            data.emitDriverId = ev.id;
            data.emitDriverValue = clamped;
            return next.stay();
          },
          cueClicked: (_st, ev, next, data) => {
            data.emitCueId = ev.id;
            return next.stay();
          },
    },
  },
  views: {
    ui: (_st, d) => {
      let stateCount = 0;
      for (const s of d.stateSections) stateCount += s.controls.length;
      const total = stateCount + d.drivers.length + d.cues.length;
      return {
        countText: String(total),
        chevronText: d.open ? '▾' : '▸',
        visible: total > 0,
        open: d.open,
        hasStateSections: d.stateSections.length > 0,
        hasDriversOrCues: d.drivers.length > 0 || d.cues.length > 0,
        hasCues: d.cues.length > 0,
        stateSections: d.open ? d.stateSections : [],
        drivers: d.drivers.map((drv) => {
          const clamped = Math.max(0, Math.min(1, drv.value));
          return {
            id: drv.id,
            label: drv.label,
            pctText: `${Math.round(clamped * 100)}%`,
            valueStr: String(clamped),
            testId: `design-driver-${drv.id}`,
            crossingFlash: d.crossingFlash,
          };
        }),
        cues: d.cues.map((cue) => ({
          id: cue.id,
          label: cue.label,
          testId: `design-cue-${cue.id}`,
          flashed: d.flashedCueId === cue.id,
        })),
      };
    },
  },
});

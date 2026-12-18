import { definePipelineUiPure } from './pipelineUi.gen.ts';

const STAGES: ReadonlyArray<{ readonly id: 'doodle' | 'study' | 'layers' | 'canvas'; readonly label: string }> =
  Object.freeze([
    { id: 'doodle', label: 'Doodle' },
    { id: 'study', label: 'Study' },
    { id: 'layers', label: 'Layers' },
    { id: 'canvas', label: 'Canvas' },
  ]);

export const pipelineUiPure = definePipelineUiPure({
  flow: {
    ready: {
      synced(_st, ev, data) {
        data.showStrip = ev.showStrip;
        data.activeStage = ev.activeStage;
        data.hasDoodle = ev.hasDoodle;
        data.providerLabel = ev.providerLabel;
        data.playbookCount = ev.playbookCount;
        data.doodleUrl = ev.doodleUrl;
        data.studies = ev.studies;
        data.layers = ev.layers;
        data.rechoreographing = ev.rechoreographing;
      },
      stageClicked(_st, ev, next, data) {
        const valid =
          (ev.id === 'doodle' || ev.id === 'study' || ev.id === 'layers' || ev.id === 'canvas') &&
          !(ev.id === 'layers' && data.layers.length === 0) &&
          !(ev.id === 'study' && data.studies.length === 0);
        data.emitStage = valid ? ev.id : null;
        return next.stay();
      },
      openDoodleClicked(_st, _ev, next) {
        return next.stay();
      },
      backToCanvasClicked(_st, _ev, next, data) {
        data.emitStage = 'canvas';
        return next.stay();
      },
      studySelected(_st, ev, next, data) {
        data.emitStudy = data.studies.find((s) => s.id === ev.id) ?? null;
        return next.stay();
      },
      layerSavePlaybook(_st, ev, next, data) {
        const layer = data.layers.find((l) => l.id === ev.id);
        data.emitLayerId = layer && !layer.savingToPlaybook ? ev.id : null;
        return next.stay();
      },
      layerModePlane(_st, ev, next, data) {
        data.emitLayerId = ev.id;
        data.emitMode = 'plane';
        return next.stay();
      },
      layerModeParticles(_st, ev, next, data) {
        data.emitLayerId = ev.id;
        data.emitMode = 'particles';
        return next.stay();
      },
      layerDepthChanged(_st, ev, next, data) {
        const parsed = Number(ev.value);
        data.emitLayerId = Number.isFinite(parsed) ? ev.id : null;
        data.emitDepth = Number.isFinite(parsed) ? parsed : 0;
        return next.stay();
      },
      layerFocusToggled(_st, ev, next, data) {
        data.emitLayerId = ev.id;
        return next.stay();
      },
      layerVisibilityToggled(_st, ev, next, data) {
        data.emitLayerId = ev.id;
        return next.stay();
      },
      rechoreographClicked(_st, _ev, next) {
        return next.stay();
      },
      closeLayersClicked(_st, _ev, next, data) {
        data.emitStage = 'canvas';
        return next.stay();
      },
    },
  },
  views: {
    ui(_st, data) {
      const layerCount = data.layers.length;
      const hasStudies = data.studies.length > 0;
      const showLayersDrawer = data.activeStage === 'layers' && layerCount > 0;
      return {
        providerMeta: data.providerLabel
          ? `${data.providerLabel}${data.playbookCount > 0 ? ` · ${data.playbookCount} ★` : ''}`
          : '',
        doodleUrl: data.doodleUrl ?? '',
        layersSubLabel: `${layerCount} layers · ${data.providerLabel}${data.playbookCount > 0 ? ` · ${data.playbookCount} saved in Playbook` : ''}`,
        redirectBtnLabel: data.rechoreographing ? 'Re-directing…' : 'Re-direct with Playbook',
        showStrip: data.showStrip,
        hasProviderMeta: Boolean(data.providerLabel),
        showDoodleCard: data.showStrip && data.activeStage === 'doodle',
        hasDoodleUrl: Boolean(data.doodleUrl),
        showStudyCard: data.showStrip && data.activeStage === 'study' && hasStudies,
        showLayersDrawer,
        rechoreographing: data.rechoreographing,
        stages: data.showStrip
          ? STAGES.map((st, idx) => {
              const disabled =
                (st.id === 'layers' && layerCount === 0) || (st.id === 'study' && !hasStudies);
              const countBadge = st.id === 'layers' && layerCount > 0 ? ` ${layerCount}` : '';
              return {
                id: st.id,
                label: st.label,
                countBadge,
                testId: `pipeline-stage-${st.id}`,
                showSep: idx > 0,
                active: data.activeStage === st.id,
                disabled,
                hasCount: Boolean(countBadge),
              };
            })
          : [],
        studies:
          data.showStrip && data.activeStage === 'study'
            ? data.studies.map((s) => ({
                id: s.id,
                label: s.label,
                imgUrl: s.url,
                active: s.active,
              }))
            : [],
        layers: showLayersDrawer
          ? data.layers.map((l) => ({
              id: l.id,
              label: l.label,
              roleLabel: l.role.replace(/_/g, ' '),
              imgUrl: l.url,
              starGlyph: l.savingToPlaybook ? '…' : l.savedToPlaybook ? '★' : '☆',
              starTitle: l.savedToPlaybook
                ? 'Saved to Studio Playbook (click to update recipe)'
                : 'Save this layer depth & motion recipe to Studio Playbook',
              depthValue: String(l.depth),
              depthReadout: l.depth > 0 ? `+${l.depth.toFixed(2)}` : l.depth.toFixed(2),
              notes: l.notes,
              soloLabel: l.focused ? 'Unsolo' : 'Solo',
              hideLabel: l.hidden ? 'Show' : 'Hide',
              cardTestId: `layer-card-${l.id}`,
              starTestId: `save-playbook-${l.id}`,
              planeTestId: `layer-mode-plane-${l.id}`,
              particlesTestId: `layer-mode-particles-${l.id}`,
              hasImg: Boolean(l.url),
              focused: l.focused,
              hiddenLayer: l.hidden,
              savedToPlaybook: l.savedToPlaybook,
              canSwitchMode: l.renderMode !== 'primitive',
              modePlane: l.renderMode === 'plane',
              modeParticles: l.renderMode === 'particles',
              hasNotes: Boolean(l.notes),
            }))
          : [],
      };
    },
  },
});

import {
  defineImpactGalleryPure,
  type IgAlertView,
  type IgCardView,
  type ImpactGalleryFlowData,
} from './impactGallery.gen.ts';
import type { ImpactGraftStrategy } from '@dotwork/ui/metal';

function strategyKey(s: ImpactGraftStrategy): string {
  if (s.kind === 'detach') return 'detach';
  if (s.kind === 'fork') return 'fork';
  return s.includeSharedTokens ? 'upstream-tokens' : 'upstream';
}

const STRATEGY_OPTIONS: ReadonlyArray<{
  readonly id: string;
  readonly label: string;
  readonly hint: string;
  readonly value: ImpactGraftStrategy;
}> = Object.freeze([
  {
    id: 'detach',
    label: 'Detach',
    hint: 'Isolate changes onto this instance only (zero blast radius)',
    value: { kind: 'detach', preserveHeadProps: true },
  },
  {
    id: 'fork',
    label: 'Fork Component',
    hint: 'Create a sibling variant component and swap only this instance',
    value: { kind: 'fork' },
  },
  {
    id: 'upstream',
    label: 'Upstream',
    hint: 'Update the shared component definition for all callers',
    value: { kind: 'upstream', includeSharedTokens: false },
  },
  {
    id: 'upstream-tokens',
    label: 'Upstream + Tokens',
    hint: 'Update the shared component and its referenced design tokens',
    value: { kind: 'upstream', includeSharedTokens: true },
  },
]);

const COMPAT_LABELS: Readonly<Record<string, string>> = Object.freeze({
  clean: 'Clean',
  needsDependencies: 'Needs Dependencies',
  blockedByLock: 'Blocked by Lock',
  hasConflicts: 'Symbol Conflicts',
  hasDiagnostics: 'Validation Warnings',
});

function applySynced(
  ev: {
    readonly open: boolean;
    readonly beatLabel: string;
    readonly compatibility: 'clean' | 'needsDependencies' | 'blockedByLock' | 'hasConflicts' | 'hasDiagnostics';
    readonly changedPaths: readonly string[];
    readonly affectedComponentCount: number;
    readonly elementScopeLabel: string | null;
    readonly strategy: ImpactGraftStrategy;
    readonly canChangeStrategy: boolean;
    readonly canSelectCard: boolean;
    readonly gateVerdict: ImpactGalleryFlowData['gateVerdict'];
    readonly cards: ImpactGalleryFlowData['cards'];
    readonly lockedConflicts: readonly string[];
    readonly compositionConflicts: ImpactGalleryFlowData['compositionConflicts'];
    readonly missingDependencyPaths: readonly string[];
    readonly diagnostics: ImpactGalleryFlowData['diagnostics'];
    readonly preparing: boolean;
    readonly applying: boolean;
    readonly error: string | null;
  },
  data: ImpactGalleryFlowData,
): boolean {
  data.open = ev.open;
  data.beatLabel = ev.beatLabel;
  data.compatibility = ev.compatibility;
  data.changedPaths = ev.changedPaths;
  data.affectedComponentCount = ev.affectedComponentCount;
  data.elementScopeLabel = ev.elementScopeLabel;
  data.strategy = ev.strategy;
  data.canChangeStrategy = ev.canChangeStrategy;
  data.canSelectCard = ev.canSelectCard;
  data.gateVerdict = ev.gateVerdict;
  data.cards = ev.cards;
  data.lockedConflicts = ev.lockedConflicts;
  data.compositionConflicts = ev.compositionConflicts;
  data.missingDependencyPaths = ev.missingDependencyPaths;
  data.diagnostics = ev.diagnostics;
  data.preparing = ev.preparing;
  data.applying = ev.applying;
  data.error = ev.error;
  const isHardBlocked = ev.compatibility === 'blockedByLock' || ev.compatibility === 'hasConflicts';
  return ev.preparing || ev.applying || isHardBlocked;
}

export const impactGalleryPure = defineImpactGalleryPure({
  flow: {
    ready: {
      synced(_st, ev, next, data) {
        return applySynced(ev, data) ? next.blocked() : next.ready();
      },
      strategySelected(_st, ev, next, data) {
        const opt = STRATEGY_OPTIONS.find((o) => o.id === ev.id);
        data.emitStrategy = data.canChangeStrategy && opt ? opt.value : null;
        return next.stay();
      },
      cardClicked(_st, ev, next, data) {
        data.emitCardId = data.canSelectCard ? ev.id : '';
        return next.stay();
      },
      cancelClicked(_st, _ev, next) {
        return next.stay();
      },
      commitClicked(_st, _ev, next, data) {
        data.emitAllowWarnings =
          data.compatibility === 'needsDependencies' || data.compatibility === 'hasDiagnostics';
        return next.stay();
      },
    },
    blocked: {
      synced(_st, ev, next, data) {
        return applySynced(ev, data) ? next.blocked() : next.ready();
      },
      strategySelected(_st, ev, next, data) {
        const opt = STRATEGY_OPTIONS.find((o) => o.id === ev.id);
        data.emitStrategy = !data.preparing && !data.applying && data.canChangeStrategy && opt ? opt.value : null;
        return next.stay();
      },
      cardClicked(_st, ev, next, data) {
        data.emitCardId = data.canSelectCard ? ev.id : '';
        return next.stay();
      },
      cancelClicked(_st, _ev, next) {
        return next.stay();
      },
    },
  },
  views: {
    ui(_st, data) {
      const isHardBlocked =
        data.compatibility === 'blockedByLock' || data.compatibility === 'hasConflicts';
      const hasSoftWarnings =
        data.compatibility === 'needsDependencies' || data.compatibility === 'hasDiagnostics';
      const activeStratKey = data.strategy ? strategyKey(data.strategy) : 'upstream';
      const showStrategies = Boolean(data.elementScopeLabel) && data.canChangeStrategy;
      const showGateBanner = data.gateVerdict?.status === 'requireReview';

      const alerts: IgAlertView[] = [];
      if (data.error) {
        alerts.push({ id: 'err', textVal: data.error, isError: true });
      }
      if (data.lockedConflicts.length > 0) {
        alerts.push({
          id: 'locks',
          textVal: `Active FieldLock(s) prevent modifying: ${data.lockedConflicts.join(', ')}`,
          isError: true,
        });
      }
      data.compositionConflicts.forEach((c, idx) => {
        alerts.push({
          id: `comp-${idx}`,
          textVal: `${c.path}: ${c.reason}`,
          isError: true,
        });
      });
      if (data.missingDependencyPaths.length > 0) {
        alerts.push({
          id: 'deps',
          textVal: `Missing dependencies: ${data.missingDependencyPaths.join(', ')}`,
          isError: false,
        });
      }
      data.diagnostics.slice(0, 4).forEach((d, idx) => {
        alerts.push({
          id: `diag-${idx}`,
          textVal: d.file ? `${d.file}: ${d.message}` : d.message,
          isError: false,
        });
      });

      const cards: IgCardView[] = data.preparing
        ? []
        : data.cards.map((card) => {
            const hasVisualPair = Boolean(card.beforeImageUrl || card.afterImageUrl);
            const changeBadge =
              card.changeKind === 'added'
                ? 'New'
                : card.changeKind === 'removed'
                  ? 'Removed'
                  : '';
            return {
              id: `${card.targetId ?? 'default'}::${card.file}::${card.componentName}`,
              componentName: card.componentName,
              filePath: card.file,
              changeBadge,
              targetId: card.targetId ?? '',
              hopLabel: card.hopDepth === 0 ? 'Direct' : `Hop ${card.hopDepth}`,
              beforeUrl: card.beforeImageUrl ?? '',
              afterUrl: card.afterImageUrl ?? '',
              beforePlaceholder: card.changeKind === 'added' ? 'Not in Live' : 'No preview',
              afterPlaceholder: card.changeKind === 'removed' ? 'Removed in Draft' : 'No preview',
              diffSummary: card.diffSummary ?? '',
              visuallyChanged: card.visuallyChanged,
              selectable: data.canSelectCard,
              hasChangeBadge: Boolean(changeBadge),
              isAdded: card.changeKind === 'added',
              isRemoved: card.changeKind === 'removed',
              hasTargetId: Boolean(card.targetId),
              hasVisualPair,
              hasBeforeImg: Boolean(card.beforeImageUrl),
              hasAfterImg: Boolean(card.afterImageUrl),
              hasDiffSummary: !hasVisualPair && Boolean(card.diffSummary),
              hasReasons: card.reasons.length > 0,
              reasons: card.reasons.slice(0, 3).map((r, i) => ({
                id: `${card.componentName}-r-${i}`,
                reasonText: r,
              })),
            };
          });

      const showChangedPaths = !data.preparing && cards.length === 0 && data.changedPaths.length > 0;
      const gateTokens =
        data.gateVerdict?.touchedSharedTokens && data.gateVerdict.touchedSharedTokens.length > 0
          ? ` Shared tokens: ${data.gateVerdict.touchedSharedTokens.join(', ')}`
          : '';

      return {
        titleText: data.elementScopeLabel
          ? `Prepare Commit · ${data.elementScopeLabel}`
          : `Prepare Commit · ${data.beatLabel}`,
        subtitleText: `${data.changedPaths.length} ${data.changedPaths.length === 1 ? 'file' : 'files'} · ${data.affectedComponentCount} ${data.affectedComponentCount === 1 ? 'component' : 'components'} in blast radius`,
        compatLabel: COMPAT_LABELS[data.compatibility] ?? data.compatibility,
        gateSummaryText: showGateBanner
          ? `Refactor Radar: ${data.gateVerdict?.surpriseReason || 'This edit reaches beyond the local scope.'}${gateTokens}`
          : '',
        commitBtnLabel: data.applying
          ? 'Committing…'
          : hasSoftWarnings
            ? 'Commit with Warnings'
            : 'Commit to Live',
        open: data.open,
        compatClean: data.compatibility === 'clean',
        compatWarn: hasSoftWarnings,
        compatBlocked: isHardBlocked,
        showStrategies,
        showGateBanner,
        hasAlerts: alerts.length > 0,
        preparing: data.preparing,
        hasCards: !data.preparing && cards.length > 0,
        hasChangedPaths: showChangedPaths,
        isEmpty: !data.preparing && cards.length === 0 && !showChangedPaths,
        disableCancel: data.applying,
        disableCommit: data.preparing || data.applying || isHardBlocked,
        strategies: showStrategies
          ? STRATEGY_OPTIONS.map((opt) => ({
              id: opt.id,
              label: opt.label,
              hint: opt.hint,
              testId: `impact-strategy-${opt.id}`,
              active: activeStratKey === opt.id,
              disabled: data.preparing || data.applying,
            }))
          : [],
        alerts,
        cards,
        files: showChangedPaths
          ? data.changedPaths.map((p) => ({ id: p, pathLabel: p }))
          : [],
      };
    },
  },
});

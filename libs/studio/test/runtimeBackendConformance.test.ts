import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { createMachineGroup } from '../src/machines/runtime.ts';
import { createHistoryTopBannerContext } from '../src/machines/contexts/historyTopBanner.gen.ts';
import { historyTopBannerPure } from '../src/machines/contexts/historyTopBanner.pure.ts';
import { createFilesNavContext } from '../src/machines/contexts/filesNav.gen.ts';
import { filesNavIo } from '../src/machines/contexts/filesNav.io.ts';
import { createFilesNavPure, filesNavPure } from '../src/machines/contexts/filesNav.pure.ts';

interface ObservableStep {
  readonly rev: number;
  readonly pubs: readonly string[];
  readonly activeRef: string;
  readonly hasMultipleRefs: boolean;
  readonly scopeChipText: string;
  readonly liveBehindText: string;
  readonly refsCount: number;
  readonly canAcceptRef: boolean;
}

describe('Phase 1A Behavioral Conformance: TS ≡ Rust parity & multi-instance identity', () => {
  it('matches real Dotwork historyTopBanner.machine step-for-step between TS and compiled Rust', () => {
    const repoRoot = resolve(import.meta.dirname, '../../..');
    const machineBin = resolve(repoRoot, '../tinkertank/target/release/machine');
    const machineFile = resolve(repoRoot, 'libs/studio/machines/historyTopBanner.machine');

    // 1. Run trace through real TS runtime
    const group = createMachineGroup({ maxTraceEvents: 64 });
    let stepPubs: string[] = [];
    const unsub = group.bus.subscribe((fact, payload) => {
      const refVal = typeof payload.emitRef === 'string' ? `:${payload.emitRef}` : '';
      stepPubs.push(`${fact}${refVal}`);
    });
    const ctx = createHistoryTopBannerContext({ pure: historyTopBannerPure, group });

    const captureTs = (): ObservableStep => {
      const ui = ctx.views.ui();
      const snap: ObservableStep = {
        rev: ctx.getCommitRevision(),
        pubs: stepPubs.slice(),
        activeRef: ui.activeRef,
        hasMultipleRefs: ui.hasMultipleRefs,
        scopeChipText: ui.scopeChipText,
        liveBehindText: ui.liveBehindText,
        refsCount: ui.refs.length,
        canAcceptRef: ctx.canAccept('refSelected'),
      };
      stepPubs = [];
      return snap;
    };

    const tsTrace: ObservableStep[] = [];
    ctx.in.synced({
      activeRef: 'main',
      availableRefs: ['main', 'feat/metal'],
      elementScopeLabel: null,
      canClearElementScope: false,
      selectedTargetLabel: 'Card',
      canStartElementScope: true,
      liveUpdatesBehind: 3,
      placingComment: false,
      canComment: true,
    });
    tsTrace.push(captureTs());

    ctx.in.refSelected({ value: 'feat/metal' });
    tsTrace.push(captureTs());

    ctx.in.refSelected({ value: '' });
    tsTrace.push(captureTs());

    ctx.in.clearScopeClicked();
    tsTrace.push(captureTs());

    ctx.in.startScopeClicked();
    tsTrace.push(captureTs());

    ctx.in.refreshLiveClicked();
    tsTrace.push(captureTs());

    ctx.in.commentClicked();
    tsTrace.push(captureTs());

    ctx.in.exitClicked();
    tsTrace.push(captureTs());

    ctx.dispose();
    ctx.in.refSelected({ value: 'should-be-dropped' });
    tsTrace.push(captureTs());

    unsub();
    group.dispose();

    // Verify TS trace invariants directly
    assert.deepEqual(tsTrace[0].pubs, []);
    assert.deepEqual(tsTrace[1].pubs, ['historyTopBanner/htbRefSelected:feat/metal']);
    assert.deepEqual(tsTrace[2].pubs, ['historyTopBanner/htbRefSelected:main']);
    assert.deepEqual(tsTrace[3].pubs, ['historyTopBanner/htbClearScopeRequested']);
    assert.deepEqual(tsTrace[4].pubs, ['historyTopBanner/htbStartScopeRequested']);
    assert.deepEqual(tsTrace[5].pubs, ['historyTopBanner/htbRefreshLiveRequested']);
    assert.deepEqual(tsTrace[6].pubs, ['historyTopBanner/htbCommentToggled']);
    assert.deepEqual(tsTrace[7].pubs, ['historyTopBanner/htbExitRequested']);
    assert.deepEqual(tsTrace[8].pubs, []);
    assert.equal(tsTrace[8].canAcceptRef, false);
    assert.equal(tsTrace[8].rev, tsTrace[7].rev);

    // 2. If sibling Tinkertank release binary is present, compile and execute Rust generated from the SAME .machine file!
    if (!existsSync(machineBin)) {
      return;
    }

    const tmp = mkdtempSync(join(tmpdir(), 'dw-phase1a-htb-'));
    try {
      execFileSync(machineBin, ['build', '--emit', 'rust', '--out', tmp, machineFile], {
        stdio: 'pipe',
      });
      const driver = `
#![allow(dead_code, unused_imports)]
mod types_gen {}
mod history_top_banner_gen;
use history_top_banner_gen::*;

struct PureImpl;
impl HistoryTopBannerPure for PureImpl {
    fn on_ready_synced(
        &self,
        _st: &mut HistoryTopBannerState,
        data: &mut HistoryTopBannerData,
        active_ref: &str,
        available_refs: &Vec<String>,
        element_scope_label: &Option<String>,
        can_clear_element_scope: bool,
        selected_target_label: &Option<String>,
        can_start_element_scope: bool,
        live_updates_behind: u64,
        placing_comment: bool,
        can_comment: bool,
    ) {
        data.active_ref = active_ref.to_string();
        data.available_refs = available_refs.clone();
        data.element_scope_label = element_scope_label.clone();
        data.can_clear_element_scope = can_clear_element_scope;
        data.selected_target_label = selected_target_label.clone();
        data.can_start_element_scope = can_start_element_scope;
        data.live_updates_behind = live_updates_behind;
        data.placing_comment = placing_comment;
        data.can_comment = can_comment;
    }
    fn on_ready_ref_selected(&self, _st: &mut HistoryTopBannerState, data: &mut HistoryTopBannerData, value: &str) {
        data.emit_ref = if value.is_empty() { data.active_ref.clone() } else { value.to_string() };
    }
    fn view_ui(&self, _st: &HistoryTopBannerState, data: &HistoryTopBannerData) -> HtbUiView {
        let has_multiple_refs = data.available_refs.len() > 1;
        let has_element_scope = data.element_scope_label.as_deref().is_some_and(|s| !s.is_empty());
        let can_isolate = !has_element_scope
            && data.selected_target_label.as_deref().is_some_and(|s| !s.is_empty())
            && data.can_start_element_scope;
        HtbUiView {
            active_ref: data.active_ref.clone(),
            scope_chip_text: match &data.element_scope_label {
                Some(s) if !s.is_empty() => format!("Element: {s}"),
                _ => String::new(),
            },
            isolate_btn_text: match &data.selected_target_label {
                Some(s) if !s.is_empty() => format!("Isolate: {s}"),
                _ => String::new(),
            },
            isolate_title: match &data.selected_target_label {
                Some(s) if !s.is_empty() => format!("Scrub timeline for only \\"{s}\\""),
                _ => String::new(),
            },
            live_behind_text: if data.live_updates_behind > 0 { format!("Live +{}", data.live_updates_behind) } else { String::new() },
            has_multiple_refs,
            has_element_scope,
            can_clear_scope: has_element_scope && data.can_clear_element_scope,
            can_isolate,
            has_live_behind: data.live_updates_behind > 0,
            show_comment: data.can_comment,
            placing_comment: data.placing_comment,
            refs: if has_multiple_refs {
                data.available_refs.iter().map(|r| HtbRefItem { id: r.clone(), label: r.clone(), value: r.clone() }).collect()
            } else {
                Vec::new()
            },
        }
    }
}

fn fmt_cmd(cmd: &HistoryTopBannerEffectCmd) -> String {
    match cmd {
        HistoryTopBannerEffectCmd::PublishHtbRefSelected { emit_ref } => format!("historyTopBanner/htbRefSelected:{emit_ref}"),
        HistoryTopBannerEffectCmd::PublishHtbClearScopeRequested => "historyTopBanner/htbClearScopeRequested".into(),
        HistoryTopBannerEffectCmd::PublishHtbStartScopeRequested => "historyTopBanner/htbStartScopeRequested".into(),
        HistoryTopBannerEffectCmd::PublishHtbRefreshLiveRequested => "historyTopBanner/htbRefreshLiveRequested".into(),
        HistoryTopBannerEffectCmd::PublishHtbCommentToggled => "historyTopBanner/htbCommentToggled".into(),
        HistoryTopBannerEffectCmd::PublishHtbExitRequested => "historyTopBanner/htbExitRequested".into(),
        other => format!("other:{other:?}"),
    }
}

fn push_step(out: &mut Vec<String>, m: &HistoryTopBannerMachine, pure: &PureImpl, cmds: &[HistoryTopBannerEffectCmd]) {
    let ui = m.view_ui(pure);
    let pubs: Vec<String> = cmds.iter().map(|c| format!("{:?}", fmt_cmd(c))).collect();
    out.push(format!(
        "{{\\"rev\\":{},\\"pubs\\":[{}],\\"activeRef\\":{:?},\\"hasMultipleRefs\\":{},\\"scopeChipText\\":{:?},\\"liveBehindText\\":{:?},\\"refsCount\\":{},\\"canAcceptRef\\":{}}}",
        m.commit_revision(),
        pubs.join(","),
        ui.active_ref,
        ui.has_multiple_refs,
        ui.scope_chip_text,
        ui.live_behind_text,
        ui.refs.len(),
        m.can_accept("refSelected"),
    ));
}

fn main() {
    let pure = PureImpl;
    let (mut m, _) = HistoryTopBannerMachine::new_with_pure(&pure);
    let mut rows = Vec::new();
    let r0 = m.step_detailed(HistoryTopBannerEvent::Synced {
        active_ref: "main".into(),
        available_refs: vec!["main".into(), "feat/metal".into()],
        element_scope_label: None,
        can_clear_element_scope: false,
        selected_target_label: Some("Card".into()),
        can_start_element_scope: true,
        live_updates_behind: 3,
        placing_comment: false,
        can_comment: true,
    }, &pure).unwrap();
    push_step(&mut rows, &m, &pure, &r0.cmds);

    let r1 = m.step_detailed(HistoryTopBannerEvent::RefSelected { value: "feat/metal".into() }, &pure).unwrap();
    push_step(&mut rows, &m, &pure, &r1.cmds);

    let r2 = m.step_detailed(HistoryTopBannerEvent::RefSelected { value: "".into() }, &pure).unwrap();
    push_step(&mut rows, &m, &pure, &r2.cmds);

    let r3 = m.step_detailed(HistoryTopBannerEvent::ClearScopeClicked, &pure).unwrap();
    push_step(&mut rows, &m, &pure, &r3.cmds);

    let r4 = m.step_detailed(HistoryTopBannerEvent::StartScopeClicked, &pure).unwrap();
    push_step(&mut rows, &m, &pure, &r4.cmds);

    let r5 = m.step_detailed(HistoryTopBannerEvent::RefreshLiveClicked, &pure).unwrap();
    push_step(&mut rows, &m, &pure, &r5.cmds);

    let r6 = m.step_detailed(HistoryTopBannerEvent::CommentClicked, &pure).unwrap();
    push_step(&mut rows, &m, &pure, &r6.cmds);

    let r7 = m.step_detailed(HistoryTopBannerEvent::ExitClicked, &pure).unwrap();
    push_step(&mut rows, &m, &pure, &r7.cmds);

    let _ = m.dispose();
    let r8 = m.step_detailed(HistoryTopBannerEvent::RefSelected { value: "should-be-dropped".into() }, &pure).unwrap();
    assert_eq!(r8.outcome, HistoryTopBannerStepOutcome::IgnoredStale);
    push_step(&mut rows, &m, &pure, &r8.cmds);

    println!("[{}]", rows.join(","));
}
`;
      writeFileSync(join(tmp, 'main.rs'), driver, 'utf8');
      const binOut = join(tmp, 'htb_runner');
      execFileSync('rustc', ['--edition', '2021', join(tmp, 'main.rs'), '-o', binOut], {
        stdio: 'pipe',
      });
      const stdout = execFileSync(binOut, [], { encoding: 'utf8' });
      const rustTrace = JSON.parse(stdout) as ObservableStep[];

      // Exact observable parity across every single step!
      assert.deepEqual(rustTrace, tsTrace);
    } finally {
      rmSync(tmp, { recursive: true, force: true });
    }
  });

  it('isolates two concurrent real FilesNav contexts in one MachineGroup with distinct instanceKey, mountGeneration, bus meta, and trace replay', () => {
    const group = createMachineGroup({ maxTraceEvents: 64 });
    const busLog: Array<{
      fact: string;
      path: string;
      sourceInstance?: string;
      mountGeneration?: number;
    }> = [];
    const unsub = group.bus.subscribe((fact, payload, meta) => {
      busLog.push({
        fact,
        path: String(payload.emitPath ?? ''),
        sourceInstance: meta?.sourceInstance,
        mountGeneration: meta?.mountGeneration,
      });
    });

    const noopPorts = { refactorPort: {} };
    const left = createFilesNavContext({ pure: filesNavPure, io: filesNavIo, ports: noopPorts, group });
    const right = createFilesNavContext({ pure: filesNavPure, io: filesNavIo, ports: noopPorts, group });

    assert.equal(left.instanceKey, 'filesNav');
    assert.equal(right.instanceKey, 'filesNav#2');
    assert.ok(right.mountGeneration > left.mountGeneration);

    const entries = [
      { id: 'a.pc', label: 'a.pc', path: 'a.pc', target: 'html', active: true },
      { id: 'b.pc', label: 'b.pc', path: 'b.pc', target: 'html', active: false },
    ];
    left.in.synced({
      entries,
      activePath: 'a.pc',
      symbols: [],
      embedded: true,
      canCreate: true,
      canRename: true,
      canDelete: true,
    });
    right.in.synced({
      entries,
      activePath: 'b.pc',
      symbols: [],
      embedded: true,
      canCreate: true,
      canRename: true,
      canDelete: true,
    });

    left.in.selectFile({ id: 'a.pc' });
    right.in.selectFile({ id: 'b.pc' });

    assert.deepEqual(busLog, [
      {
        fact: 'filesNav/fnFileSelected',
        path: 'a.pc',
        sourceInstance: 'filesNav',
        mountGeneration: left.mountGeneration,
      },
      {
        fact: 'filesNav/fnFileSelected',
        path: 'b.pc',
        sourceInstance: 'filesNav#2',
        mountGeneration: right.mountGeneration,
      },
    ]);

    // Replay trace into a fresh group and verify left & right states diverge accurately
    left.in.startRename({ id: 'a.pc' });
    const trace = group.exportTrace();
    const replay = createMachineGroup();
    const rLeft = createFilesNavContext({ pure: filesNavPure, io: filesNavIo, ports: noopPorts, group: replay });
    const rRight = createFilesNavContext({ pure: filesNavPure, io: filesNavIo, ports: noopPorts, group: replay });
    replay.replayTrace(trace);

    assert.equal(rLeft.getSnapshot().flow.state, 'renaming');
    assert.equal(rRight.getSnapshot().flow.state, 'browsing');

    unsub();
    replay.dispose();
    group.dispose();
  });

  it('Phase 1C: FilesNav 10k-file revisioned index projects rename drafts in sub-millisecond time and invalidates edit on remote deletion', () => {
    const group = createMachineGroup();
    const ctx = createFilesNavContext({ pure: createFilesNavPure(), io: filesNavIo, ports: { refactorPort: {} }, group });
    const entries = Array.from({ length: 10_000 }, (_, i) => {
      const path = `f_${String(i).padStart(5, '0')}.pc`;
      return { id: path, label: path, path, target: 'html', active: i === 4200 };
    });
    ctx.in.synced({
      entries,
      activePath: entries[4200].path,
      symbols: [],
      embedded: true,
      canCreate: true,
      canRename: true,
      canDelete: true,
    });
    assert.equal(ctx.views.tree().rows.length, 10_000);

    ctx.in.startRename({ id: entries[4200].path });
    ctx.views.tree();

    const times: number[] = [];
    for (let i = 0; i < 60; i++) {
      ctx.in.renameDraftChanged({ id: entries[4200].path, value: `next_${i}.pc` });
      const t0 = performance.now();
      const t = ctx.views.tree();
      const dt = performance.now() - t0;
      if (i >= 10) times.push(dt);
      assert.equal(t.rows[4200]?.draft, `next_${i}.pc`);
      assert.equal(t.rows[4200]?.kind.kind, 'renaming');
    }
    times.sort((a, b) => a - b);
    const p95 = times[Math.floor(times.length * 0.95)]!;
    assert.ok(p95 < 1.0, `10k-file rename draft tree() p95 must stay < 1.0ms (was 3.09ms), got ${p95.toFixed(3)}ms`);

    // Remote deletion of the file being renamed explicitly transitions to refactorBlocked
    const remaining = entries.filter((e) => e.path !== entries[4200].path);
    ctx.in.synced({
      entries: remaining,
      activePath: remaining[0].path,
      symbols: [],
      embedded: true,
      canCreate: true,
      canRename: true,
      canDelete: true,
    });
    assert.equal(ctx.getSnapshot().flow.state, 'refactorBlocked');
    assert.match(ctx.views.ui().refactorSummary, /removed from the workspace/i);

    // Search hit keys must be stable and rank-independent (no trailing `:idx`!)
    ctx.in.cancelRefactor();
    ctx.in.queryChanged({ value: 'f_0000' });
    const hits = ctx.views.tree().rows;
    assert.ok(hits.length > 0 && hits.length <= 32);
    assert.equal(hits[0].id, 'sym:file:f_00000.pc:f_00000.pc');

    group.dispose();
  });
});

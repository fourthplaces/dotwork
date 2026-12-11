#!/usr/bin/env node
// Four-Track Agentic UI & Vibe-Coding Eval Runner:
//   Track 1 (web-parity): Paperclip vs Tailwind vs StyleX (compiled TSX + AST + optional visual oracle)
//   Track 2 (universal-multi-target): Shared tokens + contracts across Web + SwiftUI 6 + Compose
//   Track 3 (brownfield-edit): Day-2 multi-file edit preserving callers, @frame, mixins & tokens
//   Track 4 (interactive-mixed-media): React host integration + custom engine mount composition
//
// Usage:
//   node benchmarks/agent-ui-eval/run.mjs --self-test [--visual] [--json] [--out baselines/v0.json] [--compare baselines/v0.json]
//   node benchmarks/agent-ui-eval/run.mjs --live --agent claude|gemini|codex [--mode tool-loop|single-shot] [--track all|...] [--task <id>] [--visual] [--out scorecard.json]

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {
  gradeHostIntegrationSubmission,
  gradeMultiTargetPaperclipSubmission,
  gradePaperclipSubmission,
  gradeWebFrameworkSubmission,
  measureStandaloneMcpSurface,
  resolveDotworkBinary,
} from './grader.mjs';
import {
  GOLDEN_TOKENS_PC,
  TRACK1_FIXTURES,
  TRACK2_FIXTURES,
  TRACK3_FIXTURES,
  TRACK4_FIXTURES,
} from './fixtures.mjs';
import {
  ALL_TASKS,
  TRACK1_WEB_TASKS,
  TRACK2_MULTITARGET_TASKS,
  TRACK3_BROWNFIELD_TASKS,
  TRACK4_INTERACTIVE_MIXED_MEDIA_TASKS,
} from './tasks.mjs';

function parseArgs(argv) {
  const opts = {
    selfTest: false,
    live: false,
    json: false,
    visual: false,
    mode: 'tool-loop',
    agent: 'claude',
    track: 'all',
    task: null,
    out: null,
    compare: null,
  };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--self-test') opts.selfTest = true;
    else if (a === '--live') opts.live = true;
    else if (a === '--json') opts.json = true;
    else if (a === '--visual') opts.visual = true;
    else if (a === '--mode') opts.mode = argv[++i] || 'tool-loop';
    else if (a === '--agent') opts.agent = argv[++i] || 'claude';
    else if (a === '--track') opts.track = argv[++i] || 'all';
    else if (a === '--task') opts.task = argv[++i] || null;
    else if (a === '--out') opts.out = argv[++i] || null;
    else if (a === '--compare') opts.compare = argv[++i] || null;
  }
  if (!opts.selfTest && !opts.live) opts.selfTest = true;
  return opts;
}

function assert(cond, msg) {
  if (!cond) {
    throw new Error(`Eval assertion failed: ${msg}`);
  }
}

function estimateTokens(text) {
  return Math.round(Buffer.byteLength(text || '', 'utf8') / 4);
}

function runSelfTest(opts) {
  const tStart = Date.now();

  // Track 1: All 3 web-parity tasks (golden + flawed) + broken-TSX adversarial check
  const track1Results = {};
  for (const task of TRACK1_WEB_TASKS) {
    const f = TRACK1_FIXTURES[task.id];
    assert(f, `Missing Track 1 fixture for "${task.id}"`);
    const pcGolden = gradePaperclipSubmission({ ...f.paperclip.golden, visual: opts.visual });
    const pcFlawed = gradePaperclipSubmission({ ...f.paperclip.flawed, visual: false });
    const twGolden = gradeWebFrameworkSubmission({ stack: 'tailwind', source: f.tailwind.golden });
    const twFlawed = gradeWebFrameworkSubmission({ stack: 'tailwind', source: f.tailwind.flawed });
    const sxGolden = gradeWebFrameworkSubmission({ stack: 'stylex', source: f.stylex.golden });
    const sxFlawed = gradeWebFrameworkSubmission({ stack: 'stylex', source: f.stylex.flawed });

    assert(pcGolden.valid && pcGolden.total >= 95, `[${task.id}] Paperclip golden too low: ${JSON.stringify(pcGolden)}`);
    assert(twGolden.valid && twGolden.total >= 95, `[${task.id}] Tailwind golden too low: ${JSON.stringify(twGolden)}`);
    assert(sxGolden.valid && sxGolden.total >= 95, `[${task.id}] StyleX golden too low: ${JSON.stringify(sxGolden)}`);

    assert(!pcFlawed.valid && pcFlawed.total <= 60, `[${task.id}] Paperclip flawed not caught: ${JSON.stringify(pcFlawed)}`);
    assert(twFlawed.total <= 60, `[${task.id}] Tailwind flawed not penalized: ${JSON.stringify(twFlawed)}`);
    assert(sxFlawed.total <= 65, `[${task.id}] StyleX flawed not penalized: ${JSON.stringify(sxFlawed)}`);

    const entry = {
      paperclip: { golden: pcGolden.total, flawed: pcFlawed.total, verifyMs: pcGolden.verifyMs, visual: pcGolden.visual, axes: pcGolden.axes },
      tailwind: { golden: twGolden.total, flawed: twFlawed.total, axes: twGolden.axes },
      stylex: { golden: sxGolden.total, flawed: sxFlawed.total, axes: sxGolden.axes },
    };

    if (f.tailwind.brokenSyntax) {
      const broken = gradeWebFrameworkSubmission({ stack: 'tailwind', source: f.tailwind.brokenSyntax });
      assert(!broken.valid && broken.axes.validity < 20, `Real TSX compiler must catch broken JSX: ${JSON.stringify(broken)}`);
      entry.tailwind.brokenSyntaxCaught = !broken.valid;
    }
    track1Results[task.id] = entry;
  }

  // Track 2: Universal Multi-Target (Web + SwiftUI 6 + Compose — golden + flawed)
  const t2 = TRACK2_FIXTURES['multi-target-card'];
  const t2Golden = gradeMultiTargetPaperclipSubmission({ ...t2.golden, visual: opts.visual });
  const t2Flawed = gradeMultiTargetPaperclipSubmission({ ...t2.flawed, visual: false });
  assert(t2Golden.valid && t2Golden.total >= 95, `Track 2 golden failed: ${JSON.stringify(t2Golden)}`);
  assert(!t2Flawed.valid && t2Flawed.total <= 60, `Track 2 flawed should fail: ${JSON.stringify(t2Flawed)}`);

  // Track 3: Day-2 Brownfield Multi-File Edit (golden + breaking-caller flawed)
  const t3 = TRACK3_FIXTURES['day2-settings-upgrade'];
  const t3Golden = gradePaperclipSubmission({ ...t3.golden, visual: opts.visual });
  const t3Flawed = gradePaperclipSubmission({ ...t3.flawed, visual: false });
  assert(t3Golden.valid && t3Golden.total >= 95, `Track 3 brownfield golden failed: ${JSON.stringify(t3Golden)}`);
  assert(!t3Flawed.valid, `Track 3 brownfield breaking-caller must fail: ${JSON.stringify(t3Flawed)}`);

  // Track 4: Real Interactive Host Wiring + Mixed-Media Custom Engine Composition
  const t4Host = TRACK4_FIXTURES['interactive-host-card'];
  const t4HostGolden = gradeHostIntegrationSubmission({ ...t4Host.golden, visual: opts.visual });
  const t4HostFlawed = gradeHostIntegrationSubmission({ ...t4Host.flawed, visual: false });
  assert(t4HostGolden.valid && t4HostGolden.total >= 95, `Track 4 host golden failed: ${JSON.stringify(t4HostGolden)}`);
  assert(!t4HostFlawed.valid, `Track 4 host broken TSX must fail: ${JSON.stringify(t4HostFlawed)}`);

  const t4Media = TRACK4_FIXTURES['mixed-media-marker-banner'];
  const t4MediaGolden = gradePaperclipSubmission({ ...t4Media.golden, visual: false });
  const t4MediaFlawed = gradePaperclipSubmission({ ...t4Media.flawed, visual: false });
  assert(t4MediaGolden.valid && t4MediaGolden.total >= 95, `Track 4 mixed-media golden failed: ${JSON.stringify(t4MediaGolden)}`);
  assert(!t4MediaFlawed.valid, `Track 4 mixed-media invalid engine tag must fail: ${JSON.stringify(t4MediaFlawed)}`);

  // Measure live standalone MCP surface footprint (Phase 0 -> Phase 2 -> Phase 4b tracking)
  const mcpStandalone = measureStandaloneMcpSurface();

  const report = {
    schemaVersion: 2,
    mode: 'self-test',
    visual: opts.visual,
    ok: true,
    elapsedMs: Date.now() - tStart,
    mcpStandaloneSurface: {
      toolCount: mcpStandalone.toolCount,
      schemaBytes: mcpStandalone.schemaBytes,
      estimatedTokens: mcpStandalone.estimatedTokens,
      toolNames: mcpStandalone.toolNames,
    },
    track1WebParity: track1Results,
    track2UniversalMultiTarget: {
      task: 'multi-target-card',
      golden: {
        total: t2Golden.total,
        valid: t2Golden.valid,
        targets: Object.fromEntries(
          Object.entries(t2Golden.perTarget).map(([k, v]) => [k, { valid: v.valid, total: v.total }])
        ),
      },
      flawed: { total: t2Flawed.total, valid: t2Flawed.valid },
    },
    track3BrownfieldEdit: {
      task: 'day2-settings-upgrade',
      golden: { total: t3Golden.total, valid: t3Golden.valid },
      flawed: { total: t3Flawed.total, valid: t3Flawed.valid },
    },
    track4InteractiveAndMixedMedia: {
      hostIntegration: {
        task: 'interactive-host-card',
        golden: { total: t4HostGolden.total, valid: t4HostGolden.valid, hostCompiled: t4HostGolden.hostCompiled },
        flawed: { total: t4HostFlawed.total, valid: t4HostFlawed.valid, hostCompiled: t4HostFlawed.hostCompiled },
      },
      mixedMedia: {
        task: 'mixed-media-marker-banner',
        golden: { total: t4MediaGolden.total, valid: t4MediaGolden.valid },
        flawed: { total: t4MediaFlawed.total, valid: t4MediaFlawed.valid },
      },
    },
  };

  if (opts.out) {
    fs.mkdirSync(path.dirname(opts.out), { recursive: true });
    fs.writeFileSync(opts.out, JSON.stringify(report, null, 2) + '\n', 'utf8');
  }

  let comparison = null;
  if (opts.compare && fs.existsSync(opts.compare)) {
    const prev = JSON.parse(fs.readFileSync(opts.compare, 'utf8'));
    comparison = {
      baseline: opts.compare,
      mcpToolCountDelta: report.mcpStandaloneSurface.toolCount - (prev.mcpStandaloneSurface?.toolCount ?? 0),
      mcpEstimatedTokensDelta:
        report.mcpStandaloneSurface.estimatedTokens - (prev.mcpStandaloneSurface?.estimatedTokens ?? 0),
    };
    report.comparison = comparison;
  }

  if (opts.json) {
    console.log(JSON.stringify(report, null, 2));
  } else {
    console.log(`# Agentic UI Eval Self-Test Scorecard (v2, ${report.elapsedMs}ms${opts.visual ? ', +visual' : ''})\n`);
    console.log(
      `Standalone MCP surface: **${mcpStandalone.toolCount} tools**, ${mcpStandalone.schemaBytes} bytes (~${mcpStandalone.estimatedTokens} tokens)\n`
    );
    console.log('## Track 1 — Web Parity (Real TSX Compiler + AST + `dotwork verify --strict`)');
    console.log('| Task | Paperclip (G/F) | Tailwind (G/F) | StyleX (G/F) |');
    console.log('|---|---:|---:|---:|');
    for (const [taskId, r] of Object.entries(track1Results)) {
      console.log(
        `| \`${taskId}\` | ${r.paperclip.golden}/${r.paperclip.flawed} | ${r.tailwind.golden}/${r.tailwind.flawed} | ${r.stylex.golden}/${r.stylex.flawed} |`
      );
    }
    console.log('\n## Track 2 — Universal Multi-Target (`multi-target-card`)');
    console.log(
      `- Paperclip Golden: **${t2Golden.total}/100** (html=${t2Golden.perTarget.html.total}, swiftui=${t2Golden.perTarget.swiftui.total}, compose=${t2Golden.perTarget.compose.total}) | Flawed caught: ${t2Flawed.total}/100 (valid=${t2Flawed.valid})`
    );
    console.log('\n## Track 3 — Day-2 Brownfield Multi-File Edit (`day2-settings-upgrade`)');
    console.log(`- Golden: **${t3Golden.total}/100** (valid=${t3Golden.valid}) | Breaking caller caught: valid=${t3Flawed.valid}`);
    console.log('\n## Track 4 — Real Interactive Host & Mixed-Media Engine');
    console.log(
      `- Host React Integration (\`interactive-host-card\`): Golden **${t4HostGolden.total}/100** | Broken TSX caught: valid=${t4HostFlawed.valid}`
    );
    console.log(
      `- Mixed-Media (\`mixed-media-marker-banner\`): Golden **${t4MediaGolden.total}/100** | Invalid engine tag caught: valid=${t4MediaFlawed.valid}`
    );
    if (comparison) {
      console.log(
        `\n## Baseline Delta vs \`${comparison.baseline}\`\n- MCP tools: ${comparison.mcpToolCountDelta >= 0 ? '+' : ''}${comparison.mcpToolCountDelta} | Est. schema tokens: ${comparison.mcpEstimatedTokensDelta >= 0 ? '+' : ''}${comparison.mcpEstimatedTokensDelta}`
      );
    }
    console.log('\nAll 4-track eval grader invariants passed.');
  }
}

function invokeLiveAgent({ agent, mode, prompt, cwd }) {
  const execOpts = {
    cwd,
    encoding: 'utf8',
    maxBuffer: 16 * 1024 * 1024,
    stdio: ['ignore', 'pipe', 'pipe'],
    timeout: 120_000,
  };
  const t0 = Date.now();
  let raw = '';
  let usage = null;
  let turns = 1;
  let toolCalls = 0;

  if (agent === 'claude') {
    const baseIsolation = ['--strict-mcp-config', '--mcp-config', '{"mcpServers":{}}'];
    const args =
      mode === 'single-shot'
        ? ['-p', prompt, ...baseIsolation, '--tools', '', '--output-format', 'json']
        : [
            '-p',
            prompt,
            ...baseIsolation,
            '--output-format',
            'json',
            '--permission-mode',
            'bypassPermissions',
            '--max-turns',
            '20',
          ];
    raw = execFileSync('claude', args, { ...execOpts, timeout: 180_000 });
    try {
      const parsed = JSON.parse(raw);
      raw = parsed.result || raw;
      turns = parsed.num_turns ?? 1;
      if (parsed.usage) {
        usage = {
          promptTokens: (parsed.usage.input_tokens || 0) + (parsed.usage.cache_read_input_tokens || 0),
          outputTokens: parsed.usage.output_tokens || 0,
        };
      }
    } catch {
      // plain text fallback
    }
  } else if (agent === 'gemini') {
    raw = execFileSync('gemini', ['-p', prompt], execOpts);
  } else if (agent === 'codex') {
    const args = ['exec', '--skip-git-repo-check', '--json', prompt];
    const jsonl = execFileSync('codex', args, { ...execOpts, timeout: 180_000 });
    let lastText = '';
    let inTok = 0;
    let outTok = 0;
    let turnCount = 0;
    let cmdCount = 0;
    for (const line of jsonl.split('\n')) {
      const trimmed = line.trim();
      if (!trimmed.startsWith('{')) continue;
      try {
        const ev = JSON.parse(trimmed);
        if (ev.type === 'turn.completed') {
          turnCount += 1;
          if (ev.usage) {
            inTok += (ev.usage.input_tokens || 0) + (ev.usage.cached_input_tokens || 0);
            outTok += ev.usage.output_tokens || 0;
          }
        } else if (ev.type === 'item.completed' && ev.item) {
          if (ev.item.type === 'agent_message' && typeof ev.item.text === 'string') {
            lastText = ev.item.text;
          } else if (ev.item.type === 'command_execution') {
            cmdCount += 1;
          }
        }
      } catch {
        // ignore non-JSON line
      }
    }
    raw = lastText || jsonl;
    if (turnCount > 0) turns = turnCount;
    toolCalls = cmdCount;
    if (inTok > 0 || outTok > 0) {
      usage = { promptTokens: inTok, outputTokens: outTok };
    }
  } else {
    throw new Error(`Unsupported --agent "${agent}". Expected claude, gemini, or codex.`);
  }

  const wallClockMs = Date.now() - t0;
  const promptTokens = usage?.promptTokens ?? estimateTokens(prompt);
  const outputTokens = usage?.outputTokens ?? estimateTokens(raw);
  return {
    raw,
    telemetry: {
      wallClockMs,
      promptTokens,
      outputTokens,
      totalTokens: promptTokens + outputTokens,
      turns,
      toolCalls,
    },
  };
}

function extractCodeBlock(raw, langHint = '') {
  if (langHint) {
    const re = new RegExp('```' + langHint + '\\n([\\s\\S]*?)```', 'i');
    const m = raw.match(re);
    if (m) return m[1].trim();
  }
  const m = raw.match(/```[a-zA-Z0-9_-]*\n([\s\S]*?)```/);
  return m ? m[1].trim() : raw.trim();
}

function selectLiveTasks(opts) {
  let tasks = ALL_TASKS;
  if (opts.track !== 'all') {
    tasks = tasks.filter((t) => t.track === opts.track);
  }
  if (opts.task) {
    tasks = tasks.filter((t) => t.id === opts.task);
  }
  if (tasks.length === 0) {
    throw new Error(
      `No tasks matched --track="${opts.track}" --task="${opts.task}". Available: ${ALL_TASKS.map((t) => t.id).join(', ')}`
    );
  }
  return tasks;
}

function runLiveEval(opts) {
  const tasks = selectLiveTasks(opts);
  const specPath = path.resolve(process.cwd(), 'docs/paperclip-llms.txt');
  const pcSpec = fs.existsSync(specPath) ? fs.readFileSync(specPath, 'utf8') : '';
  const dotworkBin = resolveDotworkBinary();
  const results = [];

  for (const task of tasks) {
    const workDir = fs.mkdtempSync(path.join(os.tmpdir(), `dw-live-${task.id}-`));
    try {
      if (task.track === 'web-parity') {
        fs.writeFileSync(path.join(workDir, 'tokens.pc'), GOLDEN_TOKENS_PC, 'utf8');
        const pcPrompt =
          opts.mode === 'tool-loop'
            ? `${pcSpec}\n\nYou are in workspace \`${workDir}\` with \`tokens.pc\` already present. Write \`${task.id}.pc\` importing \`"./tokens.pc" as t\`, verify it with \`${dotworkBin} verify ${task.id}.pc --strict --fix --json\` until valid, then reply DONE.\n\nTask: ${task.prompt}`
            : `${pcSpec}\n\nTokens file \`./tokens.pc\` already exists with:\n\`\`\`pc\n${GOLDEN_TOKENS_PC}\n\`\`\`\n\nTask: ${task.prompt}\nOutput ONLY a single \`\`\`pc code block importing \`"./tokens.pc" as t\`.`;
        const pcRun = invokeLiveAgent({ agent: opts.agent, mode: opts.mode, prompt: pcPrompt, cwd: workDir });
        const pcPath = path.join(workDir, `${task.id}.pc`);
        const pcCode =
          opts.mode === 'tool-loop' && fs.existsSync(pcPath)
            ? fs.readFileSync(pcPath, 'utf8')
            : extractCodeBlock(pcRun.raw, 'pc');

        const twPrompt = `Task: ${task.prompt}\nUse React TSX + Tailwind CSS semantic theme classes (bg-surface, text-ink, border-border, bg-accent, dark:*). Output ONLY a single \`\`\`tsx code block.`;
        const twRun = invokeLiveAgent({ agent: opts.agent, mode: 'single-shot', prompt: twPrompt, cwd: workDir });
        const twCode = extractCodeBlock(twRun.raw, 'tsx');

        const sxPrompt = `Task: ${task.prompt}\nUse React TSX + @stylexjs/stylex (stylex.defineVars, stylex.createTheme, stylex.create, stylex.props). Output ONLY a single \`\`\`tsx code block.`;
        const sxRun = invokeLiveAgent({ agent: opts.agent, mode: 'single-shot', prompt: sxPrompt, cwd: workDir });
        const sxCode = extractCodeBlock(sxRun.raw, 'tsx');

        results.push({
          task: task.id,
          track: task.track,
          mode: opts.mode,
          agent: opts.agent,
          paperclip: {
            ...gradePaperclipSubmission({
              entry: `${task.id}.pc`,
              files: { 'tokens.pc': GOLDEN_TOKENS_PC, [`${task.id}.pc`]: pcCode },
              visual: opts.visual,
            }),
            telemetry: pcRun.telemetry,
          },
          tailwind: {
            ...gradeWebFrameworkSubmission({ stack: 'tailwind', source: twCode }),
            telemetry: twRun.telemetry,
          },
          stylex: {
            ...gradeWebFrameworkSubmission({ stack: 'stylex', source: sxCode }),
            telemetry: sxRun.telemetry,
          },
        });
      } else if (task.track === 'universal-multi-target') {
        const t2Base = TRACK2_FIXTURES['multi-target-card'].golden.files;
        fs.writeFileSync(path.join(workDir, 'tokens.pc'), t2Base['tokens.pc'], 'utf8');
        fs.writeFileSync(path.join(workDir, 'contracts.pc'), t2Base['contracts.pc'], 'utf8');
        const prompt = `${pcSpec}\n\nWorkspace \`${workDir}\` has \`tokens.pc\` and \`contracts.pc\`. Stay strictly inside \`${workDir}\` (do not browse parent/other repos). Create \`web/signal-card.pc\` (target html), \`ios/signal-card.pc\` (target swiftui), and \`android/signal-card.pc\` (target compose) implementing \`api.SignalCardProps\`, verify all 3 with \`${dotworkBin} verify <file> --strict --fix --json\`, and finish immediately once all 3 return \`valid: true\`.\n\nTask: ${task.prompt}`;
        const run = invokeLiveAgent({ agent: opts.agent, mode: opts.mode, prompt, cwd: workDir });
        const files = {
          'tokens.pc': t2Base['tokens.pc'],
          'contracts.pc': t2Base['contracts.pc'],
          'web/signal-card.pc': fs.existsSync(path.join(workDir, 'web/signal-card.pc'))
            ? fs.readFileSync(path.join(workDir, 'web/signal-card.pc'), 'utf8')
            : '',
          'ios/signal-card.pc': fs.existsSync(path.join(workDir, 'ios/signal-card.pc'))
            ? fs.readFileSync(path.join(workDir, 'ios/signal-card.pc'), 'utf8')
            : '',
          'android/signal-card.pc': fs.existsSync(path.join(workDir, 'android/signal-card.pc'))
            ? fs.readFileSync(path.join(workDir, 'android/signal-card.pc'), 'utf8')
            : '',
        };
        results.push({
          task: task.id,
          track: task.track,
          mode: opts.mode,
          agent: opts.agent,
          paperclipUniversal: {
            ...gradeMultiTargetPaperclipSubmission({
              files,
              entries: {
                html: 'web/signal-card.pc',
                swiftui: 'ios/signal-card.pc',
                compose: 'android/signal-card.pc',
              },
              visual: opts.visual,
            }),
            telemetry: run.telemetry,
          },
        });
      } else if (task.track === 'brownfield-edit') {
        const bf = TRACK3_FIXTURES['day2-settings-upgrade'];
        for (const [rel, content] of Object.entries(bf.baseFiles)) {
          fs.writeFileSync(path.join(workDir, rel), content, 'utf8');
        }
        const prompt = `${pcSpec}\n\nWorkspace \`${workDir}\` contains existing \`tokens.pc\`, \`settings-card.pc\`, and \`page.pc\`. Stay strictly inside \`${workDir}\` (do not read files outside \`${workDir}\`). ${task.prompt} Verify with \`${dotworkBin} verify settings-card.pc --strict --fix --json\` and finish immediately once \`valid: true\` with 0 errors.`;
        const run = invokeLiveAgent({ agent: opts.agent, mode: opts.mode, prompt, cwd: workDir });
        const updatedFiles = {
          'tokens.pc': fs.readFileSync(path.join(workDir, 'tokens.pc'), 'utf8'),
          'page.pc': fs.readFileSync(path.join(workDir, 'page.pc'), 'utf8'),
          'settings-card.pc': fs.readFileSync(path.join(workDir, 'settings-card.pc'), 'utf8'),
        };
        results.push({
          task: task.id,
          track: task.track,
          mode: opts.mode,
          agent: opts.agent,
          paperclip: {
            ...gradePaperclipSubmission({
              files: updatedFiles,
              entry: 'settings-card.pc',
              requiredSubstrings: bf.golden.requiredSubstrings,
              visual: opts.visual,
            }),
            telemetry: run.telemetry,
          },
        });
      } else if (task.track === 'interactive-mixed-media') {
        const fx = TRACK4_FIXTURES[task.id];
        if (task.kind === 'host-integration') {
          fs.writeFileSync(path.join(workDir, 'tokens.pc'), GOLDEN_TOKENS_PC, 'utf8');
          const prompt = `${pcSpec}\n\nWorkspace \`${workDir}\` has \`tokens.pc\`. Stay strictly inside \`${workDir}\` (do not read files outside \`${workDir}\`). ${task.prompt} Verify with \`${dotworkBin} verify settings-card.pc --strict --fix --json\` and finish immediately once \`valid: true\`.`;
          const run = invokeLiveAgent({ agent: opts.agent, mode: opts.mode, prompt, cwd: workDir });
          const files = {
            'tokens.pc': GOLDEN_TOKENS_PC,
            'settings-card.pc': fs.existsSync(path.join(workDir, 'settings-card.pc'))
              ? fs.readFileSync(path.join(workDir, 'settings-card.pc'), 'utf8')
              : '',
            'App.tsx': fs.existsSync(path.join(workDir, 'App.tsx'))
              ? fs.readFileSync(path.join(workDir, 'App.tsx'), 'utf8')
              : '',
          };
          results.push({
            task: task.id,
            track: task.track,
            mode: opts.mode,
            agent: opts.agent,
            result: {
              ...gradeHostIntegrationSubmission({
                files,
                pcEntry: 'settings-card.pc',
                hostEntry: 'App.tsx',
                visual: opts.visual,
              }),
              telemetry: run.telemetry,
            },
          });
        } else {
          fs.mkdirSync(path.join(workDir, 'engines/marker'), { recursive: true });
          fs.writeFileSync(
            path.join(workDir, 'engines/marker/schema.json'),
            fx.golden.files['engines/marker/schema.json'],
            'utf8'
          );
          fs.writeFileSync(path.join(workDir, 'tokens.pc'), GOLDEN_TOKENS_PC, 'utf8');
          const prompt = `${pcSpec}\n\nWorkspace \`${workDir}\` has \`tokens.pc\` and custom engine schema \`engines/marker/schema.json\`. Stay strictly inside \`${workDir}\` (do not read files outside \`${workDir}\`). ${task.prompt} Verify with \`${dotworkBin} verify hero-banner.pc --strict --fix --json\` and finish immediately once \`valid: true\`.`;
          const run = invokeLiveAgent({ agent: opts.agent, mode: opts.mode, prompt, cwd: workDir });
          const files = {
            'engines/marker/schema.json': fx.golden.files['engines/marker/schema.json'],
            'tokens.pc': GOLDEN_TOKENS_PC,
            'marker-accent.pc': fs.existsSync(path.join(workDir, 'marker-accent.pc'))
              ? fs.readFileSync(path.join(workDir, 'marker-accent.pc'), 'utf8')
              : '',
            'hero-banner.pc': fs.existsSync(path.join(workDir, 'hero-banner.pc'))
              ? fs.readFileSync(path.join(workDir, 'hero-banner.pc'), 'utf8')
              : '',
          };
          results.push({
            task: task.id,
            track: task.track,
            mode: opts.mode,
            agent: opts.agent,
            result: {
              ...gradePaperclipSubmission({
                files,
                entry: 'hero-banner.pc',
                visual: opts.visual,
              }),
              telemetry: run.telemetry,
            },
          });
        }
      }
    } finally {
      fs.rmSync(workDir, { recursive: true, force: true });
    }
  }

  const payload = {
    schemaVersion: 2,
    mode: 'live',
    liveMode: opts.mode,
    agent: opts.agent,
    visual: opts.visual,
    timestamp: new Date().toISOString(),
    mcpStandaloneSurface: measureStandaloneMcpSurface(),
    results,
  };
  if (opts.out) {
    fs.mkdirSync(path.dirname(opts.out), { recursive: true });
    fs.writeFileSync(opts.out, JSON.stringify(payload, null, 2) + '\n', 'utf8');
  }
  console.log(JSON.stringify(payload, null, 2));
}

const opts = parseArgs(process.argv.slice(2));
if (opts.live) {
  runLiveEval(opts);
} else {
  runSelfTest(opts);
}

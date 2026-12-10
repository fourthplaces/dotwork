#!/usr/bin/env node
// Two-track Agentic UI Eval Runner (Paperclip vs. Tailwind vs. StyleX + Universal Multi-Target).
//
// Usage:
//   node benchmarks/agent-ui-eval/run.mjs --self-test [--json]
//   node benchmarks/agent-ui-eval/run.mjs --live --agent claude|gemini|codex [--task settings-card] [--out scorecard.json]

import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import {
  gradeMultiTargetPaperclipSubmission,
  gradePaperclipSubmission,
  gradeWebFrameworkSubmission,
} from './grader.mjs';
import { GOLDEN_TOKENS_PC, TRACK1_FIXTURES, TRACK2_FIXTURES } from './fixtures.mjs';
import { TRACK1_WEB_TASKS, TRACK2_MULTITARGET_TASKS } from './tasks.mjs';

function parseArgs(argv) {
  const opts = { selfTest: false, live: false, json: false, agent: 'claude', task: null, out: null };
  for (let i = 0; i < argv.length; i++) {
    const a = argv[i];
    if (a === '--self-test') opts.selfTest = true;
    else if (a === '--live') opts.live = true;
    else if (a === '--json') opts.json = true;
    else if (a === '--agent') opts.agent = argv[++i] || 'claude';
    else if (a === '--task') opts.task = argv[++i] || null;
    else if (a === '--out') opts.out = argv[++i] || null;
  }
  if (!opts.selfTest && !opts.live) opts.selfTest = true;
  return opts;
}

function assert(cond, msg) {
  if (!cond) {
    throw new Error(`Eval self-test assertion failed: ${msg}`);
  }
}

function runSelfTest(asJson) {
  const f = TRACK1_FIXTURES['settings-card'];

  const pcGolden = gradePaperclipSubmission(f.paperclip.golden);
  const pcFlawed = gradePaperclipSubmission(f.paperclip.flawed);
  const twGolden = gradeWebFrameworkSubmission({ stack: 'tailwind', source: f.tailwind.golden });
  const twFlawed = gradeWebFrameworkSubmission({ stack: 'tailwind', source: f.tailwind.flawed });
  const sxGolden = gradeWebFrameworkSubmission({ stack: 'stylex', source: f.stylex.golden });
  const sxFlawed = gradeWebFrameworkSubmission({ stack: 'stylex', source: f.stylex.flawed });

  const t2Golden = gradeMultiTargetPaperclipSubmission(TRACK2_FIXTURES['multi-target-card'].golden);

  // Grader fairness & discrimination invariants across all three stacks:
  assert(pcGolden.valid && pcGolden.total >= 95, `Paperclip golden score too low: ${JSON.stringify(pcGolden)}`);
  assert(twGolden.valid && twGolden.total >= 95, `Tailwind golden score too low: ${JSON.stringify(twGolden)}`);
  assert(sxGolden.valid && sxGolden.total >= 95, `StyleX golden score too low: ${JSON.stringify(sxGolden)}`);

  assert(!pcFlawed.valid && pcFlawed.total <= 60, `Paperclip flawed should be caught cleanly: ${JSON.stringify(pcFlawed)}`);
  assert(twFlawed.total <= 55, `Tailwind flawed should be penalized: ${JSON.stringify(twFlawed)}`);
  assert(sxFlawed.total <= 65, `StyleX flawed should be penalized: ${JSON.stringify(sxFlawed)}`);

  assert(
    t2Golden.valid && t2Golden.total >= 95,
    `Track 2 universal multi-target (Web + SwiftUI + Compose) failed: ${JSON.stringify(t2Golden)}`
  );

  const report = {
    mode: 'self-test',
    ok: true,
    track1WebParity: {
      task: 'settings-card',
      paperclip: { golden: pcGolden.total, flawed: pcFlawed.total, axes: pcGolden.axes },
      tailwind: { golden: twGolden.total, flawed: twFlawed.total, axes: twGolden.axes },
      stylex: { golden: sxGolden.total, flawed: sxFlawed.total, axes: sxGolden.axes },
    },
    track2UniversalMultiTarget: {
      task: 'multi-target-card',
      paperclip: {
        total: t2Golden.total,
        valid: t2Golden.valid,
        targets: Object.fromEntries(
          Object.entries(t2Golden.perTarget).map(([k, v]) => [k, { valid: v.valid, total: v.total }])
        ),
      },
      tailwind: { total: null, note: 'N/A (Web CSS only — no SwiftUI 6 or Jetpack Compose target)' },
      stylex: { total: null, note: 'N/A (Web CSS only — no SwiftUI 6 or Jetpack Compose target)' },
    },
  };

  if (asJson) {
    console.log(JSON.stringify(report, null, 2));
  } else {
    console.log('# Agentic UI Eval Self-Test Scorecard\n');
    console.log('## Track 1 — Web Parity (`settings-card`)');
    console.log('| Stack | Golden Score | Flawed Score | Validity | Tokens | A11y | Dark/Resp/Motion | Cascade |');
    console.log('|---|---:|---:|---:|---:|---:|---:|---:|');
    for (const [label, g, fl] of [
      ['Paperclip (`.pc`)', pcGolden, pcFlawed],
      ['Tailwind CSS', twGolden, twFlawed],
      ['StyleX', sxGolden, sxFlawed],
    ]) {
      console.log(
        `| ${label} | ${g.total}/100 | ${fl.total}/100 | ${g.axes.validity}/25 | ${g.axes.tokens}/20 | ${g.axes.a11y}/25 | ${g.axes.responsiveDarkMotion}/15 | ${g.axes.cascade}/15 |`
      );
    }
    console.log('\n## Track 2 — Universal Multi-Target (`multi-target-card`: Web + SwiftUI 6 + Compose)');
    console.log('| Stack | Web (`html`) | iOS (`swiftui`) | Android (`compose`) | Overall |');
    console.log('|---|---:|---:|---:|---:|');
    console.log(
      `| Paperclip (\`.pc\`) | ${t2Golden.perTarget.html.total}/100 | ${t2Golden.perTarget.swiftui.total}/100 | ${t2Golden.perTarget.compose.total}/100 | **${t2Golden.total}/100** |`
    );
    console.log('| Tailwind CSS | — | N/A | N/A | N/A |');
    console.log('| StyleX | — | N/A | N/A | N/A |');
    console.log('\nAll eval grader invariants passed.');
  }
}

function invokeLiveAgent(agent, prompt) {
  const execOpts = {
    encoding: 'utf8',
    maxBuffer: 8 * 1024 * 1024,
    stdio: ['ignore', 'pipe', 'pipe'],
    timeout: 90_000,
  };
  if (agent === 'claude') {
    return execFileSync('claude', ['-p', prompt, '--tools', ''], execOpts);
  }
  if (agent === 'gemini') {
    return execFileSync('gemini', ['-p', prompt], execOpts);
  }
  if (agent === 'codex') {
    return execFileSync('codex', ['exec', prompt], execOpts);
  }
  throw new Error(`Unsupported --agent "${agent}". Expected claude, gemini, or codex.`);
}

function extractFirstCodeBlock(raw) {
  const m = raw.match(/```[a-zA-Z0-9_-]*\n([\s\S]*?)```/);
  return m ? m[1].trim() : raw.trim();
}

function runLiveEval(opts) {
  const tasks = opts.task
    ? TRACK1_WEB_TASKS.filter((t) => t.id === opts.task)
    : TRACK1_WEB_TASKS;
  if (tasks.length === 0) {
    throw new Error(`Unknown --task "${opts.task}". Available: ${TRACK1_WEB_TASKS.map((t) => t.id).join(', ')}`);
  }

  const specPath = path.resolve(process.cwd(), 'docs/paperclip-llms.txt');
  const pcSpec = fs.existsSync(specPath) ? fs.readFileSync(specPath, 'utf8') : '';
  const results = [];

  for (const task of tasks) {
    const pcPrompt = `${pcSpec}\n\nTokens file \`./tokens.pc\` already exists with:\n\`\`\`pc\n${GOLDEN_TOKENS_PC}\n\`\`\`\n\nTask: ${task.prompt}\nOutput ONLY a single \`\`\`pc code block importing \`"./tokens.pc" as t\`.`;
    const twPrompt = `Task: ${task.prompt}\nUse React TSX + Tailwind CSS semantic theme classes (bg-surface, text-ink, border-border, bg-accent, dark:*). Output ONLY a single \`\`\`tsx code block.`;
    const sxPrompt = `Task: ${task.prompt}\nUse React TSX + @stylexjs/stylex (stylex.defineVars, stylex.createTheme, stylex.create, stylex.props). Output ONLY a single \`\`\`tsx code block.`;

    const pcCode = extractFirstCodeBlock(invokeLiveAgent(opts.agent, pcPrompt));
    const twCode = extractFirstCodeBlock(invokeLiveAgent(opts.agent, twPrompt));
    const sxCode = extractFirstCodeBlock(invokeLiveAgent(opts.agent, sxPrompt));

    results.push({
      task: task.id,
      agent: opts.agent,
      paperclip: gradePaperclipSubmission({
        entry: `${task.id}.pc`,
        files: { 'tokens.pc': GOLDEN_TOKENS_PC, [`${task.id}.pc`]: pcCode },
      }),
      tailwind: gradeWebFrameworkSubmission({ stack: 'tailwind', source: twCode }),
      stylex: gradeWebFrameworkSubmission({ stack: 'stylex', source: sxCode }),
    });
  }

  const payload = { mode: 'live', agent: opts.agent, timestamp: new Date().toISOString(), results };
  if (opts.out) {
    fs.writeFileSync(opts.out, JSON.stringify(payload, null, 2), 'utf8');
  }
  console.log(JSON.stringify(payload, null, 2));
}

const opts = parseArgs(process.argv.slice(2));
if (opts.live) {
  runLiveEval(opts);
} else {
  runSelfTest(opts.json);
}

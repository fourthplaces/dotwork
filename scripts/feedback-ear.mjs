#!/usr/bin/env node
/**
 * Dotwork Feedback Sidecar ("Ear") — universal bridge between Dotwork Studio's
 * Feedback Flywheel (`~/.dotwork/feedback.jsonl`) and any developer AI agent
 * (Antigravity, Claude Code, Codex, CI bots, or GitHub Issues).
 *
 * Usage:
 *   node scripts/feedback-ear.mjs --once       # Wait for the next new feedback item, print JSON, and exit (ideal for reactive agent wakeup)
 *   node scripts/feedback-ear.mjs --list       # Print all open feedback items
 *   node scripts/feedback-ear.mjs --watch      # Stream every new feedback item as JSON lines
 *   node scripts/feedback-ear.mjs --pull-gh    # List open `dotwork-feedback` GitHub issues via `gh`
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const args = new Set(process.argv.slice(2));
const feedbackFile =
  process.env.DOTWORK_FEEDBACK_FILE || path.join(os.homedir(), '.dotwork', 'feedback.jsonl');

function readItems() {
  if (!fs.existsSync(feedbackFile)) return [];
  const raw = fs.readFileSync(feedbackFile, 'utf8');
  return raw
    .split('\n')
    .map((l) => l.trim())
    .filter(Boolean)
    .flatMap((line) => {
      try {
        return [JSON.parse(line)];
      } catch {
        return [];
      }
    });
}

if (args.has('--pull-gh')) {
  const repo = process.env.DOTWORK_FEEDBACK_GITHUB_REPO || 'fourthplaces/dotwork';
  try {
    const out = execFileSync(
      'gh',
      [
        'issue',
        'list',
        '--repo',
        repo,
        '--label',
        'dotwork-feedback',
        '--state',
        'open',
        '--json',
        'number,title,url,body,createdAt',
      ],
      { encoding: 'utf8' },
    );
    process.stdout.write(out);
  } catch (err) {
    process.stderr.write(`Failed to pull GitHub feedback issues: ${err.message}\n`);
    process.exit(1);
  }
  process.exit(0);
}

if (args.has('--list')) {
  const open = readItems().filter((i) => i.status === 'open' || i.status === 'in_progress');
  process.stdout.write(`${JSON.stringify({ file: feedbackFile, openCount: open.length, items: open }, null, 2)}\n`);
  process.exit(0);
}

const once = args.has('--once') || !args.has('--watch');
const seenIds = new Set(readItems().map((i) => i.id));
fs.mkdirSync(path.dirname(feedbackFile), { recursive: true });

const poll = () => {
  const items = readItems();
  const fresh = items.filter((i) => !seenIds.has(i.id));
  if (fresh.length === 0) return;
  for (const item of fresh) {
    seenIds.add(item.id);
    process.stdout.write(`${JSON.stringify(item, null, 2)}\n`);
  }
  if (once) {
    process.exit(0);
  }
};

const timer = setInterval(poll, 450);
process.on('SIGINT', () => {
  clearInterval(timer);
  process.exit(0);
});

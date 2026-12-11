#!/usr/bin/env node
/**
 * Dotwork Feedback Sidecar ("Ear") — push-driven bridge between Dotwork Studio's
 * Feedback Flywheel (`~/.dotwork/feedback.jsonl` or live `dotwork-serve` SSE stream)
 * and any developer AI agent (Antigravity, Claude Code, Codex, CI bots, or GitHub Issues).
 *
 * Uses OS `fs.watch` (zero 450ms polling!) and optional `--url http://127.0.0.1:8651`
 * live SSE push streaming.
 *
 * Usage:
 *   node scripts/feedback-ear.mjs --once       # Wait for the next new feedback item, print JSON, and exit
 *   node scripts/feedback-ear.mjs --list       # Print all open feedback items
 *   node scripts/feedback-ear.mjs --watch      # Stream every new feedback item as JSON lines (push-driven)
 *   node scripts/feedback-ear.mjs --url http://127.0.0.1:8651 --watch  # Subscribe to live server SSE push
 *   node scripts/feedback-ear.mjs --pull-gh    # List open `dotwork-feedback` GitHub issues via `gh`
 */

import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { execFileSync } from 'node:child_process';

const argv = process.argv.slice(2);
const args = new Set(argv);
const urlFlagIdx = argv.indexOf('--url');
const serverUrl =
  (urlFlagIdx !== -1 ? argv[urlFlagIdx + 1] : null) || process.env.DOTWORK_SERVER_URL || null;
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
const feedbackDir = path.dirname(feedbackFile);
const feedbackBase = path.basename(feedbackFile);
fs.mkdirSync(feedbackDir, { recursive: true });

const emitFresh = (items) => {
  for (const item of items) {
    if (!item || !item.id || seenIds.has(item.id)) continue;
    seenIds.add(item.id);
    process.stdout.write(`${JSON.stringify(item, null, 2)}\n`);
    if (once) {
      cleanup();
      process.exit(0);
    }
  }
};

const flushFile = () => {
  emitFresh(readItems());
};

const abortController = new AbortController();
let watcher = null;
try {
  // Event-driven OS filesystem push (`fs.watch` on parent directory handles atomic renames & appends).
  watcher = fs.watch(feedbackDir, (_eventType, filename) => {
    if (!filename || filename === feedbackBase) {
      flushFile();
    }
  });
} catch {
  // Fallback if OS watcher limit is exhausted
}

async function startSsePush(baseUrl) {
  const endpoint = `${baseUrl.replace(/\/+$/, '')}/mcp`;
  const headers = { Accept: 'text/event-stream' };
  if (process.env.DOTWORK_AUTH_TOKEN) {
    headers.Authorization = `Bearer ${process.env.DOTWORK_AUTH_TOKEN}`;
  }
  let backoffMs = 250;
  while (!abortController.signal.aborted) {
    try {
      const res = await fetch(endpoint, { headers, signal: abortController.signal });
      if (!res.ok || !res.body) {
        if (res.status === 401 || res.status === 403 || res.status === 405) return;
      } else {
        backoffMs = 250;
        const reader = res.body.getReader();
        const decoder = new TextDecoder();
        let buf = '';
        while (!abortController.signal.aborted) {
          const { done, value } = await reader.read();
          if (done) break;
          buf += decoder.decode(value, { stream: true });
          let idx;
          while ((idx = buf.indexOf('\n')) !== -1) {
            const line = buf.slice(0, idx).trim();
            buf = buf.slice(idx + 1);
            if (!line.startsWith('data:')) continue;
            try {
              const notif = JSON.parse(line.slice(5).trim());
              if (notif && notif.method === 'notifications/dotwork/inbox') {
                const ev = notif.params || {};
                emitFresh([
                  {
                    id: `${ev.sessionId || 'session'}:${ev.eventType || 'inbox'}:${ev.rev ?? Date.now()}`,
                    source: 'mcp-sse',
                    ...ev,
                  },
                ]);
              }
            } catch {
              // ignore keepalive / non-JSON frame
            }
          }
        }
      }
    } catch {
      // Server offline or restarting; reconnect with bounded backoff while fs.watch stays live.
    }
    if (abortController.signal.aborted) return;
    await new Promise((r) => setTimeout(r, backoffMs));
    backoffMs = Math.min(backoffMs * 2, 4000);
  }
}

if (serverUrl) {
  void startSsePush(serverUrl);
}

function cleanup() {
  abortController.abort();
  if (watcher) {
    try {
      watcher.close();
    } catch {}
  }
}

process.on('SIGINT', () => {
  cleanup();
  process.exit(0);
});
process.on('SIGTERM', () => {
  cleanup();
  process.exit(0);
});

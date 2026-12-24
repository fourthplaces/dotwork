import type { IncomingMessage, ServerResponse } from 'node:http';
import type { DraftOverlayController, OverlayViewMode } from '@dotwork/bundler-core';
import { renderStageHtml, type DotworkViteStageOptions } from './stage.ts';
import type { DotworkViteOptions, EditorHandoffOption, ViteDevServerLike } from './index.ts';

/**
 * Enforce strict loopback same-origin + CSRF checks before proxying `/__dotwork/mcp` or
 * `/__dotwork/api/*` with the local daemon's owner Bearer token.
 * Rejects cross-origin, cross-port loopback, DNS-rebinding Host headers, and non-JSON mutating POSTs.
 */
export function validateLocalProxyRequest(
  req: IncomingMessage,
): { ok: true } | { ok: false; status: number; error: string } {
  const hostHeader = String(req.headers.host ?? '').trim().toLowerCase();
  const hostWithoutPort = hostHeader.startsWith('[')
    ? hostHeader.slice(0, hostHeader.indexOf(']') + 1)
    : (hostHeader.split(':')[0] ?? '');
  if (
    hostWithoutPort !== 'localhost' &&
    hostWithoutPort !== '127.0.0.1' &&
    hostWithoutPort !== '[::1]'
  ) {
    return { ok: false, status: 403, error: `Refusing non-loopback Host "${hostHeader}".` };
  }

  const originHeader = req.headers.origin ? String(req.headers.origin).trim() : '';
  if (originHeader) {
    let originHost = '';
    try {
      originHost = new URL(originHeader).host.toLowerCase();
    } catch {
      return { ok: false, status: 403, error: 'Malformed Origin header.' };
    }
    if (originHost !== hostHeader) {
      return {
        ok: false,
        status: 403,
        error: `Cross-origin request rejected (Origin "${originHeader}" != Host "${hostHeader}").`,
      };
    }
  }

  const secFetchSite = req.headers['sec-fetch-site']
    ? String(req.headers['sec-fetch-site']).trim().toLowerCase()
    : '';
  if (secFetchSite && secFetchSite !== 'same-origin' && secFetchSite !== 'none') {
    return {
      ok: false,
      status: 403,
      error: `Blocked cross-site/cross-port fetch (Sec-Fetch-Site: "${secFetchSite}").`,
    };
  }

  const method = (req.method ?? 'GET').toUpperCase();
  if (method === 'POST' || method === 'PUT' || method === 'PATCH' || method === 'DELETE') {
    const contentType = String(req.headers['content-type'] ?? '').trim().toLowerCase();
    const contentLength = Number(req.headers['content-length'] ?? '0');
    if (contentLength > 0 && !contentType.startsWith('application/json')) {
      return {
        ok: false,
        status: 415,
        error: 'Mutating proxy requests must use Content-Type: application/json.',
      };
    }
  }

  return { ok: true };
}

export async function readRequestBody(req: IncomingMessage): Promise<Buffer> {
  const chunks: Buffer[] = [];
  for await (const chunk of req) {
    chunks.push(Buffer.isBuffer(chunk) ? chunk : Buffer.from(chunk));
  }
  return Buffer.concat(chunks);
}

export function sendJson(res: ServerResponse, status: number, body: unknown): void {
  const payload = JSON.stringify(body);
  res.statusCode = status;
  res.setHeader('content-type', 'application/json; charset=utf-8');
  res.setHeader('cache-control', 'no-store');
  res.end(payload);
}

async function pipeSseOrBuffer(
  req: IncomingMessage,
  res: ServerResponse,
  upstream: Response,
  ct: string | null,
): Promise<void> {
  if (ct?.includes('text/event-stream') && upstream.body) {
    const reader = upstream.body.getReader();
    req.once('close', () => {
      void reader.cancel().catch(() => {});
    });
    try {
      while (true) {
        const { done, value } = await reader.read();
        if (done) break;
        if (res.writableEnded || res.destroyed) break;
        res.write(Buffer.from(value));
      }
    } catch {
      // Client disconnected or upstream SSE closed cleanly
    } finally {
      if (!res.writableEnded) res.end();
    }
    return;
  }
  const buf = Buffer.from(await upstream.arrayBuffer());
  res.end(buf);
}

/** Mount `/__dotwork/*` local proxy, config, compare, bar, MCP, and isolated stage middlewares. */
export function mountDotworkMiddlewares(params: {
  server: ViteDevServerLike;
  options: DotworkViteOptions;
  hmrProducerEpoch: string;
  ensureOverlay: () => Promise<DraftOverlayController>;
}): void {
  const { server, options, hmrProducerEpoch, ensureOverlay } = params;
  const stageEnabled = options.stage !== false;
  const stageCfg: DotworkViteStageOptions =
    typeof options.stage === 'object' && options.stage !== null ? options.stage : {};
  const stagePath = stageCfg.path?.trim() || '/__dotwork/stage';
  const stageSubpath = stagePath.startsWith('/__dotwork')
    ? stagePath.slice('/__dotwork'.length) || '/stage'
    : null;

  const serveStageHtml = async (_req: IncomingMessage, res: ServerResponse, fullUrl: string) => {
    const rawHtml = renderStageHtml();
    const transformed = server.transformIndexHtml
      ? await server.transformIndexHtml(fullUrl, rawHtml, fullUrl)
      : rawHtml;
    res.statusCode = 200;
    res.setHeader('content-type', 'text/html; charset=utf-8');
    res.setHeader('cache-control', 'no-store');
    res.end(transformed);
  };

  if (stageEnabled && !stageSubpath) {
    server.middlewares.use(stagePath, async (req, res, next) => {
      const method = (req.method ?? 'GET').toUpperCase();
      if (method !== 'GET' && method !== 'HEAD') {
        next();
        return;
      }
      try {
        await serveStageHtml(req, res, `${stagePath}${req.url && req.url !== '/' ? req.url : ''}`);
      } catch (err) {
        sendJson(res, 500, { error: err instanceof Error ? err.message : String(err) });
      }
    });
  }

  server.middlewares.use('/__dotwork', async (req, res, next) => {
    const rawUrl = req.url ?? '/';
    const [pathname = '/', query = ''] = rawUrl.split('?');
    const method = (req.method ?? 'GET').toUpperCase();

    if (stageEnabled && stageSubpath && pathname === stageSubpath && (method === 'GET' || method === 'HEAD')) {
      try {
        await serveStageHtml(req, res, `/__dotwork${rawUrl}`);
      } catch (err) {
        sendJson(res, 500, { error: err instanceof Error ? err.message : String(err) });
      }
      return;
    }

    try {
      const active = await ensureOverlay();

      if (pathname === '/config' && method === 'GET') {
        const guard = validateLocalProxyRequest(req);
        if (!guard.ok) {
          sendJson(res, guard.status, { error: guard.error });
          return;
        }
        const manifest = await active.refreshManifest();
        let editorHandoff: EditorHandoffOption | null = null;
        if (options.editor === false) {
          editorHandoff = null;
        } else if (typeof options.editor === 'string') {
          const trimmed = options.editor.trim();
          if (trimmed) {
            const isWeb = /^https?:\/\//i.test(trimmed);
            editorHandoff = {
              mode: isWeb ? 'tab' : 'deeplink',
              label: 'Studio',
              urlTemplate: trimmed,
            };
          }
        } else if (options.editor && typeof options.editor === 'object') {
          editorHandoff = options.editor;
        } else if (active.daemon.studioUrl) {
          editorHandoff = {
            mode: 'tab',
            label: 'Studio',
            urlTemplate: `${active.daemon.studioUrl}?session={sessionId}&file={file}#node={nodeId}`,
          };
        }
        sendJson(res, 200, {
          sessionId: active.daemon.sessionId,
          refName: active.refName,
          mode: active.getMode(),
          projectRoot: active.daemon.projectRoot,
          mcpEndpoint: '/__dotwork/mcp',
          hmrEpoch: hmrProducerEpoch,
          editorHandoff,
          manifest,
        });
        return;
      }

      if (pathname === '/compare' && method === 'POST') {
        const guard = validateLocalProxyRequest(req);
        if (!guard.ok) {
          sendJson(res, guard.status, { error: guard.error });
          return;
        }
        const raw = await readRequestBody(req);
        let parsed: { mode?: OverlayViewMode } = {};
        if (raw.length > 0) {
          try {
            parsed = JSON.parse(raw.toString('utf8')) as { mode?: OverlayViewMode };
          } catch {
            sendJson(res, 400, { error: 'Invalid JSON body' });
            return;
          }
        }
        const nextMode: OverlayViewMode =
          parsed.mode === 'disk' || parsed.mode === 'draft'
            ? parsed.mode
            : active.getMode() === 'draft'
              ? 'disk'
              : 'draft';
        const ev = await active.setCompareMode(nextMode);
        sendJson(res, 200, { ok: true, mode: nextMode, treeSha256: ev.treeSha256 });
        return;
      }

      if (pathname === '/bar.js' && method === 'GET') {
        const upstream = await fetch(`${active.daemon.endpoint}/api/dotwork/live-bar.js`);
        const text = await upstream.text();
        res.statusCode = upstream.status;
        res.setHeader('content-type', 'application/javascript; charset=utf-8');
        res.setHeader('cache-control', 'no-store');
        res.end(text);
        return;
      }

      if (pathname === '/mcp' || pathname.startsWith('/mcp/')) {
        const guard = validateLocalProxyRequest(req);
        if (!guard.ok) {
          sendJson(res, guard.status, { error: guard.error });
          return;
        }
        const suffix = pathname === '/mcp' ? '' : pathname.slice('/mcp'.length);
        const upstreamUrl = `${active.daemon.endpoint}/mcp${suffix}${query ? `?${query}` : ''}`;
        const headers: Record<string, string> = {};
        for (const key of ['content-type', 'accept', 'mcp-session-id', 'mcp-protocol-version']) {
          const val = req.headers[key];
          if (val) headers[key] = Array.isArray(val) ? val.join(', ') : String(val);
        }
        if (active.daemon.token) {
          headers.authorization = `Bearer ${active.daemon.token}`;
        }
        const body = method === 'GET' || method === 'HEAD' ? undefined : await readRequestBody(req);
        const upstream = await fetch(upstreamUrl, {
          method,
          headers,
          body: body && body.length > 0 ? new Uint8Array(body) : undefined,
        });
        res.statusCode = upstream.status;
        const ct = upstream.headers.get('content-type');
        if (ct) res.setHeader('content-type', ct);
        const mcpSid = upstream.headers.get('mcp-session-id');
        if (mcpSid) res.setHeader('mcp-session-id', mcpSid);
        res.setHeader('cache-control', 'no-store');
        await pipeSseOrBuffer(req, res, upstream, ct);
        return;
      }

      if (pathname.startsWith('/api/')) {
        const guard = validateLocalProxyRequest(req);
        if (!guard.ok) {
          sendJson(res, guard.status, { error: guard.error });
          return;
        }
        const targetPath = `/api/dotwork/${pathname.slice('/api/'.length)}${query ? `?${query}` : ''}`;
        const upstreamUrl = `${active.daemon.endpoint}${targetPath}`;
        const headers: Record<string, string> = {};
        if (req.headers['content-type']) {
          headers['content-type'] = String(req.headers['content-type']);
        }
        if (req.headers.accept) {
          headers.accept = String(req.headers.accept);
        }
        if (active.daemon.token) {
          headers.authorization = `Bearer ${active.daemon.token}`;
        }
        const body = method === 'GET' || method === 'HEAD' ? undefined : await readRequestBody(req);
        const upstream = await fetch(upstreamUrl, {
          method,
          headers,
          body: body && body.length > 0 ? new Uint8Array(body) : undefined,
        });
        res.statusCode = upstream.status;
        const ct = upstream.headers.get('content-type');
        if (ct) res.setHeader('content-type', ct);
        res.setHeader('cache-control', 'no-store');
        await pipeSseOrBuffer(req, res, upstream, ct);
        return;
      }
    } catch (err) {
      if (!res.headersSent) {
        sendJson(res, 502, {
          error: err instanceof Error ? err.message : String(err),
        });
      } else if (!res.writableEnded) {
        res.end();
      }
      return;
    }
    next();
  });
}

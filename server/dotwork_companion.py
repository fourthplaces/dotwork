"""dotwork_companion: manage the Rust dotwork-serve process beside the Python server.

The companion serves `/api/dotwork/*` (HTTP, SSE and WebSocket) over the real Studio. This
module starts it, waits for it to come up, and proxies requests to it from the Python server.
Call `start()` once at import time and `proxy(handler)` on every `/api/dotwork/...` request.

Environment:
  DOTWORK_SERVER_PORT  – the companion's port (default 8651).
  DOTWORK_SERVER=off   – skip starting the companion entirely.
  DOTWORK_SERVER_BIN   – path to the binary (default: `cargo run -p dotwork-server --bin dotwork-serve`).
"""

import atexit
import http.client
import json
import os
import signal
import subprocess
import sys
import time
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
PORT = int(os.environ.get('DOTWORK_SERVER_PORT', '8651'))
DISABLED = os.environ.get('DOTWORK_SERVER', '').strip().lower() == 'off'

_process = None


def is_up():
    """Probe the companion's health endpoint."""
    try:
        conn = http.client.HTTPConnection('127.0.0.1', PORT, timeout=1)
        conn.request('GET', '/api/dotwork/health')
        resp = conn.getresponse()
        conn.close()
        return resp.status == 200
    except Exception:
        return False


def start():
    """Start the companion unless it's already running or disabled."""
    global _process
    if DISABLED or _process is not None or is_up():
        return

    # Find the binary.
    custom_bin = os.environ.get('DOTWORK_SERVER_BIN', '').strip()
    if custom_bin:
        cmd = [custom_bin, '--port', str(PORT)]
    else:
        cmd = [
            'cargo', 'run', '--quiet',
            '--manifest-path', str(REPO_ROOT / 'libs' / 'rust' / 'Cargo.toml'),
            '-p', 'dotwork-server', '--bin', 'dotwork-serve',
            '--', '--port', str(PORT),
        ]

    # Set the projects dir so the companion picks up the same roots.
    env = os.environ.copy()
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    try:
        import projects_store as store
        env.setdefault('DOTWORK_PROJECTS_DIR', str(store.PROJECTS_DIR))
    except Exception:
        pass

    spices = REPO_ROOT / 'libs' / 'spices'
    if spices.is_dir():
        cmd.extend(['--spices', str(spices)])

    try:
        _process = subprocess.Popen(cmd, env=env, cwd=str(REPO_ROOT))
    except Exception as exc:
        print(f'[dotwork-companion] failed to start: {exc}', file=sys.stderr, flush=True)
        return

    atexit.register(_stop)

    # Wait up to 15 seconds for the health check.
    deadline = time.monotonic() + 15
    while time.monotonic() < deadline:
        if is_up():
            print(f'[dotwork-companion] ready at http://127.0.0.1:{PORT}/api/dotwork', flush=True)
            return
        time.sleep(0.3)
    print(f'[dotwork-companion] started but health check timed out', file=sys.stderr, flush=True)


def _stop():
    global _process
    if _process is None:
        return
    try:
        _process.terminate()
        _process.wait(timeout=5)
    except Exception:
        try:
            _process.kill()
        except Exception:
            pass
    _process = None


def proxy(handler):
    """Forward a request on `handler` to the companion. Returns True if handled."""
    asked = handler.path.split('?', 1)[0].split('#', 1)[0]
    if not asked.startswith('/api/dotwork'):
        return False
    if not is_up():
        handler._send_json(503, {'ok': False, 'error': 'The Dotwork workspace companion is not running.'})
        return True

    method = handler.command  # GET, POST, HEAD
    path = handler.path  # includes query string

    # WebSocket upgrades: the Python server can't relay them; point to the direct URL.
    if handler.headers.get('Upgrade', '').lower() == 'websocket':
        handler._send_json(501, {
            'ok': False,
            'error': 'WebSocket is available directly from the companion.',
            'ws': f'ws://127.0.0.1:{PORT}/api/dotwork/ws',
        })
        return True

    try:
        conn = http.client.HTTPConnection('127.0.0.1', PORT, timeout=120)
        # Forward Host, Origin and other headers.
        forward_headers = {}
        for key in ('Host', 'Origin', 'Content-Type', 'Content-Length',
                     'Accept', 'If-None-Match', 'Sec-Fetch-Site'):
            val = handler.headers.get(key)
            if val:
                forward_headers[key] = val

        body = None
        if method == 'POST':
            length = int(handler.headers.get('Content-Length', '0'))
            body = handler.rfile.read(length) if length else None

        conn.request(method, path, body=body, headers=forward_headers)
        resp = conn.getresponse()

        # Stream the response back (SSE can be large).
        handler.send_response(resp.status)
        # Forward response headers, skipping hop-by-hop.
        skip = {'transfer-encoding', 'connection', 'keep-alive'}
        for key, value in resp.getheaders():
            if key.lower() not in skip:
                handler.send_header(key, value)
        handler.end_headers()

        # SSE: stream with small reads.
        content_type = resp.getheader('Content-Type', '')
        if 'text/event-stream' in content_type:
            while True:
                chunk = resp.read1(4096) if hasattr(resp, 'read1') else resp.read(4096)
                if not chunk:
                    break
                handler.wfile.write(chunk)
                handler.wfile.flush()
        else:
            data = resp.read()
            handler.wfile.write(data)

        conn.close()
    except Exception as exc:
        handler._send_json(502, {'ok': False, 'error': f'Companion proxy error: {exc}'})
    return True

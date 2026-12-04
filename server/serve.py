#!/usr/bin/env python3
"""The local server for these pages.   python3 docs/demos/serve.py 8650 0.0.0.0

(Told no port, it takes 8641, and answers only this machine.)

It is Python's own file server, with two things added: it tells the browser to keep no copy of anything, and it
lends the engine and its checks an address each among the pages (see LENT, below).

Why. A browser that is told nothing keeps a copy of a page and of each script, and goes on showing it after the file
has changed. That has cost us three times: an hour on 22 November on a fault that was only an old copy; on 24 November
the storybook's slower changes not showing, because the engine's build was asked for by the same hand-written number;
and the same day a page still shown without its "set aside" mark. With this, what is on the screen is what is on disk.
"""
import base64
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
import uuid
from datetime import datetime, timezone
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote

sys.path.insert(0, str(Path(__file__).resolve().parent))
import designer_backend as designer
import dotwork_companion as companion
import layer_pipeline as layers
import layer_playbook as playbook
import projects_store as store


REPO_ROOT = store.REPO_ROOT
LIBS = REPO_ROOT / 'libs'
LENT = {
    '/shapes/': LIBS / 'particle-shapes' / 'src',
    '/projects/': store.PROJECTS_DIR,
    '/references/': store.REFS_DIR,
    '/sources/': store.SOURCES_DIR,
    '/layered/': store.LAYERED_DIR,
    '/render-embed/': LIBS / 'render-host' / 'assets' / 'embed',
    '/render-reader/': LIBS / 'render-host' / 'wasm' / 'pkg-reader',
    '/shader-lib/': LIBS / 'render-host' / 'assets' / 'shader-lib',
}
NOTES_FILE = store.NOTES_FILE
NOTES_LOCK = threading.Lock()
REFS_DIR = store.REFS_DIR
SOURCES_DIR = store.SOURCES_DIR
SOURCES_INDEX = store.SOURCES_INDEX
SOURCES_LOCK = threading.Lock()
STUDIO_STATE_FILE = store.STUDIO_STATE_FILE
STUDIO_STATE_LOCK = threading.Lock()
_VISION_ENV = os.environ.get('DOTWORK_VISION_BIN', '').strip()
VISION_ANALYZE_BIN = Path(_VISION_ENV).expanduser() if _VISION_ENV else None
IMAGE_EXTS = {'.png', '.jpg', '.jpeg', '.webp', '.gif', '.svg'}


def coreml_cutout_available():
    return bool(VISION_ANALYZE_BIN and VISION_ANALYZE_BIN.is_file() and os.access(VISION_ANALYZE_BIN, os.X_OK))


def run_coreml_cutout(png_bytes: bytes):
    if not coreml_cutout_available():
        return None, 'Native Core ML vision-analyze helper is not available on this host.'
    with tempfile.TemporaryDirectory(prefix='dotwork-cutout-') as td:
        td_path = Path(td)
        in_path = td_path / 'input.png'
        mask_path = td_path / 'mask.png'
        cutout_path = td_path / 'cutout.png'
        in_path.write_bytes(png_bytes)
        proc = subprocess.run(
            [str(VISION_ANALYZE_BIN), str(in_path), str(mask_path), str(cutout_path)],
            capture_output=True,
            text=True,
            timeout=30,
        )
        if proc.returncode != 0 or not mask_path.is_file():
            err = (proc.stderr or proc.stdout or '').strip()
            return None, err or f'vision-analyze exited with code {proc.returncode}'
        meta = {}
        try:
            meta = json.loads((proc.stdout or '{}').strip().splitlines()[-1])
        except Exception:
            meta = {}
        mask_b64 = base64.b64encode(mask_path.read_bytes()).decode('ascii')
        cutout_b64 = (
            base64.b64encode(cutout_path.read_bytes()).decode('ascii')
            if cutout_path.is_file()
            else ''
        )
        return {
            'ok': True,
            'ms': meta.get('ms', 0),
            'faces': meta.get('faces', 0),
            'maskDataUrl': f'data:image/png;base64,{mask_b64}',
            'cutoutDataUrl': f'data:image/png;base64,{cutout_b64}' if cutout_b64 else '',
        }, None


def read_studio_state():
    state = {'version': 1, 'customProjects': [], 'overrides': {}, 'renderBoards': {}}
    if STUDIO_STATE_FILE.exists():
        try:
            data = json.loads(STUDIO_STATE_FILE.read_text('utf-8'))
            if isinstance(data, dict):
                state = {
                    'version': 1,
                    'customProjects': data.get('customProjects') if isinstance(data.get('customProjects'), list) else [],
                    'overrides': data.get('overrides') if isinstance(data.get('overrides'), dict) else {},
                    'renderBoards': data.get('renderBoards') if isinstance(data.get('renderBoards'), dict) else {},
                }
        except Exception:
            pass
    # Also hydrate any standalone custom `.dotwork.json` files placed directly in `projects/custom/`
    known_ids = {p.get('id') for p in state['customProjects'] if isinstance(p, dict)}
    for item in store.list_custom_project_files():
        proj = item['project']
        pid = proj.get('id')
        if pid and pid not in known_ids:
            state['customProjects'].append(proj)
            known_ids.add(pid)
        if pid and item.get('overrides') is not None and pid not in state['overrides']:
            state['overrides'][pid] = item['overrides']
        if pid and item.get('renderBoard') is not None and pid not in state['renderBoards']:
            state['renderBoards'][pid] = item['renderBoard']
    return state


def write_studio_state(data):
    STUDIO_STATE_FILE.parent.mkdir(parents=True, exist_ok=True)
    tmp = STUDIO_STATE_FILE.with_suffix('.json.tmp')
    tmp.write_text(json.dumps(data, indent=2) + '\n', 'utf-8')
    tmp.replace(STUDIO_STATE_FILE)
    store.sync_custom_project_files(
        data.get('customProjects') or [],
        data.get('overrides') or {},
        data.get('renderBoards') or {},
    )


def read_sources_index():
    if not SOURCES_INDEX.exists():
        return {'version': 1, 'sources': []}
    try:
        data = json.loads(SOURCES_INDEX.read_text('utf-8'))
        if isinstance(data, dict) and isinstance(data.get('sources'), list):
            return data
    except Exception:
        pass
    return {'version': 1, 'sources': []}


def write_sources_index(data):
    SOURCES_DIR.mkdir(parents=True, exist_ok=True)
    tmp = SOURCES_INDEX.with_suffix('.json.tmp')
    tmp.write_text(json.dumps(data, indent=2) + '\n', 'utf-8')
    tmp.replace(SOURCES_INDEX)


def render_pdf_pages_mac(pdf_path: Path, stem: str, max_pages: int = 24):
    swift_code = f'''
import Foundation
import PDFKit
import AppKit
let url = URL(fileURLWithPath: "{pdf_path}")
guard let doc = PDFDocument(url: url) else {{ exit(2) }}
let total = min(doc.pageCount, {max_pages})
var out: [String] = []
for i in 0..<total {{
    guard let page = doc.page(at: i) else {{ continue }}
    let box = page.bounds(for: .cropBox)
    let rot = ((page.rotation % 360) + 360) % 360
    let rotW = (rot == 90 || rot == 270) ? box.height : box.width
    let rotH = (rot == 90 || rot == 270) ? box.width : box.height
    let scale: CGFloat = min(2.2, max(1.25, 1600.0 / max(rotW, rotH, 1.0)))
    let w = max(64, Int(round(rotW * scale)))
    let h = max(64, Int(round(rotH * scale)))
    guard let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil,
        pixelsWide: w,
        pixelsHigh: h,
        bitsPerSample: 8,
        samplesPerPixel: 4,
        hasAlpha: true,
        isPlanar: false,
        colorSpaceName: .deviceRGB,
        bytesPerRow: 0,
        bitsPerPixel: 0
    ) else {{ continue }}
    let thumb = page.thumbnail(of: NSSize(width: w, height: h), for: .cropBox)
    guard let nsCtx = NSGraphicsContext(bitmapImageRep: rep) else {{ continue }}
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = nsCtx
    let ctx = nsCtx.cgContext
    // Crisp warm paper fill so transparent reMarkable strokes always read cleanly
    ctx.setFillColor(CGColor(red: 0.985, green: 0.976, blue: 0.955, alpha: 1.0))
    ctx.fill(CGRect(x: 0, y: 0, width: w, height: h))
    thumb.draw(in: NSRect(x: 0, y: 0, width: w, height: h), from: .zero, operation: .sourceOver, fraction: 1.0)
    NSGraphicsContext.restoreGraphicsState()
    guard let png = rep.representation(using: .png, properties: [:]) else {{ continue }}
    let fname = "{stem}-p\\(i + 1).png"
    let dest = URL(fileURLWithPath: "{SOURCES_DIR}/" + fname)
    try? png.write(to: dest)
    out.append(fname)
}}
if let data = try? JSONSerialization.data(withJSONObject: out), let s = String(data: data, encoding: .utf8) {{
    print(s)
}}
'''
    try:
        res = subprocess.run(['swift', '-e', swift_code], capture_output=True, text=True, timeout=60)
        if res.returncode == 0 and res.stdout.strip():
            return json.loads(res.stdout.strip())
    except Exception:
        pass
    return []


def list_local_references():
    if not REFS_DIR.exists():
        return []
    manifest = {}
    manifest_file = REFS_DIR / 'manifest.json'
    if manifest_file.exists():
        try:
            raw = json.loads(manifest_file.read_text('utf-8'))
            if isinstance(raw, dict):
                manifest = raw
        except Exception:
            manifest = {}
    items = []
    for entry in sorted(REFS_DIR.iterdir(), key=lambda p: p.name.lower()):
        if not entry.is_file() or entry.name.startswith('.') or entry.name == 'manifest.json':
            continue
        ext = entry.suffix.lower()
        if ext in IMAGE_EXTS:
            kind = 'image'
            thumb_url = f'/references/{entry.name}'
        elif ext == '.pdf':
            kind = 'pdf'
            thumb_file = REFS_DIR / '.thumbs' / f'{entry.name}.png'
            thumb_url = f'/references/.thumbs/{entry.name}.png' if thumb_file.exists() else ''
        else:
            continue
        meta = manifest.get(entry.name, {}) if isinstance(manifest.get(entry.name), dict) else {}
        stem = entry.stem.replace('-', ' ').replace('_', ' ')
        items.append({
            'file': entry.name,
            'kind': kind,
            'url': f'/references/{entry.name}',
            'thumbUrl': thumb_url,
            'size': entry.stat().st_size,
            'title': meta.get('title') or stem,
            'note': meta.get('note') or '',
            'tags': meta.get('tags') or [],
            'scenes': meta.get('scenes') or []
        })
    return items


class NothingKept(SimpleHTTPRequestHandler):
    extensions_map = {
        **SimpleHTTPRequestHandler.extensions_map,
        '.wasm': 'application/wasm',
        '.wgsl': 'text/plain; charset=utf-8',
        '.glsl': 'text/plain; charset=utf-8',
    }

    def end_headers(self):
        self.send_header('Cache-Control', 'no-store')
        super().end_headers()

    def _send_json(self, code, payload):
        body = json.dumps(payload, indent=2).encode('utf-8')
        self.send_response(code)
        self.send_header('Content-Type', 'application/json; charset=utf-8')
        self.send_header('Content-Length', str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_GET(self):
        if companion.proxy(self):
            return
        asked = unquote(self.path.split('?', 1)[0].split('#', 1)[0])
        if asked == '/api/projects':
            self._send_json(200, {
                'projectsDir': str(store.PROJECTS_DIR),
                'packs': store.list_project_packs(),
                'customFiles': [
                    {'file': item['file'], 'url': item['url'], 'id': item['project'].get('id'), 'title': item['project'].get('title')}
                    for item in store.list_custom_project_files()
                ],
            })
            return
        if asked == '/api/references':
            self._send_json(200, {'items': list_local_references()})
            return
        if asked == '/api/sources':
            with SOURCES_LOCK:
                self._send_json(200, read_sources_index())
            return
        if asked == '/api/studio-state':
            with STUDIO_STATE_LOCK:
                self._send_json(200, read_studio_state())
            return
        if asked == '/api/designer/status':
            self._send_json(200, designer.public_status())
            return
        if asked == '/api/layers/status':
            self._send_json(200, layers.get_layer_provider_status())
            return
        if asked == '/api/render/capabilities':
            self._send_json(200, {'ok': True, 'coreMLAvailable': coreml_cutout_available()})
            return
        if asked == '/api/render/embed':
            self.send_response(302)
            self.send_header('Location', '/render-embed/embed.html')
            self.end_headers()
            return
        if asked == '/api/playbook':
            self._send_json(200, playbook.list_playbook())
            return
        if asked == '/api/escalations':
            self._send_json(200, designer.read_escalations())
            return
        if asked == '/api/notes':
            with NOTES_LOCK:
                if NOTES_FILE.exists():
                    try:
                        data = json.loads(NOTES_FILE.read_text('utf-8'))
                    except Exception:
                        data = {'version': 1, 'notes': []}
                else:
                    data = {'version': 1, 'notes': []}
            self._send_json(200, data)
            return
        super().do_GET()

    def do_POST(self):
        if companion.proxy(self):
            return
        asked = unquote(self.path.split('?', 1)[0].split('#', 1)[0])
        if asked == '/api/notes':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 2_000_000))
            try:
                data = json.loads(raw.decode('utf-8'))
                if not isinstance(data, dict) or not isinstance(data.get('notes'), list):
                    raise ValueError('expected { notes: [...] }')
            except Exception as exc:
                self._send_json(400, {'error': str(exc)})
                return
            with NOTES_LOCK:
                NOTES_FILE.parent.mkdir(parents=True, exist_ok=True)
                tmp = NOTES_FILE.with_suffix('.json.tmp')
                tmp.write_text(json.dumps(data, indent=2) + '\n', 'utf-8')
                tmp.replace(NOTES_FILE)
            self._send_json(200, {'ok': True, 'count': len(data['notes'])})
            return
        if asked == '/api/sources':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 28_000_000))
            try:
                payload = json.loads(raw.decode('utf-8'))
                data_url = str(payload.get('dataUrl') or '')
                m = re.match(r'^data:([^;]+);base64,(.+)$', data_url, re.S)
                if not m:
                    raise ValueError('expected base64 dataUrl')
                mime = m.group(1).lower()
                blob = base64.b64decode(m.group(2))
            except Exception as exc:
                self._send_json(400, {'error': str(exc)})
                return

            SOURCES_DIR.mkdir(parents=True, exist_ok=True)
            uid = 'src_' + hex(int(time.time() * 1000))[2:] + '_' + uuid.uuid4().hex[:5]
            now = datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')
            base_name = str(payload.get('name') or 'Doodle').strip()[:120]
            kind = str(payload.get('kind') or ('pdf' if 'pdf' in mime else 'doodle'))
            project_id = payload.get('projectId')
            book_id = payload.get('bookId')
            scene_index = payload.get('sceneIndex')
            vector_data = payload.get('vectorData')

            created = []
            if 'pdf' in mime:
                pdf_file = SOURCES_DIR / f'{uid}.pdf'
                pdf_file.write_bytes(blob)
                page_files = render_pdf_pages_mac(pdf_file, uid)
                if page_files:
                    for pi, fname in enumerate(page_files):
                        created.append({
                            'id': f'{uid}_p{pi + 1}',
                            'projectId': project_id,
                            'bookId': book_id,
                            'sceneIndex': scene_index,
                            'name': f'{base_name} (p.{pi + 1})' if len(page_files) > 1 else base_name,
                            'kind': 'pdf-page',
                            'url': f'/sources/{fname}',
                            'pdfUrl': f'/sources/{uid}.pdf',
                            'page': pi + 1,
                            'createdAt': now
                        })
                else:
                    created.append({
                        'id': uid,
                        'projectId': project_id,
                        'bookId': book_id,
                        'sceneIndex': scene_index,
                        'name': base_name,
                        'kind': 'pdf',
                        'url': f'/sources/{uid}.pdf',
                        'createdAt': now
                    })
            else:
                ext_map = {
                    'image/png': 'png',
                    'image/jpeg': 'jpg',
                    'image/jpg': 'jpg',
                    'image/webp': 'webp',
                    'image/gif': 'gif',
                    'image/svg+xml': 'svg'
                }
                ext = ext_map.get(mime, 'png')
                img_file = SOURCES_DIR / f'{uid}.{ext}'
                img_file.write_bytes(blob)
                rec = {
                    'id': uid,
                    'projectId': project_id,
                    'bookId': book_id,
                    'sceneIndex': scene_index,
                    'name': base_name,
                    'kind': kind,
                    'url': f'/sources/{uid}.{ext}',
                    'createdAt': now
                }
                if vector_data is not None:
                    vec_file = SOURCES_DIR / f'{uid}.vectors.json'
                    vec_file.write_text(json.dumps(vector_data), 'utf-8')
                    rec['vectorUrl'] = f'/sources/{uid}.vectors.json'
                created.append(rec)

            with SOURCES_LOCK:
                idx_data = read_sources_index()
                idx_data['sources'].extend(created)
                write_sources_index(idx_data)
            self._send_json(200, {'ok': True, 'sources': created})
            return
        if asked == '/api/studio-state':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 2_000_000))
            try:
                data = json.loads(raw.decode('utf-8'))
                if not isinstance(data, dict):
                    raise ValueError('expected object')
            except Exception as exc:
                self._send_json(400, {'error': str(exc)})
                return
            clean = {
                'version': 1,
                'customProjects': data.get('customProjects') if isinstance(data.get('customProjects'), list) else [],
                'overrides': data.get('overrides') if isinstance(data.get('overrides'), dict) else {},
                'renderBoards': data.get('renderBoards') if isinstance(data.get('renderBoards'), dict) else {},
            }
            with STUDIO_STATE_LOCK:
                write_studio_state(clean)
            self._send_json(200, {'ok': True})
            return
        if asked == '/api/designer/config':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 64_000))
            try:
                patch = json.loads(raw.decode('utf-8'))
                if not isinstance(patch, dict):
                    raise ValueError('expected object')
            except Exception as exc:
                self._send_json(400, {'error': str(exc)})
                return
            self._send_json(200, designer.save_config(patch))
            return
        if asked == '/api/layers/decompose':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 16_000_000))
            try:
                payload = json.loads(raw.decode('utf-8'))
                image_url = str(payload.get('imageUrl') or '')
                if not image_url:
                    raise ValueError('expected imageUrl')
                label = str(payload.get('label') or '')
                force = bool(payload.get('force', False))
                result = layers.decompose_illustration(image_url, label=label, force=force)
            except Exception as exc:
                self._send_json(500, {'ok': False, 'error': str(exc)})
                return
            self._send_json(200, result)
            return
        if asked == '/api/layers/rechoreograph':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 64_000))
            try:
                payload = json.loads(raw.decode('utf-8'))
                cache_key = str(payload.get('cacheKey') or '').strip()
                if not cache_key:
                    raise ValueError('expected cacheKey')
                label = str(payload.get('label') or '')
                result = layers.rechoreograph_layers(cache_key, label=label)
            except Exception as exc:
                self._send_json(500, {'ok': False, 'error': str(exc)})
                return
            self._send_json(200, result)
            return
        if asked == '/api/playbook':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 256_000))
            try:
                payload = json.loads(raw.decode('utf-8'))
                result = playbook.save_playbook_entry(payload)
            except Exception as exc:
                self._send_json(400, {'ok': False, 'error': str(exc)})
                return
            self._send_json(200, result)
            return
        if asked == '/api/playbook/delete':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 64_000))
            try:
                payload = json.loads(raw.decode('utf-8'))
                result = playbook.delete_playbook_entry(str(payload.get('id') or ''))
            except Exception as exc:
                self._send_json(400, {'ok': False, 'error': str(exc)})
                return
            self._send_json(200, result)
            return
        if asked == '/api/layers/regenerate':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 16_000_000))
            try:
                payload = json.loads(raw.decode('utf-8'))
                prompt = str(payload.get('prompt') or '').strip()
                entity_id = str(payload.get('entityId') or 'subject').strip()
                if not prompt:
                    raise ValueError('expected prompt')
                result = layers.regenerate_entity_layer(
                    prompt=prompt,
                    entity_id=entity_id,
                    project_title=str(payload.get('projectTitle') or ''),
                    scene_image_data_url=str(payload.get('sceneImage') or ''),
                )
            except Exception as exc:
                self._send_json(500, {'ok': False, 'error': str(exc)})
                return
            self._send_json(200 if result.get('ok') else 400, result)
            return
        if asked == '/api/designer/turn':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 16_000_000))
            try:
                payload = json.loads(raw.decode('utf-8'))
                if not isinstance(payload, dict):
                    raise ValueError('expected object')
            except Exception as exc:
                self._send_json(400, {'error': str(exc)})
                return
            out = designer.run_designer_turn(payload)
            if not out.get('ok') and not out.get('unconfigured'):
                print(f"[designer/turn error] {out.get('error')}", file=sys.stderr, flush=True)
            self._send_json(200 if out.get('ok') or out.get('unconfigured') else 502, out)
            return
        if asked == '/api/escalations':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 512_000))
            try:
                entry = json.loads(raw.decode('utf-8'))
                if not isinstance(entry, dict):
                    raise ValueError('expected object')
            except Exception as exc:
                self._send_json(400, {'error': str(exc)})
                return
            item = designer.add_escalation(entry)
            self._send_json(200, {'ok': True, 'escalation': item})
            return
        if asked == '/api/escalations/update':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 64_000))
            try:
                patch = json.loads(raw.decode('utf-8'))
                eid = patch.get('id')
                if not eid:
                    raise ValueError('missing id')
            except Exception as exc:
                self._send_json(400, {'error': str(exc)})
                return
            item = designer.update_escalation(eid, patch)
            if not item:
                self._send_json(404, {'error': 'not found'})
                return
            self._send_json(200, {'ok': True, 'escalation': item})
            return
        if asked == '/api/render/cutout':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 24_000_000))
            ctype = (self.headers.get('Content-Type') or '').lower()
            png_bytes = None
            try:
                if 'application/json' in ctype:
                    payload = json.loads(raw.decode('utf-8'))
                    data_url = str(payload.get('dataUrl') or '')
                    m = re.match(r'^data:[^;]+;base64,(.+)$', data_url, re.S)
                    if not m:
                        raise ValueError('expected base64 dataUrl')
                    png_bytes = base64.b64decode(m.group(1))
                else:
                    png_bytes = raw
                if not png_bytes:
                    raise ValueError('empty image payload')
            except Exception as exc:
                self._send_json(400, {'ok': False, 'error': str(exc)})
                return
            result, err = run_coreml_cutout(png_bytes)
            if err or not result:
                self._send_json(503 if not coreml_cutout_available() else 500, {'ok': False, 'error': err or 'cutout failed'})
                return
            self._send_json(200, result)
            return
        if asked == '/api/sources/delete':
            length = int(self.headers.get('Content-Length', '0'))
            raw = self.rfile.read(min(length, 64_000))
            try:
                sid = json.loads(raw.decode('utf-8')).get('id')
            except Exception:
                sid = None
            if not sid:
                self._send_json(400, {'error': 'missing id'})
                return
            with SOURCES_LOCK:
                idx_data = read_sources_index()
                removed = [s for s in idx_data['sources'] if s.get('id') == sid]
                kept = [s for s in idx_data['sources'] if s.get('id') != sid]
                idx_data['sources'] = kept
                write_sources_index(idx_data)
                still_used = set()
                for s in kept:
                    for key in ('url', 'vectorUrl', 'pdfUrl'):
                        if s.get(key):
                            still_used.add(s[key])
                for s in removed:
                    for key in ('url', 'vectorUrl', 'pdfUrl'):
                        u = s.get(key)
                        if u and u.startswith('/sources/') and u not in still_used:
                            p = (SOURCES_DIR / u[len('/sources/'):]).resolve()
                            if SOURCES_DIR.resolve() in p.parents and p.is_file():
                                try:
                                    p.unlink()
                                except Exception:
                                    pass
            self._send_json(200, {'ok': True})
            return
        self._send_json(404, {'error': 'not found'})

    def translate_path(self, path):
        asked = unquote(path.split('?', 1)[0].split('#', 1)[0])
        for address, folder in LENT.items():
            if asked.startswith(address):
                file = (folder / asked[len(address):]).resolve()
                # (nothing outside the folder is given by its address)
                return str(file if folder in file.parents else folder / 'nothing-there')
        return super().translate_path(path)


if __name__ == '__main__':
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8650
    bind = sys.argv[2] if len(sys.argv) > 2 else '127.0.0.1'
    here = str(Path(__file__).resolve().parent)
    companion.start()
    with ThreadingHTTPServer((bind, port), partial(NothingKept, directory=here)) as server:
        print(
            f'Dotwork server listening at http://{bind}:{port}/ '
            f'(projects: {store.PROJECTS_DIR})',
            flush=True,
        )
        server.serve_forever()

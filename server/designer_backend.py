#!/usr/bin/env python3
"""Dotwork — Autonomous Particle Designer & Training Wheels Backend.

Connects the in-browser Studio right-sidebar Designer to a live vision-capable LLM
(Anthropic Claude or Google Gemini), using only Python's standard library so the
local Studio stays zero-dependency and instant to run.

Key principles:
  - Never expose raw API keys to the browser or logs.
  - Strictly bounded toolbelt over @dotwork/particle-shapes.
  - 2-pass "Watching it move" loop: act -> render 3 real frames -> visual self-check.
  - Training Wheels: escalate genuine engine rule gaps into gitignored data/escalations.json
    so Gemini + Craig can graduate them into real native primitives.
"""
import json
import os
import re
import threading
import time
import urllib.error
import urllib.request
import uuid
from datetime import datetime, timezone
from pathlib import Path

import projects_store as store

REPO_ROOT = store.REPO_ROOT
DATA_DIR = store.WORKSPACE_DIR
ESCALATIONS_FILE = store.ESCALATIONS_FILE
CONFIG_FILE = store.CONFIG_FILE
ESCALATIONS_LOCK = threading.Lock()
CONFIG_LOCK = threading.Lock()

# Candidate .env files (repo root or local projects directory)
ENV_CANDIDATES = [
    REPO_ROOT / '.env',
    store.PROJECTS_DIR / '.env',
]


def _read_dotenv(path: Path) -> dict:
    out = {}
    if not path.is_file():
        return out
    try:
        for raw in path.read_text('utf-8').splitlines():
            line = raw.strip()
            if not line or line.startswith('#') or '=' not in line:
                continue
            k, v = line.split('=', 1)
            k = k.strip()
            v = v.strip().strip('"').strip("'")
            if k and v:
                out[k] = v
    except Exception:
        pass
    return out


def _read_config_file() -> dict:
    if not CONFIG_FILE.is_file():
        return {}
    try:
        data = json.loads(CONFIG_FILE.read_text('utf-8'))
        return data if isinstance(data, dict) else {}
    except Exception:
        return {}


def resolve_provider() -> dict:
    """Resolve active LLM provider & credentials without ever returning raw secrets to clients."""
    cfg = _read_config_file()
    env_merged = {}
    for p in reversed(ENV_CANDIDATES):
        env_merged.update(_read_dotenv(p))
    for k in ('GEMINI_API_KEY', 'GOOGLE_API_KEY', 'ANTHROPIC_API_KEY', 'DESIGNER_PROVIDER', 'DESIGNER_MODEL'):
        if os.environ.get(k):
            env_merged[k] = os.environ[k]

    pref = (cfg.get('provider') or env_merged.get('DESIGNER_PROVIDER') or 'auto').lower()
    gemini_key = cfg.get('geminiKey') or env_merged.get('GEMINI_API_KEY') or env_merged.get('GOOGLE_API_KEY') or ''
    anthropic_key = cfg.get('anthropicKey') or env_merged.get('ANTHROPIC_API_KEY') or ''

    provider = None
    api_key = ''
    model = cfg.get('model') or env_merged.get('DESIGNER_MODEL') or ''

    if pref == 'gemini' and gemini_key:
        provider, api_key = 'gemini', gemini_key
    elif pref == 'anthropic' and anthropic_key:
        provider, api_key = 'anthropic', anthropic_key
    elif gemini_key:
        provider, api_key = 'gemini', gemini_key
    elif anthropic_key:
        provider, api_key = 'anthropic', anthropic_key

    if not model:
        model = 'gemini-2.5-flash' if provider == 'gemini' else 'claude-sonnet-5-5'

    return {
        'ready': bool(provider and api_key),
        'provider': provider or 'none',
        'model': model,
        'api_key': api_key,
        'hasGemini': bool(gemini_key),
        'hasAnthropic': bool(anthropic_key),
    }


def public_status() -> dict:
    info = resolve_provider()
    return {
        'ready': info['ready'],
        'provider': info['provider'],
        'model': info['model'],
        'hasGemini': info['hasGemini'],
        'hasAnthropic': info['hasAnthropic'],
    }


def save_config(patch: dict) -> dict:
    with CONFIG_LOCK:
        cur = _read_config_file()
        for k in ('provider', 'model', 'geminiKey', 'anthropicKey'):
            if k in patch:
                val = str(patch[k] or '').strip()
                if val:
                    cur[k] = val
                elif k in cur:
                    del cur[k]
        DATA_DIR.mkdir(parents=True, exist_ok=True)
        tmp = CONFIG_FILE.with_suffix('.json.tmp')
        tmp.write_text(json.dumps(cur, indent=2) + '\n', 'utf-8')
        tmp.replace(CONFIG_FILE)
    return public_status()


# ============================================================
# TRAINING WHEELS ESCALATION QUEUE (data/escalations.json)
# ============================================================
def read_escalations() -> dict:
    if not ESCALATIONS_FILE.is_file():
        return {'version': 1, 'escalations': []}
    try:
        data = json.loads(ESCALATIONS_FILE.read_text('utf-8'))
        if isinstance(data, dict) and isinstance(data.get('escalations'), list):
            return data
    except Exception:
        pass
    return {'version': 1, 'escalations': []}


def write_escalations(data: dict):
    DATA_DIR.mkdir(parents=True, exist_ok=True)
    tmp = ESCALATIONS_FILE.with_suffix('.json.tmp')
    tmp.write_text(json.dumps(data, indent=2) + '\n', 'utf-8')
    tmp.replace(ESCALATIONS_FILE)


def add_escalation(entry: dict) -> dict:
    now = datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')
    item = {
        'id': 'esc_' + hex(int(time.time() * 1000))[2:] + '_' + uuid.uuid4().hex[:5],
        'status': 'open',
        'projectId': entry.get('projectId') or '',
        'projectTitle': str(entry.get('projectTitle') or 'Studio Project')[:120],
        'entityId': entry.get('entityId') or None,
        'title': str(entry.get('title') or 'Engine Rule Gap')[:140],
        'userRequest': str(entry.get('userRequest') or '')[:1200],
        'whyBlocked': str(entry.get('whyBlocked') or '')[:1200],
        'currentRulesChecked': entry.get('currentRulesChecked') if isinstance(entry.get('currentRulesChecked'), list) else [],
        'proposedRule': str(entry.get('proposedRule') or '')[:1200],
        'images': entry.get('images') if isinstance(entry.get('images'), list) else [],
        'createdAt': now,
        'updatedAt': now,
        'resolution': ''
    }
    with ESCALATIONS_LOCK:
        data = read_escalations()
        data['escalations'].append(item)
        write_escalations(data)
    return item


def update_escalation(eid: str, patch: dict):
    now = datetime.now(timezone.utc).isoformat().replace('+00:00', 'Z')
    with ESCALATIONS_LOCK:
        data = read_escalations()
        found = None
        for item in data['escalations']:
            if item.get('id') == eid:
                if 'status' in patch and patch['status'] in ('open', 'graduated', 'dismissed'):
                    item['status'] = patch['status']
                if 'resolution' in patch:
                    item['resolution'] = str(patch['resolution'] or '')[:1200]
                item['updatedAt'] = now
                found = item
                break
        if found:
            write_escalations(data)
        return found


# ============================================================
# DESIGNER SYSTEM PROMPT & STRICT OUTPUT CONTRACT
# ============================================================
SYSTEM_PROMPT = """You are the Autonomous Particle Designer inside Dotwork — a calm, artistically discerning collaborator working directly with Craig on Finding Light's contemplative living-particle visualizations powered by @dotwork/particle-shapes.

YOUR TWO TIERS (TRAINING WHEELS):
- Tier 1 (Autonomous): You work fluidly inside the real @dotwork/particle-shapes vocabulary below. Make bold, tasteful, restrained adjustments — poetic pacing, breathable space, luminous depth.
- Tier 2 (Training Wheels Escalation): If Craig asks for something the current engine genuinely CANNOT express cleanly (e.g., particles physically parting/deflecting around a 3D boulder, continuous cross-layer wind/fluid fields, a brand-new complex figurative silhouette not in SHAPES, or a bespoke AI illustration repaint), DO NOT fake it with an ugly hack. Instead, return an `escalation` object explaining cleanly why the current rules hit their ceiling and proposing the exact native engine rule Gemini + Craig should add — AND optionally offer the nearest subtle adjustment you *can* make right now.

VALID @dotwork/particle-shapes VOCABULARY (STRICT):
1. Look styles (`look`):
   "brushed", "fine gouache", "fluid dust", "sumi-e", "watercolour", "luminous", "stardust", "moonlight", "ember", "bokeh", "chalk", "deep"
2. Modifying existing holds (`holds` map: `{ "<entityId>": { ... } }`):
   - `color`: "#rrggbb" hex string (automatically shaded into a rich 5-tone palette on the hold)
   - `hidden`: true | false
   - `size`: number (0.05 to 2.4)
   - `at`: [x, y] normalized page coords (-0.9..0.9, -0.7..0.7)
   - `depth`: number (-0.6 front to +1.8 back)
   - `brush`: number (0.02 fine velvety dots to 0.45 long painterly trails)
   - `density`: number (0.05 to 2.0)
   - `spin`: { axis: "upright" | "across" | "depth", duration: number (seconds, e.g. 24..72) } or null
   - `flows`: array (max 4) of { kind, duration, far?, angle?, ring?, winds?, loops? } where `kind` is one of:
     "orbit", "torus", "wander", "wave", "twist", "pulse", "swell", "curl"
   - `speedScale`: number (0.25 to 3.0) — scales existing arrows/flows/spin smoothly
3. Adding new procedural entities (`addEntities` array, max 4):
   Each: `{ id: "snake_case", shape, dots (400..12000), color: "#rrggbb", at: [x, y], size: 0.1..1.2, depth: -0.4..1.4, brush: 0.03..0.25, spin?, flows?, body?: { shape: "ball" | "dome" | "column" | "bowl" } }`
   Valid `shape` values: "ball", "ring", "torus", "torus knot", "double helix", "galaxy", "earth", "maple", "whirlwind", "atom", "flock", "shell", "curve", "surface"
   (If shape is "curve", include `across` & `down` formulas in `t`, e.g. `"0.7*cos(tau*t)"`; if "surface", include `across`, `down`, `deep` in `u`, `v`.)
4. Removing designer-added entities (`removeEntities`: ["id", ...]).
5. Opening 6-up Variations contact sheet (`openVariations`: "painterly" | "luminous" | "remix").
6. Regenerating / redrawing a selected entity (`regenerateEntity`):
   When Craig asks to regenerate, redraw, redesign, or replace an entity (for example, selecting a butterfly or subject and saying "regenerate the butterfly" or "make it a golden monarch"), return:
   `"regenerateEntity": { "entityId": "<existing entityId>", "prompt": "vivid painterly description of the new isolated subject matching the scene's style and lighting" }`
   Always use `regenerateEntity` directly for entity regeneration requests rather than escalating them!

RESPONSE FORMAT — RETURN STRICT JSON ONLY (no markdown prose outside the JSON):
{
  "reply": "1-3 crisp, warm, artist-to-artist sentences explaining what you did or noticed.",
  "patch": null | {
    "look": "...",
    "speedScale": 0.45,
    "holds": { "<entityId>": { ... } },
    "addEntities": [ ... ],
    "removeEntities": [ ... ]
  },
  "regenerateEntity": null | {
    "entityId": "<existing entityId>",
    "prompt": "vivid painterly art direction for the regenerated isolated subject"
  },
  "openVariations": null | "painterly" | "luminous" | "remix",
  "escalation": null | {
    "title": "Short imperative rule name",
    "whyBlocked": "Plain explanation of what the current engine vocabulary cannot express cleanly",
    "currentRulesChecked": ["flows", "body", "..."],
    "proposedRule": "Concise proposed declarative primitive for @dotwork/particle-shapes"
  }
}

RULES:
- In `phase: "act"`, inspect the current canvas frame AND any attached doodles/reMarkable sketches carefully before choosing your patch.
- In `phase: "review"` ("Watching it move"), you are shown 3 real motion frames captured from the live GPU engine after your patch (plus any compiler error if a patch was rejected). Judge the actual visuals & motion honestly! If it looks great, set `"patch": null` and write a crisp confirmation referencing what you actually saw moving. If something looks clipped, too faint, too fast, or had a compiler error, return ONE corrected `"patch"` and explain the refinement!
- Never invent entity IDs that do not exist when editing `holds`; only put existing IDs from `entities` in `holds`.
"""


def _parse_data_url(data_url: str):
    if not isinstance(data_url, str):
        return None
    m = re.match(r'^data:(image/(?:jpeg|jpg|png|webp));base64,([A-Za-z0-9+/=\s]+)$', data_url, re.S)
    if not m:
        return None
    mime = 'image/jpeg' if m.group(1) == 'image/jpg' else m.group(1)
    b64 = re.sub(r'\s+', '', m.group(2))
    if len(b64) > 2_400_000:
        return None
    return mime, b64


def _load_local_source_image(url_path: str):
    """Read a local /sources/... or /references/... image into (mime, base64) for vision LLM."""
    import base64
    if not isinstance(url_path, str):
        return None
    base = None
    rel = ''
    if url_path.startswith('/sources/'):
        base = store.SOURCES_DIR
        rel = url_path[len('/sources/'):]
    elif url_path.startswith('/references/'):
        base = store.REFS_DIR
        rel = url_path[len('/references/'):]
    elif url_path.startswith('/projects/'):
        base = store.PROJECTS_DIR
        rel = url_path[len('/projects/'):]
    else:
        return None
    p = (base / rel).resolve()
    if base.resolve() not in p.parents or not p.is_file():
        return None
    ext = p.suffix.lower()
    mime_map = {'.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.webp': 'image/webp'}
    mime = mime_map.get(ext)
    if not mime:
        return None
    raw = p.read_bytes()
    if len(raw) > 2_000_000:
        return None
    return mime, base64.b64encode(raw).decode('ascii')


def _extract_json(text: str) -> dict:
    raw = str(text or '').strip()
    # Strip optional ```json ... ``` fence
    m = re.search(r'```(?:json)?\s*(\{.*\})\s*```', raw, re.S)
    if m:
        raw = m.group(1).strip()
    else:
        start = raw.find('{')
        end = raw.rfind('}')
        if start >= 0 and end > start:
            raw = raw[start:end + 1]
    parsed = json.loads(raw)
    if not isinstance(parsed, dict):
        raise ValueError('Model output was not a JSON object')
    return parsed


def _call_anthropic(api_key: str, model: str, user_parts: list) -> str:
    candidates = [model, 'claude-sonnet-5-5', 'claude-sonnet-5', 'claude-sonnet-4-6']
    seen = []
    last_err = None
    for candidate in candidates:
        if not candidate or candidate in seen:
            continue
        seen.append(candidate)
        body = json.dumps({
            'model': candidate,
            'max_tokens': 1600,
            'system': SYSTEM_PROMPT,
            'messages': [{'role': 'user', 'content': user_parts}],
        }).encode('utf-8')
        req = urllib.request.Request(
            'https://api.anthropic.com/v1/messages',
            data=body,
            headers={
                'Content-Type': 'application/json',
                'x-api-key': api_key,
                'anthropic-version': '2023-06-01',
            },
            method='POST',
        )
        try:
            with urllib.request.urlopen(req, timeout=45) as resp:
                data = json.loads(resp.read().decode('utf-8'))
            chunks = [b.get('text', '') for b in data.get('content', []) if b.get('type') == 'text']
            return '\n'.join(chunks).strip()
        except urllib.error.HTTPError as exc:
            last_err = exc
            if exc.code == 404:
                continue
            raise
    raise last_err or RuntimeError('Anthropic call failed')


def _call_gemini(api_key: str, model: str, parts: list) -> str:
    url = f'https://generativelanguage.googleapis.com/v1beta/models/{model}:generateContent?key={api_key}'
    body = json.dumps({
        'systemInstruction': {'parts': [{'text': SYSTEM_PROMPT}]},
        'contents': [{'role': 'user', 'parts': parts}],
        'generationConfig': {
            'temperature': 0.35,
            'maxOutputTokens': 1600,
            'responseMimeType': 'application/json',
        },
    }).encode('utf-8')
    req = urllib.request.Request(
        url,
        data=body,
        headers={'Content-Type': 'application/json'},
        method='POST',
    )
    with urllib.request.urlopen(req, timeout=45) as resp:
        data = json.loads(resp.read().decode('utf-8'))
    cands = data.get('candidates') or []
    if not cands:
        raise ValueError('Gemini returned no candidates')
    p_list = (cands[0].get('content') or {}).get('parts') or []
    return '\n'.join(p.get('text', '') for p in p_list if 'text' in p).strip()


def run_designer_turn(payload: dict) -> dict:
    """Execute one Designer turn (phase='act' or phase='review')."""
    info = resolve_provider()
    if not info['ready']:
        return {
            'ok': False,
            'unconfigured': True,
            'error': 'No live LLM API key configured (set ANTHROPIC_API_KEY or GEMINI_API_KEY).',
        }

    phase = payload.get('phase') or 'act'
    message = str(payload.get('message') or payload.get('prompt') or '').strip()
    project = payload.get('project') or {}
    scope = payload.get('scope') or {}
    entities = payload.get('entities') or []
    history = (payload.get('history') or [])[-8:]
    attached_sources = payload.get('sources') or []
    frames = payload.get('frames') or []
    prior_patch = payload.get('priorPatch')
    compile_error = payload.get('compileError')

    # Compact, clean scene context for the Designer
    context_lines = [
        f'PHASE: {phase}',
        f'PROJECT: {project.get("title", "Untitled")} (id={project.get("id", "")}, look={project.get("look", "brushed")}, source={project.get("canvasSource", "crafted")})',
        f'FOCUS SCOPE: {json.dumps(scope)}',
        f'CURRENT ENTITIES ({len(entities)}):',
        json.dumps(entities, indent=1),
    ]
    if history:
        context_lines.append('RECENT CONVERSATION:')
        for h in history:
            context_lines.append(f'  {h.get("author", "Craig")}: {str(h.get("text", ""))[:300]}')
    context_lines.append(f'CRAIG\'S REQUEST: {message or "(see attached doodle / sketch)"}')
    if phase == 'review':
        context_lines.append(f'YOUR APPLIED PATCH: {json.dumps(prior_patch)}')
        if compile_error:
            context_lines.append(f'ENGINE COMPILER ERROR (your patch was rolled back): {compile_error}')
            context_lines.append('Fix the invalid field or escalate if the engine lacks that primitive.')
        else:
            context_lines.append('Look carefully at the 3 live motion frames attached below from @dotwork/particle-shapes. Confirm if the movement and composition match Craig\'s intent, or emit ONE refinement patch.')

    text_block = '\n'.join(context_lines)

    # Gather vision images (attached doodles/PDF pages + live canvas frames)
    images = []  # list of (label, mime, b64)
    for src in attached_sources[:4]:
        url = src.get('url') if isinstance(src, dict) else str(src)
        name = (src.get('name') if isinstance(src, dict) else 'Attached Source') or 'Attached Source'
        loaded = _parse_data_url(url) if isinstance(url, str) and url.startswith('data:') else _load_local_source_image(url)
        if loaded:
            images.append((f'Attached Source ({name})', loaded[0], loaded[1]))

    for fr in frames[:4]:
        parsed = _parse_data_url(fr.get('image') if isinstance(fr, dict) else '')
        if parsed:
            lbl = (fr.get('label') if isinstance(fr, dict) else 'Canvas frame') or 'Canvas frame'
            images.append((lbl, parsed[0], parsed[1]))

    try:
        if info['provider'] == 'anthropic':
            parts = [{'type': 'text', 'text': text_block}]
            for lbl, mime, b64 in images:
                parts.append({'type': 'text', 'text': f'[{lbl}]'})
                parts.append({
                    'type': 'image',
                    'source': {'type': 'base64', 'media_type': mime, 'data': b64},
                })
            raw_text = _call_anthropic(info['api_key'], info['model'], parts)
        else:
            parts = [{'text': text_block}]
            for lbl, mime, b64 in images:
                parts.append({'text': f'[{lbl}]'})
                parts.append({'inlineData': {'mimeType': mime, 'data': b64}})
            raw_text = _call_gemini(info['api_key'], info['model'], parts)

        result = _extract_json(raw_text)
    except urllib.error.HTTPError as exc:
        detail = ''
        try:
            detail = exc.read().decode('utf-8', 'ignore')[:400]
        except Exception:
            pass
        return {'ok': False, 'error': f'{info["provider"]} API HTTP {exc.code}: {detail}'}
    except Exception as exc:
        return {'ok': False, 'error': f'Designer error: {exc}'}

    # If the Designer emitted a Training Wheels escalation, persist it immediately (unless Pass 1 already logged one)!
    saved_escalation = None
    esc = result.get('escalation')
    if not payload.get('skipEscalation') and isinstance(esc, dict) and (esc.get('title') or esc.get('whyBlocked')):
        saved_escalation = add_escalation({
            'projectId': project.get('id'),
            'projectTitle': project.get('title'),
            'entityId': scope.get('entityId'),
            'title': esc.get('title') or 'Engine Rule Gap',
            'userRequest': message,
            'whyBlocked': esc.get('whyBlocked') or '',
            'currentRulesChecked': esc.get('currentRulesChecked') or [],
            'proposedRule': esc.get('proposedRule') or '',
            'images': [
                {'url': s.get('url'), 'name': s.get('name')}
                for s in attached_sources[:4]
                if isinstance(s, dict) and s.get('url')
            ],
        })

    # Optional entity regeneration (redraw selected entity as a fresh transparent RGBA layer)
    regenerated = None
    regen_req = result.get('regenerateEntity')
    if phase == 'act' and isinstance(regen_req, dict) and regen_req.get('prompt'):
        target_eid = str(regen_req.get('entityId') or scope.get('entityId') or '').strip()
        if target_eid:
            try:
                import layer_pipeline as layers_mod
                first_frame = ''
                if frames and isinstance(frames[0], dict):
                    first_frame = str(frames[0].get('image') or '')
                regen_res = layers_mod.regenerate_entity_layer(
                    prompt=str(regen_req.get('prompt') or ''),
                    entity_id=target_eid,
                    project_title=str(project.get('title') or ''),
                    scene_image_data_url=first_frame,
                )
                if regen_res.get('ok'):
                    regenerated = {
                        'entityId': target_eid,
                        'paintingName': regen_res['paintingName'],
                        'imageUrl': regen_res['imageUrl'],
                        'prompt': str(regen_req.get('prompt') or ''),
                        'provider': regen_res.get('provider', 'llm'),
                    }
            except Exception as regen_exc:
                result['reply'] = f"{result.get('reply') or ''} (Regeneration failed: {regen_exc})".strip()

    return {
        'ok': True,
        'provider': info['provider'],
        'model': info['model'],
        'phase': phase,
        'reply': str(result.get('reply') or '').strip() or 'Updated the scene.',
        'patch': result.get('patch') if isinstance(result.get('patch'), dict) else None,
        'regenerated': regenerated,
        'openVariations': result.get('openVariations') if isinstance(result.get('openVariations'), str) else None,
        'escalation': saved_escalation,
    }

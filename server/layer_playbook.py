#!/usr/bin/env python3
"""Dotwork — Living Studio Playbook (Material-Motion Grammar & Few-Shot Taste Memory).

Stores user-approved per-layer representation, depth, and animation recipes in gitignored
`data/layer-playbook.json`, paired with a curated baseline Material-Motion Grammar.
Every Stage 2 Vision Director call retrieves the closest matching recipes so Dotwork
genuinely learns the author's aesthetic taste over time without weight fine-tuning.
"""

from __future__ import annotations

import json
import re
import threading
import time
import uuid
from datetime import datetime, timezone
from pathlib import Path

import projects_store as store

REPO_ROOT = store.REPO_ROOT
DATA_DIR = store.WORKSPACE_DIR
PLAYBOOK_FILE = store.PLAYBOOK_FILE
_LOCK = threading.Lock()

VALID_ROLES = {
    'sky',
    'far_landscape',
    'ground',
    'grass',
    'water',
    'grounded_structure',
    'foliage',
    'subject',
    'glow',
    'atmosphere',
    'symbolic_primitive',
}

# Curated baseline Material-Motion Grammar (never contains personal data)
BASELINE_GRAMMAR: list[dict] = [
    {
        'id': 'base_sky',
        'role': 'sky',
        'layerLabel': 'Sunlit Dawn Sky & Clouds',
        'renderMode': 'plane',
        'depth': 0.52,
        'zRelief': 0.10,
        'stroke': 0.12,
        'brush': 0.40,
        'drift': [0.004, -0.0004],
        'flows': [{'kind': 'curl', 'far': 0.0032, 'grain': 0.85, 'duration': 22.0, 'gust': 0.05}],
        'note': 'Continuous painted base plane at far depth with ultra-slow horizontal cloud drift — zero dark gaps.',
        'isBaseline': True,
    },
    {
        'id': 'base_far_landscape',
        'role': 'far_landscape',
        'layerLabel': 'Distant Misty Mountains',
        'renderMode': 'plane',
        'depth': 0.30,
        'zRelief': 0.14,
        'stroke': 0.08,
        'brush': 0.32,
        'drift': [0.0, 0.0],
        'flows': [{'kind': 'curl', 'far': 0.0014, 'grain': 1.2, 'duration': 20.0, 'gust': 0.02}],
        'note': 'Calm painted distant ridge sitting far behind the foreground so parallax separation reads unmistakably.',
        'isBaseline': True,
    },
    {
        'id': 'base_ground',
        'role': 'ground',
        'layerLabel': 'Sunlit Grassy Hill',
        'renderMode': 'particles',
        'depth': -0.02,
        'zRelief': 0.28,
        'stroke': 0.20,
        'brush': 0.24,
        'flows': [{'kind': 'curl', 'far': 0.0034, 'grain': 2.6, 'duration': 9.5, 'gust': 0.14}],
        'note': 'Grounded sloped earth/turf with subtle tactile shimmer; shares foreground depth plane with tree roots.',
        'isBaseline': True,
    },
    {
        'id': 'base_grass',
        'role': 'grass',
        'layerLabel': 'Swaying Meadow Grass Blades',
        'renderMode': 'particles',
        'depth': -0.05,
        'zRelief': 0.24,
        'stroke': 0.52,
        'brush': 0.18,
        'flows': [
            {'kind': 'wave', 'far': 0.015, 'duration': 3.2, 'waves': 2.8, 'moves': 'across', 'along': 'across'},
            {'kind': 'curl', 'far': 0.011, 'grain': 4.1, 'duration': 3.0, 'gust': 0.46},
        ],
        'note': 'Lively wind-swept grass blades & wildflowers rippling across the ridge without warping the hill below.',
        'isBaseline': True,
    },
    {
        'id': 'base_water',
        'role': 'water',
        'layerLabel': 'Living Water Surface',
        'renderMode': 'particles',
        'depth': 0.04,
        'zRelief': 0.20,
        'stroke': 0.36,
        'brush': 0.24,
        'flows': [
            {'kind': 'swell', 'far': 0.011, 'duration': 5.2, 'waves': 2.2},
            {'kind': 'curl', 'far': 0.0055, 'grain': 2.6, 'duration': 7.0, 'gust': 0.18},
        ],
        'note': 'Deep-water Gerstner swell + organic surface shimmer.',
        'isBaseline': True,
    },
    {
        'id': 'base_trunk',
        'role': 'grounded_structure',
        'layerLabel': 'Gnarled Tree Trunk & Branches',
        'renderMode': 'particles',
        'depth': -0.14,
        'zRelief': 0.32,
        'stroke': 0.08,
        'brush': 0.19,
        'flows': [{'kind': 'curl', 'far': 0.0011, 'grain': 1.6, 'duration': 18.0, 'gust': 0.02}],
        'note': 'Rock-solid anchored sculptural bark positioned slightly forward inside the canopy so branches stay crisp.',
        'isBaseline': True,
    },
    {
        'id': 'base_foliage',
        'role': 'foliage',
        'layerLabel': 'Crimson & Gold Maple Canopy',
        'renderMode': 'particles',
        'depth': -0.11,
        'zRelief': 0.38,
        'stroke': 0.42,
        'brush': 0.21,
        'body': {'shape': 'hill', 'rise': 0.14},
        'swing': {'about': [0.25, 0.42], 'angle': 0.02, 'duration': 7.8},
        'flows': [
            {'kind': 'curl', 'far': 0.014, 'grain': 4.3, 'duration': 3.5, 'gust': 0.48},
            {'kind': 'wander', 'far': 0.0085, 'duration': 6.2, 'grain': 2.4, 'loose': 0.36},
        ],
        'hasAccents': True,
        'note': 'Lush volumetric canopy with vivid multi-frequency leaf flutter, subtle crown breeze, and drifting autumn leaves.',
        'isBaseline': True,
    },
]


def _read_raw() -> list[dict]:
    if not PLAYBOOK_FILE.exists():
        return []
    try:
        data = json.loads(PLAYBOOK_FILE.read_text('utf-8'))
        if isinstance(data, dict) and isinstance(data.get('entries'), list):
            return [e for e in data['entries'] if isinstance(e, dict)]
    except Exception:
        pass
    return []


def _write_raw(entries: list[dict]) -> None:
    DATA_DIR.mkdir(parents=True, exist_ok=True)
    tmp = PLAYBOOK_FILE.with_suffix('.json.tmp')
    payload = {'version': 1, 'entries': entries}
    tmp.write_text(json.dumps(payload, indent=2) + '\n', 'utf-8')
    tmp.replace(PLAYBOOK_FILE)


def list_playbook() -> dict:
    with _LOCK:
        entries = _read_raw()
    return {
        'ok': True,
        'entries': entries,
        'baseline': BASELINE_GRAMMAR,
    }


def save_playbook_entry(raw: dict) -> dict:
    if not isinstance(raw, dict):
        raise ValueError('expected playbook entry object')
    role = str(raw.get('role') or 'subject').strip().lower()
    if role not in VALID_ROLES:
        role = 'subject'
    render_mode = str(raw.get('renderMode') or 'particles').strip().lower()
    if render_mode not in ('plane', 'particles', 'primitive'):
        render_mode = 'particles'

    def _f(v, lo, hi, default):
        try:
            n = float(v)
            return round(max(lo, min(hi, n)), 4)
        except Exception:
            return default

    slug = re.sub(r'[^a-z0-9_]+', '_', str(raw.get('layerLabel') or role).lower()).strip('_')[:24] or role
    entry_id = str(raw.get('id') or '').strip() or f'pb_{slug}_{uuid.uuid4().hex[:6]}'
    entry = {
        'id': entry_id,
        'createdAt': datetime.now(timezone.utc).isoformat(),
        'projectTitle': str(raw.get('projectTitle') or '').strip()[:80],
        'layerId': str(raw.get('layerId') or slug).strip()[:40],
        'layerLabel': str(raw.get('layerLabel') or role.replace('_', ' ').title()).strip()[:48],
        'role': role,
        'renderMode': render_mode,
        'depth': _f(raw.get('depth', 0.0), -0.35, 0.60, 0.0),
        'zRelief': _f(raw.get('zRelief', 0.24), 0.04, 0.52, 0.24),
        'stroke': _f(raw.get('stroke', 0.20), 0.0, 0.65, 0.20),
        'brush': _f(raw.get('brush', 0.22), 0.08, 0.48, 0.22),
        'drift': raw.get('drift') if isinstance(raw.get('drift'), list) and len(raw['drift']) >= 2 else None,
        'flows': raw.get('flows') if isinstance(raw.get('flows'), list) else [],
        'swing': raw.get('swing') if isinstance(raw.get('swing'), dict) else None,
        'body': raw.get('body') if isinstance(raw.get('body'), dict) else None,
        'hasAccents': bool(raw.get('hasAccents', False)),
        'note': str(raw.get('note') or '').strip()[:220],
    }

    with _LOCK:
        entries = _read_raw()
        # Replace if same id or same (projectTitle, layerId) exists, else prepend most-recent-first
        entries = [
            e for e in entries
            if e.get('id') != entry['id']
            and not (
                entry['projectTitle']
                and e.get('projectTitle') == entry['projectTitle']
                and e.get('layerId') == entry['layerId']
            )
        ]
        entries.insert(0, entry)
        entries = entries[:64]
        _write_raw(entries)

    return {'ok': True, 'entry': entry, 'entries': entries}


def delete_playbook_entry(entry_id: str) -> dict:
    eid = str(entry_id or '').strip()
    if not eid:
        raise ValueError('missing id')
    with _LOCK:
        entries = _read_raw()
        kept = [e for e in entries if e.get('id') != eid]
        _write_raw(kept)
    return {'ok': True, 'removed': len(entries) - len(kept), 'entries': kept}


def retrieve_few_shot_block(roles: list[str], limit: int = 7) -> str:
    """Format the most relevant user-approved Playbook entries (prioritized over baseline)
    as concise few-shot taste memory for Stage 2 Vision Director prompts."""
    wanted = [str(r or '').lower() for r in roles if r]
    wanted_set = set(wanted)
    with _LOCK:
        user_entries = _read_raw()

    selected: list[dict] = []
    seen_roles: dict[str, int] = {}

    # 1. Exact role matches from user-approved Playbook (most recent first, up to 2 per role)
    for e in user_entries:
        r = str(e.get('role') or '').lower()
        if r in wanted_set and seen_roles.get(r, 0) < 2:
            selected.append(e)
            seen_roles[r] = seen_roles.get(r, 0) + 1
            if len(selected) >= limit:
                break

    # 2. Fill any remaining needed roles from curated Baseline Material-Motion Grammar
    if len(selected) < limit:
        for b in BASELINE_GRAMMAR:
            r = str(b.get('role') or '').lower()
            if r in wanted_set and seen_roles.get(r, 0) == 0:
                selected.append(b)
                seen_roles[r] = 1
                if len(selected) >= limit:
                    break

    if not selected:
        return ''

    lines = ['APPROVED STUDIO PLAYBOOK RECIPES (honor the author\'s preferred renderMode, depth & motion feel):']
    for item in selected:
        tag = 'BASELINE' if item.get('isBaseline') else f'AUTHOR APPROVED ({item.get("projectTitle") or "Studio"})'
        compact = {
            'role': item.get('role'),
            'renderMode': item.get('renderMode', 'particles'),
            'depth': item.get('depth'),
            'stroke': item.get('stroke'),
            'flows': item.get('flows'),
            **({'drift': item['drift']} if item.get('drift') else {}),
            **({'swing': item['swing']} if item.get('swing') else {}),
            **({'body': item['body']} if item.get('body') else {}),
        }
        lines.append(f'  - [{tag}] {item.get("layerLabel")}: {json.dumps(compact)} — {item.get("note", "")}')
    return '\n'.join(lines)

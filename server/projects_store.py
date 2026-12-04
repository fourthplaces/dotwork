#!/usr/bin/env python3
"""Shared local projects & workspace directory resolution for Dotwork Server.

All personal design files, project packs, custom saved projects, references,
studio state, notes, sources, and caches live inside a single gitignored
projects directory (`<repo>/projects` by default, overridable via
`DOTWORK_PROJECTS_DIR`).
"""
from __future__ import annotations

import json
import os
import re
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[1]
PROJECTS_DIR = Path(
    os.environ.get('DOTWORK_PROJECTS_DIR') or str(REPO_ROOT / 'projects')
).expanduser().resolve()

PACKS_DIR = PROJECTS_DIR / 'packs'
CUSTOM_DIR = PROJECTS_DIR / 'custom'
WORKSPACE_DIR = PROJECTS_DIR / '.workspace'

STUDIO_STATE_FILE = WORKSPACE_DIR / 'studio-state.json'
NOTES_FILE = WORKSPACE_DIR / 'gallery-notes.json'
SOURCES_DIR = WORKSPACE_DIR / 'studio-sources'
SOURCES_INDEX = SOURCES_DIR / 'index.json'
REFS_DIR = WORKSPACE_DIR / 'references'
LAYERED_DIR = WORKSPACE_DIR / 'layered-cache'
COREML_MODELS_DIR = WORKSPACE_DIR / 'coreml-models'
ESCALATIONS_FILE = WORKSPACE_DIR / 'escalations.json'
CONFIG_FILE = WORKSPACE_DIR / 'studio-config.json'
PLAYBOOK_FILE = WORKSPACE_DIR / 'layer-playbook.json'


def safe_slug(raw: str) -> str:
    slug = re.sub(r'[^a-zA-Z0-9._-]+', '-', (raw or '').strip()).strip('-').lower()
    return slug[:80] or 'untitled'


def list_project_packs() -> list[dict]:
    """Discover local project packs under `projects/packs/<id>/pack.json`."""
    packs: list[dict] = []
    if not PACKS_DIR.is_dir():
        return packs
    for entry in sorted(PACKS_DIR.iterdir(), key=lambda p: p.name.lower()):
        if not entry.is_dir() or entry.name.startswith('.'):
            continue
        manifest_path = entry / 'pack.json'
        if not manifest_path.is_file():
            continue
        try:
            meta = json.loads(manifest_path.read_text('utf-8'))
            if not isinstance(meta, dict):
                continue
        except Exception:
            continue
        pack_id = str(meta.get('id') or entry.name)
        catalog_rel = str(meta.get('catalogEntry') or 'catalog.js').lstrip('/')
        asset_base_rel = str(meta.get('assetBase') or '').lstrip('/')
        if asset_base_rel and not asset_base_rel.endswith('/'):
            asset_base_rel += '/'
        base_url = f'/projects/packs/{entry.name}/'
        img_to_canvas = entry / asset_base_rel / 'image-to-canvas.js'
        packs.append({
            'id': pack_id,
            'dirName': entry.name,
            'name': str(meta.get('name') or pack_id),
            'description': str(meta.get('description') or ''),
            'catalogUrl': f'{base_url}{catalog_rel}',
            'assetBaseUrl': f'{base_url}{asset_base_rel}',
            'imageToCanvasUrl': (
                f'{base_url}{asset_base_rel}image-to-canvas.js'
                if img_to_canvas.is_file()
                else None
            ),
        })
    return packs


def list_custom_project_files() -> list[dict]:
    """Read standalone `.dotwork.json` files from `projects/custom/`."""
    out: list[dict] = []
    if not CUSTOM_DIR.is_dir():
        return out
    for entry in sorted(CUSTOM_DIR.glob('*.dotwork.json'), key=lambda p: p.name.lower()):
        try:
            doc = json.loads(entry.read_text('utf-8'))
            if isinstance(doc, dict) and isinstance(doc.get('project'), dict):
                out.append({
                    'file': entry.name,
                    'url': f'/projects/custom/{entry.name}',
                    'project': doc['project'],
                    'overrides': doc.get('overrides'),
                    'renderBoard': doc.get('renderBoard'),
                })
        except Exception:
            continue
    return out


def sync_custom_project_files(
    custom_projects: list[dict],
    overrides: dict,
    render_boards: dict,
) -> None:
    """Mirror each custom project to its own portable `projects/custom/<slug>.dotwork.json` file."""
    CUSTOM_DIR.mkdir(parents=True, exist_ok=True)
    written: set[str] = set()
    for proj in custom_projects:
        if not isinstance(proj, dict):
            continue
        pid = str(proj.get('id') or '').strip()
        if not pid:
            continue
        fname = f'{safe_slug(pid)}.dotwork.json'
        written.add(fname)
        payload = {
            'version': 1,
            'project': proj,
            'overrides': overrides.get(pid),
            'renderBoard': render_boards.get(pid),
        }
        dest = CUSTOM_DIR / fname
        tmp = dest.with_suffix('.json.tmp')
        tmp.write_text(json.dumps(payload, indent=2) + '\n', 'utf-8')
        tmp.replace(dest)
    for existing in CUSTOM_DIR.glob('*.dotwork.json'):
        if existing.name not in written:
            try:
                existing.unlink()
            except Exception:
                pass

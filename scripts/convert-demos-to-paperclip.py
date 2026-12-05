#!/usr/bin/env python3
"""
Convert Dotwork render-module starters (libs/render-host/assets/modules/*) and
legacy .dotproj demos (~/Documents/Dotwork Projects/*.dotproj) to Paperclip (.pc).

Generates clean, valid `theme.pc` + `skin.pc` or `brushwork.pc` while preserving
all existing runtime assets (`assets/book.json`, `module.json`, shaders, previews).
"""
import glob
import json
import os
import re
import sys
import zipfile


def to_ident(raw: str, pascal: bool = False) -> str:
    parts = [p for p in re.split(r"[^a-zA-Z0-9]+", raw or "") if p]
    if not parts:
        return "Item" if pascal else "item"
    if pascal:
        out = "".join(p[0].upper() + p[1:] for p in parts)
    else:
        out = parts[0].lower() + "".join(p[0].upper() + p[1:] for p in parts[1:])
    if out[0].isdigit():
        out = ("V" if pascal else "v") + out
    # Avoid Paperclip reserved keywords
    if out in ("style", "variant", "component", "render", "prop", "token", "import", "public", "export", "target", "namespace", "transition", "trigger", "slot", "text", "true", "false", "as", "extends", "var"):
        out = out + "Item"
    return out


def esc_str(s: str) -> str:
    return str(s).replace("\\", "\\\\").replace('"', "'").replace("\n", " ")


def fmt_num(v) -> str:
    """Format a float/int cleanly without scientific notation (Paperclip lexer requires plain decimals)."""
    f = float(v)
    if abs(f) < 1e-5:
        return "0"
    if f == int(f):
        return str(int(f))
    s = f"{f:.5f}".rstrip("0").rstrip(".")
    return "0" if s in ("", "-0") else s


def collect_book_palette(book: dict) -> list[str]:
    colors: list[str] = []
    seen = set()

    def add(c):
        if isinstance(c, str) and re.match(r"^#[0-9a-fA-F]{6}([0-9a-fA-F]{2})?$", c.strip()):
            hx = c.strip().lower()[:7]
            if hx not in seen:
                seen.add(hx)
                colors.append(hx)

    for pv in (book.get("paintings") or {}).values():
        if isinstance(pv, dict):
            for c in pv.get("palette") or []:
                add(c)
    for ev in (book.get("entities") or {}).values():
        if isinstance(ev, dict):
            for fv in (ev.get("forms") or {}).values():
                if isinstance(fv, dict):
                    p = fv.get("painting")
                    if isinstance(p, dict):
                        for c in (p.get("colours") or p.get("palette") or []):
                            add(c)
    if not colors:
        colors = ["#f6f1e6", "#1d2230", "#c85a3a", "#4e7a9e", "#e8c47a"]
    return colors[:10]


def generate_theme_pc(title: str, colors: list[str]) -> str:
    names = ["ink", "deep", "accent", "warm", "far", "paper", "highlight", "mid", "shadow", "mist"]
    lines = [
        "target any",
        "",
        f"// Theme tokens extracted for {esc_str(title)}",
    ]
    for i, hx in enumerate(colors):
        tok = names[i] if i < len(names) else f"swatch{i + 1}"
        lines.append(f"public token {tok} {hx}")
    lines.append("")
    return "\n".join(lines)


def generate_brushwork_pc(title: str, book: dict) -> tuple[str, str]:
    colors = collect_book_palette(book)
    theme_pc = generate_theme_pc(title, colors)
    entities = book.get("entities") or {}
    scenes = book.get("scenes") or []

    comp_blocks: list[str] = []
    entity_comp_map: dict[str, str] = {}
    used_comp_names: set[str] = set()

    for ek, ev in entities.items():
        if not isinstance(ev, dict):
            continue
        base_name = to_ident(ev.get("label") or ek, pascal=True)
        comp_name = base_name
        n = 2
        while comp_name in used_comp_names:
            comp_name = f"{base_name}{n}"
            n += 1
        used_comp_names.add(comp_name)
        entity_comp_map[ek] = comp_name

        forms = ev.get("forms") or {}
        form_keys = [k for k in forms.keys() if isinstance(k, str)]
        first_form = forms.get(form_keys[0], {}) if form_keys else {}
        painting_ref = first_form.get("painting")
        kind = "painting"
        if isinstance(painting_ref, dict) and isinstance(painting_ref.get("shape"), str):
            kind = painting_ref["shape"]

        variant_lines = []
        for fk in form_keys[1:]:
            variant_lines.append(f"  variant {to_ident(fk)}")

        attrs = [f'kind: "{esc_str(kind)}"']
        if isinstance(painting_ref, str):
            attrs.append(f'painting: "{esc_str(painting_ref)}"')
        if isinstance(ev.get("dots"), (int, float)):
            attrs.append(f"dots: {int(ev['dots'])}")

        body_lines = []
        if isinstance(ev.get("density"), (int, float)):
            body_lines.append(f"    style {{ density: {fmt_num(ev['density'])} }}")
        for fl in (first_form.get("flows") or []):
            if isinstance(fl, dict) and isinstance(fl.get("kind"), str):
                fargs = [f'kind: "{esc_str(fl["kind"])}"']
                if isinstance(fl.get("duration"), (int, float)):
                    fargs.append(f"duration: {fmt_num(fl['duration'])}")
                if isinstance(fl.get("far"), (int, float)):
                    fargs.append(f"far: {fmt_num(fl['far'])}")
                body_lines.append(f"    Flow({', '.join(fargs)})")

        block = [f"public component {comp_name} {{"]
        block.extend(variant_lines)
        if variant_lines:
            block.append("")
        if body_lines:
            block.append(f"  render Entity({', '.join(attrs)}) {{")
            block.extend(body_lines)
            block.append("  }")
        else:
            block.append(f"  render Entity({', '.join(attrs)})")
        block.append("}")
        comp_blocks.append("\n".join(block))

    scene_blocks: list[str] = []
    for idx, sc in enumerate(scenes):
        if not isinstance(sc, dict):
            continue
        sc_name = sc.get("name") or f"Scene {idx + 1}"
        sc_id = to_ident(sc_name) if sc.get("name") else f"scene{idx + 1}"
        if sc_id in ("scene", "book"):
            sc_id = f"{sc_id}{idx + 1}"
        holds = sc.get("holds") or {}
        hold_lines = []
        for hk, hv in holds.items():
            cname = entity_comp_map.get(hk)
            if not cname:
                continue
            inst = to_ident(hk)
            hargs = []
            if isinstance(hv, dict):
                at = hv.get("at")
                if isinstance(at, list) and len(at) >= 2 and all(isinstance(v, (int, float)) for v in at[:2]):
                    hargs.append(f"at: [{fmt_num(at[0])}, {fmt_num(at[1])}]")
                if isinstance(hv.get("size"), (int, float)):
                    hargs.append(f"size: {fmt_num(hv['size'])}")
            args_str = f"({', '.join(hargs)})" if hargs else ""
            hold_lines.append(f"      {cname} {inst}{args_str}")
        if hold_lines:
            scene_blocks.append(
                f'    Scene {sc_id}(name: "{esc_str(sc_name)}") {{\n'
                + "\n".join(hold_lines)
                + "\n    }"
            )
        else:
            scene_blocks.append(f'    Scene {sc_id}(name: "{esc_str(sc_name)}")')

    book_comp_name = to_ident(title, pascal=True)
    if book_comp_name in used_comp_names:
        book_comp_name += "Book"

    pc_lines = [
        "target dotwork/brushwork",
        "",
        'import "./theme.pc" as theme',
        "",
        *comp_blocks,
        "",
        f"public component {book_comp_name} {{",
        f'  render Book(name: "{esc_str(title)}") {{',
        *scene_blocks,
        "  }",
        "}",
        "",
    ]
    return theme_pc, "\n".join(pc_lines)


def generate_skin_pc(mod_id: str, mod: dict) -> tuple[str, str]:
    title = mod.get("label") or mod.get("title") or mod_id
    params = mod.get("params") or []
    presets = mod.get("presets") or {}

    color_tokens: list[tuple[str, str]] = []
    param_color_tok: dict[str, str] = {}
    used_tok: set[str] = set()
    for p in params:
        if p.get("type") == "color" and isinstance(p.get("default"), str):
            hx = p["default"].strip()
            if re.match(r"^#[0-9a-fA-F]{6}$", hx):
                tname = to_ident(p["id"])
                while tname in used_tok:
                    tname += "C"
                used_tok.add(tname)
                color_tokens.append((tname, hx))
                param_color_tok[p["id"]] = tname

    theme_lines = ["target any", "", f"// Theme tokens for {esc_str(title)}"]
    if not color_tokens:
        theme_lines.append("public token ink #1c2030")
        theme_lines.append("public token paper #f6f2e8")
    else:
        for tname, hx in color_tokens:
            theme_lines.append(f"public token {tname} {hx}")
    theme_lines.append("")
    theme_pc = "\n".join(theme_lines)

    comp_name = to_ident(title, pascal=True)
    lines = [
        "target dotwork/skin",
        "",
        'import "./theme.pc" as theme',
        "",
        "/**",
        f" * {esc_str(mod.get('description') or title)}",
        f' * @id("{esc_str(mod_id)}")',
        f' * @label("{esc_str(title)}")',
        " */",
        f"public component {comp_name} {{",
    ]

    # Group params by group name -> clean Paperclip namespaces
    groups: dict[str, list[dict]] = {}
    for p in params:
        g = to_ident(p.get("group") or "main")
        groups.setdefault(g, []).append(p)

    prop_path_by_id: dict[str, str] = {}
    for gname, plist in groups.items():
        lines.append(f"  namespace {gname} {{")
        used_props: set[str] = set()
        for p in plist:
            pid = p["id"]
            pname = to_ident(pid)
            while pname in used_props:
                pname += "Val"
            used_props.add(pname)
            prop_path_by_id[pid] = f"{gname}.{pname}"
            ptype = p.get("type")
            default_val = p.get("default")
            meta = []
            if pname != pid:
                meta.append(f'bind: "{esc_str(pid)}"')
            if p.get("label"):
                meta.append(f'label: "{esc_str(p["label"])}"')
            if ptype == "number":
                lo = p.get("min", 0)
                hi = p.get("max", 1)
                meta.append(f"range: {lo}..{hi}")
                if p.get("step") is not None:
                    meta.append(f"step: {p['step']}")
                press = p.get("press") or {}
                if isinstance(press, dict) and press.get("min") is not None and press.get("max") is not None:
                    meta.append(f"sweet: {press['min']}..{press['max']}")
                if p.get("hidden"):
                    meta.append("hidden: true")
                val_expr = str(default_val if default_val is not None else lo)
                lines.append(f"    prop {pname} = {val_expr} {{ {', '.join(meta)} }}")
            elif ptype == "color":
                if pid in param_color_tok:
                    val_expr = f"var(theme.{param_color_tok[pid]})"
                else:
                    val_expr = str(default_val or "#ecebe6")
                if p.get("role"):
                    meta.append(f"role: {to_ident(p['role'])}")
                lines.append(f"    prop {pname} = {val_expr} {{ {', '.join(meta)} }}")
            elif ptype == "seed":
                sval = esc_str(default_val or mod_id)
                lines.append(f'    prop {pname}: seed = "{sval}" {{ {", ".join(meta)} }}')
            elif ptype in ("boolean", "bool"):
                bval = "true" if default_val else "false"
                lines.append(f"    prop {pname} = {bval} {{ {', '.join(meta)} }}")
            else:
                sval = esc_str(default_val if default_val is not None else "")
                lines.append(f'    prop {pname} = "{sval}" {{ {", ".join(meta)} }}')
        lines.append("  }")
        lines.append("")

    preset_entries = list(presets.items()) if isinstance(presets, dict) else []
    variant_names: list[tuple[str, str, dict]] = []
    for raw_pid, pval in preset_entries[1:]:
        vname = to_ident(raw_pid)
        variant_names.append((raw_pid, vname, pval if isinstance(pval, dict) else {}))
        lines.append(f"  variant {vname}")
    if variant_names:
        lines.append("")

    # Resolve primary shader entry if present
    entry = "shaders/shader.wgsl"
    for candidate in ("shaders/shader.wgsl", f"shaders/{mod_id.replace('-wgsl', '')}.wgsl"):
        if os.path.exists(os.path.join("libs/render-host/assets/modules", mod_id, candidate)):
            entry = candidate
            break
    shader_glob = sorted(glob.glob(os.path.join("libs/render-host/assets/modules", mod_id, "shaders/*.wgsl")))
    if shader_glob:
        entry = os.path.relpath(shader_glob[0], os.path.join("libs/render-host/assets/modules", mod_id))

    temporal = "static" if mod.get("temporal") in (False, "static", "clockless") else "continuous"
    lines.append(f"  render Skin(temporal: {temporal}, mixSpace: oklab) {{")
    for _, vname, pval in variant_names:
        vals = pval.get("values") or {}
        overrides = []
        for k, v in vals.items():
            ppath = prop_path_by_id.get(k)
            if not ppath:
                continue
            if isinstance(v, bool):
                overrides.append(f"      {ppath}: {'true' if v else 'false'}")
            elif isinstance(v, (int, float)):
                overrides.append(f"      {ppath}: {v}")
            elif isinstance(v, str) and re.match(r"^#[0-9a-fA-F]{6}$", v):
                overrides.append(f"      {ppath}: {v}")
            elif isinstance(v, str):
                overrides.append(f'      {ppath}: "{esc_str(v)}"')
        if overrides:
            lines.append(f"    style variant {vname} {{")
            lines.extend(overrides)
            lines.append("    }")
    lines.append(f'    Pass main(kind: wgsl, entry: "{esc_str(entry)}")')
    lines.append("  }")
    lines.append("}")
    lines.append("")
    return theme_pc, "\n".join(lines)


def convert_render_modules() -> int:
    count = 0
    for mod_dir in sorted(glob.glob("libs/render-host/assets/modules/*")):
        if not os.path.isdir(mod_dir):
            continue
        mod_json = os.path.join(mod_dir, "module.json")
        if not os.path.exists(mod_json):
            continue
        mod_id = os.path.basename(mod_dir)
        mod = json.load(open(mod_json, "r", encoding="utf-8"))
        theme_pc, skin_pc = generate_skin_pc(mod_id, mod)
        with open(os.path.join(mod_dir, "theme.pc"), "w", encoding="utf-8") as f:
            f.write(theme_pc)
        with open(os.path.join(mod_dir, "skin.pc"), "w", encoding="utf-8") as f:
            f.write(skin_pc)
        count += 1
        print(f"  [module] {mod_id} -> theme.pc + skin.pc")
    return count


def convert_gallery_dotprojs(refresh_generated: bool = False) -> int:
    projects_dir = os.path.expanduser("~/Documents/Dotwork Projects")
    if not os.path.isdir(projects_dir):
        return 0
    count = 0
    for path in sorted(glob.glob(os.path.join(projects_dir, "*.dotproj"))):
        if os.path.isdir(path):
            continue
        with zipfile.ZipFile(path, "r") as z:
            names = z.namelist()
            existing_pcs = [n for n in names if n.endswith(".pc")]
            if existing_pcs:
                if not refresh_generated:
                    continue
                theme_bytes = z.read("pc/theme.pc") if "pc/theme.pc" in names else b""
                theme_txt = theme_bytes.decode("utf-8", errors="ignore")
                if "// Theme tokens extracted for " not in theme_txt and "// Theme tokens for " not in theme_txt:
                    continue
            entries = {n: z.read(n) for n in names}

        proj = json.loads(entries["project.json"]) if "project.json" in entries else {}
        title = proj.get("title") or os.path.splitext(os.path.basename(path))[0]

        if "assets/book.json" in entries or proj.get("engine") == "particle":
            book = json.loads(entries["assets/book.json"]) if "assets/book.json" in entries else {
                "title": title,
                "entities": {
                    "orbs": {"label": title, "dots": 4800, "forms": {"main": {"painting": {"shape": "flock", "colours": ["#f6f1e6", "#1d2230", "#c85a3a", "#e8c47a"]}}}},
                },
                "scenes": [{"name": title, "holds": {"orbs": {"at": [0, 0], "size": 0.9}}}],
            }
            theme_pc, bw_pc = generate_brushwork_pc(title, book)
            entries.pop("pc/skin.pc", None)
            entries["pc/theme.pc"] = theme_pc.encode("utf-8")
            entries["pc/brushwork.pc"] = bw_pc.encode("utf-8")
            proj["pcEntries"] = [
                {"id": "theme", "path": "theme.pc", "target": "any", "label": "Theme Tokens", "active": False},
                {"id": "brushwork", "path": "brushwork.pc", "target": "dotwork/brushwork", "label": title, "active": True},
            ]
            proj["engine"] = "particle"
            proj.pop("renderModuleId", None)
        else:
            # Skin / render-module starter (e.g. currents-starter, untitled-30)
            mod_id = proj.get("renderModuleId") or "currents-wgsl"
            mod_path = os.path.join("libs/render-host/assets/modules", mod_id, "module.json")
            if os.path.exists(mod_path):
                mod = json.load(open(mod_path, "r", encoding="utf-8"))
                theme_pc, skin_pc = generate_skin_pc(mod_id, mod)
            else:
                theme_pc = generate_theme_pc(title, ["#1c2030", "#f6f2e8", "#e25232"])
                skin_pc = f'target dotwork/skin\n\nimport "./theme.pc" as theme\n\npublic component {to_ident(title, True)} {{\n  render Skin(temporal: continuous, mixSpace: oklab) {{\n    Pass main(kind: wgsl, entry: "shaders/shader.wgsl")\n  }}\n}}\n'
            entries["pc/theme.pc"] = theme_pc.encode("utf-8")
            entries["pc/skin.pc"] = skin_pc.encode("utf-8")
            proj["pcEntries"] = [
                {"id": "theme", "path": "theme.pc", "target": "any", "label": "Theme Tokens", "active": False},
                {"id": "skin", "path": "skin.pc", "target": "dotwork/skin", "label": title, "active": True},
            ]
            proj.setdefault("engine", "render-module")
            proj.setdefault("renderModuleId", mod_id)

        entries["project.json"] = json.dumps(proj, indent=2).encode("utf-8")
        tmp_path = f"{path}.{os.getpid()}.tmp"
        with zipfile.ZipFile(tmp_path, "w", compression=zipfile.ZIP_DEFLATED) as zout:
            for k, v in entries.items():
                zout.writestr(k, v)
        os.replace(tmp_path, path)
        count += 1
        print(f"  [dotproj] {os.path.basename(path)} -> {[e['path'] for e in proj['pcEntries']]}")
    return count


if __name__ == "__main__":
    refresh = "--refresh-generated" in sys.argv
    m = convert_render_modules()
    d = convert_gallery_dotprojs(refresh_generated=refresh)
    print(f"Converted {m} render modules and {d} gallery .dotproj projects to Paperclip (.pc).")

# `binding.evidence.v1` — Frozen Producer/Consumer Contract

> **Status:** Frozen for Wave 4 (`paperclip-mount` / `.pcm` -> `airail-core`)
> **Producer:** `paperclip-mount` (sibling crate in `dotwork`, or any external UI binding compiler)
> **Consumer:** `airail-core` (`checker::check_rail`)

---

## 1. Purpose

`binding.evidence.v1` decouples UI binding code generation (`.pcm`, React/Direct-DOM/SwiftUI/Compose) from architecture & information-flow verification (`app.rail`). Air Rail never parses `.pc` or `.pcm` syntax directly; it consumes `binding.evidence.v1` JSON emitted alongside compiled bindings and enforces secret classification, taint sinks, wildcard-to-privileged bans, completeness, and input freshness.

---

## 2. Canonical JSON Schema

```json
{
  "schema": "binding.evidence.v1",
  "producer": "paperclip-mount",
  "component": "SettingsPanel",
  "target": "react",
  "complete": true,
  "provenance": {
    "inputs": [
      {
        "path": "ui/SettingsPanel.pcm",
        "sha256": "sha256:<64-lowercase-hex>"
      },
      {
        "path": "ui/SettingsPanel.pc",
        "sha256": "sha256:<64-lowercase-hex>"
      }
    ]
  },
  "edges": [
    {
      "from": "settings.ui.displayName",
      "to": "SettingsPanel.title",
      "kind": "prop",
      "transforms": ["trimLabel"],
      "extern_adapter": "@fourthplaces/prism-ui/Text",
      "wildcard": true,
      "wildcard_pattern": "bind ui.*",
      "privileged": false,
      "sink": null,
      "declassified": false
    }
  ]
}
```

### Top-Level Fields

| Field | Type | Closed-Mode Requirement | Meaning |
| :--- | :--- | :--- | :--- |
| `schema` | `string` | **Required** (`"binding.evidence.v1"`) | Schema version tag; mismatch emits `RAIL-MANIFEST-SCHEMA`. |
| `producer` | `string` | Recommended (`"paperclip-mount"`) | Producer tool identifier for audit provenance. |
| `component` | `string` | **Required** | Root UI component bound by this evidence file. |
| `target` | `string` | Optional (`"react" \| "dom" \| "swiftui" \| "compose"`) | Target backend for which bindings were emitted. |
| `complete` | `bool` | **Required (`true`)** | Must be `true` in `mode: closed`; missing or `false` emits `RAIL-BINDING-INCOMPLETE` (exit 3). |
| `provenance.inputs` | `array<{path, sha256}>` | **Required (non-empty)** | Every `.pcm` and `.pc` source file hashed at emission time; verified against disk in closed mode (`RAIL-PROVENANCE-STALE`). `..` path traversal rejected. |
| `edges` | `array<Edge>` | **Required** | Every expanded dataflow and signal edge (including every expanded wildcard edge). Missing `edges` emits `RAIL-BINDING-INCOMPLETE`. |

### Edge Object Fields

| Field | Type | Requirement | Meaning |
| :--- | :--- | :--- | :--- |
| `from` | `string` | **Required (non-empty)** | Source path (view field, machine state, or UI signal name). |
| `to` | `string` | **Required (non-empty)** | Destination port, command/fact name, or sink target. |
| `kind` | `string` | Optional (`"prop" \| "signal" \| "text" \| "attr" \| "slot"`) | Binding edge category. |
| `transforms` | `string[]` | Optional | Pure presenter/formatting helpers applied along the edge. |
| `extern_adapter` | `string` | Optional | Third-party adapter identifier (e.g., `"@fourthplaces/prism-ui/Button"`). |
| `wildcard` | `bool` | Default `false` | `true` if expanded from a wildcard rule (`bind ui.*`, `on * -> *`). |
| `wildcard_pattern` | `string` | Recommended when `wildcard: true` | Original wildcard pattern for reviewer diff attribution. |
| `privileged` | `bool` | Default `false` | `true` if `to` invokes a privileged/irreversible command. |
| `sink` | `string \| null` | Optional | Dangerous sink tag: `"raw_html"`, `"inner_html"`, `"unsafe_html"`, `"eval"`, `"url_href"`, `"log"`, `"error"`, or `"telemetry"`. |
| `declassified` | `bool` | Default `false` | Explicit reviewer-visible declassification marker (exempts `RAIL-TAINT-UI-SINK`, never exempts `RAIL-SECRET-UI`). |

---

## 3. Exact Diagnostic Identifiers (Implemented in `airail-core/src/checker.rs`)

| Code | Outcome | Condition |
| :--- | :--- | :--- |
| `RAIL-MANIFEST-SCHEMA` | `FAIL` (exit 1) | `schema != "binding.evidence.v1"`. |
| `RAIL-BINDING-INCOMPLETE` | `INCOMPLETE` (exit 3) | In closed mode: `complete != true`, missing/empty `component`, missing/empty `provenance.inputs`, missing `edges`, edge with empty `from`/`to`, non-string `transforms`, or (under `--require-binding-evidence` / when `--binding` is supplied) any declared `mount` missing matching non-empty evidence. |
| `RAIL-PROVENANCE-STALE` | `INCOMPLETE` (exit 3) | Any `provenance.inputs[]` entry missing non-empty `path` or `sha256`, changed on disk, missing, or using `..` traversal. |
| `RAIL-WILDCARD-PRIVILEGED` | `FAIL` (exit 1) | Any edge has `wildcard: true && privileged: true`. |
| `RAIL-TAINT-UI-SINK` | `FAIL` (exit 1) | Any untrusted `taint` source flows into a dangerous `sink` without `declassified: true`. |
| `RAIL-SECRET-UI` | `FAIL` (exit 1) | Any `classify secret` source flows across any UI binding edge. |

---

## 4. Compatibility & Evolution Rules

1. Additive optional fields on `Edge` or top-level objects are backward-compatible within `binding.evidence.v1`.
2. Breaking changes to required fields or semantics MUST increment the schema tag to `binding.evidence.v2` with dual-read support during migration.
3. Producers MUST expand wildcards into concrete `edges[]` entries before emitting `binding.evidence.v1`; unexpanded wildcards MUST set `complete: false`.

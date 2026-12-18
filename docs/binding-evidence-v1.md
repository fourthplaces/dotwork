# `binding.evidence.v1` — Frozen Producer/Consumer Contract

> **Status:** Frozen for Wave 4 (`paperclip-mount` / `.pcm` -> `airail-core`)
> **Producer:** `paperclip-mount` (sibling crate in `dotwork`, or any external UI binding compiler)
> **Consumer:** `airail-core` (`checker::check_rail`)

---

## 1. Purpose

`binding.evidence.v1` decouples UI binding code generation (`.pcm`, React/Direct-DOM/SwiftUI/Compose) from architecture & information-flow verification (`app.rail`). Air Rail never parses `.pc` or `.pcm` syntax directly; it consumes `binding.evidence.v1` JSON emitted alongside compiled bindings and independently enforces secret classification, taint sinks, wildcard-to-privileged bans, per-document & per-instance `RAIL-DEAD-CONTROL`, endpoint/fact integrity, completeness, and input freshness.

> **Strict Policy Boundary:** `binding.evidence.v1` is **factual dataflow evidence only**. Producers MUST NOT emit a self-authorizing `declassified` boolean; Air Rail ignores any producer-supplied `declassified` field and enforces taint/secret policy independently.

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
        "path": "manifests/ui.manifest.v1.json",
        "sha256": "sha256:<64-lowercase-hex>"
      },
      {
        "path": "manifests/machine.manifest.v1.json",
        "sha256": "sha256:<64-lowercase-hex>"
      }
    ]
  },
  "mounted_instances": [
    {
      "instance": "SettingsPanel",
      "component": "SettingsPanel"
    }
  ],
  "edges": [
    {
      "instance": "SettingsPanel",
      "from": "settings.ui.displayName",
      "to": "SettingsPanel.title",
      "kind": "prop",
      "transforms": ["trimLabel"],
      "extern_adapter": "@fourthplaces/prism-ui/Text",
      "wildcard": true,
      "wildcard_pattern": "bind ui.*",
      "privileged": false,
      "sink": null
    }
  ]
}
```

### Top-Level Fields

| Field | Type | Closed-Mode Requirement | Meaning |
| :--- | :--- | :--- | :--- |
| `schema` | `string` | **Required** (`"binding.evidence.v1"`) | Schema version tag; mismatch emits `RAIL-MANIFEST-SCHEMA`. |
| `producer` | `string` | Recommended (`"paperclip-mount"`) | Producer tool identifier for audit provenance. |
| `component` | `string` | **Required** | Authoritative root UI component bound by this evidence file. |
| `target` | `string` | Optional (`"react" \| "dom" \| "swiftui" \| "compose"`) | Target backend for which bindings were emitted (`<Component>.<target>.binding.evidence.v1.json`). |
| `complete` | `bool` | **Required (`true`)** | Must be `true` in `mode: closed`; emitted as `true` ONLY when resolved against source-backed `ui.manifest.v1` + `machine.manifest.v1` bytes hashed into `provenance.inputs`. |
| `provenance.inputs` | `array<{path, sha256}>` | **Required (non-empty)** | Every `.pcm` and manifest source file hashed at emission time; verified against disk in closed mode (`RAIL-PROVENANCE-STALE`). `..` path traversal rejected. |
| `mounted_instances` | `array<{instance, component}>` | Recommended (mandatory for nested/repeated mounts) | Unique mounted component instances (root, `when`, `each`, `match`) verified independently per document so nested children cannot skip required signals. Duplicate or root-conflicting instances fail `RAIL-MOUNT-UI`. |
| `edges` | `array<Edge>` | **Required** | Every expanded dataflow and signal edge (including every expanded wildcard edge). Missing `edges` emits `RAIL-BINDING-INCOMPLETE`. |

### Edge Object Fields

| Field | Type | Requirement | Meaning |
| :--- | :--- | :--- | :--- |
| `instance` | `string` | Recommended (required when `mounted_instances` is present) | Mounted component instance identifier matching an entry in `mounted_instances`. |
| `from` | `string` | **Required (non-empty)** | Canonical source path (context-qualified view/row field, or `<Component>.<signal>` for signal edges). |
| `to` | `string` | **Required (non-empty)** | Destination `<Component>.<port>` (or `<context>.<fact>` for signal edges). |
| `kind` | `string` | Optional (`"prop" \| "signal" \| "signal_arg" \| "slot" \| "extern"`) | Binding edge category. Air Rail enforces kind-matching for `RAIL-DEAD-CONTROL` (a `prop`/`extern`/`slot` edge never satisfies a required `signal`). |
| `transforms` | `string[]` | Optional | Pure presenter/formatting helpers applied along the edge (factual evidence only). |
| `extern_adapter` | `string` | Optional | Third-party adapter identifier (e.g., `"@fourthplaces/prism-ui/Button"`). |
| `wildcard` | `bool` | Default `false` | `true` if expanded from a wildcard rule (`bind ui.*`, `on * -> *`). |
| `wildcard_pattern` | `string` | Recommended when `wildcard: true` | Original wildcard pattern for reviewer diff attribution. |
| `privileged` | `bool` | Default `false` | `true` if `to` invokes a privileged/irreversible command. |
| `sink` | `string \| null` | Optional | Dangerous sink tag: `"raw_html"`, `"inner_html"`, `"unsafe_html"`, `"eval"`, `"url_href"`, `"log"`, `"error"`, or `"telemetry"`. |

---

## 3. Exact Diagnostic Identifiers (Implemented in `airail-core/src/checker.rs`)

| Code | Outcome | Condition |
| :--- | :--- | :--- |
| `RAIL-MANIFEST-SCHEMA` | `FAIL` (exit 1) | `schema != "binding.evidence.v1"`. |
| `RAIL-BINDING-INCOMPLETE` | `INCOMPLETE` (exit 3) | In closed mode: `complete != true`, missing/empty `component`, missing/empty `provenance.inputs`, missing `edges`, malformed `mounted_instances`, empty usable `--ui` components or `--machine` contexts, missing evidence under `--require-binding-evidence`, or any inline `mount` missing matching non-empty evidence. |
| `RAIL-PROVENANCE-STALE` | `INCOMPLETE` (exit 3) | Any `provenance.inputs[]` entry missing non-empty `path` or `sha256`, changed on disk, missing, or using `..` traversal. |
| `RAIL-MOUNT-UI` | `FAIL` (exit 1) | Root or nested instance component not found in `ui.manifest.v1`, duplicate/conflicting `mounted_instances`, undeclared edge instance, or edge endpoint component mismatching its declared instance. |
| `RAIL-MOUNT-EVENT` | `FAIL` (exit 1) | Signal edge targets a fact not declared in `machine.manifest.v1`. |
| `RAIL-DEAD-CONTROL` | `FAIL` (exit 1) | Required interactive port on any mounted instance is not wired by an edge of the matching `kind` within the same evidence document (verified strictly per document; partial React + DOM docs never union into a PASS). |
| `RAIL-WILDCARD-PRIVILEGED` | `FAIL` (exit 1) | Any edge has `wildcard: true && privileged: true`. |
| `RAIL-TAINT-UI-SINK` | `FAIL` (exit 1) | Any untrusted `taint` source flows into a dangerous `sink` (producer-supplied `declassified: true` is ignored). |
| `RAIL-SECRET-UI` | `FAIL` (exit 1) | Any `classify secret` source flows across any UI binding edge. |

---

## 4. Compatibility & Evolution Rules

1. Additive optional fields on `Edge` or top-level objects are backward-compatible within `binding.evidence.v1`.
2. Breaking changes to required fields or semantics MUST increment the schema tag to `binding.evidence.v2` with dual-read support during migration.
3. Producers MUST expand wildcards into concrete `edges[]` entries before emitting `binding.evidence.v1`; unexpanded wildcards or unverified manifest inputs MUST set `complete: false`.

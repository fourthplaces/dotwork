# Ticket: Future Verification Ideas (Rattle / Cinch / Chelis Synthesis)

> **Status:** Parked for post-Wave 5 exploration
> **Sources:**
> - Anthropic Rattle (`https://github.com/anthropics/rattle`) & HN #50953345
> - Ian Duncan's Cinch (`https://www.iankduncan.com/engineering/2026-11-24-introducing-cinch`, Parts 1–6)
> - Chelis (`https://github.com/Chelis-Lang/chelis`, `proving.md` & `opaque-invariants.md`)

## Strategic Positioning (Validated)
- Keep our **polyglot exoskeleton** model (Airlock + Air Rail + Tinkertank + Paperclip/PCM over existing TS/React/Prism, Direct-DOM, Swift/Metal, Kotlin, Rust) rather than building a greenfield general-purpose PL.
- Keep our **two-layer / SRP split** (human-reviewable spec/contract DSLs linked to target code via canonical JSON manifests) and keep the root of trust (`airail-core`, `Airlock`, `paperclip-mount` code<->evidence correspondence) minimal and auditable.

## Concrete Ideas to Evaluate After Unblocking Current Projects

1. **Machine-Readable Epistemic Honesty (from Chelis `proving.md`):**
   - Emit `{ method, qualifiers }` on every check result in `rail check --json` and `machine verify --json` (e.g., `method: "bounded_bfs"`, `qualifiers: ["bounded_depth", "pure_helpers_unverified"]` vs `method: "exact_static_graph"`, `qualifiers: []`).
   - Add `--capabilities` JSON output to `rail` and `machine` so agents and CI can inspect active verifiers without guessing.

2. **Relational `meta` Fact Catalog (from Cinch Part 2):**
   - Treat `ui.manifest.v1` + `machine.manifest.v1` + `binding.evidence.v1` + `workspace.evidence.v1` as one monotonic relational fact database (`rail meta` queries) so custom `always` laws and architectural walls can be authored declaratively instead of hand-coding Rust/JS regex rules.

3. **Typed Mutation Testing on `.machine` (from Cinch Part 3):**
   - Mutate guards/transitions in `.machine` contexts and verify that declared `always` invariants and tests actually fail, catching vacuous invariants.

4. **`@opaque` Types With Producer Obligations (from Chelis `opaque-invariants.md`):**
   - Formalize module-private constructors + checked invariants on domain types (like `VerifiedTenant` in Airlock or bounded values in Tinkertank `.machine`).

5. **Typed Live State Upgrades (from Cinch Part 6):**
   - Static schema-evolution checks across `.machine` / `DurableGate` state versions (`v1 -> v2`) for hot reload and persisted durable workflows.

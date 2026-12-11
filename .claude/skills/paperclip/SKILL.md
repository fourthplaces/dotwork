---
name: paperclip
description: Author, scaffold, and verify Paperclip (`.pc`) multi-target UI files with zero cascade bugs and 100% token adherence. Activate whenever reading, creating, or editing `.pc` files or UI components in this repo.
---

# Paperclip UI Authoring

Read `.dotwork/AGENT.md` first for this workspace's live tokens, shared styles, components, active targets, and Paperclip v2 syntax card.

## Required Loop
1. Reuse existing tokens and components listed in `.dotwork/AGENT.md` (run `dotwork add <primitive>` or MCP `dotwork_kit` for standard accessible primitives).
2. After every `.pc` edit, run `dotwork verify --fix --json <file.pc>` (or call MCP `dotwork_verify` with `autoFix: true`) until `valid: true`.
3. Re-run `dotwork agent sync` after adding new public tokens or components so `.dotwork/AGENT.md` stays fresh.

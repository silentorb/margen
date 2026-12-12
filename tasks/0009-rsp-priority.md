---
id: 9
title: Give RSP nodes priority, bend weak connections and drop weak rooms
status: in-progress
area: rsp-layout
created: 2026-12-12
related:
  - docs/rsp-flow.md
  - docs/rsp.md
  - docs/fallbacks.md
  - docs/journal/2026-12-11-rsp-priority-density-brainstorm.md
---

## Goal

Make layouts dense by letting weak parts give way: node priority set only by design, connection tolerance that widens as priority falls, and interleaved subdivision where a weak node forcing a stretch is dropped.

## Context

The [priority and density brainstorm](../docs/journal/2026-12-11-rsp-priority-density-brainstorm.md) found that direction constraints, not separations, stretch the layout, and a prototype measured orientation priority with drop-only yield as the agreed first step.

## Constraints

- Priority comes only from design, and a child's never exceeds its parent's.
- Off-route priority 1 reproduces the layout before priority exactly.
- Trial and error is allowed as a listed provisional method ([fallbacks.md](../docs/fallbacks.md)).

## Done when

- `RspNode::priority`, pattern priorities, split slots and history-wide ids; `generate_layout` with drop-only yield; per-edge tolerance; `validate_priorities`.
- Validators pass on the sweeps, or remaining failures are reported and accepted.
- C ABI, margen-godot (settings, priority-sized nodes, dropped count) and CompuQuest docs updated.

## Notes

- 2026-12-12: line-cut claims keep every edge strict (`without_bending`): with bending, 5% of depth-4 and 23% of depth-5 maps had connected rooms whose claims didn't touch. Atoms fail on about 1–2% of depth-5 maps (`NoPassage`) after drops; none at depths 0–4. Accepted for now (the realization sweep allows at most 2 at depth 5); the fix is [task 0010](0010-rsp-atom-routes-after-drops.md).

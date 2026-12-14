---
id: 3
title: Design a modular system for the space between RSP nodes
status: open
area: rsp-layout
created: 2026-12-06
related:
  - docs/rsp.md
  - docs/abstract-to-concrete.md
  - tasks/0001-rsp-clean-elegant-layouts.md
---

## Goal

A modular system for adapting the space between nodes, where different solutions can be used in different cases, chosen by context.

## Context

This is a long-standing intent for RSP that the first meshing pass skipped. What it will look like is still undefined.

## Constraints

- Capture requirements before designing.
- Until then, layout work should avoid choices that would preclude it.

## Open questions

- Which cases need different treatment, and what context selects between solutions?
- At which step of the abstract-to-concrete sequence does this system sit?

## Done when

Requirements are agreed, a design follows from them, and RSP uses it.

## Notes

- 2026-12-06: In the [target flow](../docs/rsp-flow.md#data-models-and-transitions) this is the room and connection kinds stage, after absolute scale.
- 2026-12-06: The previous flow, including its floor-plan fit and composite rooms, was removed; skinning was kept as source only, and later removed when the baseline modules replaced it. This task is the room and connection kinds stage of [rsp-flow.md](../docs/rsp-flow.md).
- 2026-12-09: Requirements captured in [rsp-realization.md](../docs/rsp-realization.md): the room and connection kinds stage decides which features and junction kinds each node and edge emits; junctions realize the space between features, with a universal baseline and alternatives chosen by consensus; negative space (mass) is owned like rooms. Brainstorm in the [journal](../docs/journal/2026-12-09-rsp-realization-brainstorm.md).
- 2026-12-11: Measured the baseline world against the walk-through requirements (no corner under 90°, long rooms only as hallways, larger dead ends, no facing doorways). The wedges come from distance resolution and ownership, not allocation, so this task waits on rounder room cells: [brainstorm](../docs/journal/2026-12-11-rsp-round-rooms-brainstorm.md). Allocation's first kinds stay as discussed: merged connections, rooms leaving solid, tags feeding module pools; tiers are a later experiment.

---
id: 4
title: Design a target RSP generation flow
status: done
area: rsp-layout
created: 2026-12-06
related:
  - docs/rsp-flow.md
  - docs/abstract-to-concrete.md
  - docs/distilled-creativity.md
  - docs/randomness.md
  - tasks/0001-rsp-clean-elegant-layouts.md
  - tasks/0002-rsp-neighbour-constraints-shape-cells.md
  - tasks/0003-rsp-modular-space-between-nodes.md
---

## Goal

Brainstorm, design and document a target flow for RSP generation, beside the current flow in [rsp-flow.md](../docs/rsp-flow.md): the data model of every stage, and the transitions between them. RSP then moves toward it one transition at a time.

## Context

[rsp-flow.md](../docs/rsp-flow.md) records the current flow. It has no relative-only stage, it uses one type for several stages, and it makes two big leaps (subdivision, and floor-plan fitting). Tasks 0001–0003 each touch part of that flow. Seen this way, they are transitions or stages in the target flow, not standalone fixes.

## Constraints

- Many small steps, one concern each ([abstract-to-concrete.md](../docs/abstract-to-concrete.md)).
- Name the data model of every stage, and what each transition introduces.
- Influence flows one way. No step cleans up an earlier one.
- Constructive steps ([distilled-creativity.md](../docs/distilled-creativity.md)); randomness only as bounded variation ([randomness.md](../docs/randomness.md)).

## Open questions

- Which intermediate models should exist? Candidates include a topology-only graph with intended directions, a coarse sidedness arrangement before exact shapes, and room and connection kinds decided before footprints.
- Where does the space between nodes ([task 0003](0003-rsp-modular-space-between-nodes.md)) sit?
- Which stage introduces absolute scale, and which introduces room size?
- Does intent live in the graph or in the geometry at each stage?

## Done when

A target flow is agreed and documented beside the current flow in `rsp-flow.md`.

## Notes

- 2026-12-06: Target flow agreed and written to [rsp-flow.md](../docs/rsp-flow.md#target-flow): graph first, stages of constraints (primary orientation, secondary separations), the forces rule as its own stage with a well-posed solver, and subdivision as zooming in. Follow-up work follows its migration order.

---
id: 2
title: Let neighbour constraints shape RSP cells
status: done
area: rsp-layout
created: 2026-12-06
related:
  - docs/rsp.md
  - docs/randomness.md
  - docs/abstract-to-concrete.md
  - tasks/0001-rsp-clean-elegant-layouts.md
---

## Goal

A node's constraints with its neighbours influence its cell's shape early in layout, during subdivision. Random cut angles should no longer decide shape.

## Context

Today each split cuts the parent cell at a random angle (binary) or random rotation (ternary); see the Randomness note in [rsp.md](../docs/rsp.md). Neighbour relationships play no part in where cuts fall, and the later metric layout relaxes node points to make up for it.

## Constraints

- Randomness only as bounded, configurable variation on a deterministic result ([randomness.md](../docs/randomness.md)).
- Shape must be right when the cut is made. Later steps (relaxation, clamping) must not need to compensate for poor cuts ([abstract-to-concrete.md](../docs/abstract-to-concrete.md), intentional steps).
- Keep the partition invariants and overlap-free guarantee in [rsp.md](../docs/rsp.md).

## Open questions

- How should children be placed relative to the parent's inherited doorways and its neighbours?
- Which neighbour information is available, and legitimate to use, at each subdivision level?

## Done when

Cell shapes follow from neighbour constraints, with randomness limited to bounded variation, and the invariants still hold.

## Notes

- 2026-12-06: Subdivision decides topology, sidedness, shape and position in one step ([rsp-flow.md](../docs/rsp-flow.md)). This task will be reframed as one or more transitions in the target flow ([task 0004](0004-rsp-target-flow.md)) before work starts.
- 2026-12-06: In the [target flow](../docs/rsp-flow.md#target-flow) this lands in graph subdivision (A), where inherited directions orient each pattern, and in separation constraints (B), which replace polygon cells as containment. Migration steps 1–2.
- 2026-12-06: Migration step 1 implemented stage A without geometry: graph subdivision with frozen directions, patterns oriented from inherited exits ([rsp.md](../docs/rsp.md#graph-subdivision-target-stage-a)). Next is B (separation constraints).
- 2026-12-06: Migration step 2 implemented stage B: hierarchical separation constraints, one per child pair per split, which replace polygon cells as containment ([rsp.md](../docs/rsp.md#separation-constraints-target-stage-b)). Next is C (distance resolution).
- 2026-12-06: Migration step 3 implemented stage C: distance resolution by hierarchical compaction ([rsp.md](../docs/rsp.md#distance-resolution-target-stage-c)). Next is E (boundaries), or a Godot view of the new path.
- 2026-12-06: Done. The new flow replaced the previous one ([rsp-flow.md](../docs/rsp-flow.md#previous-flow-removed)): random cuts are gone, inherited directions orient each pattern (A), and separations derived from the patterns are the abstract cells (B). Polygon cells, if still needed, will be derived from them (E).

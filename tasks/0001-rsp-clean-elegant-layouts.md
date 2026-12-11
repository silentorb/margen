---
id: 1
title: Make RSP layouts geometrically clean and elegant
status: open
area: rsp-layout
created: 2026-12-06
related:
  - docs/rsp.md
  - docs/abstract-to-concrete.md
  - docs/randomness.md
  - tasks/0002-rsp-neighbour-constraints-shape-cells.md
---

## Goal

RSP layouts (subdivision, cell partition, node placement) that are geometrically clean and elegant.

## Context

The higher the layout's quality, the more easily it translates to later concrete stages such as skinning. That ease is a by-product of quality, not a target. The skinning of that time (since removed) was a quick experiment that is likely to be redesigned, so layout must not be designed around it.

## Constraints

- Judge layout in layout terms: cell shape, how well the partition reflects the graph's constraints, and congruency between the graph and its geometry. Room sizes and skinning metrics are not layout measures.
- Follow [abstract-to-concrete.md](../docs/abstract-to-concrete.md) (no concrete concepts in layout; no downstream cleanup) and [randomness.md](../docs/randomness.md).

## Open questions

- What does "clean and elegant" mean concretely for a partition? It needs a layout-level definition before work starts.

## Done when

There is an agreed, layout-level definition of quality, and generated layouts meet it.

## Notes

- 2026-12-06: In the [target flow](../docs/rsp-flow.md#target-flow), layout quality is judged on the output of distance resolution and boundaries.
- 2026-12-06: The new path now produces positions (distance resolution, `resolve_distances`), so layout quality can be judged on its output.
- 2026-12-06: The previous flow (cell subdivision and metric layout) was removed. Layout is now judged in `MargenRspGraphView` (marloth `scenes/rsp_graph_debug.tscn`) on distance resolution's output.
- 2026-12-09: Ownership claims are built and drawn under the graph in `MargenRspGraphView` (`show_claims`), so layout quality can now be judged on claim shapes (convex regions cut by mid-gap separation lines), not only on points and edges.

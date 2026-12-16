---
id: 13
title: Port RSP's flow into the requirements prototype as decisions, then back to RSP
status: dropped
area: requirements-prototype
created: 2026-12-14
related:
  - docs/requirements-prototype.md
  - docs/resolution.md
  - tasks/0014-rsp-layout-on-the-decision-system.md
  - docs/rsp-flow.md
  - docs/journal/2026-12-14-rsp-into-the-prototype-brainstorm.md
  - docs/journal/2026-12-13-requirements-nodes-not-discs-brainstorm.md
---

## Goal

RSP's layout runs as decisions in the [resolution system](../docs/resolution.md): graph subdivision, separations, distances, sizing and added nodes become unknowns and requirements, not fixed stages. The flow is refined in the requirements prototype, where every feature can be a decision, and then ported back to RSP.

## Context

Porting the prototype's prioritized unknowns into RSP's layout one stage at a time failed: a partial conversion fights the fixed stages around it ([journal](../docs/journal/2026-12-14-rsp-into-the-prototype-brainstorm.md)). The prototype had also drifted from RSP, re-solving problems RSP already solves. So RSP's features come into the prototype instead, each as decisions, taking RSP's solution wherever RSP has one, on margen's own structures.

## Constraints

- Reuse margen's structures and functions; don't copy them ([port RSP into the prototype](../docs/journal/2026-12-14-rsp-into-the-prototype-brainstorm.md#reusing-margen)).
- Nodes have no size; minimum distances are requirements and final distances unknowns ([nodes, not discs](../docs/journal/2026-12-13-requirements-nodes-not-discs-brainstorm.md)).
- Waypoints and added nodes are regular nodes; their role comes from context.
- Constructive steps; trial and error only as inventoried provisional methods ([fallbacks.md](../docs/fallbacks.md)).

## Port order

1. **Nodes instead of discs** — done 2026-12-14: worlds are `RspGraphHistory`, `RspPlacement` and `RspClaims`; essential minimum distances; links decided by the forces rule; Voronoi atoms from RSP's atom code; RSP's later stages run on prototype worlds.
2. **The hierarchy** — done 2026-12-14: a world-wide `Depth(n)`; form pools and pattern splits as decisions through RSP's own split code, level by level in priority order; frozen directions (zero drift; leaf edges within 20°); RSP's priority inheritance; design requirements on their carrier edges. Holds on every seed at depth 1 without loops between subtrees ([measured limits](../docs/requirements-prototype.md#the-hierarchy)).
3. **Separations** — done 2026-12-14: added as requirements by the decisions that freeze their edges (design links, splits), at their priority, through RSP's `split_separations`; leaves keep them, and they can give way only through the forces fallback. Ladder worlds keep every one.
4. **Tolerance by priority** — done 2026-12-14: RSP's rule and defaults (an edge's weaker endpoint's priority; 20° at 1 widening to 60° at 0) on every leaf edge's frozen direction.
5. The forces rule over the hierarchy (distance resolution's closed form, where it applies).
6. Added nodes: angle resolution (paths that bend round what a straight leg can't pass), long connections, leftover space.

Then the port back: RSP's layout stages give way to the decisions.

## Done when

- The prototype generates hierarchical worlds by decisions alone, through every RSP feature above, and RSP's later stages run on them.
- RSP's layout is the decision flow, with yield gone.

## Notes

- 2026-12-16: **Dropped** after step 4. Porting RSP into the prototype as a step toward porting it back had become busy work. The prototype → RSP direction resumes in [task 0014](0014-rsp-layout-on-the-decision-system.md), broken up differently: one RSP stage moves onto the resolution system with its method unchanged, and the others merge into it one at a time. Steps 1–4 stay in the prototype, which is kept as a reference; step 5 was planned but not built.
- 2026-12-14: One atom per node means a node can't hold legs at narrow angles (their doors and corridor atoms cut into each other), so a loop with a narrow corner can't close with straight legs. Added path nodes (step 6) are what bend them.
- 2026-12-14: The hierarchy alone fails where a loop closes between subtrees (a three-room loop at depth 1 holds on 11 of 24 seeds; one room at depth 2 on 13, at depth 3 on 3, at depth 4 on none). Leaves are placed one at a time and nothing reserves room for a subtree, so the loop's frozen directions no longer meet. Steps 3 and 5 are expected to lift it; `depth_report` measures each step's effect. Until separations, requirements between unconnected rooms conflict at depth ≥ 1.
- 2026-12-14: Separations alone barely move the depth limits (three-room loop at depth 1: 11 → 15 of 24; one room at depth 2: 13 → 14; at depth 3: 3 → 2). They keep subtrees apart but nothing reserves room for one: that is step 5, whose spacing bounds read these separations.
- 2026-12-14: Tolerance by priority moved the depth limits far more than separations did (one room at depth 2: 14 → 23 sound, 18 keeping every separation; at depth 3: 2 → 16 and 10; two rooms at depth 3: 1 → 10 and 6; three-room loop at depth 2: 0 → 5 and 3). Many of those close only through the forces fallback dropping a separation; step 5 should make them close whole.

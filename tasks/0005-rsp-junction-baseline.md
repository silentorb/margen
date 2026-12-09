---
id: 5
title: Design the RSP junction kinds and their baseline
status: open
area: rsp-realization
created: 2026-12-09
related:
  - docs/rsp-realization.md
  - docs/rsp.md
  - tasks/0003-rsp-modular-space-between-nodes.md
---

## Goal

Decide which junction kinds exist, and the shared parameters each kind's baseline needs, so that any two modules meet correctly through the baseline alone. This is the foundational design work named in [rsp-realization.md](../docs/rsp-realization.md#open-questions-and-next-steps), and the second half of its build order step 2.

## Context

Junction topology is built ([rsp.md](../docs/rsp.md#junctions)): every level's junctions between two owners (node claims, gap claims or the outside), their meeting points, the final constraint each connection realizes, and parents one level up. What a junction *becomes* depends on what its owners are:
- walkable space, mass or an open drop, which is space allocation (stage F, [task 0003](0003-rsp-modular-space-between-nodes.md));
- whether a graph edge crosses it (a connection, so an opening) or not (plain adjacency).

Measurements to design against (seeds 0–49, both designs, depths 0–5): 5.5 % of final junctions are shorter than `gap / 20` (gap slivers), and the shortest connection is 0.46 gap.

## Constraints

- Brainstorm and design before any implementation plan.
- Junction kinds and baselines follow [rsp-realization.md](../docs/rsp-realization.md#junctions): single owner, parent sets the interface spec, LCD baseline, consensus alternatives (different, not better), no pairwise compatibility rules.
- Keep verticality expressible: floors and ceilings are junctions too.

## Open questions

- The kinds: space–space, space–mass, space–outside, connection openings, corners at meeting points? Or kinds derived from the owners' allocation?
- Who owns a junction, and how its spec flows down to finer junctions (parents).
- How very short junctions and meeting points of many owners are realized.
- What allocation (F) must decide before junctions can be realized.

## Done when

The kinds, their baseline parameters and ownership are documented in [rsp-realization.md](../docs/rsp-realization.md), with an implementation plan for the baseline.

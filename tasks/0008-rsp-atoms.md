---
id: 8
title: Build RSP ownership as atoms owned by the hierarchy
status: done
area: rsp-layout
created: 2026-12-11
related:
  - docs/rsp-flow.md
  - docs/rsp.md
  - docs/rsp-realization.md
  - docs/journal/2026-12-11-rsp-round-rooms-brainstorm.md
---

## Goal

Replace line-cut claims as ownership's default with convex atoms grown from the hierarchy, so rooms are organic concave shapes made of convex parts instead of wedges, and every part of the world is owned by the level that made it.

## Context

The [round rooms brainstorm](../docs/journal/2026-12-11-rsp-round-rooms-brainstorm.md) traced the wedges to line cuts through whole parents. Prototypes showed that hierarchy-seeded atoms (no lattice) are hex-like: convex, about six neighbours, practically no corner under 60°.

## Done when

- Atoms: room rings, Poisson fill sized by owner height, Lloyd relaxation, passages (shared door-wide wall or a route), owned space.
- Junctions, articulation and the scene work on atoms; validators pass on the sweep (seeds 0–49, both designs, depths 0–5).
- Line-cut claims stay selectable (`realization`), with their own gap default.
- C ABI, margen-godot and both games' docs updated.

## Notes

- 2026-12-11: Built ([rsp.md](../docs/rsp.md#atoms)). One upstream change from the prototype: each room's ring turns so one atom faces its first connection, which removed the only blocked passage (depth 5). Articulation needed three adaptations for uninset walls inside rooms: no inset on such edges, rim pieces kept to their atom (corner pieces as the floor vertex's outward wedge), and floor rings cleaned of rounding-length and collinear edges.
- 2026-12-20: line-cut claims were retired, so `realization` is gone and atoms are the only ownership ([task 0014](0014-rsp-layout-on-the-decision-system.md)).

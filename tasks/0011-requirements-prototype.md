---
id: 11
title: Prototype worlds generated from requirements, with a traceable ladder of design steps
status: done
area: requirements-prototype
created: 2026-12-12
related:
  - docs/requirements-prototype.md
  - docs/journal/2026-12-12-rsp-decision-queue-brainstorm.md
  - docs/journal/2026-12-12-rsp-requirements-ladder-brainstorm.md
---

## Goal

Test the new direction at its most basic layout: a world defined by prioritized requirements (the problem), met by patterns (the solution) through a queue of locked decisions. The design of the generator grows from one room by single steps, recorded as a traceable ladder.

## Context

The RSP flow is a pipeline of uniform stages, so priority can't cut across stages or levels ([decision queue brainstorm](../docs/journal/2026-12-12-rsp-decision-queue-brainstorm.md)). The prototype (`margen_requirements`) is a fresh start, kept apart from the RSP flow, the C ABI and the games, and not compared with them.

## Constraints

- Constructive steps; trial and error only as inventoried provisional methods ([distilled-creativity.md](../docs/distilled-creativity.md), [fallbacks.md](../docs/fallbacks.md)).
- Every ladder step adds one design goal to its parent.
- Prototype terms (requirements, solvers) stay out of margen's other docs and code until the direction is proved.

## Open questions

- What comes next on the ladder: connection requirements, shapes, more rooms, or levels of detail (the gradual descent)?
- How do decision kinds of different types order against each other once there is more than one level?

## Done when

- The first ladder (one room through a three-room loop) and the conflict scenarios pass, and their SVGs show sensible worlds. Further steps are new tasks or notes here.

## Notes

- 2026-12-12: first ladder built: one room → two rooms (→ north → sized → near) and → chain → loop, plus six conflict scenarios. All pass over seeds 0–23 with open aspects varying.
- 2026-12-12: atoms and a heterogeneous queue ([atoms brainstorm](../docs/journal/2026-12-12-requirements-atoms-brainstorm.md)). Atoms are power-diagram cells tiling the world outline. A room is one atom; a connection with a gap becomes a pathway node, a chain of disc atoms; space is one node whose atoms are Poisson-filled. Door edges are locked first, at the connection's priority, and placement only offers positions where doors fit, so passages exist by construction. Decisions of every kind wait in one list with prerequisites and inherited priority. New ladder steps two-rooms-touching and two-rooms-corridor.
- 2026-12-12: nested requirements ([nesting brainstorm](../docs/journal/2026-12-12-requirements-nesting-brainstorm.md)). A requirement may refine a parent: it waits on it, is capped by its priority and is dropped with it. The first child, `Approach`, refines `Connected(a, b)` with a range for the angle between the path's arrival at b and the vector a→b (also given as dot products). The path winds round b through waypoint nodes, each one atom, with every bend at least a right angle so the doors fit. New ladder steps two-rooms-right-angle and two-rooms-reversed, and two conflict scenarios.
- 2026-12-12: the decision queue became the general resolution system ([task 0012](0012-resolution-system.md), [resolution.md](../docs/resolution.md)). Patterns are now solvers, selected per unknown from a table, and each ladder step and conflict scenario writes a decision log beside its drawing.
- 2026-12-21: **closed.** RSP's layout now takes prioritized requirements itself (rooms, connections and directions, the weaker side of a conflict giving way), and the prototype crate and its doc were deleted ([task 0014](0014-rsp-layout-on-the-decision-system.md)). Its last version is margen commit `61c907e`. What RSP didn't take over (sizes, minimum distances, approach angles) is in [ideas.md](ideas.md).

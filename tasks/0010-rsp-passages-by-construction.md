---
id: 10
title: Build every passage by construction instead of finding it by trial and error
status: done
area: rsp-layout
created: 2026-12-12
related:
  - docs/rsp.md
  - docs/rsp-flow.md
  - docs/abstract-to-concrete.md
  - tasks/0009-rsp-priority.md
  - docs/journal/2026-12-12-rsp-passages-brainstorm.md
  - docs/journal/2026-12-12-rsp-decision-queue-brainstorm.md
---

## Goal

Every connection's door-wide passage is a requirement, so it should exist because the flow builds it, not because trial and error finds it in random geometry. Settings should only set proportions (door size, atom coarseness); when sizes can't work together, that is a fit check reported up front, as articulation's `DoesNotFit` is.

## Context

Atoms currently seed rooms, fill the rest by Poisson sampling, relax, and only then look for each passage by trial and error: a shared wall at least the door span wide, or a route through free atoms, one connection at a time. Nothing upstream reserves space for passages, and rooms often sit exactly one gap apart. With yield ([task 0009](0009-rsp-priority.md)), about 2 in 100 depth-5 maps failed with `NoPassage`. Since yield was dropped, none fail on the sweeps, but only by luck of the geometry.

## Constraints

- Requirements hold by construction ([abstract-to-concrete.md](../docs/abstract-to-concrete.md)); don't fix them downstream by tuning.
- Thresholds only where congruency needs them (proportions that must fit together), and checked explicitly.

## Open questions

Directions to brainstorm, not exclusive:
1. **Passages first in atoms:** seed each connection's door-wide wall (or its route atoms) before the fill, so nothing can block it.
2. **Layout reserves passage space:** room for a passage as a requirement in layout.
3. **Doors belong to the connection:** atoms shaped to fit the door, rather than the door looking for a wide enough atom wall.

## Done when

- Every connection has a door-wide passage by construction on the sweeps (seeds 0–49, both designs, depths 0–5), rather than because the trial and error happens to find one.

## Notes

- 2026-12-12: tuning the room rings was tried and abandoned. Failed depth-5 maps (of 100): ring facing the first connection (committed) 2; an atom facing every connection 8; ring facing the nearest connection 7. Results swing both ways with small seeding changes: passages succeed by luck. In both committed failures the rooms were neighbours sharing only walls of 2.4–2.8 m (the door span is 3.2 m), and the only other way between them was through other rooms.
- 2026-12-12: paused. The layout already keeps connections planar with a clear corridor (no other room within 0.87 gaps of a connection's line), and a "reserve, then fill" model was proposed ([passages journal](../docs/journal/2026-12-12-rsp-passages-brainstorm.md)). The flow itself is now under review as a queue of decisions ordered by priority ([decision queue journal](../docs/journal/2026-12-12-rsp-decision-queue-brainstorm.md)), where passages would be one kind of decision. Resume once that direction is settled.
- 2026-12-16: yield was dropped ([task 0014](0014-rsp-layout-on-the-decision-system.md), step 3). The realization sweep has no failed maps (seeds 0–49, both designs, depths 0–5), and `ACCEPTED_DEPTH_5_NO_PASSAGE` is gone, so any failure now fails the tests. Passages are still found by trial and error, so the task stays open.
- 2026-12-20: done, with [task 0014](0014-rsp-layout-on-the-decision-system.md)'s step 9 moved up. All three directions were needed: layout keeps every path, and every way out of a region, clear; every connection's doors and atoms are planned before any other; and nothing placed later may cut a door ([rsp.md](../docs/rsp.md#clear-paths), [journal](../docs/journal/2026-12-20-rsp-jigsaw-and-passages.md)). `NoPassage` is gone. A gap too small for the door is refused before layout. Fresh depth 4–5 maps: 740 of 740 (5 failed just before).

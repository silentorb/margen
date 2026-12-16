---
id: 14
title: Merge RSP's layout stages into one stage on the resolution system
status: in-progress
area: rsp-layout
created: 2026-12-16
related:
  - docs/rsp-flow.md
  - docs/rsp.md
  - docs/resolution.md
  - docs/journal/2026-12-16-rsp-layout-merge-brainstorm.md
  - docs/journal/2026-12-16-rsp-drops-yield.md
  - docs/journal/2026-12-16-rsp-connections-turn.md
  - tasks/0013-port-rsp-into-the-prototype.md
---

## Goal

RSP's layout is one stage: one set of requirements and prioritized unknowns in the [resolution system](../docs/resolution.md), where decisions of different kinds (splits, spacings, added nodes, sizes) are weighed against each other by priority.

## Context

Porting the prototype's decisions into RSP failed when it replaced distance resolution's method and machinery together ([journal](../docs/journal/2026-12-14-rsp-into-the-prototype-brainstorm.md#the-first-slice-failed)). Porting RSP into the prototype instead ([task 0013](0013-port-rsp-into-the-prototype.md)) became busy work. So one stage moves onto the resolution system first, even though it has only one kind of unknown, and the others merge into it one at a time ([journal](../docs/journal/2026-12-16-rsp-layout-merge-brainstorm.md)).

## Constraints

- RSP works fully after every step, and each step changes one concern.
- **Layout only adds.** No layout decision removes a node.
- **Nothing removes nodes outside layout either.** Adding and removing nodes in one decision loop could go on forever, so yield stayed out of the merge, and step 3 dropped it.
- Room and connection kinds stay a separate stage.
- Reuse RSP's methods as solvers; constructive steps, with trial and error only as inventoried provisional methods ([fallbacks.md](../docs/fallbacks.md)).

## Steps

One plan each.

| Step | Change | Worlds change? | Status |
|---|---|---|---|
| 1 | Distance resolution runs on the resolution system: each split's spacing is an unknown | No | Done 2026-12-16 |
| 2 | **Separations** join: each split is a requirement that adds its separations when it enters. The merged stage is named **layout** | No | Done 2026-12-16 |
| 3 | **Yield is settled**, outside the merge: worlds with and without it were compared, and it was **dropped** | Yes | Done 2026-12-16 |
| 4 | **Added nodes for paths that can't run straight:** a connection may turn through two added nodes instead of pushing its sides apart | Yes | Done 2026-12-16 |
| 5 | **Added nodes for long connections,** with a fixed limit on how many | Yes | |
| 6 | **Added nodes for leftover space,** with a fixed limit on how many | Yes | |
| 7 | **Graph subdivision** joins: forms and splits are unknowns beside spacings, the first real mix of kinds | Yes | |
| 8 | **Sizing** joins, as minimum extents only | Yes | |

Steps 4–6 were one step until 2026-12-16. Its three uses of added nodes are separate concerns, and paths that can't run straight come first because the stretch they cause is the main source of both long connections and leftover space.

Yield was settled before step 4 because it removed nodes between levels: layout had to run once per level for it, it would have worked against added nodes, and subdivision couldn't join while something outside edited the graph between levels.

## Open questions

- **How is a spacing decided before its subtree exists?** (Step 7.) Each spacing waits for its whole subtree, so the order is bottom-up whatever the priorities are. If that stayed, the merged stage would be separate passes inside a decision system. Spacings need a bound planned ahead from minimum distances, and whether such a bound reserves enough room is untested.

## Done when

- Layout is one stage on the resolution system, mixing kinds of unknowns by priority, and RSP's later stages run on its output.

## Notes

- 2026-12-16: step 1 done. Output is bit-identical: the decisions match the old loop exactly (`decisions_match_the_loop`), and `report_layout_time`'s fingerprints of whole layouts are unchanged at depths 1–5.
- 2026-12-16: cost of step 1. Start-end design, 10 seeds, mean per layout in release:

  | Depth | Plain loop | Resolution system, as it was | Resolution system, indexed |
  |---|---|---|---|
  | 3 | 0.9 ms | 3.3 ms | 2.3 ms |
  | 4 | 9 ms | 50 ms | 20 ms |
  | 5 | 84 ms | 823 ms | 155 ms |

  Yield multiplies it: one layout resolves every distance about 120 times at depth 4 and 320 at depth 5, once per node it tests. Dropping yield (step 3) would remove nearly all of it.
- 2026-12-16: step 2 done. Output is bit-identical again (the same fingerprints, and the separations match the old derivation in content and order), and so is the cost: 2.3, 20 and 155 ms at depths 3, 4 and 5. A missing separation is no longer possible, so its error is gone.
- 2026-12-16: for graph subdivision's step. Spacing unknowns are posted up front rather than as their split enters: splits enter highest priority first, so a parent enters before its children, and its spacing would have to wait on unknowns without ids yet. Once splits are decisions, a spacing can't name its children's spacings beforehand either, so this is part of the open question above.
- 2026-12-16: step 3 done: yield is dropped ([comparison](../docs/journal/2026-12-16-rsp-drops-yield.md)). Graph subdivision runs through every level and layout runs once. Each room takes 16%, 23% and 36% more area at depths 3, 4 and 5, with about half as many rooms again. The output is exactly what the old code gave without yield (same fingerprints at depths 1–5, with and without priority). Subdivision and layout together now take 0.1, 0.3 and 0.9 ms at depths 3, 4 and 5. The atom sweep has no failed maps and no longer accepts any.
- 2026-12-16: step 4 done: connections turn ([comparison](../docs/journal/2026-12-16-rsp-connections-turn.md)). Area per room falls from 497 to 400 m² at depth 4 and from 1 080 to 632 at depth 5; depth 3 hardly changes. With turns off the output is exactly step 3's (same fingerprints at depths 1–5, with and without priority). Subdivision and layout together take 0.1, 0.4 and 1.1 ms at depths 3, 4 and 5. The atom sweep still has no failed maps.
- 2026-12-16: for the long connections step. The longest connections are now 35, 77 and 167 m at depths 3, 4 and 5 (at a 10 m gap), down from 60, 159 and 440.

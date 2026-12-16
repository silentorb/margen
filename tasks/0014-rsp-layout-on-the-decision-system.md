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
  - tasks/0013-port-rsp-into-the-prototype.md
---

## Goal

RSP's layout is one stage: one set of requirements and prioritized unknowns in the [resolution system](../docs/resolution.md), where decisions of different kinds (splits, spacings, added nodes, sizes) are weighed against each other by priority.

## Context

Porting the prototype's decisions into RSP failed when it replaced distance resolution's method and machinery together ([journal](../docs/journal/2026-12-14-rsp-into-the-prototype-brainstorm.md#the-first-slice-failed)). Porting RSP into the prototype instead ([task 0013](0013-port-rsp-into-the-prototype.md)) became busy work. So one stage moves onto the resolution system first, even though it has only one kind of unknown, and the others merge into it one at a time ([journal](../docs/journal/2026-12-16-rsp-layout-merge-brainstorm.md)).

## Constraints

- RSP works fully after every step, and each step changes one concern.
- **Layout only adds.** No layout decision removes a node.
- **Yield stays out of the merge.** Adding and removing nodes in one decision loop could go on forever. Yield may be dropped altogether.
- Room and connection kinds stay a separate stage.
- Reuse RSP's methods as solvers; constructive steps, with trial and error only as inventoried provisional methods ([fallbacks.md](../docs/fallbacks.md)).

## Steps

One plan each.

| Step | Change | Worlds change? | Status |
|---|---|---|---|
| 1 | Distance resolution runs on the resolution system: each split's spacing is an unknown | No | Done 2026-12-16 |
| 2 | **Separations** join: each split is a requirement that adds its separations when it enters. The merged stage is named **layout** | No | Done 2026-12-16 |
| 3 | **Yield is settled**, outside the merge: compare worlds with and without it, then drop it or keep it as its own pass wholly before or after layout | If dropped or moved | |
| 4 | **Added nodes** for paths that can't run straight, long connections and leftover space, with a fixed limit on how many | Yes | |
| 5 | **Graph subdivision** joins: forms and splits are unknowns beside spacings, the first real mix of kinds | Yes | |
| 6 | **Sizing** joins, as minimum extents only | Yes | |

Yield is settled before step 4 because it removes nodes between levels: layout has to run once per level for it, it would work against added nodes, and subdivision can't join while something outside edits the graph between levels.

## Open questions

- **How is a spacing decided before its subtree exists?** (Step 5.) Each spacing waits for its whole subtree, so the order is bottom-up whatever the priorities are. If that stayed, the merged stage would be separate passes inside a decision system. Spacings need a bound planned ahead from minimum distances, and whether such a bound reserves enough room is untested.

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
- 2026-12-16: for step 5. Spacing unknowns are posted up front rather than as their split enters: splits enter highest priority first, so a parent enters before its children, and its spacing would have to wait on unknowns without ids yet. Once splits are decisions, a spacing can't name its children's spacings beforehand either, so this is part of the open question above.

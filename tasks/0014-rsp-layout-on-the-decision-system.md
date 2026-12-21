---
id: 14
title: Consolidate RSP and the prototype, with one layout stage on the resolution system
status: done
area: rsp-layout
created: 2026-12-16
related:
  - docs/rsp-flow.md
  - docs/rsp.md
  - docs/flexible-settings.md
  - docs/requirements-prototype.md
  - docs/resolution.md
  - docs/journal/2026-12-16-rsp-layout-merge-brainstorm.md
  - docs/journal/2026-12-16-rsp-drops-yield.md
  - docs/journal/2026-12-16-rsp-connections-turn.md
  - tasks/0013-port-rsp-into-the-prototype.md
---

## Goal

Consolidate first, then refine. Consolidation has two axes:
- **Two iterations of world generation become one.** RSP takes over what only the [requirements prototype](../docs/requirements-prototype.md) does, and the prototype is retired.
- **RSP's layout steps become one step:** one set of requirements and prioritized unknowns in the [resolution system](../docs/resolution.md), where decisions of different kinds (splits, spacings, added nodes, sizes) are weighed against each other by priority.

## Context

Porting the prototype's decisions into RSP failed when it replaced distance resolution's method and machinery together ([journal](../docs/journal/2026-12-14-rsp-into-the-prototype-brainstorm.md#the-first-slice-failed)). Porting RSP into the prototype instead ([task 0013](0013-port-rsp-into-the-prototype.md)) became busy work. So one stage moves onto the resolution system first, even though it has only one kind of unknown, and the others merge into it one at a time ([journal](../docs/journal/2026-12-16-rsp-layout-merge-brainstorm.md)).

## Constraints

- RSP works fully after every step, and each step changes one concern.
- **Layout only adds.** No layout decision removes a node.
- **Nothing removes nodes outside layout either.** Adding and removing nodes in one decision loop could go on forever, so yield stayed out of the merge, and step 3 dropped it.
- Room and connection kinds stay a separate stage.
- **Decompose, don't precompute.** The main tool for hard problems, such as how much space a region needs, is the decision system itself. Don't answer them with a full calculation of one quantity in one pass, or by reserving a computed amount of space. Break a region into abstract qualities, so that aspects of its boundaries can be defined in non-linear order until the boundaries are fully defined, like a jigsaw puzzle with more dimensions. This is partly theoretical: how far it can go is what the work is to find out.
- **Defer absolutes as late as possible, and rely less on fixed phases.** This is the spirit of RSP, *Relative* Space Partitioning, and what the whole change is for.
- **Settings are flexible** ([flexible-settings.md](../docs/flexible-settings.md)): nothing here works because a number was measured or tuned.
- Reuse RSP's methods as solvers; constructive steps, with trial and error only as inventoried provisional methods ([fallbacks.md](../docs/fallbacks.md)).

## Steps

One plan each.

| Step | Change | Worlds change? | Status |
|---|---|---|---|
| 1 | Distance resolution runs on the resolution system: each split's spacing is an unknown | No | Done 2026-12-16 |
| 2 | **Separations** join: each split is a requirement that adds its separations when it enters. The merged stage is named **layout** | No | Done 2026-12-16 |
| 3 | **Yield is settled**, outside the merge: worlds with and without it were compared, and it was **dropped** | Yes | Done 2026-12-16 |
| 4 | **Added nodes for paths that can't run straight:** a connection may turn through two added nodes instead of pushing its sides apart | Yes | Done 2026-12-16 |
| 5 | **Graph subdivision** joins: splits are unknowns beside the rest, and a region's boundary is defined one aspect at a time | Yes | Done 2026-12-20 |
| 6 | **Sizing** joins, as minimum extents only | Yes | Moved to [ideas](ideas.md) |
| 7 | **Designs as requirements:** room counts, chains, loops, directions and minimum distances, with more than two design nodes, and the weaker side of a conflict giving way | New designs only | Done 2026-12-21, without minimum distances |
| 8 | **Approach angles:** winding paths that arrive from the side or behind | New designs only | Moved to [ideas](ideas.md) |
| 9 | **Passages by construction** ([task 0010](0010-rsp-passages-by-construction.md)): every path's doors have their space kept by layout, and atoms are built around them | Yes | Done 2026-12-20 |
| 10 | **The prototype is retired** | No | Done 2026-12-21 |
| 11 | Refinement: added nodes for **long connections** and for **leftover space**, each with a fixed limit on how many, and sharp turn angles if they prove a problem | Yes | Moved to [ideas](ideas.md) |

Steps 5 and 6 finish the single layout step; step 5 also brings in the prototype's mixed decisions. Steps 7–10 finish merging the two iterations. Long connections and leftover space were steps 5 and 6 until 2026-12-19. They moved last because they refine worlds without consolidating anything, and would have been built on the bottom-up order that step 5 replaces.

Yield was settled before step 4 because it removed nodes between levels: layout had to run once per level for it, it would have worked against added nodes, and subdivision couldn't join while something outside edited the graph between levels.

## Open questions

- **How far can a region be abstracted?** Step 5 separated five aspects: its exits, the places where connections pass its sides, its contents, its distances, and its exits' ways out. The first three arrive in any order. Distances still wait for a region's whole contents, so they are bottom-up within a region. Sizing is the next test: an extent should be another minimum that can arrive at any time.
- **A region turns to fit only its strongest connection.** Others take whatever place results. Two connections could share the turn, or a place could be decided before either region splits.

## Done when

- Layout is one stage on the resolution system, mixing kinds of unknowns by priority, and RSP's later stages run on its output.
- RSP does everything the prototype does, or the user has dropped it, and the prototype crate is gone.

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
- 2026-12-19: the zigzags turns make are accepted. Their angles are a little sharper than the user likes; revisit them only if they prove a problem.
- 2026-12-19: the remaining steps were reordered around the two axes of consolidation. Deciding a region's space by calculating or measuring a bound up front was proposed and rejected in favour of decomposition (see Constraints). It is the same wrong turn as the [first slice's](../docs/journal/2026-12-14-rsp-into-the-prototype-brainstorm.md#the-first-slice-failed) question of how to reserve room.
- 2026-12-20: step 5 done ([journal](../docs/journal/2026-12-20-rsp-jigsaw-and-passages.md)): splits are unknowns, decided in priority order across levels, and neighbours share where their connections cross. The resolution system gained prerequisites added later and unknowns that lend no priority. Its new worlds showed that passages had only worked by luck, so step 9 was done with it.
- 2026-12-20: step 9 done ([task 0010](0010-rsp-passages-by-construction.md)). Clear paths now hold over the whole layout by construction.
- 2026-12-20: line-cut claims were retired. They needed strict, straight edges, which layout no longer makes by default, and every further step would have had to support both.
- 2026-12-20: layout, subdivision included, takes 0.3, 0.9 and 2.9 ms at depths 3, 4 and 5.
- 2026-12-21: **closed.** Consolidation is done on both axes. Layout takes the design's requirements (rooms, connections and directions, with priorities), and the weaker side of a conflict gives way as requirements enter. The world is one region: the design's arrangement splits it into its rooms, with loops as convex shapes of regular polygons ([rsp.md](../docs/rsp.md#designs)), and everything below works as before. `single_node_design` and `start_end_design` give exactly the worlds they gave before (the same graphs, positions and separations at depths 0–5). The prototype crate and its doc were deleted. Sizing (step 6), approach angles (step 8), the refinements (step 11) and the prototype's minimum distances weren't needed to consolidate; they are in [ideas.md](ideas.md), not planned. Next steps are chosen from what the user asks for, not from this table.

---
id: 5
title: Design and build the RSP junction cases and baseline articulations
status: done
area: rsp-realization
created: 2026-12-09
related:
  - docs/rsp-realization.md
  - docs/rsp.md
  - tasks/0003-rsp-modular-space-between-nodes.md
---

## Goal

Decide which junction kinds exist, and the shared parameters each kind's baseline needs, so that any two modules meet correctly through the baseline alone. Then build it. This is the foundational design work named in [rsp-realization.md](../docs/rsp-realization.md#open-questions-and-next-steps), and the second half of its build order step 2.

## Context

Junction topology is built ([rsp.md](../docs/rsp.md#junctions)): every level's junctions between two owners (node claims, gap claims or the outside), their meeting points, the final constraint each connection realizes, and parents one level up. What a junction *becomes* depends on what its owners are:
- walkable space, mass or an open drop, which the room and connection kinds stage decides ([task 0003](0003-rsp-modular-space-between-nodes.md));
- whether a graph edge crosses it (a connection, so an opening) or not (plain adjacency).

Measurements to design against (seeds 0–49, both designs, depths 0–5): 5.5 % of final junctions are shorter than `gap / 20` (gap slivers), and the shortest connection is 0.46 gap.

## Constraints

- Brainstorm and design before any implementation plan.
- Junction kinds and baselines follow [rsp-realization.md](../docs/rsp-realization.md#junctions): single owner, parent sets the interface spec, LCD baseline, consensus alternatives (different, not better), no pairwise compatibility rules.
- Keep verticality expressible: floors and ceilings are junctions too.

## Open questions

Answered on 2026-12-10 (see Notes) except:
- How a design states tiers, and whether they may differ between branches.
- Baseline numbers: defaults chosen (band 0.2, opening 0.6, ceiling 1, opening height 0.75, in gap units); revisit at absolute scale.
- The cover-form vocabulary: the baseline cover is the whole band, at the thickest side's value; trims and reveals are still to design.

## Done when

- The cases, their baseline parameters and ownership are documented in [rsp-realization.md](../docs/rsp-realization.md). Done 2026-12-10.
- Junction cases and baseline articulations are built, with their contracts checked. Done 2026-12-10.

## Notes

- 2026-12-10: Designed in a brainstorm ([journal](../docs/journal/2026-12-10-rsp-articulation-brainstorm.md)) and captured in [rsp-realization.md](../docs/rsp-realization.md#articulation):
  - **Articulation** is the term for the polymorphic resolver of one junction. Articulations may be hidden or expressed, and may inject forms.
  - **Roles are per side** (space, mass, open, outside). The case is the pair of roles, plus connected or not, plus segment or point. Each case has one baseline articulation; specialized ones come from pools, by consensus.
  - **Each case defines a contract shape**, and articulations fill in its values. Features support every shape and never learn which articulation was chosen.
  - **Capabilities, not types:** mesh, rigid, stretchable and (later) bundled prefabs declare what they accept. Articulations intersect those, and a cover form is the fallback. Prefabs are never cut.
  - **Ownership from provenance**, resolved top-down: declare, articulate, realize per level. T-corners go to the finer split, which butts into the coarser wall.
  - **Baseline:** a wall band inside the gap; posts at corners; short junctions collapse into posts; the opening at the point nearest the line between the nodes; floor 0 with one ceiling height carried per side; gaps are poché (mass). Before allocation, node claims present space.
  - **Passes and tiers:** a pass is mechanical subdivision, a tier is meaning over passes. The hierarchy is used only mechanically for now; anything visible waits for tiers.
  - **Still open:** how tiers are stated; baseline numbers relative to the gap; the cover-form vocabulary.
- 2026-12-10: Built in `margen_rsp_realization` ([rsp.md](../docs/rsp.md#articulation-baseline)). Two refinements came out of building it, and are now in the design:
  - **Sides that aren't space build nothing**, so space–mass and space–outside walls are one-sided.
  - **Posts fill the rim.** Every space claim is its floor plus a rim. Wall bodies take the rim along their junctions, and corners take the rest, so forms partition the rims. An earlier attempt built posts as rings around each corner, and failed on merged corners.
  - Over 600 maps: all valid. Over 99 % of openings are full width, and the narrowest is 0.2 gap. 0.9 % of post pieces exceed 1 gap (up to 5.7): wedges in acute claim corners, a design question for baseline modules and allocation.

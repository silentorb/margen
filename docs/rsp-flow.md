# RSP generation flow

RSP generation as a sequence of **data models** and the **transitions** between them, from the design input to the engine boundary. [abstract-to-concrete.md](abstract-to-concrete.md) asks for that sequence to be many small steps, each with one concern. Design input through articulation and a baseline realization are built, including priority and the nodes layout adds where a connection turns; room and connection kinds, sizing and footprints are designed but not yet built.

Detail on each built stage lives in [rsp.md](rsp.md). The direction for everything after layout (ownership, features, junctions and output) is in [rsp-realization.md](rsp-realization.md). The flow was agreed in [task 0004](../tasks/0004-rsp-target-flow.md) and replaced the [previous flow](#previous-flow-removed).

## Principles

- **Subdivision is zooming in.** It goes from general to specific; it is not just a way to generate complexity. Example: a design of two nodes, the start and the end of a level, joined by one connection. Subdivision then adds more complex navigation between start and destination. Through every level, the coarse edge's meaning survives as a route between the regions its endpoints became.
- **Graph first.** Intent lives in the graph, and geometry only realizes it. Intended directions are continuous angles. They are frozen when an edge is created and inherited unchanged, so adding detail never changes the established shape.
- **Stages of constraints.**
  - **Primary constraints** (connections with orientation ranges) cannot determine a layout on their own.
  - **Secondary constraints** keep non-connected neighbours apart. Each one acts as one edge of a cell, so a node's cell becomes abstract: the set of separations around it. Polygons become optional and are derived late.
  - Later stages may add further constraints for other concerns.
- **Forces are a rule, not a solver.** The 2026-11-14 journal's force idea: connected nodes sit as close as they can be, and stretch only as far as needed. Where keeping a connection's direction would stretch them, the connection may turn through added nodes instead. It is the bridge from orientation to distance and gets its own stage. Whatever solves it must be well-posed: deterministic, and always succeeding.
- Hierarchical uniform passes: coarse levels decide first, and finer levels refine within them.
- **Requirements and constraints.** Requirements always hold and are built into the algorithms (separations with their gap, connectivity). Constraints are weighed forces defined in data, and weights only combine constraints of the same type.
- **Priority comes only from design.** Each node has a priority from 0 to 1: the design input sets it, and each pattern gives its children a priority never above the parent's. Priority decides what gives way when constraints compete: weak connections bend further. There are no default priorities outside design.
- **Density.** Space should be varied complexity, not uniform emptiness. A layout shouldn't stretch its strong routes apart to satisfy filler ([brainstorm](journal/2026-12-11-rsp-priority-density-brainstorm.md)).

## Direction: one layout stage

RSP's layout-related stages are becoming **one layout stage**: one set of requirements and prioritized unknowns in the [resolution system](resolution.md), so that decisions of different kinds can be weighed against each other. They merge one at a time, with RSP working after every step ([task 0014](../tasks/0014-rsp-layout-on-the-decision-system.md)). Separations and distance resolution have merged, with the spacing of each split as the only kind of unknown. Deciding a spacing also decides which connections turn through added nodes. Nodes along long connections and in leftover space, graph subdivision and the planned sizing are still to come.

- **Layout only adds.** No layout decision removes a node, and what it adds is bounded: a connection turns at most once, through two nodes.
- **Nothing removes nodes between stages either.** The former yield phase dropped weak nodes after each level. It was removed before any stage starts adding nodes ([comparison](journal/2026-12-16-rsp-drops-yield.md)).
- **Room and connection kinds** stay a separate stage.

## Data models and transitions

Stages are named, never numbered or lettered in prose: the flow is meant to change as margen grows, with stages added, merged, split and moved. The **Order** column is only their current position, not an identity, so don't cite it elsewhere.

| Order | Stage | Model | Introduces | Randomness | Status |
|---|---|---|---|---|---|
| 1 | Design input (`single_node_design`, `start_end_design`) | Coarse intent graph (`RspGraph`): nodes with levels and priority 1; edges with intended directions (e.g. start → end, end east) | The design's vision | — (designed), or bounded when generated | Built |
| 2 | Graph subdivision (`subdivide_graph_pass`; primary constraints) | Hierarchical intent graph (`RspGraphHistory`: one `RspGraph` per pass, plus each pass's splits with form, rotation and children): every edge has a frozen direction, every node a priority | Topology one level finer per pass: children, sibling edges, loops, which child inherits each edge, each child's priority | Bounded pattern orientation jitter; form-pool shuffle (choosing forms by context is still to come) | Built |
| 3 | Layout (`resolve_layout`; secondary constraints and the forces rule, decided through the [resolution system](resolution.md)) | `RspSeparation` for the design pair and per child pair of every split, applying to whole subtrees (a relative BSP tree); `RspPlacement`: a position for every node in relative units, plus each split's spacing; each edge's direction tolerance follows its priority. The final graph gains two nodes for each connection that turns | Sidedness / abstract cells, then relative distance; nodes where a connection turns | — | Built ([rsp.md](rsp.md#layout)) |
| 4 | Absolute scale (`apply_absolute_scale`) | `RspPlacement` in metres, carrying its gap | Absolute scale: one designed unit (the gap in metres, default 4), applied once | — | Built ([rsp.md](rsp.md#absolute-scale)) |
| 5 | Ownership: atoms (default) or line-cut claims | **Atoms:** the world divided into convex atoms grown from the hierarchy, each owned by a room, a route (a connection whose rooms don't touch) or the split whose spacing stretched that space open. **Claims:** nested convex claims cut by separation lines within layout's gaps. Both in the `RspClaims` shape ([rsp-realization.md](rsp-realization.md#ownership)) | Ownership and topology (points → boundaries), not final shape | Atoms: bounded (seeding and filling, from the generation dice); claims: — | Built (`derive_atoms`, [rsp.md](rsp.md#atoms); `derive_claims`, [rsp.md](rsp.md#claims)) |
| 6 | Junction topology | Per level: junctions where two owners (claims, or the outside) meet on one line, meeting points, the constraint each final junction realizes, and parents one level up ([rsp-realization.md](rsp-realization.md#junctions)) | Where owners meet: a cell complex of the world | — | Built (`derive_junctions`, [rsp.md](rsp.md#junctions)) |
| 7 | Articulation | Per side: roles and capabilities; per junction of every level: case, owner and articulation, chosen top-down; final level: forms (walls, posts, lintels, cover forms) and contracts (floors, openings) ([rsp-realization.md](rsp-realization.md#articulation)) | What happens where owners meet | — (choices are deterministic until alternatives exist) | Built, baseline only (`articulate`, [rsp.md](rsp.md#articulation-baseline)) |
| 8 | Room and connection kinds | Room kind per node, connection kind per edge (corridor, merged/composite, wide opening, …) | How the space between nodes is used ([task 0003](../tasks/0003-rsp-modular-space-between-nodes.md)) | Bounded, by context | Planned |
| 9 | Sizing | Room sizes | Room size (from available space) | Bounded variation | Planned |
| 10 | Footprints | Floor plan, fitted at the fixed scale by construction | Footprints | — | Planned |
| 11 | Realization → C ABI | Room features realized by modules from pools inside their floor contracts; forms meshed by their articulations; one scene description (mesh chunks by owner and surface, the player spawn) ([rsp-realization.md](rsp-realization.md)) | Meshing strategy, 3D geometry, engine data | Bounded, per feature path (dice wired; the baseline uses none) | Built, baseline only (`realize_scene`, [rsp.md](rsp.md#baseline-modules-and-scene)) |

```text
design input
  ─graph subdivision (every level)→ RspGraphHistory
  ─layout→ RspSeparation[], RspPlacement, added nodes in RspGraphHistory's final graph
  ─absolute scale→ RspPlacement (metres)
  ─ownership (atoms or claims)→ RspClaims
  ─junctions→ RspJunctions
  ─articulation→ RspArticulation
  ─realization→ RspScene
  ─→ C ABI (MargenRspGraph) → host
```

Graph subdivision, in small steps per pass:
1. Choose a pattern (form); for now from per-level pools, later from context.
2. Orient it from the inherited edge directions, plus bounded jitter.
3. Assign each inherited edge to the child on its side of the pattern.
4. Give sibling edges their directions from the pattern.
5. Give each child its priority: a child that carries one of the parent's connections keeps the parent's priority (chains of these are the **red routes**), the others get `off_route_priority` × the parent's (default 0.6).

No geometry is involved.

Layout's separations all come from graph subdivision, added as each split enters:
- **Within a pattern:** one per pair of children, including non-connected siblings such as Ternary Open's missing side.
- **Inherited:** once two coarse nodes are separated ("A's subtree lies west of B's"), every pair of their descendants inherits that separation. Coarse shape is therefore fixed by construction.
- **Consistent with connections:** the edge between two nodes always shares its angle with the separation made where their ancestry parted.

Layout resolves the forces rule by hierarchical compaction:
- **Objective:** connected nodes as close as possible.
- **Constraints:** orientation ranges (cone conditions; each edge's range widens as its priority falls) and separations (half-plane conditions with gaps).
- **Well-posed:** with sides fixed by the separations, every condition is linear in each split's spacing, so each spacing has a closed-form minimum. No trial and error, no iteration, always feasible.
- **Turns:** a connection whose direction would stretch its split may turn through two added nodes instead ([rsp.md](rsp.md#turns)). At most three connections part at a split, so every choice of which ones turn is computed, and the closest one that leaves every path clear is taken.
- **Order:** coarse levels resolve their spacing from their already-laid-out children, then positions are placed top-down.

This mirrors compaction in graph drawing's topology → shape → metrics pipeline.

Entry point: `margen_generate_rsp_graph` runs the whole flow (graph subdivision and layout through `generate_layout`) and exports every level's nodes, positions and intended directions ([C ABI](rsp.md#c-abi)). margen-godot's `MargenRspGraphView` (CompuQuest's `scenes/rsp_graph_debug.tscn`) draws any level, sizes each node by its priority and colours each edge by how far its drawn direction is from its intended one, relative to its own tolerance.

## Open questions

- Priorities come from two built-in rules for now (design nodes 1; the off-route fraction in patterns). How should designs author them, and how should priority weigh constraints of different kinds against each other?
- Deep worlds are still mostly unowned space (71% at depth 5). Nodes along long connections and in leftover space are to fill it ([task 0014](../tasks/0014-rsp-layout-on-the-decision-system.md)).
- Should a turn have to save some minimum distance? A connection now turns for any saving, however small.
- Interlocking: packing each level loosely and only the last level precisely, so subtrees can nest into each other's gaps ([brainstorm](journal/2026-12-11-rsp-priority-density-brainstorm.md#prototype-results)). It needs leaf spacing that suits atoms first.
- How should designs of more than two nodes be resolved? Layout supports one or two design nodes for now.
- Each split's spacing is minimal, but children sit only at their pattern directions: the closest layout per pattern, not a global optimum. A global convex solve remains a possible refinement.
- 3D and elevation remain out of scope.

## Next steps

Each is a later task.

1. **Room and connection kinds, and sizing** ([task 0003](../tasks/0003-rsp-modular-space-between-nodes.md)).
2. **Footprints:** constructive fit at a fixed scale.
3. **Realization:** alternative modules and articulations, one at a time ([rsp-realization.md](rsp-realization.md) build step 4).

## Previous flow (removed)

Until 2026-12-06 RSP ran a different flow, built in parallel with this one and then removed. Its last version is margen commit `dd6538f`.

```text
seed ─1→ RspLayer ─2 (× levels)→ RspHistory ─3→ RspLayout ─4→ re-centred RspLayer ─5→ RspFloorPlan ─6→ skinners ─7→ RspMesh ─8→ C ABI
```

- **1–2, cell subdivision:** one seed cell (a unit square) cut at random angles into nested convex cells, with each edge's angle read back from the cell centroids and each edge inherited by whichever child held its doorway. One step decided topology, sidedness, shape and position. Directions drifted up to about 90° as detail was added, and absolute room radii were rolled during subdivision.
- **3, metric layout:** iterative relaxation (angle bands, springs, repulsion), clamped inside the cells, then a clearance scale-up. Each step repaired the one before.
- **4–5, floor-plan fit:** rooms re-centred on their cells' inscribed circles, then rooms and pathways fitted into the cells with margins by a scale search.
- **6–8:** skinner assignment, meshing and the C ABI.

Why it was replaced ([journal review](journal/2026-12-06-rsp-guideline-review.md)): the cells only *seemed* to resolve the graph, because the constraints were read back from random geometry; and relaxation, the solver of the forces rule, had no guarantee and fought the clamps. The rule itself survives as layout's compaction.

| Previous | Now |
|---|---|
| 1 seed cell | One kind of design input |
| 2 cell subdivision | Graph subdivision and layout; ownership derives the polygons (atoms, or line-cut claims) |
| 3 metric layout, 4 re-centring | Layout, then absolute scale. No relaxation, clamp, clearance scale-up or re-centring |
| 5 floor-plan fit | To become room and connection kinds (including composites), sizing (radii no longer in subdivision) and footprints (constructive fit at a fixed scale) |
| 6–8 skinning, C ABI | Graph ABI replaced (`margen_generate_rsp_graph`); skinning replaced by realization, and its crate removed (last at `9ccd9a7`) |

# RSP generation flow

RSP generation as a sequence of **data models** and the **transitions** between them, from the design to the engine boundary. [abstract-to-concrete.md](abstract-to-concrete.md) asks for that sequence to be many small steps, each with one concern. Designs through articulation and a baseline realization are built, including priority, the nodes layout adds where a connection turns, and sizing in layout (reach); room and connection kinds, and footprints are designed but not yet built.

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
- **Priority comes only from design.** Each node has a priority from 0 to 1: the design's requirements set its rooms', and each pattern gives its children a priority never above the parent's. Priority decides what gives way when requirements conflict (the weaker is dropped) and when constraints compete (weak connections bend further). There are no default priorities outside design.
- **Density.** Space should be varied complexity, not uniform emptiness. A layout shouldn't stretch its strong routes apart to satisfy filler ([brainstorm](journal/2026-12-11-rsp-priority-density-brainstorm.md)).

## Direction: one layout stage

RSP's layout-related stages are **one layout stage**: one set of requirements and prioritized unknowns in the [resolution system](resolution.md), so that decisions of different kinds can be weighed against each other. They merged one at a time, with RSP working after every step ([task 0014](../tasks/0014-rsp-layout-on-the-decision-system.md)): design input, graph subdivision, separations and distances. The design's requirements enter first, the weaker side of each conflict giving way; the world is then one region like any other, which the design's arrangement splits into its rooms. What a region is made of and how far apart its parts sit are both unknowns, and regions are decided in priority order, not level by level.

This is the spirit of RSP, *Relative* Space Partitioning: defer absolutes as late as possible, and rely less on fixed phases. A region is an abstract thing whose boundary is put together one relative fact at a time, in any order ([rsp.md](rsp.md#layout)).

- **Layout only adds.** No layout decision removes a node, and what it adds is bounded: a connection turns at most once, through two nodes.
- **Nothing removes nodes between stages either.** The former yield phase dropped weak nodes after each level. It was removed before any stage starts adding nodes ([comparison](journal/2026-12-16-rsp-drops-yield.md)).
- **Sizing belongs to layout** (built, [rsp.md](rsp.md#reach)). Layout used to have one loose size, the gap: every room was a point that paths kept half a gap from and other rooms a gap from, so every room was in effect a disc one gap across. Atoms then gave rooms a count of their own, which layout didn't reserve, so a room lost atoms where a path passed too close. Room size can't come from available space after layout: by then a room's space is what its atoms grew to, and a later stage could only shrink it.
  - **Reach** is the term for a room's size in RSP: how far the room extends in a given direction, in gaps, as a minimum. A room has a reach in every direction, never one radius, so sizing is never disc-based; "size" names only the general idea. It is made of **arms**, each a direction and a length: along a connection, so one room keeps different gaps from different neighbours, or free. The room reaches out to the outline through its arms' ends. Rooms are rough convex polygons, such as a long hall or a room deep on one side, not discs.
  - **Every node has one, regions included.** A region's reach is known before it splits, and each arm passes at full length to the child facing it, down to a room.
  - **The gap between two rooms** is how far each reaches towards the other: along the connection for connected rooms, along the separation's direction otherwise.
  - **Layout takes it without new machinery.** A separation counts each room's point plus its reach in the separation's direction, so each split's smallest spacing keeps its closed form. Clear paths keep clear of a room's reach towards the path, and a turn's added nodes sit beyond every reach on their side. A reach is only a minimum, so moving children apart still always clears the way.
  - **Atoms fill each room out to its reach**, so its atom count follows from its shape and no passing path cuts into it.
  - **Reaches come from** reach requirements in the design, with their priority (a weaker one giving way), and for every room from today's sizes: short free arms in the widest gaps between its connections. Patterns giving the rooms they make a shape by role (a deep dead end, a long narrow room) remain an idea ([ideas](../tasks/ideas.md)). Reaches can arrive at any time, like other minimums.
  - **Limit:** a reach per direction describes only convex shapes. A room that wraps around something (an L or a U) is several nodes, made by subdivision or a room kind.
- **Room and connection kinds** stay a separate stage. Where it belongs is open: some kinds, such as a wide opening, change articulation and perhaps layout.

## Data models and transitions

Stages are named, never numbered or lettered in prose: the flow is meant to change as margen grows, with stages added, merged, split and moved. The **Order** column is only their current position, not an identity, so don't cite it elsewhere.

| Order | Stage | Model | Introduces | Randomness | Status |
|---|---|---|---|---|---|
| 1 | Design (`RspDesign`, `sample_design`) | Prioritized requirements: rooms, connections, directions and reach, and a depth | The design's vision | — (designed), or bounded when generated | Built ([rsp.md](rsp.md#designs)) |
| 2 | Layout (`resolve_layout`; the design's requirements, its arrangement, primary and secondary constraints and the forces rule, decided through the [resolution system](resolution.md)) | Hierarchical intent graph (`RspGraphHistory`: the arranged design, then one `RspGraph` per level, plus each level's splits): every edge has a frozen direction, every node a priority. `RspSeparation` per pair of design rooms and per child pair of every split, applying to whole subtrees (a relative BSP tree). `RspPlacement`: a position for every node in relative units, plus each split's and design region's spacing. Every node's reach (`RspPlacement::reaches`). The final graph gains two nodes for each connection that turns. The requirements that gave way | Which requirements hold; the design's arrangement (loop shapes, free directions, connections joining parts); children, sibling edges, loops and priorities; which child carries each edge, and where it passes the region's side; every node's reach; sidedness; relative distance; nodes where a connection turns; clear ways for every path | Free directions of the arrangement; bounded pattern orientation jitter; where each level's form sequence starts | Built ([rsp.md](rsp.md#layout)) |
| 3 | Absolute scale (`apply_absolute_scale`) | `RspPlacement` in metres, carrying its gap | Absolute scale: one designed unit (the gap in metres, default 10), applied once | — | Built ([rsp.md](rsp.md#absolute-scale)) |
| 4 | Ownership: atoms | The world divided into convex atoms grown from the hierarchy (`RspClaims`), each owned by a room, a route (a connection whose rooms don't touch) or the split whose spacing stretched that space open ([rsp-realization.md](rsp-realization.md#ownership)) | Every connection's doors and the atoms along its path, each room's atoms filling its reach, then the atoms around them (points → boundaries); not final shape | Bounded (filling, from the generation dice) | Built (`derive_atoms`, [rsp.md](rsp.md#atoms)) |
| 5 | Junction topology | Per level: junctions where two owners (or an owner and the outside) meet on one line, meeting points, the constraint each final junction realizes, and parents one level up ([rsp-realization.md](rsp-realization.md#junctions)) | Where owners meet: a cell complex of the world | — | Built (`derive_junctions`, [rsp.md](rsp.md#junctions)) |
| 6 | Articulation | Per side: roles and capabilities; per junction of every level: case, owner and articulation, chosen top-down; final level: forms (walls, posts, lintels, cover forms) and contracts (floors, openings) ([rsp-realization.md](rsp-realization.md#articulation)) | What happens where owners meet | — (choices are deterministic until alternatives exist) | Built, baseline only (`articulate`, [rsp.md](rsp.md#articulation-baseline)) |
| 7 | Room and connection kinds | Room kind per node, connection kind per edge (corridor, merged/composite, wide opening, …) | How the space between nodes is used ([task 0003](../tasks/0003-rsp-modular-space-between-nodes.md)) | Bounded, by context | Planned; position open |
| 8 | Footprints | Floor plan inside each room's atoms, fitted at the fixed scale by construction | Footprints | — | Planned |
| 9 | Realization → C ABI | Room features realized by modules from pools inside their floor contracts; forms meshed by their articulations; one scene description (mesh chunks by owner and surface, the player spawn) ([rsp-realization.md](rsp-realization.md)) | Meshing strategy, 3D geometry, engine data | Bounded, per feature path (dice wired; the baseline uses none) | Built, baseline only (`realize_scene`, [rsp.md](rsp.md#baseline-modules-and-scene)) |

```text
RspDesign (requirements)
  ─layout→ RspGraphHistory (with added nodes in its final graph), RspSeparation[], RspPlacement
  ─absolute scale→ RspPlacement (metres)
  ─ownership (atoms)→ RspClaims
  ─junctions→ RspJunctions
  ─articulation→ RspArticulation
  ─realization→ RspScene
  ─→ C ABI (MargenRspGraph) → host
```

A split (graph subdivision), in small steps:
1. Choose a pattern (form); for now from each level's sequence, later from context.
2. Orient it from the inherited edge directions, then turn it a little: towards passing a connection where the region at its other end already does, or at random.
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
- **Well-posed:** with sides fixed by the separations, separations and directions are linear in each split's spacing, so their smallest spacing has a closed form.
- **Clear paths:** the spacing then grows until every path, and every way out of the region, has room for its doors ([rsp.md](rsp.md#clear-paths)).
- **Turns:** a connection whose direction would stretch its split may turn through two added nodes instead ([rsp.md](rsp.md#turns)). Few connections part at a split, so every choice of which ones turn is compared, each at the smallest spacing where its paths are clear; at a design region, turns are added one at a time.
- **Order:** coarse levels resolve their spacing from their already-laid-out children, then positions are placed top-down.

This mirrors compaction in graph drawing's topology → shape → metrics pipeline.

Entry point: `margen_generate_rsp_graph` runs the whole flow for a sample design (layout through `generate_layout`) and exports every level's nodes, positions and intended directions ([C ABI](rsp.md#c-abi)). margen-godot's `MargenRspGraphView` (CompuQuest's `scenes/rsp_graph_debug.tscn`) draws any level with each node's reach outline, sizes each node by its priority and colours each edge by how far its drawn direction is from its intended one, relative to its own tolerance.

## Open questions

- Rooms' priorities come from the requirements naming them, and children's from the off-route fraction in patterns. How should priority weigh constraints of different kinds against each other?
- How should a game write its designs? Hosts choose among sample designs for now.
- Deep worlds are still mostly unowned space (79% at depth 5). Nodes along long connections and in leftover space are to fill it ([task 0014](../tasks/0014-rsp-layout-on-the-decision-system.md)).
- Should a turn have to save some minimum distance? A connection now turns for any saving, however small.
- Interlocking: packing each level loosely and only the last level precisely, so subtrees can nest into each other's gaps ([brainstorm](journal/2026-12-11-rsp-priority-density-brainstorm.md#prototype-results)). It needs leaf spacing that suits atoms first.
- Loops are regular polygons, loops at a room add up to at most 180°, and loops must make one convex shape ([rsp.md](rsp.md#arrangement)). Uneven loops, and arrangements such as grids and hubs, would each be one more kind of shape.
- Each split's spacing is minimal, but children sit only at their pattern directions: the closest layout per pattern, not a global optimum. A global convex solve remains a possible refinement.
- 3D and elevation remain out of scope.

## Next steps

Each is a later task.

Before them, [rsp-reasoning.md](rsp-reasoning.md) maps which guarantees are provable on paper and which rest on search or sweeps, rates the features by how easy they are to reason about, and lists candidates to simplify or remove. What is restructured comes from there.

1. **Room and connection kinds** ([task 0003](../tasks/0003-rsp-modular-space-between-nodes.md)), and where they belong in the flow.
2. **Footprints:** constructive fit inside each room's atoms at a fixed scale.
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
| 1 seed cell | Designs as prioritized requirements |
| 2 cell subdivision | Graph subdivision and layout; ownership derives the polygons (atoms) |
| 3 metric layout, 4 re-centring | Layout, then absolute scale. No relaxation, clamp, clearance scale-up or re-centring |
| 5 floor-plan fit | To become room and connection kinds (including composites), sizing in layout (radii no longer in subdivision) and footprints (constructive fit at a fixed scale) |
| 6–8 skinning, C ABI | Graph ABI replaced (`margen_generate_rsp_graph`); skinning replaced by realization, and its crate removed (last at `9ccd9a7`) |

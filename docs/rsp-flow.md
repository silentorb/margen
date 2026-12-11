# RSP generation flow

RSP generation as a sequence of **data models** and the **transitions** between them, from the design input to the engine boundary. [abstract-to-concrete.md](abstract-to-concrete.md) asks for that sequence to be many small steps, each with one concern. Stages 0–C and E are built; the later stages are designed but not yet built.

Detail on each built stage lives in [rsp.md](rsp.md). The direction for everything after C (ownership, features, junctions and output) is in [rsp-realization.md](rsp-realization.md). The flow was agreed in [task 0004](../tasks/0004-rsp-target-flow.md) and replaced the [previous flow](#previous-flow-removed).

## Principles

- **Subdivision is zooming in.** It goes from general to specific; it is not just a way to generate complexity. Example: a design of two nodes, the start and the end of a level, joined by one connection. Subdivision then adds more complex navigation between start and destination. Through every level, the coarse edge's meaning survives as a route between the regions its endpoints became.
- **Graph first.** Intent lives in the graph, and geometry only realizes it. Intended directions are continuous angles. They are frozen when an edge is created and inherited unchanged, so adding detail never changes the established shape.
- **Stages of constraints.**
  - **Primary constraints** (connections with orientation ranges) cannot determine a layout on their own.
  - **Secondary constraints** keep non-connected neighbours apart. Each one acts as one edge of a cell, so a node's cell becomes abstract: the set of separations around it. Polygons become optional and are derived late.
  - Later stages may add further constraints for other concerns.
- **Forces are a rule, not a solver.** The 2026-11-14 journal's force idea: connected nodes sit as close as they can be, and stretch only as far as needed. It is the bridge from orientation to distance and gets its own stage. Whatever solves it must be well-posed: deterministic, and always succeeding.
- Hierarchical uniform passes: coarse levels decide first, and finer levels refine within them.

## Data models and transitions

| # | Stage | Model | Introduces | Randomness | Status |
|---|---|---|---|---|---|
| 0 | Design input (`single_node_design`, `start_end_design`) | Coarse intent graph (`RspGraph`): nodes with levels; edges with intended directions (e.g. start → end, end east) | The design's vision | — (designed), or bounded when generated | Built |
| A | Graph subdivision (`subdivide_graph_fully`; primary constraints) | Hierarchical intent graph (`RspGraphHistory`: one `RspGraph` per pass, plus each pass's splits with form and rotation): every edge has a frozen direction; the orientation range is one constant (`angle_tolerance`) for now | Topology one level finer per pass: children, sibling edges, loops, which child inherits each edge | Bounded pattern orientation jitter; form-pool shuffle (choosing forms by context is still to come) | Built |
| B | Separation constraints (`derive_separations`; secondary) | `RspSeparation` per design pair and per child pair of every split, applying to whole subtrees (a relative BSP tree); the minimum gap is set in C | Sidedness / abstract cells | — | Built |
| C | Distance resolution (`resolve_distances`; forces rule) | `RspPlacement`: a position for every node in relative units, plus each split's spacing | Relative distance | — | Built |
| D | Absolute scale (`apply_absolute_scale`) | `RspPlacement` in metres, carrying its gap | Absolute scale: one designed unit (the gap in metres, default 4), applied once | — | Built ([rsp.md](rsp.md#absolute-scale-stage-d)) |
| E | Ownership: atoms (default) or line-cut claims | **Atoms:** the world divided into convex atoms grown from the hierarchy, each owned by a room, a route (a connection whose rooms don't touch) or the split whose spacing stretched that space open. **Claims:** nested convex claims cut by separation lines within C's gaps. Both in the `RspClaims` shape ([rsp-realization.md](rsp-realization.md#ownership)) | Ownership and topology (points → boundaries), not final shape | Atoms: bounded (seeding and filling, from the generation dice); claims: — | Built (`derive_atoms`, [rsp.md](rsp.md#atoms-stage-e); `derive_claims`, [rsp.md](rsp.md#claims-stage-e)) |
| E′ | Junction topology | Per level: junctions where two owners (claims, or the outside) meet on one line, meeting points, the constraint each final junction realizes, and parents one level up ([rsp-realization.md](rsp-realization.md#junctions)) | Where owners meet: a cell complex of the world | — | Built (`derive_junctions`, [rsp.md](rsp.md#junctions)) |
| E″ | Articulation | Per side: roles and capabilities; per junction of every level: case, owner and articulation, chosen top-down; final level: forms (walls, posts, lintels, cover forms) and contracts (floors, openings) ([rsp-realization.md](rsp-realization.md#articulation)) | What happens where owners meet | — (choices are deterministic until alternatives exist) | Built, baseline only (`articulate`, [rsp.md](rsp.md#articulation-baseline)) |
| F | Space allocation | Room kind per node, connection kind per edge (corridor, merged/composite, wide opening, …) | How the space between nodes is used ([task 0003](../tasks/0003-rsp-modular-space-between-nodes.md)) | Bounded, by context | Planned |
| G | Sizing | Room sizes | Room size (from available space) | Bounded variation | Planned |
| H | Footprints | Floor plan, fitted at the fixed scale by construction | Footprints | — | Planned |
| I–K | Realization → C ABI | Room features realized by modules from pools inside their floor contracts; forms meshed by their articulations; one scene description (mesh chunks by owner and surface, the player spawn) ([rsp-realization.md](rsp-realization.md)) | Meshing strategy, 3D geometry, engine data | Bounded, per feature path (dice wired; the baseline uses none) | Built, baseline only (`realize_scene`, [rsp.md](rsp.md#baseline-modules-and-scene)) |

```text
design ─A (× levels)→ RspGraphHistory ─B→ RspSeparation[] ─C→ RspPlacement ─D→ RspPlacement (metres) ─E (atoms or claims)→ RspClaims ─E′→ RspJunctions ─E″→ RspArticulation ─I–K→ RspScene ─→ C ABI (MargenRspGraph) → host
```

Stage A, in small steps per pass:
1. Choose a pattern (form); for now from per-level pools, later from context.
2. Orient it from the inherited edge directions, plus bounded jitter.
3. Assign each inherited edge to the child on its side of the pattern.
4. Give sibling edges their directions from the pattern.

No geometry is involved.

Stage B derives every separation from A:
- **Within a pattern:** one per pair of children, including non-connected siblings such as Ternary Open's missing side.
- **Inherited:** once two coarse nodes are separated ("A's subtree lies west of B's"), every pair of their descendants inherits that separation. Coarse shape is therefore fixed by construction.
- **Consistent with connections:** the edge between two nodes always shares its angle with the separation made where their ancestry parted.

Stage C resolves the forces rule by hierarchical compaction:
- **Objective:** connected nodes as close as possible.
- **Constraints:** orientation ranges (cone conditions) and separations (half-plane conditions with gaps).
- **Well-posed:** with sides fixed by A and B, every condition is linear in each split's spacing, so each spacing has a closed-form minimum. No search, no iteration, always feasible.
- **Order:** coarse levels resolve their spacing from their already-laid-out children, then positions are placed top-down.

This mirrors compaction in graph drawing's topology → shape → metrics pipeline.

Entry point: `margen_generate_rsp_graph` runs 0 → C and exports every level's nodes, positions and intended directions ([C ABI](rsp.md#c-abi)). margen-godot's `MargenRspGraphView` (marloth `scenes/rsp_graph_debug.tscn`) draws any level and colours each edge by how far its drawn direction is from its intended one.

## Open questions

- How is each edge's orientation tolerance set? For now it is one constant (`angle_tolerance`, 20°); per-edge tolerance is open.
- How should designs of more than two nodes be resolved? Stage C supports one or two design nodes for now.
- Each split's spacing is minimal, but children sit only at their pattern directions: the closest layout per pattern, not a global optimum. A global convex solve remains a possible refinement.
- 3D and elevation remain out of scope.

## Next steps

Each is a later task.

1. **F / G:** space allocation and sizing ([task 0003](../tasks/0003-rsp-modular-space-between-nodes.md)).
2. **H:** constructive footprint fit at a fixed scale.
3. **I–K:** alternative modules and articulations, one at a time ([rsp-realization.md](rsp-realization.md) build step 4).

## Previous flow (removed)

Until 2026-12-06 RSP ran a different flow, built in parallel with this one and then removed. Its last version is margen commit `dd6538f`.

```text
seed ─1→ RspLayer ─2 (× levels)→ RspHistory ─3→ RspLayout ─4→ re-centred RspLayer ─5→ RspFloorPlan ─6→ skinners ─7→ RspMesh ─8→ C ABI
```

- **1–2, cell subdivision:** one seed cell (a unit square) cut at random angles into nested convex cells, with each edge's angle read back from the cell centroids and each edge inherited by whichever child held its doorway. One step decided topology, sidedness, shape and position. Directions drifted up to about 90° as detail was added, and absolute room radii were rolled during subdivision.
- **3, metric layout:** iterative relaxation (angle bands, springs, repulsion), clamped inside the cells, then a clearance scale-up. Each step repaired the one before.
- **4–5, floor-plan fit:** rooms re-centred on their cells' inscribed circles, then rooms and pathways fitted into the cells with margins by a scale search.
- **6–8:** skinner assignment, meshing and the C ABI.

Why it was replaced ([journal review](journal/2026-12-06-rsp-guideline-review.md)): the cells only *seemed* to resolve the graph, because the constraints were read back from random geometry; and relaxation, the solver of the forces rule, had no guarantee and fought the clamps. The rule itself survives as stage C.

| Previous | Now |
|---|---|
| 1 seed cell | One kind of design input (0) |
| 2 cell subdivision | A (graph subdivision), B (separations) and C (distances); E derives the polygons (atoms, or line-cut claims) |
| 3 metric layout, 4 re-centring | C, then D. No relaxation, clamp, clearance scale-up or re-centring |
| 5 floor-plan fit | To become F (space allocation, including composites), G (sizing; radii no longer in subdivision) and H (constructive fit at a fixed scale) |
| 6–8 skinning, C ABI | Graph ABI replaced (`margen_generate_rsp_graph`); skinning replaced by realization (I–K), and its crate removed (last at `9ccd9a7`) |

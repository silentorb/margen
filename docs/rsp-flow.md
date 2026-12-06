# RSP generation flow

RSP generation as a sequence of **data models** and the **transitions** between them, from the seed to the engine boundary. [abstract-to-concrete.md](abstract-to-concrete.md) asks for that sequence to be many small steps, each with one concern. This doc records what the sequence is today ([Current flow](#current-flow)) and where it is headed ([Target flow](#target-flow)). RSP moves toward the target one transition at a time.

Detail on each step lives in [rsp.md](rsp.md) (subdivision and layout) and [rsp-skinning.md](rsp-skinning.md) (skinning).

## Data models

| Model | Crate | Holds | Stage meaning |
|---|---|---|---|
| `RspGraph` | `margen_rsp` | Nodes (`id`, `level`, `parent`) and constraints (`subject`, `angle`, `reference`) | Relative graph; no positions. Its angles are read from the partition, so it never exists without one |
| `RspPartition` | `margen_rsp` | Convex cells, node points and one doorway per constraint | Geometry of one layer |
| `RspLayer` | `margen_rsp` | `graph` + `partition` + `radii` (rolled room radius per leaf) | One stage of generation. The same type stands for the scale-free partition, the metric layout, and the re-centred, scaled layer inside a floor plan |
| `RspHistory` | `margen_rsp` | `layers`: one `RspLayer` per subdivision pass | Every coarse layer, seed first. Only `final_layer()` is consumed today |
| `RspLayout` | `margen_rsp_generation` | `layer` (`RspLayer`) + `stats` (`RspLayoutStats`) | Final layer in absolute layout units |
| `RspFloorPlan` | `margen_rsp_skinning` | `layer` (scaled, doorways moved to door centres), `scale`, `rooms` (`RspRoom`), `pieces` (`RspFloorPiece`), `composites` (`RspComposite`) | 2D footprints: rooms, half-pathways and necks |
| `RspPieceSkinner` (one per piece) | `margen_rsp_skinning` | Meshing strategy per floor piece (today always `Slab`) | Delegation seam for region- or biome-specific meshing |
| `RspMesh` | `margen_rsp_skinning` | Positions, normals, indices, and `RspMeshPiece` ranges by `RspSurface` (`Floor`, `Wall`, `Ceiling`) | 3D geometry |
| `MargenRspGraph`, `MargenRspSkin` | `margen_ffi` | Opaque C ABI handles over the final layout and over the floor plan + mesh | Engine boundary |

## Current flow

```text
seed ─1→ RspLayer ─2 (× levels)→ RspHistory ─final_layer→ RspLayer
     ─3→ RspLayout ─4→ RspLayer (re-centred) ─5→ RspFloorPlan
     ─6→ [RspPieceSkinner] ─7→ RspMesh ─8→ C ABI → host
```

| # | Transition | In → out | Responsibility | Introduces | Randomness |
|---|---|---|---|---|---|
| 1 | `seed_rsp_layer` | — → `RspLayer` | One node at the top level | A unit-square cell | — |
| 2 | `subdivide_rsp_pass` (once per level) | `RspLayer` → `RspLayer` | Replace every node above level 0 by 2 or 3 children that tile its cell | Topology (children, sibling edges, loops); which child inherits each edge; sidedness; cell shapes; points (centroids); doorways; angles read back from points; room radii and area-weighted cuts (final pass only) | Cut angle and ternary rotation, form-pool shuffle, Ternary Open drop, radius rolls |
| 3 | `layout_rsp_metric_2d` | `RspLayer` → `RspLayout` | Give the final layer absolute size and relax its points | Absolute scale; relaxed points (forces, clamp into 80% of the cell, clearance scale-up) | — |
| 4 | `center_rooms` (inside `fit_floor_plan`) | `RspLayer` → `RspLayer` | Move each point to its cell's largest inscribed circle | Point positions | — |
| 5 | `fit_floor_plan` | `RspLayer` → `RspFloorPlan` | Fit rooms and pathways into the cells with margins | Door slots and widths; room polygons; half-pathways; skin scale (doubled until a fit succeeds, then bisected); composite rooms (fit, merge close rooms, refit) | — |
| 6 | `assign_skinners` | `RspFloorPlan` → one `RspPieceSkinner` per piece | Choose how each piece is meshed | Meshing strategy; enclosure height (`RspSkinDebug` is read only here) | — |
| 7 | `skin_floor_plan` | `RspFloorPlan` + skinners → `RspMesh` | Emit triangles | Floor slabs, walls, ceilings (3D) | — |
| 8 | C ABI (`margen_ffi`) | → opaque handles → host | Export datasets | Engine data (host side) | — |

Entry points:
- `margen_generate_rsp_skeletal` runs steps 1–3 for the graph view (`MargenRspGraph`: ids, parents, angles, positions, cells, doorways).
- `margen_generate_rsp_skin` runs steps 1–7 (`MargenRspSkin`).
- In Rust, `generate_skeletal_rsp` covers steps 1–2, and `skin_rsp_layer` covers steps 5–7, step 4 included.

Details: subdivision in [rsp.md](rsp.md#subdivision-forms) and [Cells and doorways](rsp.md#cells-and-doorways); layout in [Metric layout](rsp.md#metric-layout); steps 4–7 in [rsp-skinning.md](rsp-skinning.md#pipeline).

## Shape of the current flow

Observations, not proposals:

- **No relative-only stage.** `RspGraph` holds no positions, but each pass produces it together with its partition and reads its angles from that geometry. Relative nodes and cell partitioning are one step, not two ([Inheritance](rsp.md#inheritance)).
- **One type, several stages.** `RspLayer` stands for the scale-free partition (steps 1–2), the metric layout (step 3), the re-centred layer (step 4), and the scaled layer inside the floor plan (step 5). The type doesn't say which stage it holds. It also carries `radii`, a concrete field, from step 2 onward ([Room radii](rsp.md#room-radii-and-weighted-leaf-splits)).
- **Two big leaps.**
  - Step 2 decides topology, sidedness, shape and position at once.
  - Step 5 goes from points in cells to finished footprints: door slots, rooms, pathways, scale and merging. The space between nodes ([task 0003](../tasks/0003-rsp-modular-space-between-nodes.md)) has no stage of its own.
- **Steps 3 and 4 only move points,** and step 4 discards step 3's points. The graph view (steps 1–3) and the world (steps 1–7) therefore place nodes differently ([Metric layout](rsp.md#metric-layout) callouts).
- **Concrete concepts enter early.** Room radii are rolled and shape cuts in step 2, and drive step 3's springs.
- **Coarse layers go unused.** `RspHistory` keeps every layer, but every later step reads only the final one.

## Target flow

Agreed in [task 0004](../tasks/0004-rsp-target-flow.md). This is a design to migrate toward, not a description of the code.

### Principles

- **Subdivision is zooming in.** It goes from general to specific; it is not just a way to generate complexity. Example: a design of two nodes, the start and the end of a level, joined by one connection. Subdivision then adds more complex navigation between start and destination. Through every level, the coarse edge's meaning survives as a route between the regions its endpoints became.
- **Graph first.** Intent lives in the graph, and geometry only realizes it. Intended directions are continuous angles. They are frozen when an edge is created and inherited unchanged, so adding detail never changes the established shape.
- **Stages of constraints.**
  - **Primary constraints** (connections with orientation ranges) cannot determine a layout on their own.
  - **Secondary constraints** keep non-connected neighbours apart. Each one acts as one edge of a cell, so a node's cell becomes abstract: the set of separations around it. Polygons become optional and are derived late.
  - Later stages may add further constraints for other concerns.
- **Forces are a rule, not a solver.** The 2026-11-14 journal's force idea: connected nodes sit as close as they can be, and stretch only as far as needed. It is the bridge from orientation to distance and gets its own stage. Whatever solves it must be well-posed: deterministic, and always succeeding.
- Hierarchical uniform passes stay: coarse levels decide first, and finer levels refine within them.

### Data models and transitions

| # | Stage | Model | Introduces | Randomness |
|---|---|---|---|---|
| 0 | Design input (`single_node_design`, `start_end_design`) | Coarse intent graph (`RspGraph`): nodes with levels; edges with intended directions (e.g. start → end, end east) | The design's vision | — (designed), or bounded when generated |
| A | Graph subdivision (`subdivide_graph_fully`; primary constraints) | Hierarchical intent graph (`RspGraphHistory`: one `RspGraph` per pass, plus each pass's splits with form and rotation; tolerance not stored yet): every edge has a frozen direction plus a tolerance (orientation range) | Topology one level finer per pass: children, sibling edges, loops, which child inherits each edge | Bounded pattern orientation jitter; pattern choice by context within pool proportions |
| B | Separation constraints (`derive_separations`; secondary) | `RspSeparation` per design pair and per child pair of every split, applying to whole subtrees (a relative BSP tree); the minimum gap is set in C | Sidedness / abstract cells | — |
| C | Distance resolution (`resolve_distances`; forces rule) | `RspPlacement`: a position for every node in relative units, plus each split's spacing | Relative distance | — |
| D | Absolute scale | Positions in absolute units | Absolute scale (one designed unit, applied uniformly) | — |
| E | Boundaries (optional) | Concrete cell polygons from positions and separation lines | Concrete boundaries (points → boundaries) | — |
| F | Space allocation | Room kind per node, connection kind per edge (corridor, merged/composite, wide opening, …) | How the space between nodes is used ([task 0003](../tasks/0003-rsp-modular-space-between-nodes.md)) | Bounded, by context |
| G | Sizing | Room sizes | Room size (from available space) | Bounded variation |
| H | Footprints | Floor plan, fitted at the fixed scale by construction | Footprints | — |
| I–K | Skinner assignment → mesh → C ABI | As in the current flow | Meshing strategy, 3D geometry, engine data | — |

Stage A, in small steps per pass:
1. Choose a pattern (form) from context.
2. Orient it from the inherited edge directions, plus bounded jitter.
3. Assign each inherited edge to the child on its side of the pattern.
4. Give sibling edges their directions from the pattern.

No geometry is involved.

Stage B derives every separation from A:
- **Within a pattern:** non-connected siblings, for example Ternary Open's missing side.
- **Inherited:** once two coarse nodes are separated ("A's subtree lies west of B's"), every pair of their descendants inherits that separation. Coarse shape is therefore fixed by construction.
- **Implied by connections:** connected neighbours are also separated across their shared boundary.

Stage C resolves the forces rule:
- **Objective:** minimise connected distances.
- **Constraints:** orientation ranges (cone conditions) and separations (half-plane conditions with gaps).
- **Well-posed:** with sides fixed by A and B, every condition is linear, so the problem has a deterministic solution, for example a linear program.
- **Fit to the rule:** "stretch as needed" is the feasible region, and "as close as possible" is the objective.
- **Order:** coarse levels resolve first, and each finer level stays within its coarse result.

This mirrors compaction in graph drawing's topology → shape → metrics pipeline.

### Current → target mapping

| Current | Target |
|---|---|
| 1 `seed_rsp_layer` | One kind of design input (0) |
| 2 `subdivide_rsp_pass` | Split into A (graph subdivision), B (separations) and C (distances). E derives polygons, if they are still needed |
| 3 `layout_rsp_metric_2d`, 4 `center_rooms` | Replaced by C and D. No relaxation, clamp, clearance scale-up or re-centring |
| 5 `fit_floor_plan` | Split into F (space allocation, including composites), G (sizing; radii leave subdivision) and H (constructive fit at a fixed scale, with no scale search or refit) |
| 6–8 | Kept |

### Superseded

- **Polygon cells as the resolver.** Today's cells seem to resolve the graph, but the constraints are read back from random geometry, so nothing is resolved. Containment moves to separation constraints (B). Polygons become an optional late product (E).
- **Iterative relaxation as the solver of the forces rule.** The rule stays (C). Relaxation's flaws (no guarantee, clamps fighting forces, global coupling, physics knobs) belong to that solver, not to the rule.

### Open questions

- ~~Which non-connected pairs need separations, and should they be pairwise or group-wide?~~ Decided in migration step 2: hierarchical. One separation per child pair per split covers every pair of nodes through their lowest common ancestor ([Separation constraints](rsp.md#separation-constraints-target-stage-b)).
- How is each edge's orientation tolerance set? For now it is one constant (`angle_tolerance`, 20°); per-edge tolerance is open.
- ~~Which solver?~~ Decided in migration step 3: hierarchical compaction, closed form per split ([Distance resolution](rsp.md#distance-resolution-target-stage-c)). A global convex solve remains a possible refinement.
- How should designs of more than two nodes be resolved? Stage C supports one or two design nodes for now.
- Is E needed before F, or can F work from separations directly?
- 3D and elevation remain out of scope.

### Migration order

The target flow is built as a **parallel path**: new code beside the current flow, which stays unmodified. When the new path can replace current steps 2–5, a later step switches the C ABI and hosts over and retires the old code.

Changing step 2 in place doesn't work:
- Stage A gives each inherited edge to a child by direction, while today's cuts give it to whichever child holds the doorway. Making the cuts follow A would need repair steps.
- Nothing downstream can use A's graph-only output until C produces positions.

The new path was verified by unit tests until C existed. Since stage C it is also viewable in Godot: `margen_generate_rsp_target` feeds margen-godot's `MargenRspTargetView` (marloth `scenes/rsp_target_debug.tscn`), which draws any level and colours each edge by how far its drawn direction is from its intended one.

Each step below is a later task. The current flow keeps working until its step is replaced.

1. **0 + A (done):** design inputs (`single_node_design`, `start_end_design`) and graph subdivision with frozen directions (`subdivide_graph_fully`), plus a direction-drift measure for comparing it with today's subdivision ([Graph subdivision](rsp.md#graph-subdivision-target-stage-a)).
2. **B (done):** separation constraints derived from A (`derive_separations`, [Separation constraints](rsp.md#separation-constraints-target-stage-b)).
3. **C (done):** distance resolution for A + B by hierarchical compaction (`resolve_distances`, [Distance resolution](rsp.md#distance-resolution-target-stage-c)). On the new path it takes the place of relaxation, clamping and re-centring.
4. **E:** boundaries derived from C, retiring polygon subdivision.
5. **F / G:** space allocation and sizing (task 0003 and the radii), retiring radii in subdivision.
6. **H:** constructive footprint fit at a fixed scale.

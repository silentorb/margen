# RSP generation flow

RSP generation as a sequence of **data models** and the **transitions** between them, from the seed to the engine boundary. [abstract-to-concrete.md](abstract-to-concrete.md) asks for that sequence to be many small steps, each with one concern. This doc records what the sequence is today. A target flow will be written beside it ([task 0004](../tasks/0004-rsp-target-flow.md)), and RSP will move toward it one transition at a time.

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

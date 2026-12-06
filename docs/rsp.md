# Relative Space Partitioning (RSP)

Experimental parallel path beside the hex-grid generation pipeline. Intent comes from the design journal (`docs/journal/2026-11-14.md`): define node graphs by **relative direction constraints**, defer absolute distance/scale until late realization.

The end-to-end flow (data models and transitions, seed to C ABI) is in [rsp-flow.md](rsp-flow.md).

## Crates

| Crate | Role |
|-------|------|
| `margen_rsp` | Core model: nodes with levels, radian angles, constraints, graph, partition (cells / points / doorways) |
| `margen_rsp_generation` | Generators (skeletal seed + cell-partition subdivision + contained metric layout + embedding validator) |
| `margen_rsp_skinning` | Floor slabs: rooms and pathways fitted into the partition with margins, plus a per-piece skinner seam ([rsp-skinning.md](rsp-skinning.md)) |

None of these crates depends on `margen_generation*`. Hosts consume results through `margen_ffi` / `include/margen.h`.

## Levels

Each node has an integer `level`: remaining subdivisions until the bottom (**0**). Greater values are coarser / higher level. The skeletal generator’s `subdivisions` argument sets the seed node’s level (default hosts use **2**).

Each node also stores an optional immediate `parent` id: the node it replaced during a split (`None` for the seed / roots). Parents are removed from the active graph after a pass but remain available via ancestry and history.

## Subdivision history

`generate_skeletal_rsp` / `subdivide_rsp_fully` return an [`RspHistory`](crates/margen_rsp/src/lib.rs) whose `layers` vector keeps a full snapshot per stage. Each `RspLayer` is the relative `RspGraph` plus its `RspPartition` (cells, node points, doorways; see [Cells and doorways](#cells-and-doorways)):

| Index | Contents |
|-------|----------|
| `[0]` | Pre-subdivision input (seed for skeletal) |
| `[1..]` | Layer after each subdivision pass |
| last | Level-0 leaves used for layout / FFI |

Later pipeline steps can read coarser layers; hosts that only need the final layer use `history.final_layer()` (or `history.final_graph()` for the graph alone).

## Angle model (2D)

Constraint directions are planar **radians** in margen XY (RH Z-up):

| Angle | Meaning |
|-------|---------|
| `0` | +X east |
| `π/2` | +Y north |

An `RspConstraint` means **subject lies at `angle` relative to reference**. Connections and constraints are the same thing for now (traversable paths only). 3D / elevation constraints are out of scope.

## Subdivision forms

Each parent with `level > 0` is replaced by children at `level - 1` using one of three forms:

| Form | Children | Sibling edges |
|------|----------|---------------|
| **Binary** | Parent cell cut by a line through its centroid at a random angle | 1 |
| **Ternary open** | Parent cell cut by three rays at 120° from its centroid (random base rotation) | 2 (one side omitted at random) |
| **Ternary closed** | Same three wedges | 3 (closed loop) |

### Randomness

Randomness is currently a **core driver** of RSP shape, which does not yet follow [randomness.md](randomness.md): random cut angles, not context, decide cell shape. This is marked for re-evaluation. The random choices are:

- the binary cut angle;
- the ternary base rotation;
- the dropped side of a Ternary Open split;
- leaf room radius rolls.

The per-level form pools below follow the preferred pattern for their proportions, which are deterministic. The arrangement is still random, though (see the callout there).

### Per-level form pools

Forms are **not** rolled independently per parent. At the start of each pass, parents are grouped by `level`. For each group of size `N`, a pool of `N` forms is built from **`loop_weight`** ∈ `[0, 1]`:

- **Ternary closed** share = `loop_weight`
- **Binary** and **Ternary open** each get `(1 - loop_weight) / 2`

Integer slot counts use largest-remainder (Hamilton) allocation; remainder ties break in Binary → TernaryOpen → TernaryClosed order. The pool is then shuffled and assigned one-to-one to that group’s parents.

Default `loop_weight` is **`2/3`** (`DEFAULT_LOOP_WEIGHT`) — double the original equal-share `1/3`. Hosts such as `MargenRspGraphView` expose this as an inspector property.

**Randomness:** a shuffle decides which parent gets which form, not context. A thin sliver can receive a ternary split, and neither the parent's cell shape nor its neighbours play a part. That falls short of [randomness.md](randomness.md) (structure from context, randomness only as variation) and is marked for re-evaluation.

### Room radii and weighted leaf splits

Every leaf rolls a **room radius** (layout units, uniform in `RspRoomRadius { min, max }`, default `[18, 42]`) at the moment the final pass creates it. The radii live in `RspLayer::radii`. Unlike the partition they are absolute, so scaling the partition never changes them.

**Concrete concept:** absolute room size enters during subdivision, an abstract stage, and shapes the final pass's cuts (and the layout springs below). That contradicts [abstract-to-concrete.md](abstract-to-concrete.md) and is marked for re-evaluation.

The final pass uses them to shape its cuts: each child gets an area share of about `r_k² / Σr²`. Shares are blended toward equal until they fit `BINARY_SHARE_RANGE` (`[0.2, 0.8]`) or `TERNARY_SHARE_RANGE` (`[0.2, 0.4]`).

- **Binary:** the line keeps its rolled angle but is offset (bisection) until the left side holds its share. The split centre and the sibling doorway are the **midpoint of that chord**, strictly inside the parent.
- **Ternary:** the rays stay rooted at the centroid. Ray 0 keeps the rolled base angle, and rays 1 and 2 turn (bisection) until wedges 0 and 1 hold their shares; wedge 2 takes the rest.

Higher passes are unweighted (centroid cuts, 120° rays), since a node's eventual rooms are unknown when it splits.

**Outcome change:** the radius rolls consume dice, so every seeded graph differs from the previous algorithm's.

### Inheritance

When a parent is replaced, each of its connections is inherited by **exactly one child: the one whose cell holds the edge’s doorway**. When the doorway lies exactly on a new split wall, both children hold it and the lowest child id wins. The doorway itself is unchanged.

Every angle is the direction between the endpoint **node points** (cell centroids during subdivision), so the relative constraints always describe a drawing that actually exists.

**Lower frequencies drift:** angles are recomputed from the children's centroids after every split, and nothing keeps an inherited edge near its parent edge's direction. An edge pointing east at one level can point north-east a level later. Constraints are read back from randomly cut geometry, so the abstract graph never states an intent for geometry to realize. That contradicts [abstract-to-concrete.md](abstract-to-concrete.md) (adding detail must not change the established shape; early steps define the vision) and is marked for re-evaluation; see [task 0002](../tasks/0002-rsp-neighbour-constraints-shape-cells.md).

## Cells and doorways

Children are confined to bounds inside their parent at every level. The seed owns a unit square **cell**. Each split divides the parent’s cell into 2 or 3 convex child cells, so a leaf’s cell lies inside its parent’s, which lies inside its grandparent’s, and so on up to the seed. Each edge has a **doorway**: a point on the wall shared by its two endpoint cells. The edge is drawn `subject → doorway → reference`.

### Invariants (every layer)

1. **I1 (partition):** cells are convex (counter-clockwise), have positive area and disjoint interiors, and tile the seed square.
2. **I2 (node inside):** each node point lies strictly inside its own cell.
3. **I3 (doorway on wall):** each constraint has one doorway, stored as a vertex of both endpoint cells, and no two constraints share a doorway.

### Why nothing can overlap

If I1–I3 hold, no two nodes coincide, and two edge drawings meet only at a node they share.

- A half-edge `[node point, doorway]` runs from an interior point to a boundary point of a convex cell. Every point of it except the doorway is therefore in the cell’s interior.
- **Halves in different cells:** the interiors are disjoint, so the halves can meet only at boundary points. Those are just their doorways, which differ (I3) unless both halves belong to the same edge.
- **Halves in the same cell:** both start at the node point. They overlap only if they point the same way. A ray from an interior point leaves a convex cell exactly once, so that would mean the same doorway, which I3 rules out.
- **Node points:** each is interior to its own cell (I2). It lies on no other cell’s half-edges, and on its own only as their start point.

### Why splits keep the invariants

The proof is by induction from the seed, which is one cell with no edges.

- **Binary:** a line through the centroid yields two convex halves. Each keeps at least 4/9 of the parent’s area (Grünbaum), so neither is degenerate. The sibling doorway is the centroid itself: it lies on the wall and strictly inside the parent.
- **Weighted binary (final pass):** the offset line still cuts the parent into two convex halves, each holding at least 0.2 of its area. The sibling doorway is the chord midpoint, which lies on the wall and strictly inside the parent.
- **Ternary:** each child is the parent intersected with a 120° wedge (two half-planes), so it is convex. Its interior is non-empty because the centroid is interior. The sibling doorways are the wall midpoints, inserted as vertices of both adjacent children.
- **Weighted ternary (final pass):** each share is at most 0.4 < 4/9. A wedge spanning π or more would contain a half-plane through the centroid, which holds at least 4/9 of the area. So every wedge spans less than π, and the children are convex as before.
- **Inherited doorways:** these are parent vertices, and splits copy boundary vertices into children verbatim. Each ray’s exit point is computed once and shared by both adjacent wedges. Ownership is therefore decided by construction (a bit-identical vertex), never by a separate point-in-polygon test.
- **New doorways** lie strictly inside the parent. Every older doorway lies on the parent’s boundary or outside it, so the new ones are distinct.
- **Child node points** are cell centroids, which are strictly interior.

The proof is stated in exact arithmetic. Geometry runs in `f64`, and `validate_rsp_embedding` re-checks I1–I3 and edge conflicts independently, using a clearance tolerance of 1e-9 × the partition diagonal. Tests sweep seeds × depths × `loop_weight`.

**Outcome change:** the cell-based splits replace the earlier fixed-offset embedding, so seeded graphs differ from those of the previous algorithm.

## Skeletal generator

`generate_skeletal_rsp(dice, subdivisions, loop_weight, room_radius)` seeds one node (`id = 0`, `level = subdivisions.max(0)`, `parent = None`), then fully subdivides until all nodes are level 0, returning the full [`RspHistory`](#subdivision-history). Leaf count depends on depth and how many ternary splits appear. The relative `RspGraph` stores no positions; the geometry lives beside it in each layer’s `RspPartition`, in the scale-free seed square.

## Metric layout

`layout_rsp_metric_2d(layer, config)` produces a derived `RspLayout` (the realized layer + stats) for pipeline and preview use. Every step preserves I1–I3:

1. **Scale** the whole partition uniformly so the mean straight edge length equals the mean spring length (below).
2. **Relax** node points from their cell centroids:
   - soft angle bands (force only outside `angle_tolerance`);
   - length springs toward `r_a + r_b + preferred_pathway_length` (default 60), or `preferred_edge_length` when an endpoint has no radius;
   - soft repulsion within `max(min_separation, r_a + r_b)`.

   **Concrete concept:** the springs and repulsion use absolute room radii, so layout is shaped by a concrete concern. That contradicts [abstract-to-concrete.md](abstract-to-concrete.md) and is marked for re-evaluation.
3. **Clamp** after every step: each point moves toward its cell centroid until it is inside the cell shrunk to `CELL_CLAMP_SCALE` (0.8). That keeps it strictly inside its cell (I2).
4. **Clearance:** scale up uniformly once more, only if needed. Afterwards node points are at least `min_separation` apart, and every node point is at least `min_separation / 2` from any edge drawing it is not part of. This is a hard guarantee, so drawn node markers of radius ≤ `min_separation / 2` never overlap each other or a foreign edge.

**Downstream cleanup:** relaxation exists because centroids of randomly cut cells fit their constraints poorly. The clamp and the clearance scale-up then correct the relaxation in turn. Each step repairs the one before it, which contradicts the intentional-steps rule in [abstract-to-concrete.md](abstract-to-concrete.md) and is marked for re-evaluation. Shape should be right when the cut is made ([task 0002](../tasks/0002-rsp-neighbour-constraints-shape-cells.md)).

**Optimisation, not construction:** relaxation runs a fixed number of iterations with no guarantee that it satisfies the constraints. `max_angle_residual` reports how far it falls short. It is deterministic, but it is still an open-ended search rather than a step that produces its result directly. That goes against the spirit of [distilled-creativity.md](distilled-creativity.md) and is marked for re-evaluation.

**Concrete concept:** this step introduces absolute scale (`preferred_edge_length`, `min_separation`), not only through the room radii.

**Presentation shapes layout:** `min_separation` is sized so that preview node markers don't overlap. A debug-drawing concern therefore decides layout scale and repulsion. That contradicts [abstract-to-concrete.md](abstract-to-concrete.md) (influence flows one way) and is marked for re-evaluation.

Stats report:

- iterations
- min pairwise distance
- min node–foreign-edge distance
- max angle residual (excess outside the deadband)
- mean edge length
- `clearance_scale`
- `crossings` (validator conflicts; always 0)

The layout does **not** scale further to fit every room in its cell. Doing so let one thin cell spread the whole map 1–4×. Skinning shrinks the few rooms whose cells are too thin instead ([rsp-skinning.md](rsp-skinning.md)).

Defaults: `preferred_edge_length = 120`, `preferred_pathway_length = 60`, `min_separation = 60` (preview markers are radius 27). The C ABI runs this layout when it builds an opaque `MargenRspGraph`. It exports positions through `margen_rsp_graph_bulk`, and cells and doorways through `margen_rsp_graph_geometry`.

## C ABI

- `margen_generate_rsp_skeletal(seed, subdivisions, loop_weight, out_handle)` → opaque `MargenRspGraph` (final layer only; default room radius range, radii not exported yet)
- Bulk node ids, immediate parent ids (parallel; `UINT32_MAX` = no parent), constraints (`float angle`), and metric layout positions
- `margen_rsp_graph_geometry`:
  - Doorways, parallel to constraints. Hosts draw `subject → doorway → reference`.
  - Cells, parallel to node ids: counter-clockwise polygons addressed by `cell_offsets` / `cell_counts` into `cell_vertices`.
- Debug builds assert `validate_rsp_embedding` on the realized layer before export
- Free with `margen_rsp_graph_free`
- Full layer stacks are not exported over the ABI yet
- Skinned slabs: `margen_generate_rsp_skin` and friends ([rsp-skinning.md](rsp-skinning.md#c-abi))
- **Target flow** (stages 0 → C, [rsp-flow.md](rsp-flow.md#target-flow)):
  - `margen_generate_rsp_target(seed, MargenRspTargetConfig*, out_handle)` runs design input (`design` 0 = single node, 1 = start → end), graph subdivision, separations and distance resolution. Invalid numbers fall back to defaults; an unknown design is `MARGEN_ERR_INVALID_ARGUMENT`.
  - `margen_rsp_target_nodes`: every node of every level (sorted ids, parents, levels, positions in relative units).
  - `margen_rsp_target_layers`: each level's node ids and constraints (intended angles), as offsets and counts.
  - Free with `margen_rsp_target_free`. Debug builds assert `validate_placement`.

## Graph subdivision (target stage A)

Migration step 1 of the [target flow](rsp-flow.md#target-flow), in `graph_subdivision.rs`. It runs **beside** the subdivision above, which it does not change, and nothing in the C ABI uses it yet. It zooms a design graph in, one level per pass, **without any geometry**. Every edge's angle is its *intended* direction: frozen when the edge is created and inherited unchanged.

**Design inputs (stage 0):**
- `single_node_design(level)`: one node, no edges (today's seed as a graph).
- `start_end_design(level)`: the start (node 0) and the end (node 1) of a level, with the end east of the start (angle 0).

**Patterns:**
- Binary children sit at `0` and `π` in the pattern frame.
- Ternary children sit at `π/2 + k·2π/3`, joined in a loop (Closed) or with one side left out (Open).
- Forms come from the same per-level pools as above (`allocate_split_forms`).

**Each pass**, for every parent (reading only the previous graph, so splits don't depend on each other):

1. **Exits:** every edge of the parent, with the direction toward its neighbour. That is the edge's angle when the parent is the reference, and the opposite angle when it is the subject.
2. **Orient** (`orient_pattern`):
   - Child directions repeat with period `P = 2π / n`, so exit directions are compared mod `P`.
   - The smallest arc holding them all is the complement of their largest gap. The first child's direction goes to that arc's centre, and every exit then lies within half the arc of some child.
   - `slack = P/2 − arc/2` is how far the pattern can turn before any exit changes child.
   - This is closed-form, with no search. With no exits, the rotation is 0.
3. **Jitter** (`jitter_rotation`): a uniform turn in `±min(orientation_jitter, slack / 2)`. The default is 15°. It never changes which child an exit goes to.
4. **Assign** (`assign_exits`): each exit goes to the child whose direction is angularly closest. Ties go to the lowest index.
5. **Open drop** (`open_drop`, Ternary Open only):
   - The child holding the most exits is the hub.
   - The side between the other two children is left out, so routes through the parent pass the hub.
6. **Sibling edges:** child `j` relative to child `i` takes the direction from `i`'s pattern position to `j`'s.
7. **Rebuild:** children get level `level − 1` and `parent`. Inherited edges keep their index and their exact angle, and move to the assigned children. Sibling edges are appended.

`subdivide_graph_fully` repeats passes until every node is at level 0. It returns an `RspGraphHistory`: one graph per pass with the design first, and each pass's splits by parent. Each split records its form, its rotation after jitter, its children and where each exit went.

**Edge ancestry:** both subdivisions keep every inherited edge at its index and append sibling edges after it. Edge `i` of one pass therefore descends from edge `i` of the pass before.

**Drift measure:**
- `inherited_direction_drift` is the largest change of an inherited edge's angle from one pass to the next. `history_direction_drift` measures a current-flow `RspHistory`.
- Graph subdivision has zero drift by construction (tested).
- The current subdivision reaches about 90° over seeds 0–19 at depth 3. An edge's direction can turn a quarter circle while detail is added.

**Randomness:**
- the bounded orientation jitter, which never changes structure;
- the per-level form-pool shuffle (deterministic proportions, random arrangement, as above; choosing forms by context is a later step);
- breaking ties between hubs in an open drop.

## Separation constraints (target stage B)

Migration step 2 of the [target flow](rsp-flow.md#target-flow), in `separations.rs`. These are the secondary constraints that keep nodes apart. They are derived entirely from graph subdivision, so B makes no decisions and uses no randomness.

**Model:** `RspSeparation { reference, subject, angle }`.
- Everything under `subject` (the node and its descendants) lies on the `angle` side of a line, and everything under `reference` lies on the other side.
- The minimum gap is left to distance resolution (C), in relative units.

**Where separations come from** (`derive_separations`):
1. **Design separations** (`design_separations`): every pair of design nodes needs one, taken from the edge that joins them.
   - A pair with no edge returns `UnseparatedDesignNodes`.
   - A pair whose edges point different ways returns `ConflictingDesignEdges`.
2. **Split separations** (`split_separations`): every split records one separation per pair of children. It runs along the pattern line between the two children, in the same orientation as their sibling edge. This includes the pair a Ternary Open split leaves unconnected.

**A relative BSP tree:** each split's separations apply to its children's whole subtrees.
- **Complete:** any two nodes are separated by the record made where their ancestry parted, between the children of their lowest common ancestor or between their design nodes. `index_separations` and `separating_direction(index, a, b)` look this up.
- **Small:** one record per child pair per split, not one per node pair.
- **Consistent with every edge:** edges are only created between siblings and then inherited downward. The edge between two nodes is therefore always the sibling edge of the pair where their ancestry parted, and its angle equals that separation's angle exactly (tested).
- **Trade-off:** a subtree stays line-separable from every subtree it parted from. Regions cannot interleave or wrap around each other. This is the same nesting the current flow's convex cells give, but abstract. Allowing interleaving would take a later, deliberately local relaxation of the rule.

## Distance resolution (target stage C)

Migration step 3 of the [target flow](rsp-flow.md#target-flow), in `distances.rs`. It is the first stage on the new path that produces geometry: positions in relative units.

**The forces rule:** connected nodes sit as close as they can be, and stretch only as far as the constraints require. `resolve_distances(history, separations, config)` solves it by **hierarchical compaction**: closed-form bounds, with no search and no iteration.

**Steps:**
1. **Crossing edges** (`crossing_edges`): every final edge parts at exactly one split, its endpoints' lowest common ancestor, or at the design level. That is the only place its length and direction are decided.
2. **Bottom-up spacing:** splits are visited from the deepest pass up.
   - Each subtree is already laid out relative to its own anchor.
   - A split places its children's subtrees at `s · u_k`, where `u_k = unit(rotation + offset_k)` are the pattern directions. `s` is the smallest value satisfying both kinds of bound below.
   - **Separations**, for each pair of children with B's separation normal `n`: `s · n·(u_j − u_i) ≥ gap + max_{p∈i} n·p + max_{q∈j} −n·q`.
   - **Crossing edges**, for each edge parting at the split, with `D = u_b − u_a`, `w` = its endpoints' offset inside their subtrees, `t̂ = unit(θ)` and `T = tan(angle_tolerance)`: `d = s·D + w` must lie within the tolerance of θ. That is two linear bounds, `s ≥ (b⊥ − T·b∥) / (T·a∥ − a⊥)` and `s ≥ (−b⊥ − T·b∥) / (T·a∥ + a⊥)`, where `a∥ = D·t̂`, `a⊥ = t̂ × D`, `b∥ = w·t̂` and `b⊥ = t̂ × w`.
3. **Design level:** one design node sits at the origin. Two design nodes are compacted the same way, with the reference at the anchor and the subject along the design edge. Larger designs return `UnsupportedDesign`.
4. **Top-down positions** (`place_from_spacings`): design nodes first, then each child at its parent's anchor plus `s · u_k`. Every node gets a position: leaves are their point, and split nodes are their pattern centre. Coarse layers can therefore be drawn too.

**Always succeeds:** for `angle_tolerance` in `(0, π/2)` and `gap > 0`, every bound is finite.
- The separation denominators are positive, because `n` points from `u_i` to `u_j`.
- The edge denominators are positive, because D is parallel to t̂ (the edge and its separation share the angle exactly), so `T·a∥ > |a⊥|`.
- Other configurations return `InvalidConfig`.

**What "as close as possible" means here:** each split's spacing is minimal (tested: shrinking any one spacing by 1% breaks a constraint). Children sit only at their pattern directions, so the result is the closest layout *per pattern*, not a global optimum. Coarse directions are exact. A global convex solve (squared edge lengths under the same linear constraints) remains a possible refinement.

**Config** (`RspDistanceConfig`, relative units):
- `gap = 1`;
- `angle_tolerance = 20°`, one constant for every edge.

Over the test sweep, final edges average about 1.3 gaps long.

**Check:** `validate_placement` independently verifies every separation on the final nodes (with `gap`) and every final edge's direction (within the tolerance).

**Randomness:** none.

## Out of scope (for now)

Per-edge / hierarchical angle tolerances, separate Binary vs TernaryOpen weight knobs, connect-all / distance-similarity inheritance thresholds, exposing layout config on `MargenRspGraphView`, 3D angles, and replacing the hex/`MargenWorldMesh` pipeline.

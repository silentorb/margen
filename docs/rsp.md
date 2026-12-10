# Relative Space Partitioning (RSP)

Experimental parallel path beside the hex-grid generation pipeline. Intent comes from the design journal (`docs/journal/2026-11-14.md`): define node graphs by **relative direction constraints**, defer absolute distance/scale until late realization.

The end-to-end flow (data models and transitions, seed to C ABI) is in [rsp-flow.md](rsp-flow.md).

## Crates

| Crate | Role |
|-------|------|
| `margen_rsp` | Core model: nodes with levels, radian angles, constraints, graph, planar points, convex regions (hull, half-plane clip with optional per-edge tags, area, depth, disjointness) |
| `margen_rsp_generation` | The flow's stages: design inputs, graph subdivision (A), separations (B), distance resolution (C), claims (E) and junctions, with their validators |
| `margen_rsp_skinning` | **Out of the build.** Floor slabs from the previous flow's cells and layout, kept as source until skinning is rebuilt on this flow ([rsp-skinning.md](rsp-skinning.md)) |

None of these crates depends on `margen_generation*`. Hosts consume results through `margen_ffi` / `include/margen.h`.

## Levels

Each node has an integer `level`: remaining subdivisions until the bottom (**0**). Greater values are coarser / higher level. A design input's nodes take the level they are given (the C ABI's `subdivisions`; the debug scene uses **3**).

Each node also stores an optional immediate `parent` id: the node it replaced during a split (`None` for design nodes). Parents are removed from the active graph after a pass but remain in the history (`RspGraphHistory`), which keeps one graph per pass.

## Angle model (2D)

Constraint directions are planar **radians** in margen XY (RH Z-up):

| Angle | Meaning |
|-------|---------|
| `0` | +X east |
| `π/2` | +Y north |

An `RspConstraint` means **subject lies at `angle` relative to reference**. Connections and constraints are the same thing for now (traversable paths only). 3D / elevation constraints are out of scope.

## C ABI

Stages 0 → C, E and junctions ([rsp-flow.md](rsp-flow.md)):
- `margen_generate_rsp_graph(seed, MargenRspGraphConfig*, out_handle)` runs design input (`design` 0 = single node, 1 = start → end), graph subdivision, separations and distance resolution. Invalid numbers fall back to defaults; an unknown design is `MARGEN_ERR_INVALID_ARGUMENT`.
- `margen_rsp_graph_nodes`: every node of every level (sorted ids, parents with `UINT32_MAX` for design nodes, levels, positions in relative units).
- `margen_rsp_graph_layers`: each level's node ids and constraints (intended angles), as offsets and counts.
- `margen_rsp_graph_claims`: the world outline, then every claim with its owner (`MARGEN_RSP_CLAIM_NODE` + node id, or `MARGEN_RSP_CLAIM_GAP` + split id) and its points, as offsets and counts.
- `margen_rsp_graph_junctions`: every junction (`MargenRspJunction`: level, two owners with `MARGEN_RSP_OUTSIDE` beside the claim kinds, meeting-point ends, source line, realized final constraint and parent, `UINT32_MAX` when absent), then every meeting point (level, owner count, position).
- Free with `margen_rsp_graph_free`. Debug builds assert `validate_placement`, `validate_claims` and `validate_junctions`.

Skinning has no C ABI while it is out of the build.

## Graph subdivision (stage A)

Stage A of the [flow](rsp-flow.md), in `graph_subdivision.rs`. It zooms a design graph in, one level per pass, **without any geometry**. Every edge's angle is its *intended* direction: frozen when the edge is created and inherited unchanged.

**Design inputs (stage 0):**
- `single_node_design(level)`: one node, no edges.
- `start_end_design(level)`: the start (node 0) and the end (node 1) of a level, with the end east of the start (angle 0).

**Patterns:**
- Binary children sit at `0` and `π` in the pattern frame.
- Ternary children sit at `π/2 + k·2π/3`, joined in a loop (Closed) or with one side left out (Open).
- Forms come from per-level pools (`allocate_split_forms`). At the start of each pass, parents are grouped by `level`; for a group of `N`, a pool of `N` forms is built from `loop_weight` ∈ `[0, 1]`: Ternary Closed gets `loop_weight`, Binary and Ternary Open `(1 − loop_weight) / 2` each. Slot counts use largest-remainder allocation (ties break Binary → TernaryOpen → TernaryClosed), then the pool is shuffled and assigned to the group's parents. The default `loop_weight` is **`2/3`** (`DEFAULT_LOOP_WEIGHT`).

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

**Edge ancestry:** every inherited edge keeps its index and sibling edges are appended after it. Edge `i` of one pass therefore descends from edge `i` of the pass before.

**Drift measure:** `inherited_direction_drift` is the largest change of an inherited edge's angle from one pass to the next. Graph subdivision has zero drift by construction (tested). The previous flow's cell subdivision reached about 90° over seeds 0–19 at depth 3: an edge's direction could turn a quarter circle while detail was added.

**Randomness:**
- the bounded orientation jitter, which never changes structure;
- the per-level form-pool shuffle (deterministic proportions, random arrangement; choosing forms by context is a later step, as [randomness.md](randomness.md) asks);
- breaking ties between hubs in an open drop.

## Separation constraints (stage B)

Stage B of the [flow](rsp-flow.md), in `separations.rs`. These are the secondary constraints that keep nodes apart. They are derived entirely from graph subdivision, so B makes no decisions and uses no randomness.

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
- **Trade-off:** a subtree stays line-separable from every subtree it parted from. Regions cannot interleave or wrap around each other. This is the same nesting the previous flow's convex cells gave, but abstract. Allowing interleaving would take a later, deliberately local relaxation of the rule.

## Distance resolution (stage C)

Stage C of the [flow](rsp-flow.md), in `distances.rs`. It is the first stage that produces geometry: positions in relative units.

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

## Claims (stage E)

Stage E of the [flow](rsp-flow.md), in `claims.rs`: **who owns which space**. It is the first step of [rsp-realization.md](rsp-realization.md#ownership). Claims are ownership and topology, not final shape. It is derived entirely from A–C in relative units, so it makes no decisions and uses no randomness.

**Steps:**
1. **World** (`world_outline`): the convex hull of every leaf, each widened to a regular octagon whose inscribed circle has radius `gap / 2`. Every leaf lies at least `gap / 2` inside the world, and one node, two nodes or collinear nodes still give a proper region.
2. **Lines** (`separation_lines`): every separation from B becomes a line with the separation's angle as its normal, placed midway between the reference subtree's farthest leaf and the subject subtree's nearest one. C keeps at least `gap` between them, so every leaf is at least `gap / 2` from each line it is separated by.
   - **Concurrent snap:** when a ternary split's three lines miss a common point by less than `gap / 10 000`, the third is moved through the crossing of the other two. Otherwise the gap between them would be a sliver whose corners can't be told apart from rounding, so junctions couldn't weld them reliably. Every kept gap now misses by at least that much, and concurrent lines meet in exactly one point.
3. **Claims** (`derive_claims`), top-down:
   - The design claims are the world, cut by the design line when there are two design nodes.
   - Each split's children get their parent's claim, cut down to their own side of each line to a sibling.
   - Cutting a convex region by a line keeps it convex, so every node of every level owns a convex claim.
   - Every edge remembers its **source**, the line that cut it: a separation line or a world edge (`clip_half_plane_tagged`). Junctions are built from that provenance.
4. **Gap claims:** a ternary split's three lines need not meet at one point. When they don't, they leave a triangle where every child is on the losing side of one line, around a cycle. That triangle becomes the split's gap claim, so everything inside the world is owned. What a gap becomes (mass, a courtyard, a column) is for later stages. Binary splits never leave gaps.

**Model:** `RspClaims { world, lines, claims }`, with `RspClaim { owner: Node(id) | Gap { split }, region, sources }` (`sources[i]`: `Separation(line)` or `World(edge)` for the edge from point `i` to `i + 1`). `RspRegion` is a convex counter-clockwise point list, named a region rather than a polygon so the concept doesn't assume 2D. A claim covers the whole vertical column over its region; heights will make that extent explicit.

**Check:** `validate_claims` verifies, without using the lines:
- the world and every claim are convex and counter-clockwise;
- every claim edge lies on its source line;
- every leaf under a node lies at least `gap / 2` inside the node's claim (less the concurrent snap);
- each split's children and gap (and the design claims in the world) lie inside their parent, don't overlap, and their areas add up to the parent's.

**Gap sizes** (seeds 0–49, both designs, depths 0–5): 5 496 gap claims over 16 350 ternary splits (4 more were snapped concurrent). Area / gap²: median 0.003, p90 0.05, max 12. Most are slivers where the three lines nearly meet, so later stages must handle very small gaps sensibly.

**Randomness:** none.

## Junctions

After stage E, in `junctions.rs`: **where owners meet**. It is the topology half of [rsp-realization.md](rsp-realization.md#junctions) build step 2. It is derived from A–E, so it makes no decisions and uses no randomness. How junctions are realized (junction cases and articulations) is designed in [rsp-realization.md](rsp-realization.md#articulation) and not built yet ([task 0005](../tasks/0005-rsp-junction-baseline.md)).

**Model:** `RspJunctions { junctions, points }`.
- A **tiling** per level (`level_tiling`): that level's node claims plus the gaps of splits made before it. Together they cover the world exactly.
- An `RspJunction` is a straight piece of boundary where two owners of a tiling meet: two claims, or a claim and the `Outside`. It has its `level`, `owners` (the first on its left), the `source` line it lies on, its two `ends` (meeting points), its `connection` and its `parent`. Two convex claims touch along at most one segment, so each touching pair has exactly one junction per level.
- An `RspMeetingPoint` is where junctions end: a corner where three or more owners meet (counting the outside), or a bend of the world outline (two owners). Claims, junctions and meeting points form a cell complex of the world: faces, edges and vertices.
- **Connection:** on the final level, the junction between two graph-connected nodes records the constraint it realizes. That is where an opening will go. Junctions without one are plain adjacency (future walls, mass faces).
- **Parent:** a junction on a line that already existed one level up lies inside a coarser junction on that line, between the coarser owners. The coarse interface is split into the pieces the children actually share. Junctions on a split's own new lines have no parent.

**Steps** (`derive_junctions`), per level:
1. Group the tiling's claim edges by source line, as intervals along the line, split by which side they face. The outside faces every world edge.
2. Overlap the two sides along each line. Each overlap is a junction. Matching is by provenance, never by comparing geometry.
3. Weld junction ends into meeting points. This is the only tolerance (a billionth of the world's size), made safe by the concurrent snap in E.
4. Then mark connections on the final level, and find parents one level up.

**Check:** `validate_junctions` verifies, at every level:
- each junction joins two different owners, and its ends lie on both owners' boundaries;
- each owner's junctions cover its boundary exactly, and the outside's cover the world outline;
- **Euler's formula:** `points − junctions + claims = 1`, so the topology is exactly a subdivided disc;
- every final constraint is realized by exactly one junction, between its two nodes;
- a junction has a parent exactly when its line existed one level up, and the parent joins the coarser owners on the same line.

**Measurements** (seeds 0–49, both designs, depths 0–5; final levels): 136 138 junctions. 5.5 % are shorter than `gap / 20`, and the shortest is about `2·10⁻⁵ gap`; these come from gap slivers. The shortest connection is 0.46 gap. An earlier probe (100 seeds at each depth from 2 to 5, 63 800 edges) found every connected pair sharing a boundary of at least 0.53 gap: no connection needs a detour through a third claim. How to realize very short junctions is a baseline design question.

**Randomness:** none.

## Out of scope (for now)

Per-edge / hierarchical angle tolerances, separate Binary vs TernaryOpen weight knobs, designs of more than two nodes, 3D angles, and replacing the hex/`MargenWorldMesh` pipeline.

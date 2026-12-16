# Relative Space Partitioning (RSP)

Experimental parallel path beside the hex-grid generation pipeline. Intent comes from the design journal (`docs/journal/2026-11-14.md`): define node graphs by **relative direction constraints**, defer absolute distance/scale until late realization.

The end-to-end flow (data models and transitions, seed to C ABI) is in [rsp-flow.md](rsp-flow.md).

## Crates

| Crate | Role |
|-------|------|
| `margen_rsp` | Core model: nodes with levels, radian angles, constraints, graph, planar points, convex regions (hull, half-plane clip with optional per-edge tags, area, depth, disjointness) |
| `margen_rsp_generation` | The flow's stages: design inputs, graph subdivision and layout (run in turn by `generate_layout`), absolute scale, atoms or claims and junctions, with their validators |
| `margen_rsp_realization` | Realization ([rsp-realization.md](rsp-realization.md)): roles and capabilities, junction cases, articulation pools and the top-down choice, the baseline articulations; room features, module pools and the baseline room; the scene description; and their validators |

None of these crates depends on `margen_generation*`. Hosts consume results through `margen_ffi` / `include/margen.h`.

## Levels

Each node has an integer `level`: remaining subdivisions until the bottom (**0**). Greater values are coarser / higher level. A design input's nodes take the level they are given (the C ABI's `subdivisions`; the debug scene uses **3**).

Each node also stores an optional immediate `parent` id: the node it replaced during a split (`None` for design nodes). Parents are removed from the active graph after a pass but remain in the history (`RspGraphHistory`), which keeps one graph per pass. A node layout added to a connection ([turns](#turns)) has level 0, and its parent is the split the connection crosses.

Each node has a `priority` from 0 to 1, set only by design and never above its parent's ([priority](#priority)).

## Angle model (2D)

Constraint directions are planar **radians** in margen XY (RH Z-up):

| Angle | Meaning |
|-------|---------|
| `0` | +X east |
| `π/2` | +Y north |

An `RspConstraint` means **subject lies at `angle` relative to reference**. Connections and constraints are the same thing for now (traversable paths only). 3D / elevation constraints are out of scope.

## C ABI

Design input through ownership, junctions, articulation and the scene ([rsp-flow.md](rsp-flow.md)). Every output is in metres:
- `margen_generate_rsp_graph(seed, MargenRspGraphConfig*, out_handle)` runs design input (`design` 0 = single node, 1 = start → end), graph subdivision, layout at gap 1 (`generate_layout`, with `off_route_priority`, default 0.6, and `weak_angle_tolerance`, default 60°; line-cut claims ignore the second and keep every edge straight and within `angle_tolerance`), and absolute scale (`gap` metres; `<= 0` picks the realization's default, 10 for atoms and 4 for claims), then ownership by `realization` (`MARGEN_RSP_REALIZATION_ATOMS`, the default, or `_CLAIMS`) and everything after. Invalid numbers fall back to defaults; an unknown design is `MARGEN_ERR_INVALID_ARGUMENT`.
- `margen_rsp_graph_nodes`: every node of every level (sorted ids, parents with `UINT32_MAX` for design nodes, levels, positions in metres). Nodes layout added where a connection [turns](#turns) have the split it crosses as their parent, or `UINT32_MAX` for the design's connection.
- `margen_rsp_graph_node_priorities`: each node's priority, parallel to `margen_rsp_graph_nodes`.
- `margen_rsp_graph_layers`: each level's node ids and constraints (intended angles), as offsets and counts. Only the last level holds added nodes.
- `margen_rsp_graph_claims`: the world outline, then every claim (atoms: every atom) with its owner (`MARGEN_RSP_CLAIM_NODE` + node id, `MARGEN_RSP_CLAIM_GAP` + split id, or with atoms `MARGEN_RSP_CLAIM_ROUTE` + connection index and `MARGEN_RSP_CLAIM_DESIGN`) and its points, as offsets and counts.
- `margen_rsp_graph_junctions`: every junction (`MargenRspJunction`: level, two owners with `MARGEN_RSP_OUTSIDE` beside the claim kinds, meeting-point ends, source (`MARGEN_RSP_SOURCE_SEPARATION`, `_WORLD` or with atoms `_ATOM`), realized final constraint (atoms: a route has two) and parent, `UINT32_MAX` when absent), then every meeting point (level, owner count, position).
- `margen_rsp_graph_articulation`: the final level's forms (`MargenRspForm`: `MARGEN_RSP_FORM_WALL`, `_POST`, `_LINTEL`, `_COVER` or `_THRESHOLD`; owned by a junction or a corner; heights; footprint), floors (`MargenRspFloor`: claim and points) and openings (`MargenRspOpening`: junction, constraint, centre, width, height). Footprints and floors index one shared point array.
- `margen_rsp_graph_scene`: the realized final level, a flat-shaded triangle mesh (margen XYZ, Z up, metres, counter-clockwise outward, floor tops at z = 0), its chunks (`MargenRspChunk`: owner `MARGEN_RSP_CHUNK_ROOM` + claim, or `MARGEN_RSP_CHUNK_FORM` + form index; surface `MARGEN_RSP_SURFACE_*`; index range) and the player spawn.
- Free with `margen_rsp_graph_free`. Debug builds assert `validate_priorities`, `validate_placement`, `validate_atoms` or `validate_claims`, `validate_junctions`, `validate_articulation` and `validate_scene`; an articulation or realization error fails generation with its message, including sizes that don't fit the gap (`DoesNotFit`).

## Graph subdivision

Part of the [flow](rsp-flow.md), in `graph_subdivision.rs`. It zooms a design graph in, one level per pass, **without any geometry**. Every edge's angle is its *intended* direction: frozen when the edge is created and inherited unchanged.

**Design inputs:**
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
   - This is closed-form, with no trial and error. With no exits, the rotation is 0.
3. **Jitter** (`jitter_rotation`): a uniform turn in `±min(orientation_jitter, slack / 2)`. The default is 15°. It never changes which child an exit goes to.
4. **Assign** (`assign_exits`): each exit goes to the child whose direction is angularly closest. Ties go to the lowest index.
5. **Open drop** (`open_drop`, Ternary Open only):
   - The child holding the most exits is the hub.
   - The side between the other two children is left out, so routes through the parent pass the hub.
6. **Sibling edges:** child `j` relative to child `i` takes the direction from `i`'s pattern position to `j`'s.
7. **Rebuild:** children get level `level − 1`, `parent` and a priority: a child that carries one of the parent's exits keeps the parent's priority, the others get `off_route_priority` × the parent's (default 0.6; with no exits, the first child keeps it). Inherited edges keep their index and their exact angle, and move to the assigned children. Sibling edges are appended.

`subdivide_graph_pass` takes the first new id from the history (`RspGraphHistory::next_id`), so an id is never reused. `subdivide_graph_fully` repeats passes until every node is at level 0, and hosts use `generate_layout`, which then resolves the layout. The history (`RspGraphHistory`) holds one graph per pass with the design first, and each pass's splits by parent. Each split records its form, its rotation after jitter, its children in the pattern's order (with their directions from `child_directions`), and where each exit went.

**Edge ancestry:** every inherited edge keeps its index and sibling edges are appended after it. Edge `i` of one pass therefore descends from edge `i` of the pass before.

**Drift measure:** `inherited_direction_drift` is the largest change of an inherited edge's angle from one pass to the next. Graph subdivision has zero drift by construction (tested). The previous flow's cell subdivision reached about 90° over seeds 0–19 at depth 3: an edge's direction could turn a quarter circle while detail was added.

**Randomness:**
- the bounded orientation jitter, which never changes structure;
- the per-level form-pool shuffle (deterministic proportions, random arrangement; choosing forms by context is a later step, as [randomness.md](randomness.md) asks);
- breaking ties between hubs in an open drop.

## Layout

Part of the [flow](rsp-flow.md), in `layout_decisions.rs` (`resolve_layout`). Layout turns the subdivided graph into positions in relative units, the first geometry in the flow. It runs on the [resolution system](resolution.md), and RSP's other layout stages are merging into it one at a time ([task 0014](../tasks/0014-rsp-layout-on-the-decision-system.md)). So far it holds what used to be two stages, separations and distance resolution.

| Resolution system | Here |
|---|---|
| Requirements given (all essential) | the design (its two nodes along their edge); every split (its children in its pattern, turned to its rotation); every final edge's direction within its tolerance |
| Added on entering | the separations of each split, and of the design, refining it |
| Unknowns | the spacing of each split, and of the design when it has two nodes |
| Prerequisites | the spacings of the split's own children |
| Solver | `compaction`: the [bounds below](#spacings), and which edges [turn](#turns) (`compact_with_turns`) |
| Knowns added by a decision | the spacing, what bound it, and where it puts the subtree's leaves around the anchor; for each edge that turns, its two added nodes, which are leaves of that subtree from then on |

- **Order:** every spacing waits for the ones under it and lends them its priority, so the order is always bottom-up. Priority decides nothing here until other kinds of unknown join.
- **Output** (`RspLayoutDecisions`): the history with the added nodes in its final graph, the separations (the design's, then each split's in pass order, which line-cut claims index into), the placement, and the resolution itself. `layout_decisions_markdown` writes its log; the tests write one to `target/rsp-layout/`.
- **Errors** (`RspLayoutError`): a design layout can't place, or an invalid config.
- **Randomness:** none.

A test keeps the plain bottom-up loop the decisions replaced, over separations derived beforehand, and checks that both outputs match exactly when no edge may turn.

<a id="separation-constraints"></a>

### Separations

The secondary constraints that keep nodes apart (`separations.rs`). They follow entirely from graph subdivision.

**Model:** `RspSeparation { reference, subject, angle }`.
- Everything under `subject` (the node and its descendants) lies on the `angle` side of a line, and everything under `reference` lies on the other side.
- The minimum gap is layout's `gap`, in relative units.

**Where separations come from:**
1. **The design** adds one between its two nodes, taken from the edge that joins them.
   - Nodes with no edge between them return `UnseparatedDesignNodes`.
   - Nodes whose edges point different ways return `ConflictingDesignEdges`.
   - Designs of more than two nodes return `UnsupportedDesign`.
2. **Each split** adds one separation per pair of children as it enters (`separations_of_split`). It runs along the pattern line between the two children, in the same orientation as their sibling edge. This includes the pair a Ternary Open split leaves unconnected.

**A relative BSP tree:** each split's separations apply to its children's whole subtrees.
- **Complete:** any two nodes are separated by the record made where their ancestry parted, between the children of their lowest common ancestor or between their design nodes. `index_separations` and `separating_direction(index, a, b)` look this up.
- **Small:** one record per child pair per split, not one per node pair.
- **Consistent with every edge:** edges are only created between siblings and then inherited downward. The edge between two nodes is therefore always the sibling edge of the pair where their ancestry parted, and its angle equals that separation's angle exactly (tested).
- **Trade-off:** a subtree stays line-separable from every subtree it parted from. Regions cannot interleave or wrap around each other. This is the same nesting the previous flow's convex cells gave, but abstract. Allowing interleaving would take a later, deliberately local relaxation of the rule.

<a id="distance-resolution"></a>

### Spacings

How `compaction` decides distances (`distances.rs`).

**The forces rule:** connected nodes sit as close as they can be, and stretch only as far as the constraints require. It is solved by **hierarchical compaction**: closed-form bounds, with no trial and error and no iteration.

**Steps:**
1. **Crossing edges** (`crossing_edges`): every final edge parts at exactly one split, its endpoints' lowest common ancestor, or at the design level. That is the only place its length and direction are decided.
2. **Bottom-up spacing:** each split's spacing is decided after its children's.
   - Each subtree is already laid out relative to its own anchor.
   - A split places its children's subtrees at `s · u_k`, where `u_k = unit(rotation + offset_k)` are the pattern directions. `s` is the smallest value satisfying both kinds of bound below.
   - **Separations**, for each pair of children with its separation normal `n`: `s · n·(u_j − u_i) ≥ gap + max_{p∈i} n·p + max_{q∈j} −n·q`.
   - **Crossing edges**, for each edge parting at the split, with `D = u_b − u_a`, `w` = its endpoints' offset inside their subtrees, `t̂ = unit(θ)` and `T = tan(tolerance)` for the edge's own tolerance: `d = s·D + w` must lie within the tolerance of θ. That is two linear bounds, `s ≥ (b⊥ − T·b∥) / (T·a∥ − a⊥)` and `s ≥ (−b⊥ − T·b∥) / (T·a∥ + a⊥)`, where `a∥ = D·t̂`, `a⊥ = t̂ × D`, `b∥ = w·t̂` and `b⊥ = t̂ × w`.
3. **Design level:** one design node sits at the origin. Two design nodes are compacted the same way, with the reference at the anchor and the subject along the design edge.
4. **Top-down positions** (`place_from_spacings`): design nodes first, then each child at its parent's anchor plus `s · u_k`. Every node gets a position: leaves are their point, and split nodes are their pattern centre. Coarse layers can therefore be drawn too. Added nodes follow, from their split's anchor.

**Always succeeds:** for tolerances in `(0, π/2)` and `gap > 0`, every bound is finite.
- The separation denominators are positive, because `n` points from `u_i` to `u_j`.
- The edge denominators are positive, because D is parallel to t̂ (the edge and its separation share the angle exactly), so `T·a∥ > |a⊥|`.
- Other configurations return `InvalidConfig`.

**What "as close as possible" means here:** each split's spacing is minimal (tested: shrinking any one spacing by 1% breaks a constraint). Children sit only at their pattern directions, so the result is the closest layout *per pattern*, not a global optimum. Coarse directions are exact. A global convex solve (squared edge lengths under the same linear constraints) remains a possible refinement.

**Config** (`RspDistanceConfig`, relative units):
- `gap = 1`;
- `angle_tolerance = 20°`: the tolerance of a priority-1 edge;
- `weak_angle_tolerance = 60°`: the tolerance of a priority-0 edge. An edge's priority is the lower of its endpoints' (`edge_priority`), and its tolerance widens linearly between the two (`edge_tolerance`). `without_bending` gives every edge `angle_tolerance` and no turns; line-cut claims need it.
- `turns = true`: whether edges may [turn](#turns). Off gives the layout from before turns exactly.

**Check:** `validate_placement` independently verifies every separation on the final nodes (with `gap`) and every final edge's direction (within its own tolerance).

**What bound it:** each spacing comes with its `RspBinding` (the spacing, the kind of bound, and the two leaves of the binding bound). The decision log shows it.

<a id="turns"></a>

### Turns

Keeping a direction can stretch a layout badly: when an edge's endpoints sit far sideways of each other inside their subtrees, everything on both sides moves apart until the angle is small enough. Such an edge may **turn** instead (`compact_with_turns`), through two added nodes that make a pathway between its endpoints.

- **Path:** it leaves its reference in its intended direction until one gap beyond everything on that side (the first added node), crosses over, and arrives at its subject the same way (the second). Only the middle leg runs in another direction.
- **Regular nodes:** an added node has level 0 and the edge's priority, and its parent is the split the edge crosses. Rooms, walls and doors treat it like any other. In the final graph the edge becomes three: the first keeps its index, and the other two are appended.
- **Separated like its side:** the split's separations cover each added node as part of the side it sits on, and so do those of every split above. An edge's own two added nodes are exempt from each other. They are already a gap apart sideways, so an edge turns only if its endpoints sit at least that far sideways of each other.
- **Choice:** at most three edges part at a split, so there are at most eight choices of which ones turn. Each choice's spacing has a closed form. Layout takes the smallest, and the fewest turns among equals.
- **Clearance:** a choice counts only if every leg stays half a gap from each node it doesn't join, and the added nodes of different edges stay a gap apart. If no choice does, every edge runs straight, as without turns ([fallbacks.md](fallbacks.md)).
- **Bounded:** an edge turns at most once, so layout adds at most two nodes per edge.

The clearance is decided within each split. Across a whole layout it is measured, not guaranteed: `whole_layouts_stay_clear` finds no crossing connections, and no node within half a gap of a connection it doesn't belong to.

<a id="priority-and-yield"></a>

## Priority

Part of the [flow](rsp-flow.md): set in graph subdivision, used by layout, from the [priority and density brainstorm](journal/2026-12-11-rsp-priority-density-brainstorm.md). Layouts used to stretch: every connection had to keep within 20° of its direction, so two connected leaves deep inside two big subtrees pushed those subtrees apart, and most of the world was empty rock. Priority lets weak connections bend instead.

**Priority:** every node has one, from 0 to 1, and it comes only from design.
- Design nodes have 1.
- Graph subdivision gives each child one, never above its parent's: children carrying the parent's connections keep its priority (the **red routes**), the others get `off_route_priority` × it (0.6 by default).
- `off_route_priority = 1` gives every node priority 1: no bending.

**Orientation priority:** each edge's tolerance follows its priority, from 20° at 1 to 60° at 0 (see [spacings](#spacings)). Red routes keep strict directions; filler bends.

**Nothing is dropped.** A yield phase used to drop weak nodes that stretched the layout, after each level. It was removed ([comparison](journal/2026-12-16-rsp-drops-yield.md)): it cost about a third of the rooms, its drops left some connections without a passage, and it kept graph subdivision and layout from merging.

**Check:** `validate_priorities` independently verifies that every priority lies in `[0, 1]` and never exceeds the parent's, that no id names two nodes, that each split has one child per direction of its pattern, and that the final graph is connected.

**Measured** (`report_density`; atoms at a 10 m gap, 50 seeds × both designs; area per room and unowned space are medians, rooms and added nodes are means):

| Depth | Off-route priority | Turns | m² per room | Unowned space | Rooms | Added nodes | Longest connection | Worst bend | Failed maps |
|---|---|---|---|---|---|---|---|---|---|
| 3 | 1 | no | 419 | 59% | 30.5 | – | 76 m | 20° | 0 of 100 |
| 3 | 0.6 | no | 248 | 42% | 30.5 | – | 60 m | 36° | 0 of 100 |
| 3 | 1 | yes | 334 | 48% | 30.5 | 3.0 | 61 m | 20° | 0 of 100 |
| 3 | **0.6** | **yes** | 245 | 37% | 30.5 | 1.5 | 35 m | 36° | 0 of 100 |
| 4 | 1 | no | 1 188 | 82% | 86 | – | 239 m | 20° | 0 of 100 |
| 4 | 0.6 | no | 497 | 67% | 86 | – | 159 m | 46° | 0 of 100 |
| 4 | 1 | yes | 589 | 66% | 86 | 11.6 | 152 m | 20° | 0 of 100 |
| 4 | **0.6** | **yes** | 400 | 57% | 86 | 6.0 | 77 m | 46° | 0 of 100 |
| 5 | 1 | no | 3 473 | 93% | 243 | – | 738 m | 20° | 0 of 100 |
| 5 | 0.6 | no | 1 080 | 83% | 243 | – | 440 m | 51° | 0 of 100 |
| 5 | 1 | yes | 1 010 | 78% | 243 | 37.2 | 348 m | 20° | 0 of 100 |
| 5 | **0.6** | **yes** | 632 | 71% | 243 | 19.0 | 167 m | 51° | 0 of 100 |

Bold is the default. Rooms, and area per room, count only the rooms subdivision made. Unowned space is space owned by neither a room nor a route (atoms owned by a split or the design). A failed map is one where atoms find no door-wide route for a connection (`NoPassage`). None do on the sweeps, which accept no failures, but nothing guarantees it until passages are built by construction ([task 0010](../tasks/0010-rsp-passages-by-construction.md)).

**Line-cut claims** keep every edge strict and straight (`without_bending`): bent edges can leave connected rooms whose claims don't touch, and added nodes would get no claim.

**Randomness:** none.

## Absolute scale

Part of the [flow](rsp-flow.md), in `scale.rs`: **the one place relative becomes metres**. Graph subdivision and layout care about directions and order, not size, and run at gap 1. `apply_absolute_scale(placement, gap)` multiplies every position, split spacing and the design spacing by the designed gap in metres (the C ABI's `gap`, default 4).

- **Linear:** layout is linear in the gap, so scaling the gap-1 placement equals resolving at that gap (tested, as is that claims commute with the scale).
- **The placement carries its gap** (`RspPlacement::gap`): 1 from layout, metres after absolute scale. Claims, articulation and the scene read it from there; no later stage takes a gap or a scale parameter.
- **After absolute scale, everything is metres:** claims, junctions, articulation sizes, the scene, and the C ABI's outputs. Fixed-size elements (prefabs, headroom, stairs) can be written in metres.
- **Sizes must fit the gap:** articulation starts with `RspArticulationConfig::check_fit`. Every size is positive, the opening is lower than the ceiling, and the wall band is thinner than the gap, so every node keeps clear floor. A violation is a reported failure (`DoesNotFit`, naming the size). The property sweep proves the default proportions (walls a fifth of the gap); other proportions that pass the check may still fail at a specific junction, and that is reported too.

**Randomness:** none.

## Atoms

Ownership's default, in `atoms.rs`: **the world divided into small convex atoms grown from the hierarchy**, every atom owned by exactly one owner ([rsp-realization.md](rsp-realization.md#ownership), [round rooms brainstorm](journal/2026-12-11-rsp-round-rooms-brainstorm.md)). Rooms are concave clusters of convex atoms, with organic, low-resolution outlines like hex clusters but no grid. Line-cut claims ([next section](#claims)) stay selectable.

**Steps** (`derive_atoms(history, placement, config, dice)`; `RspAtomConfig`, metres):
1. **World:** `world_outline`, as for claims.
2. **Room rings:** each final node seeds a ring of atoms around its point: 5 for dead ends (so they end in larger rooms), 3 for two or three connections, 4 otherwise. One atom faces the room's first connection, so close connected rooms share a wide wall; a room without connections turns at random.
3. **Fill:** Poisson-disk sampling (Bridson) outward from the rooms. The spacing at a spot is 6 m near rooms and 35 % larger per level the spot's owner sits above the rooms' parents, so space owned high up has coarser atoms.
4. **Relaxation:** two Lloyd rounds, enough to remove sharp corners without evening the atoms into a grid. Cells are Voronoi cells clipped to the world, each edge tagged with the neighbour it separates (`RspEdgeSource::Atom(wall)`) or the world edge it lies on, so junctions are found from provenance.
5. **Passages,** one per final connection (`RspPassage`): the widest wall the two rooms' clusters share, if at least the door span (3.2 m: a 2.4 m opening plus wall); otherwise a **route**, the cheapest chain of unowned atoms from one cluster to the other that crosses only door-wide walls and stays near the straight line (`RspClaimOwner::Route { connection }`). No route is a reported failure (`NoPassage`).
6. **Owned space:** every other atom belongs to the lowest common ancestor of the two nearest rooms, the split whose spacing stretched it open (`RspClaimOwner::Gap { split }`), or to the design between design nodes (`RspClaimOwner::Design`). It is mass until the room and connection kinds stage.

**Shared pieces:** `atom_cell(world, sites, i)` (one site's Voronoi cell, edges tagged) and `atom_walls(cells, sites)` (the walls between them, retagging each cell's edges with wall indices) are the cell and wall steps of `derive_atoms`, public so other layouts that decide atoms their own way write the same model. The [requirements prototype](requirements-prototype.md) uses them.

**Model:** the claims shape, `RspClaims`, with one `RspClaim` per atom (index = atom) and `atoms: Some(RspAtomLayout { sites, edges, passages, door_span })`; `RspAtomEdge { atoms, origin, direction }` is the wall between two atoms, on their bisector. **Levels:** every level's tiling is the same atoms with owners mapped up the hierarchy (`level_tiling`, `LevelOwners`): a room's atoms belong to its ancestor on that level; owned space and routes are their own owners once their split has happened, and part of the split's ancestor before.

**Check:** `validate_atoms` verifies that atoms are convex, every wall appears on both its atoms with the same length, and the areas add up to the world (together: a tiling); every room's atoms form one piece; owners fit the hierarchy; every passage's doors are door-wide and join its rooms, through its route when it has one.

**Downstream:** junctions skip walls between atoms of one owner, mark the passages' doors as connections (two for a route), and validate coverage per atom. Articulation gives walls inside a room no inset, keeps every rim piece inside its atom (a corner's piece is the floor vertex's outward wedge), and opens each door at its middle. A room has one floor and one room feature per atom.

**Measurements** (`report_atoms`, seeds 0–24, both designs; default gap 10 m):

| | Depth 3 | Depth 4 | Depth 5 |
|---|---|---|---|
| Atoms per map (median) | 192 | 1 346 | 11 112 |
| Rooms / routes / owned space (area) | 32 % / 7 % / 61 % | 12 % / 6 % / 83 % | 4 % / 3 % / 93 % |
| Neighbours per atom (p10 / median / p90) | 4 / 6 / 7 | 5 / 6 / 7 | 5 / 6 / 7 |
| Atom corners under 60° / under 90° | 0.25 % / 8.2 % | 0.09 % / 5.2 % | 0.03 % / 4.0 % |
| Atoms over 2:1 | 0.12 % | 0.09 % | 0.02 % |
| Connections through a shared wall / a route | 1 784 / 216 | 5 060 / 715 | 14 341 / 2 134 |
| Route length in atoms (median / p90 / max) | 4 / 7 / 9 | 4 / 19 / 33 | 5 / 24 / 105 |

The articulation sweep (seeds 0–49, both designs, depths 0–5) passes every validator; every opening is the full 2.4 m (line-cut claims narrow some to 0.8 m). Owned space grows with depth, because deep layouts stretch the most: it is solid until the room and connection kinds stage fills it, and the gap is the lever on how much there is.

**Randomness:** bounded: ring turns for rooms without connections, and the fill, from the generation dice after subdivision.

## Claims

Ownership's alternative to [atoms](#atoms) (`MARGEN_RSP_REALIZATION_CLAIMS`), in `claims.rs`: **who owns which space**. It is the first step of [rsp-realization.md](rsp-realization.md#ownership). Claims are ownership and topology, not final shape. It is derived entirely from the stages before it, in metres, so it makes no decisions and uses no randomness.

**Steps:**
1. **World** (`world_outline`): the convex hull of every leaf, each widened to a regular octagon whose inscribed circle has radius `gap / 2`. Every leaf lies at least `gap / 2` inside the world, and one node, two nodes or collinear nodes still give a proper region.
2. **Lines** (`separation_lines`): every separation becomes a line with the separation's angle as its normal, placed midway between the reference subtree's farthest leaf and the subject subtree's nearest one. Layout keeps at least `gap` between them, so every leaf is at least `gap / 2` from each line it is separated by.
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

After ownership, in `junctions.rs`: **where owners meet**. It is the topology half of [rsp-realization.md](rsp-realization.md#junctions) build step 2. It is derived from the stages before it, so it makes no decisions and uses no randomness. How junctions are realized is the next section, [Articulation (baseline)](#articulation-baseline).

**Model:** `RspJunctions { junctions, points }`.
- A **tiling** per level (`level_tiling`): that level's node claims plus the gaps of splits made before it. Together they cover the world exactly.
- An `RspJunction` is a straight piece of boundary where two owners of a tiling meet: two claims, or a claim and the `Outside`. It has its `level`, `owners` (the first on its left), the `source` line it lies on, its two `ends` (meeting points), its `connection` and its `parent`. Two convex claims touch along at most one segment, so each touching pair has exactly one junction per level.
- An `RspMeetingPoint` is where junctions end: a corner where three or more owners meet (counting the outside), or a bend of the world outline (two owners). Claims, junctions and meeting points form a cell complex of the world: faces, edges and vertices.
- **Connection:** on the final level, the junction between two graph-connected nodes records the constraint it realizes. That is where an opening will go. Junctions without one are plain adjacency (future walls, mass faces).
- **Parent:** a junction on a line that already existed one level up lies inside a coarser junction on that line, between the coarser owners. The coarse interface is split into the pieces the children actually share. Junctions on a split's own new lines have no parent.

**Steps** (`derive_junctions`), per level:
1. Group the tiling's claim edges by source line, as intervals along the line, split by which side they face. The outside faces every world edge.
2. Overlap the two sides along each line. Each overlap is a junction. Matching is by provenance, never by comparing geometry.
3. Weld junction ends into meeting points. This is the only tolerance (a billionth of the world's size), made safe by the concurrent snap in claims.
4. Then mark connections on the final level, and find parents one level up.

**Check:** `validate_junctions` verifies, at every level:
- each junction joins two different owners, and its ends lie on both owners' boundaries;
- each owner's junctions cover its boundary exactly, and the outside's cover the world outline;
- **Euler's formula:** `points − junctions + claims = 1`, so the topology is exactly a subdivided disc;
- every final constraint is realized by exactly one junction, between its two nodes;
- a junction has a parent exactly when its line existed one level up, and the parent joins the coarser owners on the same line.

**Measurements** (seeds 0–49, both designs, depths 0–5; final levels): 136 138 junctions. 5.5 % are shorter than `gap / 20`, and the shortest is about `2·10⁻⁵ gap`; these come from gap slivers. The shortest connection is 0.46 gap. An earlier probe (100 seeds at each depth from 2 to 5, 63 800 edges) found every connected pair sharing a boundary of at least 0.53 gap: no connection needs a detour through a third claim. How to realize very short junctions is a baseline design question.

**Randomness:** none.

## Articulation (baseline)

In `margen_rsp_realization`, after junctions: **what happens where owners meet**. It builds the mechanism designed in [rsp-realization.md](rsp-realization.md#articulation), with baseline articulations only.

**Steps** (`articulate`):
1. **Declare** (`declare_baseline`): before the room and connection kinds stage, node claims present space, gap claims (poché) mass, and the outside outside. Every side accepts any wall thickness (`RspAccept::Any`) and supports only the baseline.
2. **Choose, top-down** (`choose_articulations`), for every junction of every level:
   - its case (`junction_case`) from the two roles and whether that level's graph joins them;
   - its owner from provenance: the split whose line it lies on, or the root for design lines and world edges;
   - its articulation by consensus from the pool (`choose`), inheriting its parent's choice while that is still a candidate.
3. **Bands:** each realizing final junction resolves its band thickness from the sides' capabilities (`baseline_band`). With no common value, the band takes the thickest side's value and becomes a cover form.
4. **Floors:** each space claim is inset to its bands' faces. That floor region is the claim's contract. The strip between claim and floor is its **rim**.
5. **Wall bodies** take the rim along their junction, as far as the floor reaches on every space side, so walls end at the feet of the floor corners. A side that isn't space builds nothing: space–mass and space–outside walls reach only into the space. A wall with no length left is absorbed by its corners; a connection whose wall has none is a reported failure (`NoRoomForOpening`).
6. **Corners:** the rest of every rim goes to its corners. This covers the fans from each floor corner out to the claim's corner points, and the pieces between wall bodies (T-corners). Meeting points around one floor corner form one corner, so short junctions and sliver gaps merge into one. A corner's owner is the finest split among the lines meeting there (the T-corner rule). The baseline corner articulation (`baseline_post`) realizes its whole rim as posts.
7. **Openings:** each connected wall opens at the point nearest the line between its two nodes, up to 2.4 m wide (narrower when the wall is shorter), with a lintel from 3 m up and a **threshold** under it: the band's floor, through the floor slab, owned by the junction. Rooms never build into the band, so the threshold is what you walk on between two rooms.

Because walls and posts partition the rims, nothing overlaps and the room-side shell is closed by construction.

**Model** (`RspArticulation`):
- `choices` per junction of every level (case, owner, articulation);
- `corners` (meeting points, owner, articulation, arriving walls);
- `forms` (`Wall`, `Post`, `Lintel`, `Cover`, `Threshold`; owner; convex footprint; height range);
- `floors` and `openings`.

Sizes come from `RspArticulationConfig`, in metres: band 0.8, opening up to 2.4 wide and 3 high, ceiling 4, floor slab 0.4 (at the default 4 m gap, the proportions the sweep proves). Articulations are functions in pools (`RspArticulationPool`): a specialized articulation is registered for a case and chosen when every side supports it.

**Check:** `validate_articulation` verifies that:
- forms and floors are convex;
- no two forms overlap (in plan and in height: a lintel over its threshold is fine), and no form overlaps a floor in plan;
- floors lie inside their claims, with each leaf clear inside;
- every floor edge is lined end to end by forms;
- every final constraint has exactly one opening, of positive width, on the junction between its nodes, with a threshold of that junction under its centre;
- only realizing final junctions own forms.

**Measurements** (seeds 0–49, both designs, depths 0–5; all 600 maps valid):
- **Openings:** over 99 % are the full 2.4 m; the narrowest is 0.8 m.
- **Post pieces:** median 0.49 m across. 0.9 % are over one gap (4 m), and the largest is 22.8 m: wedges filling acute claim corners too sharp to hold floor. That is valid poché, but a visible design question for baseline modules and allocation.

**Randomness:** none.

## Baseline modules and scene

In `margen_rsp_realization`, after articulation: **what rooms build inside their contracts**, and the scene that hosts load ([rsp-realization.md](rsp-realization.md#features-and-modules)).

**Steps** (`realize_scene`):
1. **Features** (`room_features`): every floor contract becomes a room feature with:
   - its claim;
   - its feature path (`[RSP_FEATURE_ROOM, node id]`);
   - its floor region;
   - its heights: the slab's bottom, the ceiling, and the ceiling slab's top;
   - the openings on its junctions.
2. **Modules** (`RspModulePool`): each room is realized by the first module in the room pool that accepts it. The baseline is last and accepts everything. Modules are functions that see only their feature, with dice seeded from the generation seed and the feature path (`feature_dice`), so swapping one module never reshuffles another.
3. **Contract check** (`within_room`): a module's output must stay in its floor region and height range. A violation is a reported failure naming the module and room (`OutsideContract`), as is a module's own failure (`ModuleFailed`).
4. **Forms:** each form is meshed by the articulation that built it (its `mesh` function), found through the form's junction choice or corner. The baselines extrude every form's footprint over its height range (`baseline_form_mesh`).
5. **Spawn:** the centroid of the start room's floor. The start room is the final-level descendant of design node 0 nearest that node, or the lowest-id room.

**Baseline room** (`baseline_room`): a floor slab filling the whole floor region (top at 0, 0.4 m thick) and a ceiling slab over it. The floor reaches every band face, so it reaches every opening.

**Why the shell is closed:** everything emitted is a closed convex solid (`prism`):
- room floor and ceiling slabs;
- walls, posts, lintels, cover forms and thresholds.

Articulation already proves that floors and forms tile every room's rim in plan. Walls and posts span floor to ceiling, slabs close top and bottom, and each opening has a threshold below and a lintel above. So every room is sealed except through its openings. Faces where two solids touch are hidden but still emitted.

**Scene** (`RspScene`):
- positions, normals and indices of a flat-shaded triangle mesh (margen XYZ, counter-clockwise outward);
- chunks: one owner's triangles of one surface, where the owner is a room (by claim) or a form (by index), and the surface is `Floor`, `Ceiling`, `Wall`, `Post`, `Lintel`, `Threshold` or `Cover`;
- the spawn.

Placed instances come later; the shape leaves room for them.

**Check:** `validate_scene` verifies that:
- every chunk's index range is valid;
- every room's mesh stays in its contract, and every form's in its footprint and height range;
- every room and form has a mesh, and each one's mesh is closed (every directed edge has its reverse);
- the spawn lies on a floor.

**Measurements** (seeds 0–49, both designs, depths 0–5; all 600 maps valid): rooms per map median 14, max 311; triangles per map median 2 916, max 63 888 (flat shaded, hidden faces included).

**Randomness:** the dice are wired per feature path, but the baseline uses none.

## Out of scope (for now)

Per-edge / hierarchical angle tolerances, separate Binary vs TernaryOpen weight knobs, designs of more than two nodes, 3D angles, and replacing the hex/`MargenWorldMesh` pipeline.

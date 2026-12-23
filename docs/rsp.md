# Relative Space Partitioning (RSP)

Experimental parallel path beside the hex-grid generation pipeline. Intent comes from the design journal (`docs/journal/2026-11-14.md`): define node graphs by **relative direction constraints**, defer absolute distance/scale until late realization.

The end-to-end flow (data models and transitions, seed to C ABI) is in [rsp-flow.md](rsp-flow.md).

How each guarantee below is justified (proved, argued, evaluated, searched or sampled), and features rated by how easy they are to reason about, is in [rsp-reasoning.md](rsp-reasoning.md).

## Crates

| Crate | Role |
|-------|------|
| `margen_rsp` | Core model: nodes with levels, radian angles, constraints, graph, planar points, convex regions (hull, half-plane clip with optional per-edge tags, area, depth, disjointness) |
| `margen_rsp_generation` | The flow's stages: designs, layout, which arranges and subdivides the design (`generate_layout`), absolute scale, atoms and junctions, with their validators |
| `margen_rsp_realization` | Realization ([rsp-realization.md](rsp-realization.md)): roles and capabilities, junction cases, articulation pools and the top-down choice, the baseline articulations; room features, module pools and the baseline room; the scene description; and their validators |

None of these crates depends on `margen_generation*`. Hosts consume results through `margen_ffi` / `include/margen.h`.

## Levels

Each node has an integer `level`: remaining subdivisions until the bottom (**0**). Greater values are coarser / higher level. A design's rooms take its depth (the C ABI's `subdivisions`; the debug scene uses **3**).

Each node also stores an optional immediate `parent` id: the node it replaced during a split (`None` for design rooms). Parents are removed from the active graph after a pass but remain in the history (`RspGraphHistory`), which keeps one graph per pass. A node layout added to a connection ([turns](#turns)) has level 0, and its parent is the split the connection crosses.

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
- `margen_generate_rsp_graph(seed, MargenRspGraphConfig*, out_handle)` runs a [sample design](#designs) (`design`: 0 = single, 1 = start → end, 2 = branching, 3 = loop, 4 = loops, 5 = conflict, 6 = sizes), layout at gap 1 (`generate_layout`, with `off_route_priority`, default 0.6, and `weak_angle_tolerance`, default 60°), absolute scale (`gap` metres, `<= 0` for the default of 10), atoms and everything after. Invalid numbers fall back to defaults; an unknown design is `MARGEN_ERR_INVALID_ARGUMENT`.
- `margen_rsp_graph_nodes`: every node of every level (sorted ids, parents with `UINT32_MAX` for design rooms, levels, positions in metres). Nodes layout added where a connection [turns](#turns) have the split it crosses as their parent, or `UINT32_MAX` for a connection between design rooms.
- `margen_rsp_graph_node_priorities`: each node's priority, parallel to `margen_rsp_graph_nodes`.
- `margen_rsp_graph_reach`: each node's [reach](#reach) outline in metres (its arms' ends in order, with its point where the outline passes through it), parallel to `margen_rsp_graph_nodes`, as offsets and counts; none for a node without arms.
- `margen_rsp_graph_dropped_requirements`: how many of the design's requirements gave way.
- `margen_rsp_graph_layers`: each level's node ids and constraints (intended angles), as offsets and counts. Only the last level holds added nodes.
- `margen_rsp_graph_claims`: the world outline, then every claim (one per atom) with its owner (`MARGEN_RSP_CLAIM_NODE` + node id, `_GAP` + split id, `_ROUTE` + connection index, or `_DESIGN`) and its points, as offsets and counts.
- `margen_rsp_graph_junctions`: every junction (`MargenRspJunction`: level, two owners with `MARGEN_RSP_OUTSIDE` beside the claim kinds, meeting-point ends, source (`MARGEN_RSP_SOURCE_WORLD` or `_ATOM`), realized final constraint (a route has two) and parent, `UINT32_MAX` when absent), then every meeting point (level, owner count, position).
- `margen_rsp_graph_articulation`: the final level's forms (`MargenRspForm`: `MARGEN_RSP_FORM_WALL`, `_POST`, `_LINTEL`, `_COVER` or `_THRESHOLD`; owned by a junction or a corner; heights; footprint), floors (`MargenRspFloor`: claim and points) and openings (`MargenRspOpening`: junction, constraint, centre, width, height). Footprints and floors index one shared point array.
- `margen_rsp_graph_scene`: the realized final level, a flat-shaded triangle mesh (margen XYZ, Z up, metres, counter-clockwise outward, floor tops at z = 0), its chunks (`MargenRspChunk`: owner `MARGEN_RSP_CHUNK_ROOM` + claim, or `MARGEN_RSP_CHUNK_FORM` + form index; surface `MARGEN_RSP_SURFACE_*`; index range) and the player spawn.
- Free with `margen_rsp_graph_free`. Debug builds assert `validate_priorities`, `validate_placement`, `validate_clear_paths`, `validate_atoms`, `validate_junctions`, `validate_articulation` and `validate_scene`; an articulation or realization error fails generation with its message, including sizes that don't fit the gap (`DoesNotFit`).

## Designs

What a world is asked to be, in `design.rs`. A design (`RspDesign`) is a list of prioritized requirements and a depth: how many times each of its rooms subdivides. [Layout](#layout) fulfils every requirement it can. One that can't be fulfilled beside stronger ones gives way, and layout carries on without it.

| Requirement (`RspRequirementKind`) | Meaning |
|---|---|
| `Rooms(n)` | The design has n rooms. Rooms that other requirements name exist without it |
| `Connected(a, b)` | Rooms a and b are connected. Chains and loops are lists of these (`RspDesign::chain`, `RspDesign::cycle`) |
| `Direction { from, to, angle }` | The connection from `from` to `to` leads at `angle`. Its connection must be in force first |
| `Reach { room, toward, length }` | The room [reaches](#reach) at least `length` gaps toward a room it is connected to (`RspReachToward::Room`, an arm along that connection) or in a direction (`RspReachToward::Angle`, a free arm). Builders `reach_to` and `reach_at` |

**Priority** (0 to 1) is the order requirements enter in, strongest first (ties in the order given), and so which one gives way. A room's priority is the highest of the requirements naming it, and a room that is only counted takes the count's. From there it works as [before](#priority): it orders decisions, and a weak connection's direction may bend further.

**Conflicts.** A requirement is dropped as it enters, with the reason, when:
- it asks for no rooms, more than `MAX_DESIGN_ROOMS`, or a different count from one in force;
- it names a room beyond the count in force, or a count leaves out a room already named;
- it connects a room to itself;
- it gives a direction that isn't a finite angle, to rooms that aren't connected, or that differs from one in force;
- a room's connections and free arms would no longer fit round it at least 60° apart (`MIN_CONNECTION_ANGLE`), so a room has at most six directions;
- it asks for a reach that isn't a finite positive length, toward a room that isn't connected, or a different length along a connection than one in force, or in a direction that isn't a finite angle;
- loops would no longer make one convex shape (below), or directions around a loop don't fit its shape.

The dropped requirements are in `RspLayout::dropped` (and the decision log's first table). Every other requirement holds in the world (tested over random designs).

### Arrangement

How the design's rooms lie around each other: the `design-arrangement` solver, layout's first decision. It is built by construction, from these rules:
- **Loop groups.** Rooms that loops join, so that no one room's removal would part them, form one **convex shape**: its outer loop runs round the outside, and every side two loops share is a chord across it. Each loop is a regular polygon with sides of one length: a loop of three is a triangle, of four a square. Such a shape exists only when every room of the group lies on its outer loop and no chords cross.
- **Branches.** Every other connection.
- **60° at every room.** A room's connections leave at least 60° apart. A loop group takes its corner at the room (the sum of its loops' corners there, at most 180°), a branch one direction.
- **The centre** is the first room the strongest requirement names. The rooms hang from it as a tree of loop groups and branches.

Every choice is a direction at a room: which way a branch leaves, and how a loop group is turned (and, for a direction requirement, mirrored). A direction requirement fixes one. Working up from the outermost rooms, each room finds which directions its own connection towards the centre may still take, with everything that hangs from it still fitting round it (`Arcs`, sets of directions). The arrangement then chooses from the centre outwards within those sets, so every choice fits:
- directions something fixes come first, each nearest the middle of what is left to it;
- everything free is spread evenly through the space left, in an order from the seed; a centre with nothing fixed takes a random turn.

**Joining.** A part of the design that nothing joins to the rest (a room only counted, or connections apart from the others) is joined by a connection of its own, from a room that has a direction free that the part can take. One always exists: in any direction, the room furthest out has it free. These connections come last in the design graph.

**Design regions.** Each room with something hanging from it makes a design region: the room in the middle, at the region's anchor, and as members the rooms of its branches and loop groups (or their own design regions), each at its offset in the arrangement. They are regions like a split's: every pair of members is separated along the line between them, every connection between them keeps its exact direction, and a spacing scales the offsets ([spacings](#spacings)). Their ids count down from `u32::MAX`. They live in layout's store and the placement (`RspPlacement::design`, `design_anchors`), not in the history, where design rooms have no parent.

**Limits:**
- Loops are regular. An uneven loop would need sides of different lengths.
- Loops sharing a room may add up to at most 180° there.
- Arrangements that aren't one convex shape, such as a 3×3 grid or a room joined to every room of a ring, lose connections until they are.
- Directions only apply between connected rooms, and around a loop they must fit its shape (a square's sides turn by 90°).
- Fixed directions are placed one at a time, so in a crowded room a requirement may give way that a cleverer order would fit.

**Sample designs** (`sample_design(index, depth)`, named in `SAMPLE_DESIGNS`; the C ABI's `design`):

| Index | Name | Design |
|---|---|---|
| 0 | `single` | One room (`single_node_design`) |
| 1 | `start_end` | The start (room 0) and the end (room 1), the end east of the start (`start_end_design`) |
| 2 | `branching` | A main route east, rooms 0 to 3, with side branches of lower priority |
| 3 | `loop` | An entrance from the west into a ring of five rooms, with two branches off it |
| 4 | `loops` | Two squares sharing a side, a triangle at room 5, and an entrance |
| 5 | `conflict` | The start and the end, with a weaker requirement that the end lie west, and another that there be one room. Both give way |
| 6 | `sizes` | Room 0 with rooms 1 east, 2 north and 3 west, asking for reach: room 1 a long hall from room 0 eastward, room 2 deep to the north, and room 0 further toward room 3 than toward the others |

Free arms take part in the arrangement as directions at their room, like connections, so they keep 60° from everything there.

## Graph subdivision

Part of the [flow](rsp-flow.md), in `graph_subdivision.rs`. It zooms a design graph in, one region at a time, **without any geometry**. [Layout](#layout) decides each split; this section is what a split is. Every edge's angle is its *intended* direction: frozen when the edge is created and inherited unchanged.

**Patterns:**
- Binary children sit at `0` and `π` in the pattern frame.
- Ternary children sit at `π/2 + k·2π/3`, joined in a loop (Closed) or with one side left out (Open).
- Each level deals its forms from an evenly spread sequence (`FormSequence`, steps of the golden ratio from a random start), so the shares hold closely after any number of splits without knowing how many there will be: Ternary Closed gets `loop_weight` ∈ `[0, 1]`, Binary and Ternary Open `(1 − loop_weight) / 2` each. The default `loop_weight` is **`2/3`** (`DEFAULT_LOOP_WEIGHT`).

**Each split** (`split_exits`) reads only its region's own exits:

1. **Exits:** every edge of the region (the parent), with the direction toward its neighbour. That is the edge's angle when the parent is the reference, and the opposite angle when it is the subject.
2. **Orient** (`orient_pattern`):
   - Child directions repeat with period `P = 2π / n`, so exit directions are compared mod `P`.
   - The smallest arc holding them all is the complement of their largest gap. The first child's direction goes to that arc's centre, and every exit then lies within half the arc of some child.
   - `slack = P/2 − arc/2` is how far the pattern can turn before any exit changes child.
   - This is closed-form, with no trial and error. With no exits, the rotation is 0.
3. **Turn,** within `±min(orientation_jitter, slack / 2)` (15° by default), so it never changes which child an exit goes to:
   - **Line up** (`aim_rotation`): when the region at the other end of a connection has split already, where the connection passes it is known (its **place**, `crossing_place`: −1 to 1 across the side, 0 in the middle). The pattern turns towards passing the strongest such connection at the same place, so that it can run straighter.
   - Otherwise **jitter** (`jitter_rotation`): a uniform random turn.
4. **Assign** (`assign_exits`): each exit goes to the child whose direction is angularly closest. Ties go to the lowest index.
5. **Open drop** (`open_drop`, Ternary Open only):
   - The child holding the most exits is the hub.
   - The side between the other two children is left out, so routes through the parent pass the hub.
6. **Sibling edges:** child `j` relative to child `i` takes the direction from `i`'s pattern position to `j`'s.
7. **Children:** they get level `level − 1`, `parent` and a priority: a child that carries one of the parent's exits keeps the parent's priority, the others get `off_route_priority` × the parent's (default 0.6; with no exits, the first child keeps it). Inherited edges keep their index and their exact angle, and move to the assigned children. Sibling edges are appended.

The history (`RspGraphHistory`) holds one graph per level with the design first, and each level's splits by parent, whatever order they were decided in. Each split records its form, its rotation, its children in the pattern's order (with their directions from `child_directions`), and where each exit went. Ids are never reused.

**Edge ancestry:** every inherited edge keeps its index and sibling edges are appended after it. Edge `i` of one level therefore descends from edge `i` of the level above.

**Drift measure:** `inherited_direction_drift` is the largest change of an inherited edge's angle from one pass to the next. Graph subdivision has zero drift by construction (tested). The previous flow's cell subdivision reached about 90° over seeds 0–19 at depth 3: an edge's direction could turn a quarter circle while detail was added.

**Randomness:**
- the bounded orientation jitter, which never changes structure;
- where each level's form sequence starts (its proportions are fixed; choosing forms by context is a later step, as [randomness.md](randomness.md) asks);
- breaking ties between hubs in an open drop.

## Layout

Part of the [flow](rsp-flow.md), in `layout_decisions.rs` (`resolve_layout`; `generate_layout` returns just the history, separations, placement and dropped requirements). Layout turns a [design](#designs) into an arranged, subdivided graph with positions in relative units. It runs on the [resolution system](resolution.md), and holds what used to be four stages: design input, graph subdivision, separations and distance resolution. The world is one region like any other: a region of several design rooms splits as the arrangement says, and a room by a pattern.

**A region is put together like a jigsaw puzzle.** Its qualities are separate, relative facts that arrive in any order, and distances come last:

| Aspect of a region | Decided by | What it says |
|---|---|---|
| Its **exits** | the split that made each connection | A connection leaves in this direction |
| A **place** on its side | whichever of the two regions splits first | Where along the side a connection passes |
| Its **contents** | its split | Its children, the sides between them, and which child carries each exit |
| Its **reach** | the design, or its parent's split | How far it extends in each direction, as a minimum ([reach](#reach)) |
| Its **distances** | its spacing | How far apart its children sit, which connections turn, and that every exit's way out is clear |

No decision states a largest distance: every fact is a direction, a place or a minimum. So a region can always be completed, whatever is already known about it, by sitting further out.

| Resolution system | Here |
|---|---|
| Requirements given | the design's [requirements](#designs); one that conflicts with stronger ones in force is dropped as it enters |
| Unknown **arrangement** | how the design's rooms lie around each other. Solver `design-arrangement` ([arrangement](#arrangement)): it adds the rooms as regions, the design regions with their members and separations, and the connections |
| Unknown **split** | what a room or region is made of. Solver `pattern-split` ([graph subdivision](#graph-subdivision)) |
| Unknown **spacing** | how far apart a region's children (or a design region's members) sit. Solver `compaction`: the [bounds](#spacings), [clear paths](#clear-paths), and which edges [turn](#turns) |
| Knowns added by a split | the children as regions, their separations and edges, which child carries each exit, each crossing's place for the region at its other end, and each child's reach |
| Knowns added by a spacing | the spacing, what bound it, and where it puts the leaves and paths inside around the anchor; for each edge that turns, its two added nodes |

- **Order:** regions split in priority order, whatever their level: a strong region may be split to the bottom while a weak one hasn't started. A spacing waits for its region's whole contents but lends them no priority (`lends: false`), so distances never decide what is split first. Distances are decided as soon as they can be, not in a phase of their own.
- **Output** (`RspLayoutDecisions`): the history (the arranged design first, with the added nodes in its final graph), the separations (the design's, then each split's by level), the placement, the dropped requirements with their conflicts, and the resolution itself. `layout_decisions_markdown` writes its log, starting with the requirements as they entered; the tests write one for each sample design, with a drawing, to `target/rsp-layout/`.
- **Errors** (`RspLayoutError`): only an invalid config (including a requirement's priority outside `[0, 1]`) or a resolution that stops. A design never fails: what can't be fulfilled gives way.
- **Randomness:** the arrangement's and graph subdivision's.

A test keeps compaction as a plain bottom-up loop, over separations derived beforehand, and checks that the spacings match it exactly when no edge may turn.

<a id="reach"></a>

### Reach

Size is layout's (`reach.rs`). Every node keeps half a gap all round, as it always has; beyond that its **reach** says how far it extends in each direction, in gaps, as a minimum, never as one radius. A reach is a set of **arms** (`RspArm { angle, length, toward }`):
- **toward a connection:** the connection leaves the node exactly in its intended direction as far as the arm's end, and runs on to the other room from there. That stretch of the path is the room's, so one room keeps different gaps from different neighbours;
- **free:** a direction with no connection, such as a long hall or a room deep on one side.

A node's arms and connections keep at least 60° apart, so it has at most six directions. Its **outline** (`outline`, `outline_edges`) runs through its arms' ends in order of direction, and through its own point where a connection without an arm leaves it or where two neighbouring arms are half a turn or more apart. The node reaches half a gap beyond that outline: rooms are convex shapes, and a room that wraps around something (an L or a U) is several nodes.

**Where arms come from:**
- **The design** ([`Reach`](#designs) requirements): the arrangement gives each design room its arms.
- **The parent.** When a region splits, each of its arms passes at full length to the child facing it (`pass_arms`): an arm toward a connection to the child carrying that connection, a free arm to the child whose direction is closest. On the child it keeps its direction where that leaves 60° from everything there, and otherwise joins the nearest connection or arm, which keeps the longer length. A region therefore always reaches at least as far as its arms.
- **Today's sizes** for every room: free arms one atom long (the door fit's `inner`), spread evenly through the widest gaps between its connections and arms while they keep 60°, up to a count by connections (`RspDistanceConfig::{dead_end_directions, room_directions, hub_directions}`: 5 for a dead end, 3 for two or three connections, 4 otherwise, counting connections and arms). Where fewer fit, the room has fewer; that is the rule, not a fallback.
- A room's arm toward a connection is at least `LONG_ARM` (one gap): its end is where a path starts, and [atoms](#atoms) need a leg's length between it and the room's point. A reach is a minimum, so a shorter one asked for is met.

**Layout makes room for it with the machinery it has.** A room's arms' ends are points of its contents, and its arms and outline edges are paths inside it, so every bound counts them as it counts any leaf and path:
- [separations](#separations) take the furthest arm's end on each side;
- [crossing edges](#spacings) are measured between their arms' ends;
- [clear paths](#clear-paths) keep every path half a gap from other rooms' arms' ends and outlines, and a path leaving an arm's end leaves it at the door's angle from the room's outline;
- [turns](#turns) go one gap beyond every arm's end on their side.

A reach is only a minimum, so moving children apart still always clears the way, and layout still always succeeds. `RspPlacement::reaches` holds every node's arms, with `toward` as an index into the final graph's constraints (`edge_end`, `points`, `outline_segments`, `outline_edges` read them).

<a id="separation-constraints"></a>

### Separations

The secondary constraints that keep nodes apart (`separations.rs`). They follow entirely from graph subdivision.

**Model:** `RspSeparation { reference, subject, angle }`.
- Everything under `subject` (the node and its descendants) lies on the `angle` side of a line, and everything under `reference` lies on the other side.
- The minimum gap is layout's `gap`, in relative units.

**Where separations come from:**
1. **Each design region** adds one per pair of its members, along the line between them, as the arrangement enters. In the output, each becomes one per pair of design rooms under the two members, so every two design rooms have exactly one. Two rooms a design connection joins take the connection's orientation and exact angle, as a split's children take their sibling edge's.
2. **Each split** adds one separation per pair of children as it enters (`separations_of_split`). It runs along the pattern line between the two children, in the same orientation as their sibling edge. This includes the pair a Ternary Open split leaves unconnected.

**A relative BSP tree:** each split's separations apply to its children's whole subtrees.
- **Complete:** any two nodes are separated by the record made where their ancestry parted, between the children of their lowest common ancestor or between their design rooms. `index_separations` and `separating_direction(index, a, b)` look this up.
- **Small:** one record per child pair per split, not one per node pair.
- **Consistent with every edge:** edges are only created between siblings and then inherited downward. The edge between two nodes is therefore always the sibling edge of the pair where their ancestry parted, and its angle equals that separation's angle exactly (tested).
- **Trade-off:** a subtree stays line-separable from every subtree it parted from. Regions cannot interleave or wrap around each other. This is the same nesting the previous flow's convex cells gave, but abstract. Allowing interleaving would take a later, deliberately local relaxation of the rule.

<a id="distance-resolution"></a>

### Spacings

How `compaction` decides distances (`distances.rs`).

**The forces rule:** connected nodes sit as close as they can be, and stretch only as far as the constraints require. It is solved by **hierarchical compaction**: closed-form bounds, then a step up from them where a path isn't clear ([below](#clear-paths)).

**Steps:**
1. **Crossing edges** (`crossing_edges`): every final edge parts at exactly one split, its endpoints' lowest common ancestor, or at the design level. That is the only place its length and direction are decided.
2. **Bottom-up spacing:** each split's spacing is decided after its children's.
   - Each subtree is already laid out relative to its own anchor.
   - A split places its children's subtrees at `s · u_k`, where `u_k = unit(rotation + offset_k)` are the pattern directions. `s` is the smallest value satisfying both kinds of bound below.
   - **Separations**, for each pair of children with its separation normal `n`: `s · n·(u_j − u_i) ≥ gap + max_{p∈i} n·p + max_{q∈j} −n·q`, where `p` and `q` range over the leaves and their arms' ends ([reach](#reach)).
   - **Crossing edges**, for each edge parting at the split, with `D = u_b − u_a`, `w` = its endpoints' offset inside their subtrees, `t̂ = unit(θ)` and `T = tan(tolerance)` for the edge's own tolerance: `d = s·D + w` must lie within the tolerance of θ. That is two linear bounds, `s ≥ (b⊥ − T·b∥) / (T·a∥ − a⊥)` and `s ≥ (−b⊥ − T·b∥) / (T·a∥ + a⊥)`, where `a∥ = D·t̂`, `a⊥ = t̂ × D`, `b∥ = w·t̂` and `b⊥ = t̂ × w`.
3. **Design regions** are compacted the same way, with each member at `s` times its offset in the arrangement (the room in the middle at the anchor); a design of one room sits at the origin.
4. **Top-down positions** (`place_from_spacings`): design regions first (`design_anchors`), then each child at its parent's anchor plus `s · u_k`. Every node gets a position: leaves are their point, and split nodes are their pattern centre. Coarse layers can therefore be drawn too. Added nodes follow, from their split's anchor.

**Always succeeds:** for tolerances in `(0, π/2)` and `gap > 0`, every bound is finite.
- The separation denominators are positive, because `n` points from `u_i` to `u_j`.
- The edge denominators are positive, because D is parallel to t̂ (the edge and its separation share the angle exactly), so `T·a∥ > |a⊥|`.
- Other configurations return `InvalidConfig`.

**What "as close as possible" means here:** each split's spacing is minimal (tested for straight edges: shrinking any one spacing by 1% breaks a constraint). Children sit only at their pattern directions, so the result is the closest layout *per pattern*, not a global optimum. Coarse directions are exact. A global convex solve (squared edge lengths under the same linear constraints) remains a possible refinement.

**Config** (`RspDistanceConfig`, relative units):
- `gap = 1`;
- `angle_tolerance = 20°`: the tolerance of a priority-1 edge;
- `weak_angle_tolerance = 60°`: the tolerance of a priority-0 edge. An edge's priority is the lower of its endpoints' (`edge_priority`), and its tolerance widens linearly between the two (`edge_tolerance`).
- `turns = true`: whether edges may [turn](#turns). Off, edges run straight and nothing keeps paths clear, so doors may not fit: only for comparing layouts.
- `door = 0.32`: the width of a door as a share of the gap, up to `MAX_DOOR` (0.44). It sets how much space [clear paths](#clear-paths) need.
- `dead_end_directions = 5`, `room_directions = 3`, `hub_directions = 4`: how many directions a room with one connection, two or three, or more (or none) has, counting connections and arms; the rest are free arms one atom long ([reach](#reach)).

**Check:** `validate_placement` independently verifies every separation on the final nodes (with `gap`) and every final edge's direction (within its own tolerance). `validate_clear_paths` verifies the [clear paths](#clear-paths).

**What bound it:** each spacing comes with its `RspBinding` (the spacing, the kind of bound, and the two leaves of the binding bound). The decision log shows it.

<a id="turns"></a>

### Turns

Keeping a direction can stretch a layout badly: when an edge's endpoints sit far sideways of each other inside their subtrees, everything on both sides moves apart until the angle is small enough. Such an edge may **turn** instead (`compact_with_turns`), through two added nodes that make a pathway between its endpoints.

- **Path:** it leaves its reference in its intended direction until one gap beyond everything on that side (the first added node), crosses over, and arrives at its subject the same way (the second). Only the middle leg runs in another direction.
- **Regular nodes:** an added node has level 0 and the edge's priority, and its parent is the split the edge crosses (none for a design region's). Rooms, walls and doors treat it like any other. In the final graph the edge becomes three: the first keeps its index, and the other two are appended.
- **Separated like its side:** the split's separations cover each added node as part of the side it sits on, and so do those of every split above. An edge's own two added nodes are exempt from each other, and are kept a gap apart as they are.
- **Choice:** few edges part at a split, so every choice of which ones turn is compared, each at the smallest spacing where its paths are [clear](#clear-paths). Layout takes the smallest, and the fewest turns among equals. A design region may have many connections, so there turns are added one at a time, each the one that makes the spacing smallest, while one does; with one connection that is the same choice.
- **Bounded:** an edge turns at most once, so layout adds at most two nodes per edge.

<a id="clear-paths"></a>

### Clear paths

Every connection needs doors, so layout keeps the space for them (`clearance.rs`, `passages.rs`). When a region's distances are decided, its children's nodes and paths are in place, and so are its exits and their directions. The spacing grows until:
- every path that crosses between the children, and every **way out** (an exit's straight line away from the region), keeps half a gap from each node it doesn't join: from its point, its arms' ends and its outline ([reach](#reach));
- none of them cross each other or a path inside a child, including rooms' arms and outline edges;
- two of them leaving one node or arm's end do so at a wide enough angle for both doors (47° at the default door, always under 60°), and so does a path and the outline of the room it leaves;
- added nodes stay a gap apart.

**Why a spacing always exists:**
- An exit leaves from the child facing closest to its direction, so moving the children apart moves the others behind it or to its side, never in front.
- Exits of one region are intended at least 60° apart, and at least 90° from the edges between its children, so they spread apart.
- A straight edge approaches its intended direction as its ends move apart.
- The argument is informal for edges that turn when several turn at one split. If such a choice never clears, it isn't used; with every edge straight, one always does.

**Where the numbers come from** (`RspDoorFit`): a door is real when both its ends are nearer to its own two atoms than to any other. That fixes how far apart the atoms along a path may be, where the first one sits, and the smallest angle between two paths at a node, all from the door's width as a share of the gap. `MAX_DOOR` is the widest door this works for. At a 3.2 m door the gap must be at least 7.3 m.

**Check:** `validate_clear_paths`, independently, over the whole layout. `every_setting_keeps_paths_clear` runs it over wide ranges of every setting.

<a id="priority-and-yield"></a>

## Priority

Part of the [flow](rsp-flow.md): set in graph subdivision, used by layout, from the [priority and density brainstorm](journal/2026-12-11-rsp-priority-density-brainstorm.md). Layouts used to stretch: every connection had to keep within 20° of its direction, so two connected leaves deep inside two big subtrees pushed those subtrees apart, and most of the world was empty rock. Priority lets weak connections bend instead.

**Priority:** every node has one, from 0 to 1, and it comes only from design.
- Design rooms take theirs from the requirements naming them ([designs](#designs)).
- Graph subdivision gives each child one, never above its parent's: children carrying the parent's connections keep its priority (the **red routes**), the others get `off_route_priority` × it (0.6 by default).
- `off_route_priority = 1` gives every node priority 1: no bending.

**Orientation priority:** each edge's tolerance follows its priority, from 20° at 1 to 60° at 0 (see [spacings](#spacings)). Red routes keep strict directions; filler bends.

**Nothing is dropped.** A yield phase used to drop weak nodes that stretched the layout, after each level. It was removed ([comparison](journal/2026-12-16-rsp-drops-yield.md)): it cost about a third of the rooms, its drops left some connections without a passage, and it kept graph subdivision and layout from merging.

**Check:** `validate_priorities` independently verifies that every priority lies in `[0, 1]` and never exceeds the parent's, that no id names two nodes, that each split has one child per direction of its pattern, and that the final graph is connected.

**Measured** (`report_density`; a 10 m gap, 50 seeds × both designs; area per room and unowned space are medians, rooms and added nodes are means). It describes the worlds and sets nothing:

| Depth | Off-route priority | m² per room | Unowned space | Rooms | Added nodes | Longest connection | Worst bend |
|---|---|---|---|---|---|---|---|
| 3 | 1 | 384 | 61% | 34.8 | 3.2 | 53 m | 20° |
| 3 | **0.6** | 301 | 56% | 34.8 | 0.7 | 40 m | 46° |
| 4 | 1 | 628 | 74% | 96.7 | 13.4 | 139 m | 20° |
| 4 | **0.6** | 464 | 69% | 96.7 | 5.9 | 77 m | 47° |
| 5 | 1 | 1 029 | 82% | 271.8 | 43.8 | 295 m | 20° |
| 5 | **0.6** | 678 | 79% | 271.8 | 19.3 | 170 m | 51° |

Bold is the default. Rooms keep today's sizes as [reach](#reach), so they sit a little further apart than when layout didn't reserve them (about a fifth more area per room). Rooms, and area per room, count only the rooms subdivision made. Unowned space is space owned by neither a room nor a route (atoms owned by a split or the design).

**Randomness:** none.

## Absolute scale

Part of the [flow](rsp-flow.md), in `scale.rs`: **the one place relative becomes metres**. Graph subdivision and layout care about directions and order, not size, and run at gap 1. `apply_absolute_scale(placement, gap)` multiplies every position, split spacing and the design spacing by the designed gap in metres (the C ABI's `gap`, default 10).

- **Linear:** layout is linear in the gap, so scaling the gap-1 placement equals resolving at that gap (tested).
- **The placement carries its gap** (`RspPlacement::gap`): 1 from layout, metres after absolute scale. Claims, articulation and the scene read it from there; no later stage takes a gap or a scale parameter.
- **After absolute scale, everything is metres:** claims, junctions, articulation sizes, the scene, and the C ABI's outputs. Fixed-size elements (prefabs, headroom, stairs) can be written in metres.
- **Sizes must fit the gap:** before layout, `RspAtomConfig::door_share` checks that the door fits ([clear paths](#clear-paths)) and gives layout its share of the gap (`RspAtomsError::DoesNotFit`). Articulation starts with `RspArticulationConfig::check_fit`. Every size is positive, the opening is lower than the ceiling, and the wall band is thinner than the gap, so every node keeps clear floor. A violation is a reported failure (`DoesNotFit`, naming the size). The property sweep covers the default proportions; other proportions that pass the check may still fail at a specific junction, and that is reported too.

**Randomness:** none.

## Atoms

Ownership, in `atoms.rs`: **the world divided into small convex atoms grown from the hierarchy**, every atom owned by exactly one owner ([rsp-realization.md](rsp-realization.md#ownership), [round rooms brainstorm](journal/2026-12-11-rsp-round-rooms-brainstorm.md)). Rooms are concave clusters of convex atoms, with organic, low-resolution outlines like hex clusters but no grid.

**Steps** (`derive_atoms(history, placement, config, dice)`; `RspAtomConfig`, metres):
1. **World** (`world_outline`): the convex hull of every room's point and arms' ends, each widened to a regular octagon whose inscribed circle has radius `gap / 2`. One node, two nodes or collinear nodes still give a proper region.
2. **Passages** (`plan_passages`), one per final connection, before anything random. Atoms are placed along the path, from arm's end to arm's end where its rooms [reach](#reach) along it, evenly, with a **door** 3.2 m wide (a 2.4 m opening plus wall) between each neighbouring pair. The first and last belong to the two rooms; any between are the connection's **route** (`RspClaimOwner::Route { connection }`). Close rooms have none and share one door. [Clear paths](#clear-paths) guarantee that no passage cuts another's door.
3. **Rooms fill their reach.** Each arm is a chain of the room's atoms, planned like a path's, and so is each outline edge between two arms at least `LONG_ARM` long; the walls between neighbouring atoms of a chain are reserved like doors. An arm shorter than that has its first atom where every path's first atom sits, and one at its end when that is a step further out (`RspDoorFit::arm_sites`); today's sizes are one atom per arm. A room with neither connections nor arms is one atom at its point. **One piece by construction:** the room's point and its long arms' ends are **hubs**: every chain or path meeting one has its first atom the same distance from it, and nothing else comes within half a gap of it, so those atoms meet around it. Along a chain, neighbouring atoms share a reserved wall. Chains meet at hubs, so every atom of a room is joined to the rest. Paths leave hubs at the door's angle from the room's outline, so [the same argument](#clear-paths) as for two paths keeps their doors. `reach_fills_with_atoms` runs this over random designs asking for reach, at wide settings.
4. **Fill:** Poisson-disk sampling (Bridson) outward from those. The spacing at a spot is 6 m near rooms and 35 % larger per level the spot's owner sits above the rooms' parents, so space owned high up has coarser atoms. A spot that would cut a door or a reserved wall, or come within half a gap of a room's point, arm's end or outline, isn't used. A spot deeper inside a room's outline belongs to the room.
5. **Relaxation:** two Lloyd rounds, enough to remove sharp corners without evening the atoms into a grid. Only the fill moves, and an atom stays put if its move would break the same rules. Cells are Voronoi cells clipped to the world, each edge tagged with the neighbour it separates (`RspEdgeSource::Atom(wall)`) or the world edge it lies on, so junctions are found from provenance.
6. **Owned space:** every other atom belongs to the lowest common ancestor of the two nearest rooms, the split whose spacing stretched it open (`RspClaimOwner::Gap { split }`), or to the design between design rooms (`RspClaimOwner::Design`). It is mass until the room and connection kinds stage.

**Shared pieces:** `atom_walls(cells, sites)` (the walls between cells, retagging each cell's edges with wall indices) is the wall step of `derive_atoms`, public so other layouts that decide atoms their own way write the same model.

<a id="claims"></a>**Model:** `RspClaims { world, claims, atoms }`, with one `RspClaim { owner, region, sources }` per atom (index = atom; `sources[i]` is the wall or world edge from point `i` to `i + 1`) and `atoms: RspAtomLayout { sites, edges, passages, door_span }`. A **claim** is who owns a convex region: ownership and topology, not final shape. It covers the whole vertical column over its region; heights will make that extent explicit. `RspAtomEdge { atoms, origin, direction }` is the wall between two atoms, on their bisector. **Levels:** every level's tiling is the same atoms with owners mapped up the hierarchy (`level_tiling`, `LevelOwners`): a room's atoms belong to its ancestor on that level; owned space and routes are their own owners once their split has happened, and part of the split's ancestor before.

**Check:** `validate_atoms` verifies that atoms are convex, every wall appears on both its atoms with the same length, and the areas add up to the world (together: a tiling); every room's atoms form one piece; owners fit the hierarchy; every passage's doors are door-wide and join its rooms, through its route when it has one. `every_setting_keeps_every_door` runs it over wide ranges of atom sizes, gaps and door widths.

**Downstream:** junctions skip walls between atoms of one owner, mark the passages' doors as connections (two for a route), and validate coverage per atom. Articulation gives walls inside a room no inset, keeps every rim piece inside its atom (a corner's piece is the floor vertex's outward wedge), and opens each door at its middle. A room has one floor and one room feature per atom.

**Measurements** (`report_atoms`, seeds 0–24, both designs; default gap 10 m):

| | Depth 3 | Depth 4 | Depth 5 |
|---|---|---|---|
| Atoms per map (median) | 160 | 548 | 2 395 |
| Rooms / routes / owned space (area) | 36 % / 7 % / 57 % | 24 % / 6 % / 70 % | 16 % / 5 % / 79 % |
| Neighbours per atom (p10 / median / p90) | 4 / 5 / 7 | 4 / 5 / 7 | 4 / 6 / 7 |
| Atom corners under 60° / under 90° | 2.6 % / 19 % | 2.0 % / 15 % | 1.5 % / 12 % |
| Atoms over 2:1 | 15 % | 14 % | 12 % |
| Connections through a shared wall / a route | 1 632 / 647 | 4 835 / 1 988 | 13 582 / 5 549 |
| Route length in atoms (median / p90 / max) | 1 / 3 / 7 | 1 / 3 / 17 | 1 / 4 / 36 |

With today's sizes reserved as reach, rooms keep their size but sit a little further apart, so more connections pass through a route. Atoms are less even than when every one was free to move: atoms along a path are thin slabs, and a room's atoms are wedges meeting at its point. Every door is at least 3.2 m wide, so every opening is the full 2.4 m. Owned space grows with depth: it is solid until the room and connection kinds stage fills it.

**Randomness:** bounded: the fill, from the generation dice after subdivision.

## Junctions

After ownership, in `junctions.rs`: **where owners meet**. It is the topology half of [rsp-realization.md](rsp-realization.md#junctions) build step 2. It is derived from the stages before it, so it makes no decisions and uses no randomness. How junctions are realized is the next section, [Articulation (baseline)](#articulation-baseline).

**Model:** `RspJunctions { junctions, points }`.
- A **tiling** per level (`level_tiling`): the atoms, each under its owner on that level. Together they cover the world exactly.
- An `RspJunction` is a straight piece of boundary where two owners of a tiling meet: two atoms of different owners, or an atom and the `Outside`. It has its `level`, `owners` (the first on its left), the `source` it lies on (an atom wall or a world edge), its two `ends` (meeting points), its `connection` and its `parent`. Two convex atoms touch along at most one segment.
- An `RspMeetingPoint` is where junctions end: a corner where three or more owners meet (counting the outside), or a bend of the world outline (two owners). Claims, junctions and meeting points form a cell complex of the world: faces, edges and vertices.
- **Connection:** on the final level, the junctions on a passage's doors record the constraint they realize: one where two rooms share the door, two for a route. That is where an opening will go. Junctions without one are plain adjacency (future walls, mass faces).
- **Parent:** a junction whose atoms already had different owners one level up has that level's junction on the same wall as its parent. Others have none.

**Steps** (`derive_junctions`), per level:
1. Group the atoms' edges by source, as intervals along it, split by which side they face. The outside faces every world edge.
2. Overlap the two sides along each source. Each overlap between two owners is a junction. Matching is by provenance, never by comparing geometry.
3. Weld junction ends into meeting points. This is the only tolerance (a billionth of the world's size).
4. Then mark connections on the final level, and find parents one level up.

**Check:** `validate_junctions` verifies, at every level:
- each junction joins two different owners, and its ends lie on both owners' boundaries;
- each owner's junctions cover its boundary exactly, and the outside's cover the world outline;
- every final constraint is realized by the junctions on its passage's doors;
- a junction has a parent exactly when its atoms had different owners one level up, and the parent joins those owners on the same wall.

**Randomness:** none.

## Articulation (baseline)

In `margen_rsp_realization`, after junctions: **what happens where owners meet**. It builds the mechanism designed in [rsp-realization.md](rsp-realization.md#articulation), with baseline articulations only.

**Steps** (`articulate`):
1. **Declare** (`declare_baseline`): before the room and connection kinds stage, rooms and routes present space, owned space (poché) mass, and the outside outside. Every side accepts any wall thickness (`RspAccept::Any`) and supports only the baseline.
2. **Choose, top-down** (`choose_articulations`), for every junction of every level:
   - its case (`junction_case`) from the two roles and whether that level's graph joins them;
   - its owner from provenance: the split that parts its two owners, or the root for the design and world edges;
   - its articulation by consensus from the pool (`choose`), inheriting its parent's choice while that is still a candidate.
3. **Bands:** each realizing final junction resolves its band thickness from the sides' capabilities (`baseline_band`). With no common value, the band takes the thickest side's value and becomes a cover form.
4. **Floors:** each space claim is inset to its bands' faces. That floor region is the claim's contract. The strip between claim and floor is its **rim**.
5. **Wall bodies** take the rim along their junction, as far as the floor reaches on every space side, so walls end at the feet of the floor corners. A side that isn't space builds nothing: space–mass and space–outside walls reach only into the space. A wall with no length left is absorbed by its corners; a connection whose wall has none is a reported failure (`NoRoomForOpening`).
6. **Corners:** the rest of every rim goes to its corners. This covers the fans from each floor corner out to the claim's corner points, and the pieces between wall bodies (T-corners). Meeting points around one floor corner form one corner, so short junctions merge into one. A corner's owner is the finest split among the lines meeting there (the T-corner rule). The baseline corner articulation (`baseline_post`) realizes its whole rim as posts.
7. **Openings:** each connected wall opens at the point nearest the line between its two nodes, up to 2.4 m wide, with a lintel from 3 m up and a **threshold** under it: the band's floor, through the floor slab, owned by the junction. Rooms never build into the band, so the threshold is what you walk on between two rooms.

Because walls and posts partition the rims, nothing overlaps and the room-side shell is closed by construction.

**Model** (`RspArticulation`):
- `choices` per junction of every level (case, owner, articulation);
- `corners` (meeting points, owner, articulation, arriving walls);
- `forms` (`Wall`, `Post`, `Lintel`, `Cover`, `Threshold`; owner; convex footprint; height range);
- `floors` and `openings`.

Sizes come from `RspArticulationConfig`, in metres: band 0.8, opening up to 2.4 wide and 3 high, ceiling 4, floor slab 0.4. Articulations are functions in pools (`RspArticulationPool`): a specialized articulation is registered for a case and chosen when every side supports it.

**Check:** `validate_articulation` verifies that:
- forms and floors are convex;
- no two forms overlap (in plan and in height: a lintel over its threshold is fine), and no form overlaps a floor in plan;
- floors lie inside their claims, with each leaf clear inside;
- every floor edge is lined end to end by forms;
- every final constraint has an opening of positive width on each of its junctions (two for a route), with a threshold of that junction under its centre;
- only realizing final junctions own forms.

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
5. **Spawn:** the centroid of the start room's floor. The start room is the final-level descendant of design room 0 nearest that room, or the lowest-id room.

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

Per-edge / hierarchical angle tolerances, separate Binary vs TernaryOpen weight knobs, writing designs from a game, 3D angles, and replacing the hex/`MargenWorldMesh` pipeline.

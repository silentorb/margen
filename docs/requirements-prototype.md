# Requirements prototype

`margen_requirements` is a prototype of a new direction for world generation. A world is defined by its **requirements**, which are the problem. **Solvers** meet them through the [resolution system](resolution.md) (the `margen_resolution` crate): each unknown, taken in priority order, is decided by the first solver that applies to it and its relevant requirements, and every decision only adds knowns. The prototype tests whether this makes sense at the most basic layout. It isn't part of the RSP flow or the C ABI, but its worlds are margen's own structures: RSP's graph, placement and atom claims, which RSP's later stages read unchanged. RSP's nodes, hierarchy, separations and tolerance by priority were ported into it as decisions ([task 0013](../tasks/0013-port-rsp-into-the-prototype.md)). That work has stopped: RSP's own layout now moves onto the resolution system instead ([task 0014](../tasks/0014-rsp-layout-on-the-decision-system.md)), and the prototype stays as a reference for decisions of mixed kinds. Its terms (requirements, solvers) aren't yet margen's terms ([journal](journal/2026-12-12-rsp-requirements-ladder-brainstorm.md)). Solvers replaced the earlier "patterns": patterns convey more, but solvers are much more practical to apply ([journal](journal/2026-12-12-resolution-system-brainstorm.md)).

## Requirements

- **Essential (hard-coded) requirements** always hold:
  - there is at least one room;
  - every two nodes (rooms and waypoints) keep `min_distance` (6 m) apart. A node is one atom, so this is about an atom's width;
  - every room is reachable;
  - legs don't cross, and keep half the minimum distance from every node they don't join;
  - atoms tile the world and pass RSP's own atom validation, and every leg has a passage of door edges at least `door_span` (3.2 m) wide.
- **Definition (configured) requirements** are what a design asks for. Unqualified, "requirements" means these. Each has a priority from 0 to 1 that both orders its decisions and decides what gives way in a conflict.

**Nodes have no size.** RSP never needed one: it defines the distances a node needs to its neighbours. Minimum distances are requirements (all essential so far, plus a configured one for long connections); final distances are unknowns, decided by RSP's forces rule ([journal](journal/2026-12-13-requirements-nodes-not-discs-brainstorm.md)). Sizes, such as one room larger than another, are parked.

| Requirement | Decided from it | Check |
|---|---|---|
| `RoomCount(n)` | n rooms | exactly n rooms |
| `Depth(n)` | every room a design node subdivided n times (see [The hierarchy](#the-hierarchy)) | n levels below the design |
| `Connected(a, b)` | a connection | it exists |
| `Chain(rooms)` | connections along the list | each consecutive pair is connected |
| `Loop(rooms)` | the same, closed | the cycle exists |
| `Direction { from, to, angle, tolerance }` | a direction sector from `from` to `to` | the direction is within the tolerance |
| `MinimumDistance { a, b, min }` | a lower bound for the distance between the rooms (a long connection states how long it must be) | the rooms are at least that far apart |
| `Approach { min_angle, max_angle }`, refining `Connected(a, b)` | an arrival angle and a winding side, and the minimum distance the winding needs | the path enters b at an angle in range |

Rooms referred to by a requirement exist without a room count. Direction and minimum distance apply to any two rooms, connected or not; with a depth, only to connected rooms (see below). Every requirement is also its own check, `holds(requirements, i, world)`; `check_essential` checks the essential ones.

### Nested requirements

A requirement may refine a **parent** requirement, as an adjective refines a noun (`Requirement::refining(parent, kind, priority)`). Each child kind names the parent kinds it can refine; so far, an approach refines a connection. A child:
- enters after its parent;
- is capped by its parent's priority: its effective priority is the lower of the two, so it never outranks its parent or lends it priority;
- is dropped when its parent is ("its parent [p] was dropped").

A missing parent, a parent of the wrong kind, or a child kind without a parent is an `InvalidRequirement`.

### Approach and waypoints

A straight connection arrives at b along the vector from a to b. **The arrival angle** is the angle between the direction of travel as the path enters b and that vector: 0° is straight, 90° a right angle, 180° reversed, where the player passes b and comes back to it from its far side. The range can also be given as dot products (`approach_from_dot`: 1 straight, 0 a right angle, −1 reversed). This is intentional mazing: to some degree the player moves away from the destination before reaching it.

**When an approach enters** it adds, as a decided requirement refining it and scoped to a and b, the minimum distance the winding needs: the orbit plus the minimum distance beyond it (`2 × min_distance + waypoint_orbit_gap`, 15 m by default). It conflicts with another approach on its connection. It also posts the connection's approach unknown, whose solver picks an arrival angle in range and a winding side from the seed.

**The route is constructed, with no trial and error.** Its **waypoints are regular nodes** of the graph, one atom each, like a room. Their waypoint role is context: the connection whose route lists them.
- **The last waypoint is a neighbour of b,** the minimum distance away at the arrival angle, so the last leg enters b in that direction through a direct door.
- **Alone,** it is reached straight from a, while that leg meets it at a right angle or wider.
- **Otherwise the route winds round an orbit** `waypoint_orbit_gap` (3 m) beyond the minimum distance:
  - the first leg runs straight from a as far round as the *clear circle* allows (half the minimum distance plus half an atom spacing from b);
  - the route steps round the orbit at the largest step whose chord still clears that circle, never so small that two waypoints come within the minimum distance;
  - it drops to the last waypoint along the tangent of the circle that waypoint sits on.

**Each leg** (a → waypoints → b) is a constraint of the graph between two nodes, with a passage: a direct door, or corridor atoms. The connection a–b stays one connection, listing its waypoint nodes and its legs from the first room to the second.

**Open aspects** are decided by solvers where no requirement settles them, varied by the seed:
- free directions;
- random connections joining rooms that aren't reachable into a tree.

Distances aren't open: each link takes the shortest distance the requirements allow.

## The hierarchy

`Depth(n)` ports RSP's graph subdivision ([rsp.md](rsp.md)) as decisions. One depth applies to the whole world, as in RSP's designs; a second conflicts. Without one, the depth is 0 and every room is a leaf, as before.

- **Design rooms:** the rooms requirements name are RSP's design nodes, all at level n. Room `r` is still node `r`; split children and waypoints follow.
- **Leaves** (level 0) are what the world is made of: each is one atom, placed by the links solver.
- **Carriers:** every design connection is inherited down to exactly one leaf edge, its carrier. Direction, minimum distance and approach between two rooms apply to the carrier, and `holds` checks them there. A direction or minimum distance between *unconnected* rooms has no carrier, so at depth ≥ 1 it conflicts (in either entry order, against the depth or the requirement). RSP's separations, ported since, keep subtrees apart but give such a pair no carrier.

**Every level is decided, in priority order, by RSP's own split code:**

| Unknown | Solver | Decides | Reuses |
|---|---|---|---|
| links of design room *r* | `forces` | the direction to each placed neighbour, which freezes the design edge for every level below. Distances are provisional until the forces rule runs over the hierarchy | — |
| forms of level *L* | `form-pool` | each node's pattern: binary, ternary open or ternary closed, in the proportions `loop_weight` sets (⅔ closed) | `allocate_split_forms` |
| split of node *p* | `pattern-split` | the pattern's rotation (oriented to *p*'s edges, jittered within its slack, 15° at most), the child each edge goes to, a ternary open split's dropped side, and the sibling edges with their directions | `split_graph_node` on the level's graph, rebuilt from the store as `subdivide_graph_pass` rebuilds it |
| links of leaf *n* | `forces` | the leaf's position: the shortest links that keep every leaf edge within its tolerance (by priority, 20°–60°) of its frozen direction, every separation, and every requirement on its carriers | — |

- **Separations** are RSP's, added as requirements by the decisions that freeze the edges they run along, at those decisions' priority: a design room's links add one along each design edge they decide, and each split adds one per side of its pattern (RSP's `split_separations`, so a Ternary Open split's unconnected pair too). Each says every leaf under its subject lies at least the minimum distance beyond every leaf under its reference, along its angle. A leaf's links keep every separation in force between its subtree and a placed leaf's. Like other requirements in force, a separation can give way: when a leaf has no candidate, the forces fallback may drop the weakest constraint, a separation included ([fallbacks.md](fallbacks.md)). Ladder worlds keep every one; the report counts worlds that dropped any.
- **Priority inheritance** is RSP's rule: a child carrying one of its parent's edges keeps the parent's priority, the others take `off_route_priority` (0.6) of it. Splits and leaves are decided in that order.
- **Frozen directions:** an inherited edge keeps its angle exactly at every level (RSP's `inherited_direction_drift` is 0); a sibling edge takes its pattern's direction. At the leaves, every edge's frozen direction is an essential requirement, within its tolerance.
- **Tolerance by priority** is RSP's rule (`edge_priority`, `RspDistanceConfig::edge_tolerance`): a leaf edge takes the lower of its endpoints' priorities, and its tolerance widens linearly from `angle_tolerance` (20°) at priority 1 to `weak_angle_tolerance` (60°) at priority 0, so strong routes keep their directions and weak edges bend. Design edges are decided exactly, and direction requirements on carriers keep their own tolerance. A room no requirement names has priority 0 (RSP's design nodes are always 1), so a design asking only for a depth bends every edge up to 60°; two rooms connected at priority 1 keep 20° on the route and 36° on off-route edges.
- **Level synchronization by the store:** a level's forms wait until the level above is complete. The split that completes a level posts the next level's forms; the split that completes level 1 posts every leaf's links (the highest-priority leaf first, every other after a neighbour), every leaf edge's route, and the space. A design room's split also waits for its own and its neighbours' links.
- **The world:** `history` holds one graph per level, the design first, with RSP's splits, then the final graph of leaves and waypoints with the legs. `levels` holds every level's graph down to the leaves with its frozen edges. Each split node sits at the mean of its leaves in `placement`; RSP's anchors are decided pattern centres, which come with the forces rule over the hierarchy. RSP's `validate_priorities` checks every world, and its realization runs on them unchanged; waypoints have no parent, and nothing in RSP's later stages minds.

**How deep it holds** (`depth_report`, seeds 0–23; sound worlds, with those keeping every separation in brackets; every sound world also realizes). Earlier steps for comparison:

| Probe | Tolerance by priority | Separations, every edge 20° | Hierarchy alone |
|---|---|---|---|
| one room, depth 1; two rooms, depth 1 (also north, corridor, chain) | 24 (24, ladder) | 24 (24) | 24 |
| two rooms with a right-angle approach, depth 1 | 20 (19) | 21 (21) | 21 |
| three-room loop, depth 1 | 15 (14) | 15 (14) | 11 |
| one room, depth 2 | 23 (18) | 14 (14) | 13 |
| one room, depth 3 | 16 (10) | 2 (2) | 3 |
| one room, depth 4 | 3 (0) | 0 | 0 |
| two rooms, depth 2 | 18 (17) | 8 (7) | 9 |
| two rooms, depth 3 | 10 (6) | 1 (1) | 0 |
| three-room loop, depth 2 | 5 (3) | 0 | 0 |

The failures are `NoPlacement` at a leaf closing a loop between two subtrees: leaves are placed one at a time, and nothing reserves room for a subtree, so by the time the loop closes the frozen directions of its edges no longer meet at or beyond the minimum distance. Separations keep subtrees apart but don't reserve room either, so they barely move these numbers. Tolerance by priority lets weak edges bend round what's in the way, which closes many more loops (one room at depth 3: 2 → 16), but a world that closes only by the forces fallback dropping a separation still counts as sound: the bracketed counts are the ones that keep the hierarchy whole. Reserving room is what the forces rule over the hierarchy (task 0013, step 5, never built) would do, spacing each split from the separations' and edges' bounds; nothing is tuned for it.

## Nodes and atoms

**A world is margen's own structures** (`World`):
- `history`: an `RspGraphHistory`. Without a depth it is one graph: rooms and waypoints are its `RspNode`s (room `r` is node `r`; waypoints follow), and every leg is an `RspConstraint` from node to node, its angle the leg's direction. With a depth, the levels above come first (see [The hierarchy](#the-hierarchy)), and the last graph holds the leaves and waypoints with the legs;
- `placement`: an `RspPlacement` of every node, with the minimum distance as its gap;
- `claims`: `RspClaims` with an `RspAtomLayout`. Every node owns one atom (`RspClaimOwner::Node`), a leg's corridor atoms are its route (`RspClaimOwner::Route`, by leg index), and space belongs to the design (`RspClaimOwner::Design`) while the prototype has one level. Every leg has an `RspPassage`.

The prototype adds the connections (each with its waypoint nodes and legs), the locked door edges, the dropped requirements and the resolution store and log. RSP's `validate_atoms` checks every world, and the tests run RSP's later stages (junctions, articulation, realization) on every ladder world.

**Atoms are plain Voronoi cells** of their sites, computed by RSP's own `atom_cell` and walled by `atom_walls` (factored out of `derive_atoms`):
- **Sites:** a node's site is its position; corridor atoms and space atoms are points.
- **Corridor atoms keep the minimum distance from a leg's two nodes,** as a neighbouring node would. So every node's atom reaches about half the minimum distance toward each of its legs, and its doors fit side by side. A leg shorter than twice the minimum distance has a direct door; a longer one has corridor atoms from the minimum distance off one node to the minimum distance off the other, at most `atom_spacing` (6 m) apart.
- **World outline:** RSP's `world_outline`, the hull of every node widened into an octagon by `world_margin` (6 m).

**Atoms are decided in parts.** A passage's door edges come with its route, at the connection's priority, and each atom's region later.
- **Door edges** are locked segments `door_span` wide on the bisector of every consecutive pair of sites along a leg.
- **Nothing may cut a door edge.** A site cuts one when it is nearer than the edge's owner to either of the edge's ends.
- **The links solver checks the doors fit** (`realization_fits`): it only offers positions where no site cuts a prospective door. That is the one congruency check atoms add. Passages exist by construction, never by trial and error.
- **Space fill:** a Poisson fill (Bridson) at `atom_spacing`, keeping a spacing off every other site and never cutting a door, then `relax_rounds` (2) Lloyd rounds. A move that would break those rules isn't taken. This is provisional, see [fallbacks.md](fallbacks.md).

## Resolution

Generation runs on the [resolution system](resolution.md). `generate(seed, requirements, config)` builds the problem, resolves it with the solver table below, and assembles the `World` from the store.

**The problem:**
- each requirement is a given statement waiting to enter, scoped to its rooms' nodes (room `r` is node `r`) or to the world. A child is scoped to its parent's rooms;
- the first question is the **topology**. Every requirement has entered (highest capped priority first, a parent before its children) before it is answered.

**Unknowns and their solvers** (the first that applies wins):

| Unknown | Solvers | Decides | Conversion adds | Waits on | Priority |
|---|---|---|---|---|---|
| topology | `tree-completion` | the room set and default connections | the room nodes and every connection; posts links, routes and the space (with a depth: the design rooms' links and the first level's forms, see [The hierarchy](#the-hierarchy)) | — | inherited |
| approach *a–b* | `seeded-approach` | arrival angle and winding side | the known approach | — (posted when the approach enters) | the approach's |
| links of room *r* | `forces` | the orientation and distance to each placed neighbour, and any drops | the room's position and its links | the highest-priority room: nothing; others: any neighbour's links; and the approach unknowns of its connections | the room's: the highest of the requirements referring to it |
| route *a–b* | `winding-route` (an approach is known), `straight-route` | waypoints, legs, door edges | waypoint nodes and positions, legs, corridor atoms, doors, the passage | both rooms' links, and the approach unknown | the connection's: the highest of the requirements asking for it, 0 for a default connection |
| space | `poisson-fill` | outline and space sites | the outline and the space atoms; posts a region per atom | every room's links and every route | 0, inherited |
| region of an atom | `voronoi-cell` | the atom's region and the source of each edge | the region | — | its node's, 0 for corridor and space atoms |

- **Relevance:** each unknown type sees only the statement types it cares about, within its scope. For example, links see directions, minimum distances and approaches, the connections and the known approaches; a route sees connections and known approaches.
- **Solver selection by requirements:** a route goes to `winding-route` when a known approach is among its relevant requirements, otherwise to `straight-route`.
- **Integration:** solvers share domain functions, never each other. `forces` keeps "every passage fits" by its own check (`realization_fits`), which reads the same route geometry (`route_of`, `passage_plan`) the route solvers use. That is the one place one solver's concern reaches into another's geometry.
- **Conflicts** (`conflicts.rs`): every requirement is meant to be fulfilled, and enters in force by default. Exceptionally, one conflicts with what is already in force: a room count with the rooms already required, a connection or minimum distance with the room count, a direction with an earlier one, an approach with another on its connection. It is then **dropped** with the reason, along with what refines it. Higher priorities enter first, so the lower-priority side of a conflict gives way. Essential requirements are never dropped: a requirement that conflicts with one is.
- **Links (RSP's forces rule):** each link takes the **shortest** distance every requirement in force allows, at or above the minimum distance and any configured minimum. The first room sits at the origin. Around one placed neighbour, the solver tries distances upward from the lower bound in `distance_step` (0.5 m), in the required direction sector or over a full turn; the first distance any direction reaches wins, and the seed picks among the directions that reach it. With two placed neighbours (closing a loop), it takes the smallest sum of the two distances where their circles meet. Every candidate is checked against the requirements in force and the door fit.
  - If no candidate fits, the lowest-priority given direction, minimum distance or approach constraining the room is dropped and reported (provisional, see [fallbacks.md](fallbacks.md)).
  - If none is left to drop, generation fails with `NoPlacement`. Any other resolution failure is `GenerationError::Resolution`.
- **Out of order:** unknowns of different kinds interleave by priority. A route between two high-priority rooms locks its door edges before a lower-priority room has links.

Malformed input (a room connected to itself, a loop of two, a negative minimum distance) is an `InvalidRequirement` error, not a conflict.

## The ladder

The design of the generator, not the generator itself, grows from the simplest world one step at a time. Every step records its parent and the **one design goal it adds**, so every complex scenario traces back through smaller, verified steps to a single room. That trail shows the complex scenarios haven't skipped design steps.

`ladder()` is the tree:
- **one-room** (root, no requirements: essential requirements already give one room)
  - **two-rooms** (+ 0–1 connected: neighbours at the minimum distance, with a direct door)
    - **two-rooms-corridor** (+ 0–1 at least 14 m apart: two corridor atoms)
    - **two-rooms-right-angle** (+ arrival 80–100°, refining two-rooms' connection)
    - **two-rooms-reversed** (+ arrival 150–180°, refining two-rooms' connection)
    - **two-rooms-north** (+ 1 north of 0 ±15°)
    - **three-room-chain** (+ chain 0–1–2)
      - **three-room-loop** (+ loop 0–1–2)
      - **three-room-chain-depth-1** (+ depth 1)
    - **two-rooms-depth-1**, **two-rooms-north-depth-1**, **two-rooms-corridor-depth-1** (+ depth 1, each under the step it names)
  - **one-room-depth-1** (+ depth 1)

Depths and steps that don't hold on every seed yet are probes (`depth_probes`), drawn and measured by `depth_report` but not asserted.

A step's requirements are always the increments along its path from the root (`step_requirements`), and `validate_ladder` checks that the steps form one tree. To add a step, give it a parent and one increment; a tightened goal is a further requirement that narrows an existing one. A step whose increment is a nested requirement names the ancestor step whose increment it refines (`refines`).

**Tests** (`cargo test -p margen_requirements`), over seeds 0–23:
- every ladder step generates without drops, every essential and definition requirement holds (including RSP's atom validation), and open aspects vary across seeds (the direction from 0 to 1, and an approach's arrival angle and winding side);
- RSP's later stages run on every ladder world unchanged: junctions, articulation and realization, each with its validator;
- links take the shortest distance: every link of the two-room, north, chain and corridor steps is exactly its lower bound;
- conflict scenarios, kept off the tree, drop exactly the expected requirement: a lower-priority room count or chain, the weaker of two opposite directions, a direction a loop can't close with, an approach with its dropped parent, the weaker of two approaches on one connection, and zero rooms;
- a child enters after its parent and is capped by it; approaches wind through waypoint nodes of the graph (two or more for a reversed arrival), also when given as dot products;
- corridors follow the distance: a direct door for neighbours, two corridor atoms with three doors for the corridor step;
- a high-priority route resolves before a lower-priority room's links;
- a route with an approach is decided by `winding-route` and one without by `straight-route`; an approach adds its minimum distance, scoped to its two rooms, when it enters; every added statement traces to the decision or entry that added it, and every unknown is resolved;
- malformed input, including malformed nesting, is an error; generation is deterministic per seed;
- the hierarchy: every world passes RSP's `validate_priorities`, has zero direction drift, keeps every leaf edge within its tolerance by priority (20° on a priority-1 edge, 36° at 0.6, 60° at 0, tested), and keeps every separation in force (ladder worlds drop none); splits and design links add exactly RSP's separations, at their own priority; each level is the level above rebuilt from its splits; children inherit priority by RSP's rule; each level's forms are RSP's pool; two depths conflict, as does a direction between unconnected rooms at depth 1;
- `depth_report` prints how many seeds of each probe come out sound and realize, and draws them as `probe-*.svg`.

## Viewing

The tests write SVGs to `target/requirements-ladder/`. `index.svg` lists the ladder as a tree, with each step's parent and increment, and links to each step's drawing and decision log. Each drawing shows 24 seeds at one shared scale, with a 10 m bar.
- **The base is the atoms,** each outlined and coloured by owner:
  - room atoms in blue (room 0 darker); with a depth, leaf atoms tinted by their design room;
  - waypoint atoms in amber;
  - corridor atoms in orange;
  - space atoms in pale grey;
  - door edges as thick dark segments.
- **The overlay is the graph:** nodes as points (rooms or leaves labelled), and every leg as a dashed line. With a depth, the design edges are drawn as wide blue lines between the design rooms (at their leaves' mean), labelled in blue.
- **The caption** lists the requirements, and each seed notes any drops.

**Decision logs:** beside each drawing, `<name>.decisions.md` gives a general sense of how the flow played out for seed 0. It lists the requirements and any dropped by a conflict, with the reason. Then it gives one row per decision on generation's questions (topology, approaches, links, routes, space, regions): the unknown, the solver, the priority (own → inherited), which of the requirements it saw, the decision, and what it added, opened and dropped. A key at the end explains every column, and every form the unknown, solver and decision columns take. The solver key comes from the solver table's own descriptions. The statements table (`statements_markdown`) exists but isn't written.

## Limits

- Links are decided greedily, one room at a time, so an early room can crowd a later one. That's fine at ladder sizes.
- Link candidates come from a fixed set of directions and distance steps, which is provisional.
- A room is one atom, so a node can't hold legs at narrow angles: their doors and corridor atoms would cut into each other. A loop with a narrow corner can't close with straight legs; added path nodes, which the prototype doesn't have, are what would bend them.
- Approach is the only connection requirement, and it refines only `Connected`, not chain or loop edges.
- A winding route occupies a ring around the room it arrives at, so later rooms near it have fewer candidates.
- The hierarchy holds at depth 1 without loops between subtrees; deeper, or with such loops, it often fails (see [The hierarchy](#the-hierarchy)). RSP's forces rule over the hierarchy and added nodes were the next ports when the work stopped.
- With a depth, requirements between unconnected rooms conflict, and design-level distances are provisional. Unconnected design rooms have no separation (RSP needs every design pair joined).
- What space becomes (mass, courtyards) is undecided.
- Small worlds have little space: the margin and the fill's clearances leave room for only a few space atoms, so node atoms reach the world's edge.

# Requirements prototype

`margen_requirements` is a prototype of a new direction for world generation. A world is defined by its **requirements**, which are the problem. **Solvers** meet them through the [resolution system](resolution.md) (the `margen_resolution` crate): each unknown, taken in priority order, is decided by the first solver that applies to it and its relevant requirements, and every decision only adds knowns. The prototype tests whether this makes sense at the most basic layout. It isn't part of the RSP flow or the C ABI, and it isn't compared with them. Its terms (requirements, solvers) aren't yet margen's terms ([journal](journal/2026-12-12-rsp-requirements-ladder-brainstorm.md)). Solvers replaced the earlier "patterns": patterns convey more, but solvers are much more practical to apply ([journal](journal/2026-12-12-resolution-system-brainstorm.md)).

## Requirements

- **Essential (hard-coded) requirements** always hold:
  - there is at least one room;
  - every room's radius is at least `min_radius` (2 m), so the player fits;
  - connected rooms don't overlap (touching is a door), and other rooms keep `clearance` (1 m);
  - every room is reachable;
  - corridors (through their waypoints) don't cross each other or pass through other rooms or waypoints, and waypoints keep the clearance from discs they aren't connected to;
  - atoms tile the world, every room's disc lies inside its atom, and every connection has a passage of door edges at least `door_span` (3.2 m) wide.
- **Definition (configured) requirements** are what a design asks for. Unqualified, "requirements" means these. Each has a priority from 0 to 1 that both orders its decisions and decides what gives way in a conflict.

Rooms are discs, and connections are straight corridors between their edges. Discs keep margen away from right-angle logic.

| Requirement | Decided from it | Check |
|---|---|---|
| `RoomCount(n)` | n rooms | exactly n rooms |
| `Connected(a, b)` | a connection | it exists |
| `Chain(rooms)` | connections along the list | each consecutive pair is connected |
| `Loop(rooms)` | the same, closed | the cycle exists |
| `Direction { from, to, angle, tolerance }` | a direction sector from `from` to `to` | the direction is within the tolerance |
| `SizeRange { room, min, max }` | a radius range | the radius is in range |
| `DistanceRange { a, b, min, max }` | a range for the gap between the discs' edges | the gap is in range |
| `Approach { min_angle, max_angle }`, refining `Connected(a, b)` | an arrival angle and a winding side, and the gap the winding needs | the path enters b at an angle in range |

Rooms referred to by a requirement exist without a room count. Direction and distance apply to any two rooms, connected or not. Every requirement is also its own check, `holds(requirements, i, world)`; `check_essential` checks the essential ones.

### Nested requirements

A requirement may refine a **parent** requirement, as an adjective refines a noun (`Requirement::refining(parent, kind, priority)`). Each child kind names the parent kinds it can refine; so far, an approach refines a connection. A child:
- enters after its parent;
- is capped by its parent's priority: its effective priority is the lower of the two, so it never outranks its parent or lends it priority;
- is dropped when its parent is ("its parent [p] was dropped").

A missing parent, a parent of the wrong kind, or a child kind without a parent is an `InvalidRequirement`.

### Approach and waypoints

A straight connection arrives at b along the vector from a to b. **The arrival angle** is the angle between the direction of travel as the path enters b and that vector: 0° is straight, 90° a right angle, 180° reversed, where the player passes b and comes back to it from its far side. The range can also be given as dot products (`approach_from_dot`: 1 straight, 0 a right angle, −1 reversed). This is intentional mazing: to some degree the player moves away from the destination before reaching it.

**When an approach enters** it adds, as a decided requirement refining it and scoped to a and b, a gap range between them that starts at what the winding needs (`waypoint_orbit_gap + 2 × waypoint_radius + clearance`, 8 m by default) and is as wide as the default gap. A conflicting higher-priority distance drops the approach, and the reverse. It also posts the connection's approach unknown, whose solver picks an arrival angle in range and a winding side from the seed.

**The route is constructed, with no trial and error.** Its **waypoints** are discs (`waypoint_radius`, 2 m), each a conceptual node (`NodeKind::Waypoint`) and one atom, like a room:
- **The last waypoint touches b** at the arrival angle, so the last leg enters b in that direction through a direct door.
- **Alone,** it is reached straight from a, while that leg meets it at a right angle or wider.
- **Otherwise the route winds round an orbit** `waypoint_orbit_gap` (3 m) off b's edge:
  - the first leg runs straight from a as far round as the *clear circle* allows (b plus half an atom spacing, the largest corridor disc, plus the clearance);
  - the route steps round the orbit at the largest step whose chord still clears that circle, never so small that neighbours overlap;
  - it drops to the last waypoint along the tangent of the circle that waypoint sits on.
- **Every bend is at least a right angle.** A waypoint's two doors lie where its neighbours' cells meet its own, so they fit a bend β when its radius is at least half a door span / tan(β/2). At a right angle that is half a span, so `waypoint_radius` must be at least that.

**Each leg** (a → waypoints → b) is an ordinary passage between two discs: a direct door, or a pathway with corridor atoms. The connection a–b stays one connection; its passage lists its waypoints, the pathway node of each leg with a gap, and its doors from the first room to the second.

**Open aspects** are decided by solvers where no requirement settles them, varied by the seed:
- radius in `default_radius` (2.5–8 m);
- connection gaps in `default_gap` (0–10 m);
- free directions;
- random connections joining rooms that aren't reachable into a tree.

## Nodes and atoms

**The hierarchy has two layers.** The conceptual level (rooms, pathways, space) is what a player thinks in. The atom level is the precise graph. Every endpoint node is a single atom, and once a node is atomized it can have no children.

```
world
├── room r                  (endpoint: one atom; room r's atom is atom r)
├── waypoint a–b k          (a bend of a winding connection: one atom)
├── pathway a–b k           (a connection's leg k with a gap of at least pathway_min_gap, 2 m)
│   └── atom …              (one per atom_spacing, 6 m, of corridor)
└── space                   (owned by the lowest common ancestor of its two nearest rooms:
    └── atom …               the world, while the hierarchy is flat)
```

**Atoms are power-diagram cells.** A power diagram is a Voronoi diagram weighted by radius, so each cell is an intersection of half-planes clipped to the world.
- **Sites:**
  - a room's site is its disc;
  - a waypoint's site is its disc;
  - a pathway is a chain of touching discs along its leg's line;
  - space atoms are points.
- **Discs don't overlap,** so each stays inside its atom. Touching discs divide at their touching point.
- **World outline:** the convex hull of every room and pathway disc, each widened into an octagon by `world_margin` (3 m), as the RSP flow's `world_outline` does.

**Atoms are decided in parts.** A passage's door edges come with its route, at the connection's priority, and each atom's region later.
- **Door edges** are locked segments at least `door_span` wide:
  - a single door on the dividing line between the two rooms when the gap is under 2 m;
  - otherwise one door at every joint of the pathway chain;
  - per leg, for a winding connection.
- **Nothing may cut a door edge.** A site cuts one exactly when it is nearer in power distance at one of the edge's two ends, because that difference is linear in position.
- **Placement checks the doors fit** (`realization_fits`): it only offers positions where no discs overlap and no disc cuts a prospective door. That is the one congruency check atoms add. Passages exist by construction, never by trial and error.
- **Space fill:** a Poisson fill (Bridson) at `atom_spacing`, keeping half a spacing off every disc and never cutting a door, then `relax_rounds` (2) Lloyd rounds. A move that would break those rules isn't taken. This is provisional, see [fallbacks.md](fallbacks.md).

## Resolution

Generation runs on the [resolution system](resolution.md). `generate(seed, requirements, config)` builds the problem, resolves it with the solver table below, and assembles the `World` from the store.

**The problem:**
- each requirement is a given statement waiting to enter, scoped to its rooms' nodes (room `r` is node `r + 1`) or to the world. A child is scoped to its parent's rooms;
- the first question is the **topology**. Every requirement has entered (highest capped priority first, a parent before its children) before it is answered.

**Unknowns and their solvers** (the first that applies wins):

| Unknown | Solvers | Decides | Conversion adds | Waits on | Priority |
|---|---|---|---|---|---|
| topology | `tree-completion` | the room set and default connections | the world and room nodes and every connection; posts discs, routes and the space | — | inherited |
| approach *a–b* | `seeded-approach` | arrival angle and winding side | the known approach | — (posted when the approach enters) | the approach's |
| disc of room *r* | `placement` | radius and centre, and any placement drops | the room's site | the highest-priority room: nothing; others: any placed neighbour; and the approach unknowns of its connections | the room's: the highest of the requirements referring to it |
| route *a–b* | `winding-route` (an approach is known), `straight-route` | waypoints, legs, door edges | waypoint, pathway and corridor atom nodes and sites, doors, the passage | both discs, and the approach unknown | the connection's: the highest of the requirements asking for it, 0 for a default connection |
| space | `poisson-fill` | outline and space sites | the outline, the space node and its atoms; posts a region per atom | every disc and route | 0, inherited |
| region of node *n* | `power-cell` | the atom's region | the region | — | its node's |

- **Relevance:** each unknown type sees only the statement types it cares about, within its scope. For example, a disc sees sizes, directions, distances and approaches, the connections and the known approaches; a route sees connections and known approaches.
- **Solver selection by requirements:** a route goes to `winding-route` when a known approach is among its relevant requirements, otherwise to `straight-route`.
- **Integration:** solvers share domain functions, never each other. `placement` keeps "every passage fits" by its own check (`realization_fits`), which reads the same route geometry (`route_of`, `passage_plan`) the route solvers use. That is the one place one solver's concern reaches into another's geometry.
- **Conflicts** (`conflicts.rs`): every requirement is meant to be fulfilled, and enters in force by default. Exceptionally, one conflicts with what is already in force: a room count with the rooms already required, a connection with the room count, a direction, size or gap with an earlier one or an essential minimum, an approach with another on its connection or with a gap too small to wind. It is then **dropped** with the reason, along with what refines it. Higher priorities enter first, so the lower-priority side of a conflict gives way. Essential requirements are never dropped: a requirement that conflicts with one is.
- **Placement:** each room's radius is chosen from its range. Its position is picked from candidates around its first placed neighbour, or, with two placed neighbours (closing a loop), from where their gap ranges' circles meet. Every candidate is checked against the requirements in force and the door fit.
  - If no candidate fits, the lowest-priority given size, direction, distance or approach requirement constraining the room is dropped and reported (provisional, see [fallbacks.md](fallbacks.md)).
  - If none is left to drop, generation fails with `NoPlacement`. Any other resolution failure is `GenerationError::Resolution`.
- **Out of order:** unknowns of different kinds interleave by priority. A route between two high-priority rooms locks its door edges before a lower-priority room has a disc.

The `World` holds:
- the rooms and connections;
- the outline, the nodes and the atoms;
- the door edges, and each connection's passage (its waypoints, pathway nodes and doors in order);
- the dropped requirements, with their reasons;
- the store (statements), the unknowns and the resolution log.

Malformed input (a room connected to itself, a loop of two) is an `InvalidRequirement` error, not a conflict.

## The ladder

The design of the generator, not the generator itself, grows from the simplest world one step at a time. Every step records its parent and the **one design goal it adds**, so every complex scenario traces back through smaller, verified steps to a single room. That trail shows the complex scenarios haven't skipped design steps.

`ladder()` is the tree:
- **one-room** (root, no requirements: essential requirements already give one room)
  - **two-rooms** (+ 0–1 connected)
    - **two-rooms-touching** (+ 0–1 gap 0–1 m: a direct door)
    - **two-rooms-corridor** (+ 0–1 gap 8–10 m: a pathway node)
    - **two-rooms-right-angle** (+ arrival 80–100°, refining two-rooms' connection)
    - **two-rooms-reversed** (+ arrival 150–180°, refining two-rooms' connection)
    - **two-rooms-north** (+ 1 north of 0 ±15°)
      - **two-rooms-north-sized** (+ room 1 radius 6–8 m)
        - **two-rooms-north-sized-near** (+ 0–1 gap 0–2 m)
    - **three-room-chain** (+ chain 0–1–2)
      - **three-room-loop** (+ loop 0–1–2)

A step's requirements are always the increments along its path from the root (`step_requirements`), and `validate_ladder` checks that the steps form one tree. To add a step, give it a parent and one increment; a tightened goal is a further requirement that narrows an existing one. A step whose increment is a nested requirement names the ancestor step whose increment it refines (`refines`).

**Tests** (`cargo test -p margen_requirements`), over seeds 0–23:
- every ladder step generates without drops, every essential and definition requirement holds, and open aspects vary across seeds (room 0's radius, the direction and gap from 0 to 1, and an approach's arrival angle and winding side);
- conflict scenarios, kept off the tree, drop exactly the expected requirement: a lower-priority room count or chain, the weaker of two opposite directions, a distance that can't close a loop, an approach with its dropped parent, an approach with no room to wind, and requirements below the essential minimum size or with zero rooms;
- a child enters after its parent and is capped by it; approaches wind through waypoint nodes (two or more for a reversed arrival), also when given as dot products;
- passages follow the gap: a direct door when touching, a two-atom pathway with three doors for the corridor step;
- a high-priority route resolves before a lower-priority room's disc;
- a route with an approach is decided by `winding-route` and one without by `straight-route`; an approach adds its gap, scoped to its two rooms, when it enters; every added statement traces to the decision or entry that added it, and every unknown is resolved;
- malformed input, including malformed nesting, is an error; generation is deterministic per seed.

## Viewing

The tests write SVGs to `target/requirements-ladder/`. `index.svg` lists the ladder as a tree, with each step's parent and increment, and links to each step's drawing and decision log. Each drawing shows 24 seeds at one shared scale, with a 10 m bar.
- **The base is the atoms,** each outlined:
  - room atoms in blue (room 0 darker);
  - pathway atoms in orange;
  - waypoint atoms in amber;
  - space atoms in pale grey;
  - door edges as thick dark segments.
- **The overlay is the conceptual graph:** dashed room and waypoint discs, and dashed lines between connected room centres through their waypoints.
- **The caption** lists the requirements, and each seed notes any drops.

**Decision logs:** beside each drawing, `<name>.decisions.md` gives a general sense of how the flow played out for seed 0. It lists the requirements and any dropped by a conflict, with the reason. Then it gives one row per decision on generation's questions (topology, approaches, discs, routes, space, regions): the unknown, the solver, the priority (own → inherited), which of the requirements it saw, the decision, and what it added, opened and dropped. A key at the end explains every column, and every form the unknown, solver and decision columns take. The solver key comes from the solver table's own descriptions. The statements table (`statements_markdown`) exists but isn't written.

## Limits

- Placement is greedy, one room at a time, so an early room can crowd a later one. That's fine at ladder sizes.
- Placement candidates come from a fixed set of directions and gaps, which is provisional.
- Approach is the only connection requirement, and it refines only `Connected`, not chain or loop edges.
- A winding route occupies a ring around the room it arrives at, so greedy placement has fewer candidates for later rooms near it.
- There are no shapes, no subdivision, and no gradual descent between levels: there is only one level. A room is one atom, and there is one space node.
- What space becomes (mass, courtyards) is undecided.
- Small worlds have little space: the margin and the fill's clearances leave room for only a few space atoms, so room atoms reach the world's edge.

# Requirements prototype

`margen_requirements` is a prototype of a new direction for world generation. A world is defined by its **requirements**, which are the problem. **Patterns** are the solution: they meet the requirements through a queue of locked decisions ordered by priority. The prototype tests whether this makes sense at the most basic layout. It isn't part of the RSP flow or the C ABI, and it isn't compared with them. Its terms (requirements, patterns) aren't yet margen's terms; features become patterns once the direction is proved ([journal](journal/2026-12-12-rsp-requirements-ladder-brainstorm.md)).

## Requirements

- **Essential (hard-coded) requirements** always hold:
  - there is at least one room;
  - every room's radius is at least `min_radius` (2 m), so the player fits;
  - connected rooms don't overlap (touching is a door), and other rooms keep `clearance` (1 m);
  - every room is reachable;
  - corridors don't cross each other or pass through other rooms;
  - atoms tile the world, every room's disc lies inside its atom, and every connection has a passage of door edges at least `door_span` (3.2 m) wide.
- **Definition (configured) requirements** are what a design asks for. Unqualified, "requirements" means these. Each has a priority from 0 to 1 that both orders its decisions and decides what gives way in a conflict.

Rooms are discs, and connections are straight corridors between their edges. Discs keep margen away from right-angle logic.

| Requirement | Its pattern commits | Check |
|---|---|---|
| `RoomCount(n)` | n rooms | exactly n rooms |
| `Connected(a, b)` | a connection | it exists |
| `Chain(rooms)` | connections along the list | each consecutive pair is connected |
| `Loop(rooms)` | the same, closed | the cycle exists |
| `Direction { from, to, angle, tolerance }` | a direction sector from `from` to `to` | the direction is within the tolerance |
| `SizeRange { room, min, max }` | a radius range | the radius is in range |
| `DistanceRange { a, b, min, max }` | a range for the gap between the discs' edges | the gap is in range |

Rooms referred to by a requirement exist without a room count. Direction and distance apply to any two rooms, connected or not. Every requirement is also its own check, `holds(requirement, world)`; `check_essential` checks the essential ones.

**Open aspects** are decided by default patterns, varied by the seed:
- radius in `default_radius` (2.5–8 m);
- connection gaps in `default_gap` (0–10 m);
- free directions;
- random connections joining rooms that aren't reachable into a tree.

## Nodes and atoms

**The hierarchy has two layers.** The conceptual level (rooms, pathways, space) is what a player thinks in. The atom level is the precise graph. Every endpoint node is a single atom, and once a node is atomized it can have no children.

```
world
├── room r                  (endpoint: one atom; room r's atom is atom r)
├── pathway a–b             (a connection with a gap of at least pathway_min_gap, 2 m)
│   └── atom …              (one per atom_spacing, 6 m, of corridor)
└── space                   (owned by the lowest common ancestor of its two nearest rooms:
    └── atom …               the world, while the hierarchy is flat)
```

**Atoms are power-diagram cells.** A power diagram is a Voronoi diagram weighted by radius, so each cell is an intersection of half-planes clipped to the world.
- **Sites:**
  - a room's site is its disc;
  - a pathway is a chain of touching discs along the corridor's line;
  - space atoms are points.
- **Discs don't overlap,** so each stays inside its atom. Touching discs divide at their touching point.
- **World outline:** the convex hull of every room and pathway disc, each widened into an octagon by `world_margin` (3 m), as the RSP flow's `world_outline` does.

**Atoms are decided in parts.** A passage's door edges come first, at the connection's priority, and the rest of each atom later.
- **Door edges** are locked segments at least `door_span` wide:
  - a single door on the dividing line between the two rooms when the gap is under 2 m;
  - otherwise one door at every joint of the pathway chain.
- **Nothing may cut a door edge.** A site cuts one exactly when it is nearer in power distance at one of the edge's two ends, because that difference is linear in position.
- **Placement checks the doors fit** (`realization_fits`): it only offers positions where no discs overlap and no disc cuts a prospective door. That is the one congruency check atoms add. Passages exist by construction, never by search.
- **Space fill:** a Poisson fill (Bridson) at `atom_spacing`, keeping half a spacing off every disc and never cutting a door, then `relax_rounds` (2) Lloyd rounds. A move that would break those rules isn't taken. This is provisional, see [fallbacks.md](fallbacks.md).

## The decision queue

Decisions are locked, and later ones only add facts. There are no phases: every decision waits in one list with a priority and prerequisites, and `generate(seed, requirements, config)` always resolves the highest-priority decision whose prerequisites are met. **A prerequisite inherits the highest priority of the decisions waiting on it,** so a low-priority placement can't hold back a high-priority passage. The log records each decision's effective priority.

| Decision | Prerequisites | Priority |
|---|---|---|
| requirement *i* | none | its own |
| default patterns | every requirement decision | inherited |
| place room *r* | defaults (first room); a placed neighbour (other rooms) | the room's: the highest of the requirements referring to it |
| passage *a–b*: door edges, and the pathway node | both rooms placed | the connection's: the highest of the requirements asking for it, 0 for a default connection |
| space fill: outline, space node and its atoms | every placement and passage | 0, inherited |
| complete atom *n*: its remaining edges | the fill | its node's |

- **Requirement decisions:** a requirement's pattern commits all its facts, or none if they contradict what's already locked; then it is **dropped** with a reason. Higher priorities go first, so the lower-priority side of a conflict gives way. Essential requirements are never dropped: a requirement that contradicts one is.
- **Placement:** each room's radius is chosen from its range. Its position is picked from candidates around its first placed neighbour, or, with two placed neighbours (closing a loop), from where their gap ranges' circles meet. Every candidate is checked against all committed facts and the door fit.
  - If no candidate fits, the lowest-priority size, direction or distance requirement constraining the room is dropped and reported (provisional, see [fallbacks.md](fallbacks.md)).
  - If none is left to drop, generation fails with `NoPlacement`.
- **Out of order:** decisions of different kinds interleave by priority. A passage between two high-priority rooms locks its door edges before a lower-priority room is even placed.

The `World` holds:
- the rooms and connections;
- the outline, the nodes and the atoms;
- the door edges, and each connection's passage (its pathway node, if any, and its doors in order);
- the dropped requirements, with their reasons;
- the decision log.

Malformed input (a room connected to itself, a loop of two) is an `InvalidRequirement` error, not a conflict.

## The ladder

The design of the generator, not the generator itself, grows from the simplest world one step at a time. Every step records its parent and the **one design goal it adds**, so every complex scenario traces back through smaller, verified steps to a single room. That trail shows the complex scenarios haven't skipped design steps.

`ladder()` is the tree:
- **one-room** (root, no requirements: essential requirements already give one room)
  - **two-rooms** (+ 0–1 connected)
    - **two-rooms-touching** (+ 0–1 gap 0–1 m: a direct door)
    - **two-rooms-corridor** (+ 0–1 gap 8–10 m: a pathway node)
    - **two-rooms-north** (+ 1 north of 0 ±15°)
      - **two-rooms-north-sized** (+ room 1 radius 6–8 m)
        - **two-rooms-north-sized-near** (+ 0–1 gap 0–2 m)
    - **three-room-chain** (+ chain 0–1–2)
      - **three-room-loop** (+ loop 0–1–2)

A step's requirements are always the increments along its path from the root (`step_requirements`), and `validate_ladder` checks that the steps form one tree. To add a step, give it a parent and one increment; a tightened goal is a further requirement that narrows an existing one.

**Tests** (`cargo test -p margen_requirements`), over seeds 0–23:
- every ladder step generates without drops, every essential and definition requirement holds, and open aspects vary across seeds (room 0's radius, the direction and gap from 0 to 1);
- conflict scenarios, kept off the tree, drop exactly the expected requirement: a lower-priority room count or chain, the weaker of two opposite directions, a distance that can't close a loop, and requirements below the essential minimum size or with zero rooms;
- passages follow the gap: a direct door when touching, a two-atom pathway with three doors for the corridor step;
- a high-priority passage resolves before a lower-priority room is placed;
- malformed input is an error; generation is deterministic per seed.

## Viewing

The tests write SVGs to `target/requirements-ladder/`. `index.svg` lists the ladder as a tree, with each step's parent and increment, and links to each step's drawing. Each drawing shows 24 seeds at one shared scale, with a 10 m bar.
- **The base is the atoms,** each outlined:
  - room atoms in blue (room 0 darker);
  - pathway atoms in orange;
  - space atoms in pale grey;
  - door edges as thick dark segments.
- **The overlay is the conceptual graph:** dashed room discs, and dashed lines between connected room centres.
- **The caption** lists the requirements, and each seed notes any drops.

## Limits

- Placement is greedy, one room at a time, so an early room can crowd a later one. That's fine at ladder sizes.
- Placement candidates come from a fixed set of directions and gaps, which is provisional.
- Connections have no requirements of their own yet.
- There are no shapes, no subdivision, and no gradual descent between levels: there is only one level. A room is one atom, and there is one space node.
- What space becomes (mass, courtyards) is undecided.
- Small worlds have little space: the margin and the fill's clearances leave room for only a few space atoms, so room atoms reach the world's edge.

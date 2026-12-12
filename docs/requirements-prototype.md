# Requirements prototype

`margen_requirements` is a prototype of a new direction for world generation. A world is defined by its **requirements**, which are the problem. **Patterns** are the solution: they meet the requirements through a queue of locked decisions ordered by priority. The prototype tests whether this makes sense at the most basic layout. It isn't part of the RSP flow or the C ABI, and it isn't compared with them. Its terms (requirements, patterns) aren't yet margen's terms; features become patterns once the direction is proved ([journal](journal/2026-12-12-rsp-requirements-ladder-brainstorm.md)).

## Requirements

- **Essential (hard-coded) requirements** always hold:
  - there is at least one room;
  - every room's radius is at least `min_radius` (2 m), so the player fits;
  - connected rooms don't overlap (touching is a door), and other rooms keep `clearance` (1 m);
  - every room is reachable;
  - corridors don't cross each other or pass through other rooms.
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

## The decision queue

Decisions are locked, and later ones only add facts. `generate(seed, requirements, config)` resolves them in three phases (there is only one level of detail so far):
1. **Requirement decisions,** highest priority first. A requirement's pattern commits all its facts, or none if they contradict what's already locked; then it is **dropped** with a reason. Because higher priorities go first, the lower-priority side of a conflict gives way. Essential requirements are never dropped: a requirement that contradicts one is.
2. **Default patterns.**
3. **Placements,** starting from the highest-priority room and growing along connections. Each room's radius is chosen from its range. Its position is picked from candidate positions around its first placed neighbour, or, with two placed neighbours (closing a loop), from where their gap ranges' circles meet. Every candidate is checked against all committed facts.

   If no candidate fits, the lowest-priority size, direction or distance requirement constraining the room is dropped and reported (provisional, see [fallbacks.md](fallbacks.md)). If none is left to drop, generation fails with `NoPlacement`.

The `World` holds the rooms, the connections, the dropped requirements with their reasons, and the decision log. Malformed input (a room connected to itself, a loop of two) is an `InvalidRequirement` error, not a conflict.

## The ladder

The design of the generator, not the generator itself, grows from the simplest world one step at a time. Every step records its parent and the **one design goal it adds**, so every complex scenario traces back through smaller, verified steps to a single room. That trail shows the complex scenarios haven't skipped design steps.

`ladder()` is the tree:
- **one-room** (root, no requirements: essential requirements already give one room)
  - **two-rooms** (+ 0–1 connected)
    - **two-rooms-north** (+ 1 north of 0 ±15°)
      - **two-rooms-north-sized** (+ room 1 radius 6–8 m)
        - **two-rooms-north-sized-near** (+ 0–1 gap 0–2 m)
    - **three-room-chain** (+ chain 0–1–2)
      - **three-room-loop** (+ loop 0–1–2)

A step's requirements are always the increments along its path from the root (`step_requirements`), and `validate_ladder` checks that the steps form one tree. To add a step, give it a parent and one increment; a tightened goal is a further requirement that narrows an existing one.

**Tests** (`cargo test -p margen_requirements`), over seeds 0–23:
- every ladder step generates without drops, every essential and definition requirement holds, and open aspects vary across seeds (room 0's radius, the direction and gap from 0 to 1);
- conflict scenarios, kept off the tree, drop exactly the expected requirement: a lower-priority room count or chain, the weaker of two opposite directions, a distance that can't close a loop, and requirements below the essential minimum size or with zero rooms;
- malformed input is an error; generation is deterministic per seed.

## Viewing

The tests write SVGs to `target/requirements-ladder/`. `index.svg` lists the ladder as a tree, with each step's parent and increment, and links to each step's drawing. Each drawing shows 24 seeds at one shared scale, with a 10 m bar:
- discs (room 0 darker);
- corridors as orange segments (a dot pair with no segment is a door);
- the requirements as a caption, and any drops per seed.

## Limits

- Placement is greedy, one room at a time, so an early room can crowd a later one. That's fine at ladder sizes.
- Placement candidates come from a fixed set of directions and gaps, which is provisional.
- Connections have no requirements of their own yet.
- There are no shapes, no subdivision, and no gradual descent between levels: there is only one level.

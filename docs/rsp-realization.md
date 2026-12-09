# RSP realization

> **Status: design, not built.** This is the agreed direction for what sits between the RSP graph ([rsp-flow.md](rsp-flow.md), stages 0–C) and the engine's output. Nothing here is implemented yet. How it was reached is in the [2026-12-09 journal entry](journal/2026-12-09-rsp-realization-brainstorm.md).

Realization turns RSP's relative layout into something an engine can show. It replaces the idea of a single "skinning" step with a major intermediate model: owned space, features that realize it, and junctions where features meet.

## Purpose

- **Meshes are a production model, not a design model.** Deciding how parts of a world relate is hard to do in triangles. 3D modelling tools learned the same lesson and moved toward data models that describe what a shape *is*.
- **Partitioning restricts the final mesh** when it decides final shape. Hand-built worlds that are partitioned spatially only get a rough approximation of their real geometry.
- **Without any partition, skinning is blind.** Each mesh element would have to find out by brute force how it relates to the elements around it.
- **Resolution:** partitioning is kept, but only for **ownership and topology** (who owns which space, who is next to whom), never for final shape. Neighbour relations come from the RSP graph and from that topology. Proximity queries can use a spatial index built from the model, which constrains nothing.

## Influences

**Signed distance fields, as a paradigm.** SDFs are not used as storage, meshing or rendering: their performance, their sharp-feature meshing and their texturing don't suit margen. These ideas carry over:

| SDF idea | In realization |
|---|---|
| Harmony comes from composition operators, not from primitives knowing their neighbours | Features declare intent and how they combine; junctions resolve the interfaces |
| Smooth blends are parameterised transitions | Transitions are data: junctions are features with parameters |
| Every primitive answers queries (inside? how far? nearest surface?) | Features can be queried, so later steps ask the model, not the mesh |
| Primitives have local reach | Every feature declares its bounds |
| Domain operations (repeat, mirror, bend) | Modifiers on features |
| Detail is a higher-frequency layer that never moves the coarse shape | Later features add detail and never edit earlier ones ([abstract-to-concrete.md](abstract-to-concrete.md)) |
| Discretization comes late | Mesh density and resolution are chosen only at output |

**DOOM's topology without its geometry.** DOOM's sectors, lines and vertices form a clean, fully owned topology. Its walls are often relationships between sectors rather than thin objects: a much higher sector *is* the wall of a lower one. That organisation is kept. DOOM's geometric limits are not: one floor and ceiling height per sector, straight vertical walls, and no room over room. Here the topology is an integration layer, and geometry is realized freely on top of it.

## Ownership

- **The world is one convex region**, fully owned.
  - For now its outline is derived from the RSP graph after distance resolution (C): the convex hull of the layout plus a margin.
  - A predefined shape that drives the graph from the design level is a possible future direction.
- **Claims nest and stay convex.**
  - A split's separation lines ([rsp.md](rsp.md#separation-constraints-stage-b)) cut its parent's claim, so every claim at every level is convex and its children cover it exactly.
  - Each line sits within the gap stage C guarantees, so every node lies strictly inside its own claim. This is the role of stage E (boundaries) in [rsp-flow.md](rsp-flow.md), **built** as `derive_claims` ([rsp.md](rsp.md#claims-stage-e)).
  - The three lines of a ternary split can leave a central triangle. It becomes a claim of its own (mass, a courtyard, a column), so nothing is left unowned.
- **What can own space:**
  - walkable space;
  - **mass**: solid blocks, raised areas, thick walls;
  - space that emits little or no geometry, such as an open drop.
  - Negative space has the same standing as rooms.
- **The space between features matters more than the space outside.**
  - Gaps between features are always owned.
  - Outside the convex world there is a single implicit outside. Claims on the edge have a junction with it, realized by a baseline boundary.
  - Anything beyond that (infinite voids, sky, terrain) is a later alternative for that junction.

Claims decide ownership, not shape. What a module builds inside its claim, and how a junction is realized, stays free.

## Features and modules

- **Features are hierarchical.** A feature is a contract: what it is, its claim, its interfaces and its inherited context.
- **Modules realize features.**
  - A module comes from a configured pool for its feature kind, selected by context tags with bounded variation.
  - It may emit child features, which are realized by other modules. For example, a room module emits its doorways, and a doorway module delegates its frame to a submodule.
  - This mirrors RSP itself: RSP subdivides space with frozen intent, and realization subdivides the work the same way. Children refine their parent's contract and never change it.
- **This is the one sanctioned interface.** A pool of realizers is a heterogeneous list chosen by data, which [compose, don't extend](../../mythic-godot/docs/design.md) allows. Modules are functions in pools, not subclasses of a framework.
- **Modules see contracts, never a neighbour's geometry.** The read-only context is the feature's own claim, its interface specs and its parent's tags, so any module can be swapped without touching the others.
- **Seeds come from the feature's path.** Each feature's dice is seeded from its id path in the tree. Changing or swapping one module doesn't reshuffle its siblings.
- **A room is not a primitive.** It is a composition of small features (floor, bounding treatment, openings, columns) emitted by a pattern. Variety comes from the breadth of the pattern library ([distilled-creativity.md](distilled-creativity.md)). Composing small elements comes first; landmark rooms come later, if at all, as patterns that emit one large rigid element.

## Junctions

- **A boundary between claims is itself a feature.**
  - It may be the boundary of two claims, or a corner or meeting point of three or more.
  - It has exactly one owner, so every surface has exactly one owner. Overlapping coplanar faces, and the z-fighting they cause, can't happen by construction.
- **Walls are relationships**, realized by the junction between whatever meets there:

  | Meeting | Example realizations |
  |---|---|
  | Space beside space, equal floors | Open, arch, partition |
  | Space beside space, small height difference | Step, ledge |
  | Space beside space, large height difference | Cliff face: a wall for the lower side |
  | Space beside mass | Solid wall face |
  | Space beside the outside | Boundary wall |

- **Specs come from above.**
  - The parent fixes each interface's spec (outline, floor level, thickness, …) before its sides are realized.
  - Both sides read the same spec and conform to it, and neighbours never negotiate. In the doorframe example, the wall cuts exactly the spec's outline, the doorway owns the reveal, and the frame submodule works inside the same outline.
- **Contracts can be checked.** A module receives only a claim and its specs, so its output can be checked: it stays within its claim and emits only surfaces it owns. A violation is a reported failure naming the module, which keeps configured modules from silently breaking their neighbours.

## Baseline and consensus

- **Every junction kind has a baseline realization** that every module supports: the lowest common denominator. Its shared parameters must be enough for any two modules to meet correctly without anything else.
- **Modules may declare alternatives** for a junction kind. Alternatives are different, not necessarily more intricate.
- **The candidates for a junction** are the baseline plus every alternative that all of its participants support. With no shared alternative, the candidate is the baseline alone.
- **The junction's owner picks** among the candidates from context (tags, the pattern's preferences, bounded variation). Picking the baseline is legitimate even when alternatives exist.
- **There are no pairwise compatibility rules.** Modules declare what they can realize and never what they can meet. Adding an alternative touches only the modules that opt in; everyone else keeps the baseline. A grid of prefabs whose edges carried required and forbidden properties of their neighbours collapsed under its own weight exactly because compatibility lived between peers.
- **Style travels as context.** Matching trim across a boundary, or a wing's architectural style, comes down as inherited tags that both sides read. It is never negotiated.

## Placed elements

Prefab meshes take part in the composition. They lie on a continuum, sorted by what they do to the model:

| Role | Effect | Examples | When |
|---|---|---|---|
| Shapes space | Takes part in composition; generated geometry adapts to it | Wall segments, door frames, stairs, large pillars | During composition |
| Attaches to structure | Needs a surface or socket; may reserve clearance | Railings, torches, shelves, beams | After structure resolves |
| Dresses | Cosmetic; finds a surface and avoids clearance | Clutter, debris, small props | Last |

- **Rigid elements describe themselves through a manifest:** envelope (solid and walkable parts), connectors (openings with width and floor level, attachment faces) and role. margen reads only the manifest. It outputs "element X at this transform", and the host resolves the asset ([late engine boundary](../AGENTS.md)).
- **Generated geometry adapts to rigid elements**, never the reverse.
- **Early stages reserve proxies** ("a stair about this size, entering from this edge") and the asset binds late, so influence still flows one way.
- **One asset can play different roles in different contexts.** A crate is dressing in one room and an obstacle that shapes space in another.

## Scale

Realization works from boundaries and junctions, never by sampling a claim's interior. Cost therefore scales with the number of junctions, not with area: a large region of mass costs about the same as a small one. Only optional, area-driven steps such as dressing scale with size, and they control their own density.

## Verticality: deferred, not blocked

Horizontal layout is primary. People walk far more than they climb or fly. Height variation comes later, and room over room after that if practical. Today's paradigms must not block either:

1. **Topology concepts don't assume 2D.** Claims, junctions between two claims and junctions among several are cell-complex ideas. Today's version is 2D cells extruded upward, but nothing is named or shaped around "polygon" or "line".
2. **Claims carry a vertical extent**, even while every extent is the same. "Floor at z = 0" and "one height per claim" may be properties of the baseline, never invariants of the model. Stage E's claims are planar regions, each covering the whole vertical column (an unbounded extent); the stage that introduces heights makes the extent explicit.
3. **Floors and ceilings are junctions too.** A room's ceiling is its junction with what is above it, today always mass or the outside. Room over room then needs no new concept: the claim above is a room, and the junction between them is realized as a slab. "A higher sector is a wall" and "a room above is a ceiling" are the same mechanism, sideways and vertical.
4. **Horizontal junction kinds stay expressible:** slabs, openings in floors, stairwells.
5. **RSP's planar directions** are fine for now, as long as nothing downstream depends on them beyond the stages that state that assumption.

## Output

The output is a scene description:
- generated mesh chunks (per feature or region, which also helps materials, culling and streaming);
- placed element instances with transforms;
- metadata linking each part to the feature and graph element it realizes.

A single mesh is its simplest case: one chunk and no instances. The C ABI should take this shape from the start.

## Fit with the guidelines

- **[Abstract to concrete](abstract-to-concrete.md):** claims and junction specs are decided top-down and frozen. Modules realize them and never reshape them, and detail comes in later layers.
- **[Distilled creativity](distilled-creativity.md):**
  - Composition is constructive.
  - Junction candidates come from declared support; the baseline guarantees there is always one, so there is no search.
  - Variety comes from pools and patterns.
- **[Randomness](randomness.md):** choices among candidates are bounded variation over deterministic context, seeded per feature path.
- **Late engine boundary:** margen outputs datasets and manifests references. Hosts own assets and rendering.

## Open questions and next steps

- **Negative space in the abstract graph.**
  - Mass could appear as nodes in RSP's abstract levels, so intent ("solid between these regions") is stated early rather than left over.
  - That requires telling *adjacent* apart from *connected*: today a constraint is always a traversable connection ([rsp.md](rsp.md#angle-model-2d)).
  - The ternary central triangle may become an explicit node.
- **The baseline.** Which junction kinds exist, and which shared parameters their baseline needs. This is the foundational design work.
- **Choosing among alternatives:** how owners weigh context, patterns and variation.
- **Space allocation** ([task 0003](../tasks/0003-rsp-modular-space-between-nodes.md)): what each node and edge becomes, now framed as which features and junction kinds they emit.
- **A predefined world shape** driving the graph from the design level.
- **Build order:**
  1. convex world and nested claims (stage E) — built;
  2. junction features with baseline kinds:
     - topology (junctions, meeting points, connections, nesting) — built ([rsp.md](rsp.md#junctions));
     - kinds and their baseline — to design ([task 0005](../tasks/0005-rsp-junction-baseline.md));
  3. baseline modules, which give simple rooms, openings and walls;
  4. alternatives and richer modules, one at a time.

The previous skinning ([rsp-skinning.md](rsp-skinning.md)) is superseded by this direction. What still applies from it (overlap arguments, extrusion, closed-mesh tests) is reference for step 3.

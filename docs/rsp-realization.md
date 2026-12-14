# RSP realization

> **Status: baseline built.** This is the agreed direction for what sits between the RSP graph ([rsp-flow.md](rsp-flow.md), design input through distance resolution) and the engine's output. Built so far, baselines only: claims (ownership), junction topology, articulation ([rsp.md](rsp.md#articulation-baseline)), and room modules with the scene output ([rsp.md](rsp.md#baseline-modules-and-scene)). Alternatives are next. How it was reached is in the journal: the [realization brainstorm](journal/2026-12-09-rsp-realization-brainstorm.md) (2026-12-09) and the [articulation brainstorm](journal/2026-12-10-rsp-articulation-brainstorm.md) (2026-12-10).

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

**Architectural articulation.** In architecture, articulation is how distinct parts are joined, and whether the joint is expressed or hidden. It gives realization its vocabulary ([Articulation](#articulation)):

| Architectural idea | In realization |
|---|---|
| The joint is where character lives (Kahn, Scarpa) | Junctions are features, and their articulations are where variety goes |
| Articulated versus fused joints | Articulations may be expressed (a pillar, a frame) or hidden (seamless alignment) |
| The reveal: a deliberate recess so materials never meet flush and tolerances disappear | The wall band: sides stop at the band's face; cover forms hide what can't be matched |
| Hierarchy of articulation: major joints read stronger than minor ones | Later, articulation can follow semantic tiers ([Passes and tiers](#passes-and-tiers)) |
| Poché: the solid between rooms, holding the servant spaces | Gap claims and mass are servant space, not waste |
| Stereotomic (carved from mass) versus tectonic (assembled from members) | Two possible building cultures over the same junction topology |

**DOOM's topology without its geometry.** DOOM's sectors, lines and vertices form a clean, fully owned topology. Its walls are often relationships between sectors rather than thin objects: a much higher sector *is* the wall of a lower one. That organisation is kept. DOOM's geometric limits are not: one floor and ceiling height per sector, straight vertical walls, and no room over room. Here the topology is an integration layer, and geometry is realized freely on top of it.

## Convex atoms, composite shapes

Agreed 2026-12-11 ([round rooms brainstorm](journal/2026-12-11-rsp-round-rooms-brainstorm.md)). It supersedes "every claim stays convex" below wherever it conflicts.

- **Only atomic parts must be convex.** Every shape above them may be concave: rooms, groups and regions are unions of convex parts. The data always knows the parts, so later steps can still reason about each part as convex.
- **Concave rooms are welcome,** as long as they are understood as their convex parts.
- **Any realization step may subdivide a node into more nodes to resolve its constraints,** room nodes included. Subdivision is a normal tool, not a last resort.
- **Roundness means organic, low-resolution shapes,** not circles. Hex-grid worlds had it: rooms as clusters of hexes, with smooth, wavy outlines both convex and concave. The aim is that quality without the grid, as very low-resolution meshes of convex parts.

## Ownership

**Atoms are the default** (built 2026-12-11, [rsp.md](rsp.md#atoms)). The world is divided into small convex atoms grown from the hierarchy, and every atom has one owner:
- **a room:** a cluster of atoms around the room's point (dead ends get more, so they end in larger rooms);
- **a route:** the atoms joining two connected rooms whose clusters don't share a wall wide enough for a door, owned by the connection under the rooms' lowest common ancestor;
- **owned space:** the rest, owned by the split whose spacing stretched it open (the lowest common ancestor of the two nearest rooms), or by the design between design nodes. It is mass until the room and connection kinds stage fills it.

Every level's tiling is the same atoms with their owners mapped up the hierarchy: a room's atoms belong to its parent one level up, and a split's owned space and routes appear as their own owners once the split has happened (`LevelOwners`). Rooms are concave, made of convex parts, as [above](#convex-atoms-composite-shapes). Line-cut claims, described below, remain selectable (`MARGEN_RSP_REALIZATION_CLAIMS`); where this section's "claims stay convex" conflicts with atoms, atoms win.

The rest of this section describes line-cut claims.

- **The world is one convex region**, fully owned.
  - For now its outline is derived from the RSP graph after distance resolution: the convex hull of the layout plus a margin.
  - A predefined shape that drives the graph from the design level is a possible future direction.
- **Claims nest and stay convex.**
  - A split's separation lines ([rsp.md](rsp.md#separation-constraints)) cut its parent's claim, so every claim at every level is convex and its children cover it exactly.
  - Each line sits within the gap distance resolution guarantees, so every node lies strictly inside its own claim. This is the role of ownership (boundaries) in [rsp-flow.md](rsp-flow.md), **built** as `derive_claims` ([rsp.md](rsp.md#claims)).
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

## Articulation

### Terms

| Term | Meaning |
|---|---|
| **Junction** | The topological place: a segment where two owners meet, or a point (corner) where three or more meet ([rsp.md](rsp.md#junctions)) |
| **Role** | What a side presents at a junction: **space** (walkable), **mass** (solid), **open** (a drop or void that can be seen into) or **outside** |
| **Junction case** | The unordered pair of roles, whether a graph edge crosses it (connected), and segment or point |
| **Articulation** | The resolver for one junction: it integrates the features meeting there and may inject a form of its own |
| **Contract** | What an articulation hands the features: the values they build to |
| **Capability** | What a feature's chosen realization can accept at a junction |
| **Cover form** | A form an articulation injects to hide a mismatch it can't resolve |

### Roles are per side

A role belongs to a side of a junction, not to a whole claim. A module can put a room inside part of its claim and leave solid around it, so it presents space at some junctions and mass at others. The baseline module presents space at every junction.

### Junction cases and the baseline

The case is derived from what meets, never from which modules meet, so the set of cases is small and closed. Each case has one **baseline articulation**:

| Case | Baseline articulation |
|---|---|
| space–space, connected | Wall with an opening |
| space–space, not connected | Wall |
| space–mass | Wall face; the mass side builds nothing |
| space–outside | Outer wall |
| space–open | Edge (railing or drop); needs heights, so later |
| mass–mass, mass–outside | Nothing |
| Corner (point) | A post filling the rim the walls leave around the corner |

Only junctions with a space or open side cost anything: mass between rooms is free.

### Articulations

- **Articulations are polymorphic.** The baseline is one default articulation per case. Specialized articulations come from configured pools, like modules, and are used when a junction's context allows.
- **They may be hidden or expressed.** At a corner of three walls, a hidden articulation aligns the walls' ends seamlessly at the shared vertex. An expressed one places a pillar mesh and stops the walls at its faces.
- **Each case defines its contract's shape; articulations fill in the values.** For a corner, the shape is "for each arriving wall, the end cut it stops at". The hidden articulation hands out miter cuts through the vertex; the pillar articulation hands out cuts at the pillar's faces. The walls do the same thing either way, and never learn which articulation was chosen.
- **Features support every case's contract shape, and nothing else.** That shape is the lowest common denominator. All variety lives in articulations.
- **Consensus picks the candidates.** The candidates for a junction are the baseline plus every articulation that all of its participants support. With none shared, the baseline alone. Alternatives are different, not better, and picking the baseline is always legitimate.
- **There are no pairwise compatibility rules.** Modules declare what they can realize and support, never what they can meet. Adding an articulation touches only the modules that opt in. A grid of prefabs whose edges carried required and forbidden properties of their neighbours collapsed under its own weight exactly because compatibility lived between peers.
- **Style travels as context.** Matching trim across a boundary, or a wing's style, comes down as inherited tags that both sides and the articulation read. It is never negotiated.

### Capabilities and cover forms

Features can be realized as generated meshes or placed prefabs, and one junction may join both. Articulations never branch on the kind of realization. Instead, each feature's chosen realization declares what it can accept at the junction (where a wall end can stop, how thick a face can be, what opening widths it hosts):

| Realization | Accepts |
|---|---|
| Generated mesh | Anything |
| Rigid prefab | Exactly one value: what it is |
| Stretchable prefab (scalable within limits, 9-slice) | An interval |
| Bundle of size variants (later; like an icon file holding several sizes) | A discrete set; the chosen value picks the variant |

The articulation intersects what every side accepts:
- **Not empty:** it picks a value from the intersection, which becomes the contract, and every side conforms.
- **Empty** (rigid pieces that don't match): it injects a **cover form**, such as trim, a reveal or a post, sized to hide the mismatch. This is the baseline fallback.

Prefabs are never cut. A connected junction needs an opening, so modules must choose connection-capable realizations for connected junctions (a prefab wall without a doorway accepts no opening). That is a selection rule when realizations are chosen, not an articulation problem.

### Resolution order and ownership

- **Ownership comes from provenance.** A segment junction lies on a separation line, and the split that drew the line owns it; the root owns the world's edges. That is "the parent sets the interface spec", from data that already exists.
- **Top-down.** Each line is decided once by its owner, and finer junctions along it refine within that decision. A long wall keeps one articulation along its length unless a finer junction's participants support an alternative.
- **Three phases per level, coarse to fine:**
  1. **Declare:** each feature's module picks how it will realize (which prefab, or a mesh), and declares its roles per side, its capabilities and the articulations it supports.
  2. **Articulate:** each junction's owner picks an articulation from the candidates. The articulation intersects capabilities and hands out contracts and any forms it injects.
  3. **Realize:** features build to their contracts.
- **T-corners.** Where a finer line meets a coarser one, the corner belongs to the finer split and conforms to the coarser wall. The coarser wall stays continuous, and the partition butts into its face. Corners where every line comes from the same split belong to that split.

### Baseline parameters

- **Wall band:** a band of thickness `t` centred on the junction's line, inside the gap distance resolution guarantees (and absolute scale converts to metres). Each side builds up to the band's face and never into it. A side that isn't space builds nothing, so a space–mass or space–outside wall is only the space half of the band.
- **Rims:** the strip between a space claim and its floor is its rim. Wall bodies take the rim along their junctions, as far as the floor reaches. Corners take the rest. So walls end at the feet of the floor's corners, and walls plus posts partition the rims: no overlap, and a closed room-side shell, by construction.
- **Short junctions:** a junction with no rim left between its corners is absorbed by them. Meeting points around one floor corner form one corner, so short junctions and sliver gaps become one fattened corner.
- **Opening (connected junction):** at the point of the junction nearest the straight line between the two nodes, with width `w` and height `h`. Each side's module must reach the opening from inside its claim, whether it fills the claim with a room or runs a corridor to it.
- **Threshold:** the band's floor under an opening belongs to the junction, as a form through the floor slab. Rooms never build into the band, so the threshold joins the two rooms' floors.
- **Corner:** a post filling the corner's rim. Its contract shape is the rim pieces and where the arriving walls end; an expressed alternative (a pillar) would fill or cover the same rim differently. In acute claim corners too sharp to hold floor, the post becomes a long wedge of solid.
- **Vertical:** the floor is at 0 with one ceiling height everywhere, but heights are carried per side so that differences stay expressible ([Verticality](#verticality-deferred-not-blocked)).
- **Gaps are poché:** servant mass by default. Allocation can later turn a gap into a niche, a column, a stair or a secret.
- **Before allocation**, every node claim presents space, gaps are mass, and the outside is outside. That gives packed rooms with walls, an opening on every connection and posts at corners, which is enough for baseline modules. Allocation later changes roles, not the mechanism.

### Passes and tiers

- **A pass** is mechanical: one round of subdivision. It is how RSP gets quantity, and it stays meaning-free: subdivide again for more detail.
- **A tier** is semantic: a concept such as region, wing or room. A tier can span several passes. For example, rooms might take three passes to reach the intended count, and every line those passes draw is still a line between rooms.
- **Tiers are a labelling over passes**, which the design input could state ("two passes of region, then three of room"). The subdivision algorithm doesn't change.
- **The hierarchy is used sparingly at first, and only mechanically:** ownership, top-down order and the T-corner rule. They say only that a coarser line was decided first, not that it means something.
- **Anything that makes the hierarchy visible waits for tiers:** heavier articulation for structural walls, a wing's facade, a region's style, grouping one wall across passes. It must key on tiers, not pass numbers; otherwise two room-to-room walls would differ only because different passes drew them. Until then, the baseline treats every wall alike.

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
2. **Claims carry a vertical extent**, even while every extent is the same. "Floor at z = 0" and "one height per claim" may be properties of the baseline, never invariants of the model. Ownership's claims are planar regions, each covering the whole vertical column (an unbounded extent); the stage that introduces heights makes the extent explicit.
3. **Floors and ceilings are junctions too.** A room's ceiling is its junction with what is above it, today always mass or the outside. Room over room then needs no new concept: the claim above is a room, and the junction between them is realized as a slab. "A higher sector is a wall" and "a room above is a ceiling" are the same mechanism, sideways and vertical.
4. **Horizontal junction kinds stay expressible:** slabs, openings in floors, stairwells.
5. **RSP's planar directions** are fine for now, as long as nothing downstream depends on them beyond the stages that state that assumption.

## Output

The output is a scene description:
- generated mesh chunks (per feature or region, which also helps materials, culling and streaming);
- placed element instances with transforms;
- metadata linking each part to the feature and graph element it realizes.

A single mesh is its simplest case: one chunk and no instances. The C ABI takes this shape from the start: `margen_rsp_graph_scene` gives chunks by owner (room or form) and surface, and one placement, the player spawn. Instances come with placed elements.

## Fit with the guidelines

- **[Abstract to concrete](abstract-to-concrete.md):** claims and junction specs are decided top-down and frozen. Modules realize them and never reshape them, and detail comes in later layers.
- **[Distilled creativity](distilled-creativity.md):**
  - Composition is constructive.
  - Junction candidates come from declared support; the baseline guarantees there is always one, so there is no trial and error.
  - Variety comes from pools and patterns.
- **[Randomness](randomness.md):** choices among candidates are bounded variation over deterministic context, seeded per feature path.
- **Late engine boundary:** margen outputs datasets and manifests references. Hosts own assets and rendering.

## Open questions and next steps

- **Negative space in the abstract graph.**
  - Mass could appear as nodes in RSP's abstract levels, so intent ("solid between these regions") is stated early rather than left over.
  - That requires telling *adjacent* apart from *connected*: today a constraint is always a traversable connection ([rsp.md](rsp.md#angle-model-2d)).
  - The ternary central triangle may become an explicit node.
- **Tiers:** how a design states them, and whether they may differ between branches.
- **Baseline numbers:** in metres since absolute scale (band 0.8, opening 2.4 by 3, ceiling 4, floor slab 0.4, at a 4 m gap). Which sizes stay fixed and which follow the gap is for the first fixed-size element to decide.
- **Cover forms:** the baseline cover is the whole band at the thickest side's value; a richer vocabulary (trim, reveal) is still to design.
- **Acute corners:** claim corners too sharp to hold floor become long solid wedges. Baseline modules or allocation may want to treat them.
- **Choosing among alternatives:** how owners weigh context, patterns and variation.
- **Room and connection kinds** ([task 0003](../tasks/0003-rsp-modular-space-between-nodes.md)): what each node and edge becomes, now framed as which features and junction kinds they emit.
- **A predefined world shape** driving the graph from the design level.
- **Build order:**
  1. convex world and nested claims (ownership) — built;
  2. junction features with baseline kinds:
     - topology (junctions, meeting points, connections, nesting) — built ([rsp.md](rsp.md#junctions));
     - cases, articulations and their baseline — built ([rsp.md](rsp.md#articulation-baseline); [task 0005](../tasks/0005-rsp-junction-baseline.md));
  3. baseline modules, which give simple rooms, openings and walls — built ([rsp.md](rsp.md#baseline-modules-and-scene); [task 0006](../tasks/0006-rsp-baseline-modules.md));
  4. alternatives and richer modules, one at a time.

The previous flow's skinning is superseded by this direction and removed (its crate and doc are in git history before the baseline modules).

*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-09.*

# From basic skinning to a realization model

The session started with what sounded like an implementation task: set up basic skinning on the new RSP flow, designed more carefully than the previous quick-and-dirty version. It ended as a brainstorm with no code written. The outcome is a design direction for everything between the RSP graph and the mesh, captured in [rsp-realization.md](../rsp-realization.md).

## Two plans that were set aside

First I measured what stage C already gives. A throwaway probe ran 800 maps (200 seeds at each depth from 2 to 5):

- No straight edges crossed.
- Clearance between elements that don't touch was at least 0.79 gaps.
- Edges met at a node at least 35° apart.
- No node had more than four edges.
- Edges grew long at depth: up to 74 gaps at depth 5.

So C's straight-line drawing is a clean planar skeleton.

The first plan thickened that skeleton: rooms as circles and corridors as rectangles, with sizes clamped to half the clearances, so pieces are overlap-free by construction without the old scale search. You then suggested an intermediate state of DOOM-like sectors, and the plan was revised so footprints became a sector map of sectors joined by wall and portal lines.

Then you asked to back up further: brainstorm and design before planning anything.

## The real problem

The larger context:

- **Partitions restrict the mesh.** Every spatial partitioning system you've used ended up severely restricting the final mesh. Even partitions of hand-built AAA worlds are only rough approximations.
- **But without one, skinning is blind.** It would have to brute-force how each mesh element relates to its neighbours.
- **Meshes aren't a design model.** Modelling tools went through ever more complex workarounds before the more advanced ones moved to more organic data models.

DOOM's sectors appealed because they're near to your heart, and custom DOOM II maps have stretched that paradigm for three decades. But it's a restrictive model that breaks if stretched too far, so it isn't the long-term direction. What's needed is a major intermediate model between RSP and the mesh. Two hard requirements:

- push an effectively 2D RSP as far as possible, with height variation later;
- eventually support room over room, and in any case more complex geometry than sectors can express.

My reframing was that a partition does two jobs. It *decides* who owns space, with hard boundaries, and it *answers* "what's near me". The second can come from the graph plus a spatial index that constrains nothing. Only the first restricts meshes, and only when it decides final shape.

## SDF, revisited

You prototyped SDFs extensively years ago, in generation and in real-time rendering:

- **In generation**, you didn't miss SDF after moving away, because it was sandwiched between restrictive steps. Without RSP, its input already carried the baggage margen now avoids.
- **In rendering**, its 3D LOD was impressive, but continuity between LOD transitions was a problem.
- **Performance** was the main problem: GPUs aren't designed for SDFs, and triangles were the safe path.

The conclusion: SDF isn't practical as storage or meshing, but it's a useful paradigm. These ideas carry over:
- harmony through composition operators;
- transitions as data;
- features that can be queried;
- local reach;
- modifiers;
- detail in layers that never move the coarse shape;
- late discretization.

## Prefabs and composition

**Composition, not one mesh.** The baseline outputs a single mesh, but in the long run you want worlds partly built from placed prefab meshes.

**A continuum of placed elements.** You're interested in kit pieces and props: some props are cosmetic rather than structural, and there's a continuum between the two. We sorted placed elements by what they do to the model: shape space, attach to structure, or dress. You're less interested in landmark rooms and want to see first how far composing small elements goes.

**Hierarchical modules.** You want generation that scales through composition:
- the graph is broken into pieces, each handed to a configured module;
- each module may delegate to smaller modules;
- for example, one module outputs simple rooms with simple doors, another outputs doors with intricate frames, and the frames come from a submodule.

This is a case where you're willing to have interfaces despite preferring to avoid them. The main challenge is that neighbouring modules have to harmonize. Z-fighting is the classic failure: in an earlier all-prefab system, a room function and a hallway function placed aligned, overlapping meshes.

**Single-owner junctions.** The answer we reached: the boundary between features is itself a feature with one owner. Its spec is set by the parent, and both sides conform to it.

## A system that collapsed under its own weight

In another of your past systems (you've built over a dozen world generators), prefabs on a 3D grid carried per-edge properties, much like physics collision masks:
- which properties an edge had;
- which properties it required of its neighbour;
- eventually, which it could not be connected to.

It was cool and it collapsed: adding a property often meant updating many related edges.

The diagnosis: compatibility lived between peers, so it grew like a matrix. The replacement: interfaces are decided above both sides, and modules declare capabilities, never compatibility. You turned that into a principle:
- **a universal low-fidelity baseline** for integrating features;
- **alternative realizations** that become available when every feature at an intersection supports them.

You also corrected my word "intricate". Consensus doesn't lead to something more intricate, just something different. The baseline is the lowest common denominator, and alternatives are a set of options, not a ranking.

## Negative space

The naive approach to skinning relies on narrow walls, as in human buildings. DOOM walls were often large solid sectors: a much higher sector effectively becomes a wall for its lower neighbour, and there's something very harmonic about that organisation. So far we'd been thinking about isolated features floating in space, but the system also has to support tightly packed features.

That led to:
- **Walls as relationships.** A wall is how two meeting things relate, not an object.
- **Mass as a feature** with the same standing as rooms.
- **Ownership everywhere between features.**

You added refinements:
- the space between features matters more than the space outside them; an infinite void around the world can wait;
- ideally the world is a comprehensively owned convex shape;
- large negative space isn't a problem, because the only difference between a small space and a large one should be more junctions;
- the convex shape should be derived from the RSP graph for now; a predefined shape driving the graph is worth exploring later;
- some negative space could eventually live in the RSP graph's more abstract levels.

## Verticality

You want to defer vertical relationships but keep them in mind. People walk around more than they climb or fly, so horizontal is primary and vertical secondary. The concern is only that core paradigms don't commit to anything that blocks verticality later. The main safeguard we found: floors and ceilings are junctions too. Then room over room needs no new concept, and "a higher sector is a wall" and "a room above is a ceiling" are the same mechanism.

## Where it landed

[rsp-realization.md](../rsp-realization.md) records the direction:
- a convex, fully owned world with nested convex claims;
- hierarchical feature modules;
- single-owner junctions with a baseline and consensus alternatives;
- placed elements sorted by role;
- cost that scales with junctions, not area;
- verticality left open.

The next design work is the baseline itself: which junction kinds exist, and what shared parameters every module must honour.

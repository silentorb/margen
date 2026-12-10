*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-10.*

# Articulation

The day before, junction topology was built: every place two owners meet is now explicit, with its meeting points, the graph edge it carries and its parent one level up. This session was about what a junction *becomes*. It was a brainstorm with no code. The outcome is the [Articulation](../rsp-realization.md#articulation) section of the realization design.

## A strawman of junction kinds

I started from a table. If each side of a junction has a role (space, mass, open or outside), a junction's kind is just the pair of roles, plus whether a graph edge crosses it. That's a small, closed set, and no module ever needs another module's identity, which is how pairwise compatibility rules stay out. Mass beside mass and mass beside the outside realize to nothing, so solid mass costs nothing, however large.

Around it I proposed:
- ownership from the line a junction lies on, since every line belongs to the split that drew it;
- corners as junctions of their own, owning a post, so walls stop at posts and never overlap;
- a wall band centred on the line, which each side builds up to;
- a baseline that doesn't wait for space allocation: node claims are space, gaps are mass.

## The architectural word for it

You found that architecture has a name for this: **articulation**, how parts are joined and whether the joint is expressed. Its neighbouring ideas lined up closely:
- Kahn and Scarpa's view that the joint is where character lives;
- articulated versus fused joints;
- the **reveal**, a deliberate recess so materials never meet flush and tolerances disappear, which is exactly our answer to z-fighting;
- a hierarchy of articulation, major joints read stronger than minor ones;
- **poché**, the solid between rooms in Beaux-Arts plans, holding the servant spaces, which is what gap claims are;
- stereotomic (carved) versus tectonic (assembled) construction.

I first used articulation to split "baseline" into a fixed contract and a chosen expression. You weren't sure what I meant, and proposed something cleaner: junction resolution is **polymorphic**. The baseline is a collection of default resolvers, one per junction case, and specialized, configured resolvers are used instead where context allows. And the resolvers themselves should be called **articulations**: they integrate the joining features, and may inject a form of their own. Your example: at a meeting of three walls, one articulation aligns their vertex joints seamlessly (hidden), while another drops a pillar mesh to hide the joint (expressed).

The contract didn't disappear; it became the articulation's output. Each case defines the shape of its contract (for a corner, "where each arriving wall stops"), and every articulation fills in the values differently. The walls do the same thing either way. Features support every case's contract shape and nothing else, so all variety lives in articulations.

## Order: top-down

A corner articulation decides where walls end, and a segment articulation decides the wall body. Corners first (DOOM's vertices before linedefs) or top-down by the hierarchy? You chose top-down. Each level declares, then articulates, then realizes.

## Meshes and prefabs at one junction

You want some features to be generated meshes and some placed prefabs, so one wall junction might join a mesh and a prefab. You asked whether a baseline articulation must branch on every combination. I suggested branching on **capability** instead of type, to avoid the combinatorial growth that sank your old edge-mask grid:
- a generated mesh accepts anything;
- a rigid prefab accepts exactly one value;
- a stretchable prefab accepts an interval.

The articulation intersects what every side accepts. If the intersection is empty, it injects a **cover form** (trim, a reveal, a post) to hide the mismatch, which you accepted as the baseline fallback.

You'd rather not cut prefabs. As a later compromise you described bundles of similar prefabs in different sizes, like an icon file holding several image sizes, as you did in one of your earlier world generators. That fits with nothing new: a bundle accepts a discrete set of values, and the chosen value picks the variant.

## Smaller decisions

- Roles are per side of a junction, not per claim, so a room can sit inside part of its claim with solid around it.
- The baseline opening sits at the point of the junction nearest the line between the two nodes.

## Passes and tiers

When I asked about corners on lines shared across levels, and about walls being heavier between wings than between rooms, you said you'd thought of the final graph as flat, and hadn't realized the hierarchy would reach skinning. I explained that it only does so by choice: the topology keeps the hierarchy, and using it for ownership was my assumption, built on hierarchical features in the design. You couldn't recall the cases you had in mind for nested features, but thought them useful, to be used sparingly at first.

Then you named what you'd been wrestling with. Subdivision is mostly used for *quantity*: to get more nodes, subdivide more times. But levels could also carry *meaning*, each one a different concept, with a single meaning spanning several subdivisions to reach the intended number of nodes. You considered packing more quantity into one subdivision, but you like the purity of subdividing repeatedly for more detail.

That gave two words:
- a **pass** is mechanical, one round of subdivision, and stays meaning-free;
- a **tier** is semantic (region, wing, room), a labelling over passes that the design could state.

So the hierarchy is used only mechanically for now: ownership, top-down order, and T-corners, where a finer partition butts into the coarser wall. Anything that makes the hierarchy visible, such as heavier walls between wings, waits for tiers, and will key on tiers rather than passes. Until then every wall looks alike.

## Where it landed

[rsp-realization.md](../rsp-realization.md#articulation) now has the terms, the cases and their baseline articulations, capabilities and cover forms, the resolution order and ownership, the baseline parameters, and passes and tiers. Still open: how tiers are stated, the baseline numbers relative to the gap, and the cover-form vocabulary. [Task 0005](../../tasks/0005-rsp-junction-baseline.md) carries on to an implementation plan.

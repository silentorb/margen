*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-14.*

# Porting RSP into the prototype

This follows the [re-evaluation](2026-12-13-requirements-re-evaluation-brainstorm.md). The session set out to port the prototype's prioritized unknowns into the RSP flow. It ended by reversing the direction: RSP gets ported into the prototype.

## A layout stage made of decisions

Your plan for the first application of the decision system was one **layout** stage that turns the abstract graph into a positional graph and fills it out. Several of the [flow's](../rsp-flow.md) stages would merge into it:
- separation constraints;
- distance resolution;
- sizing;
- some graph subdivision.

Graph subdivision still runs first. The layout stage can subdivide further where it needs to, by adding nodes:
- **for long connections**, so a long connection becomes part of the world rather than an empty hallway;
- **for leftover space**;
- **for angle resolution:** when two nodes can't be connected in a straight line, nodes are added to make a pathway between them. You have raised this several times, and so far only the prototype's waypoints have used it.

With these changes **yield** shouldn't be needed. Yield only prunes nodes, but it picks them by distance: a weak node goes when it is the one forcing distance resolution to stretch a split apart. Stretching is the rubber band's only way to keep a direction. With added nodes resolving angles instead, there is nothing to relieve.

**Sizing, for now, is minimum extent only.** A node's extent comes from essential minimum distances, and size requirements stay parked.

**"Space allocation" is a misnomer.** The planned stage of that name decides room and connection kinds, not space. Space allocation proper is a core part of layout. You had asked for the rename before, and it hadn't been made. That stage doesn't merge into layout.

You were hesitant to split the plan, because the merge only works once all of these are converted to the decision system. But it also looked like too much to take on at once, so it was split into four plans. The first was to extract the resolution system into its own crate and build the layout stage with straight links only.

## The first slice failed

The resolution system moved into its own crate, `margen_resolution`, and the prototype runs on it unchanged.

The layout stage was then built on the final level of a fully subdivided graph:
- separations entered as essential requirements, as pairwise half-planes;
- each connection was a link unknown (orientation and distance), decided in priority order;
- positions were derived from the links.

It failed as soon as graphs had a few levels (25 seeds per row):

| Depth | single-node: failed, unmet links | start-end: failed, unmet links |
|---|---|---|
| 1 | 0, 0 of 75 | 0, 0 of 125 |
| 2 | 1, 17 of 240 | 0, 13 of 425 |
| 3 | 9, 43 of 464 | 19, 21 of 306 |
| 4 | 24 of 25 failed | 25 of 25 failed |

A failure was a node left with no position that kept every separation, boxed in by nodes placed before it.

The agent's reading was that greedy placement doesn't reserve room ahead. It asked how room should be planned: by planned extents per level, by reserving regions, by making sidedness weaker, or by ordering placement by subtree. **You pointed out that those questions went the wrong way, and that needing to ask them shows the value of the priority and decision system was missed.** Only links had become decisions. Separations stayed what they were in the old flow, a fixed, precomputed stage handed to the decisions as hard requirements, and the two models fought. That is why the whole merge has to happen together. The code was set aside; it isn't committed.

## RSP into the prototype

You want to keep prototyping. Agents have increasingly struggled to keep parity between the prototype and the RSP flow, often trying to solve problems the RSP flow had already solved, and solving them in worse ways. Running into more problems integrating into the RSP flow shows that more work is needed in the prototype.

**So instead of porting the prototype into RSP, more of RSP gets ported into the prototype.** Once the new flow is refined there, the port back to RSP should be more seamless. Each RSP feature arrives in the prototype as decisions, not as a stage beside them, and takes RSP's solution where RSP has one. The agent's suggested order:
1. nodes instead of discs;
2. the hierarchy: graph subdivision's patterns, frozen directions, priority inheritance;
3. separations, added as requirements by each split's decision;
4. tolerance by priority;
5. the forces rule as how distance unknowns are solved;
6. the added nodes (angle resolution, long connections, leftover space).

## Reusing margen

You had assumed all along that the prototype reused large parts of margen, and only recently found it didn't. Besides its tests and drawings, it reuses only margen's geometry primitives (`RspPoint`, `RspRegion`, half-plane clipping, convex hull). Everything structural is its own copy:
- rooms and connections, where margen has `RspNode`, `RspConstraint` and `RspGraph`;
- its node hierarchy, where margen has `RspGraphHistory`;
- positions, where margen has `RspPlacement`;
- its world outline, where margen has `world_outline`;
- its atoms, doors and passages, where margen has `RspClaims` and `RspAtomLayout`;
- its Poisson fill.

In theory the prototype should use margen's graph data structures. margen's node structures have no radius at all, so **moving the prototype onto them and dropping discs are one change**: one can't happen without the other.

The agent noted where that could lead. If the prototype's decisions fill RSP's structures, everything after layout could run on prototype output: junctions, articulation, the scene, the C ABI, and margen-godot's views. Porting back would then mostly mean switching which layout fills the structures. Two places need care:
- every `RspConstraint` carries a direction, while the prototype decides free directions, so the graph is assembled from the store after the decisions;
- RSP's `derive_atoms` seeds a ring of atoms per room, while the prototype settled on one atom per endpoint node, so the prototype keeps its own atom solver but writes `RspClaims`.

## Long connections

If requirements specify a long connection, they should specify a minimum distance or length. The prototype's gap ranges between disc edges give way to that. The corridor step stays on the ladder, asking for a minimum length, and the final distance remains an unknown.

## Next

The first plan is nodes instead of discs: the prototype moves onto margen's structures, discs go, and the requirements and unknowns follow from the [nodes, not discs](2026-12-13-requirements-nodes-not-discs-brainstorm.md) entry.

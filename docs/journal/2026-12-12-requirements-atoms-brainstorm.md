*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-12.*

# Atoms in the requirements prototype

This follows the [requirements ladder brainstorm](2026-12-12-rsp-requirements-ladder-brainstorm.md) and the first [requirements prototype](../requirements-prototype.md). The next realization step is atomization. No code yet.

## Partial atoms

Atom creation should be divided into parts, so an atom can be partially defined before it is fully defined. For example, an atom's pathway edges might have higher priority than its other edges: a single atom becomes several decisions.

From the discussion, a representation that fits locked, add-only decisions: **an atom is an intersection of half-planes.**
- Each decided edge adds a half-plane, which can only shrink the atom.
- A **pathway edge** is a high-priority half-plane plus a locked segment at least a door span wide, which later half-planes may not cut. That is passages by construction ([task 0010](../../tasks/0010-rsp-passages-by-construction.md)) in a new form.
- The rest come later, at lower priority.
- **Invariant:** every partly decided atom stays completable as a convex polygon holding its locked segments and the room's minimum disc.
- Discs suggest the edges: a power diagram (Voronoi weighted by radius) gives each pair of neighbouring discs a straight dividing line, through the touching point when they touch.

## All states, filled out of order

Stated explicitly: unlike the RSP flow, where earlier stages' states were mostly not needed afterwards, the new system works on **all of the states, gradually filling each one in, out of order.**

At this point the prototype has one shared store of facts, but its queue still runs in fixed phases (requirements, defaults, placements). The next prototype starts using the decision priority queue with **heterogeneous resolution**: decisions of different kinds interleave by priority.

## Branches end at different levels

With commitment and no node deletion, the hierarchy needn't have uniform levels. Branches can end at different levels, and only endpoint nodes (nodes without children) are atomized. Once a node begins being atomized, it can no longer have children.

## An endpoint node is a single atom

You always felt the RSP atom implementation was partly redundant with node subdivision. Cleaner: an endpoint node becomes a single atom, and what the atom stage subdivided becomes node subdivision.

That wasn't how RSP atoms worked. The atoms stage did a second subdivision of its own: each room seeded as a ring of 3–5 atoms, and Poisson-sampled fill atoms between rooms, through which routes were searched.

## Atoms tile the world

- **Atoms tile the whole world.** That involves higher-level **space nodes**: the space between rooms belongs to nodes too.
- **Two layers, one hierarchy:** there is a Venn diagram between the atom layer and the flattened level right above it.
  - The **atom level** is the precise, granular graph.
  - The **level right above it** is the highest fidelity at which a human player would normally conceptualize the world.
  - They can be modeled with the same node hierarchy, but they are conceptually distinct: the level above atoms groups with the levels above it, and the atom level stands apart.
- **Visualization:** the level right above atoms is normally the interesting graph; the atom graph would be too noisy. That graph is drawn as an overlay over the actual atoms.
- **A room can be subdivided into one room or several rooms.** Eventually requirements may say so, for example that a particular room must stay one room.

## Settled, and reused from the RSP flow

Questions about world bounds and space were already answered in margen:
- **World bounds:** the convex hull around the non-space nodes (as `world_outline`, with a margin). Space fills in the gaps; nothing beyond the hull needs tiling.
- **Space nodes:** space belongs to the lowest common ancestor of its two nearest rooms (`RspClaimOwner::Gap { split }`), or to the design. In the flat prototype, that is one space node under the world.
- **Space atoms:** as RSP atoms: Poisson fill relaxed by Lloyd rounds, cells clipped to the world.
- **A room is one atom for now.**
- **Connections with a gap** become pathway nodes, conceptual nodes a player would recognise as corridors, with their own atoms.

## Next

Built: [requirements-prototype.md](../requirements-prototype.md#nodes-and-atoms), [task 0011](../../tasks/0011-requirements-prototype.md).

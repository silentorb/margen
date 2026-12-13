*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-13.*

# Nodes, not discs

This follows the [resolution system brainstorm](2026-12-12-resolution-system-brainstorm.md). It was prompted by reading the [requirements prototype](../requirements-prototype.md)'s decision logs. Nothing was built in this session. Some of the ideas in this direction aren't working out, so a later entry will re-evaluate it, and no task has been written.

## What prompted it

You had grown wary of how often recent plans used "disc", and the decision logs showed why it is a problem. A decision such as "disc of room 0: radius 6.9 at (0.0, 0.0)" adds a room to the world with a radius already chosen, before the room has any neighbour. That radius is premature.

Discs are useful for visualization, but part of RSP's intent is to not need them. The flow should first create nodes, independent of shape and size. RSP is about defining the distances a node needs from its neighbours.

"Rooms are discs" came from the [ladder brainstorm](2026-12-12-rsp-requirements-ladder-brainstorm.md), as a way to keep margen away from right-angle logic. It has since spread through the prototype:
- `disc of room r` is the placement unknown, and its radius comes from `default_radius`;
- `SizeRange` and the essential `min_radius` are requirements;
- `DistanceRange` measures the gap between disc edges;
- waypoints are discs of `waypoint_radius`, and a pathway is a chain of touching discs;
- atoms are power-diagram cells weighted by radius, and one essential requirement is that every room's disc lies inside its atom.

The RSP flow itself never had discs. It works in relative positions with a minimum gap, and metres enter only at absolute scale.

## Distances: minimums are requirements, final distances are unknowns

Distances are not necessarily requirements:
- **Minimum distances are requirements.** For now, all of them are potentially essential requirements, not definition requirements.
- **Final distances are unknowns** that need solving.

## The questions that matter are RSP's

Position is late in resolution, so the flow shouldn't centre on it. This should use RSP. For each node, the most important unknowns are:
1. What are my neighbours?
2. What is my orientation with each of my neighbours?
3. What is the distance between me and each of my neighbours?

## Size waits

Requirements that make one node larger and another smaller will probably be useful eventually, but that feature is low priority.

## Waypoints are regular nodes

Some of the sample graph drawings suggest that waypoints are being treated as something other than regular nodes. In the prototype they have their own node kind, their own radius, their own colour, and placement inside the route solver. Waypoints should be regular nodes. Their waypoint role is a matter of context and of additional constraints.

## Atoms in parts, again

When the agent raised that a room's extent would come only from its neighbours' distances, you noted that you had made this point in an earlier session and it had been ignored. The [atoms brainstorm](2026-12-12-requirements-atoms-brainstorm.md) said atom creation should be divided into parts, so an atom can be partially defined before it is fully defined. The prototype only half-followed that. Door edges are locked with their route, but each region is still a cell weighted by a radius chosen at placement.

Atom resolution should be able to happen in parts, without realizing an entire atom shape in one pass. Ideally an atom's connection edges are resolved first and its other edges later. The alternative is that atoms are always resolved in one pass, and some higher-level abstraction has to consider things like door sizes sooner.

## Low-level concerns bubble up

Concerns such as minimum door size need to affect higher-level layout resolution. This is part of the goal of the oscillating decision resolution, the gradual descent of the [decision queue brainstorm](2026-12-12-rsp-decision-queue-brainstorm.md#a-gradual-descent). The decision flow dips up and down between high-level and low-level concerns, so low-level concerns can bubble up and affect high-level decisions that haven't been locked yet.

The agent sketched one way it could go: once a connection's orientation and distance are decided, its door edge is decided next, and from then on it constrains the orientations and distances still open. This wasn't settled.

## Open questions

1. Which of the ideas in this direction aren't working out? That is for the next entry.
2. Atoms in parts, or atoms in one pass with a higher-level abstraction that considers door sizes sooner?
3. How do neighbour, orientation and distance unknowns map onto the resolution system's unknowns, and how much of RSP's flow (graph subdivision, separations, distance resolution) do they reuse?
4. Which essential minimum distances are there (player fit, clearance, door span), and what replaces `DistanceRange` as a definition requirement, if anything?
5. Which additional constraints give a regular node its waypoint role?

*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-12.*

# Nested requirements: the approach of a connection

This follows the [atoms brainstorm](2026-12-12-requirements-atoms-brainstorm.md) and continues the [requirements prototype](../requirements-prototype.md).

## Nested requirements

You introduced **nested requirements**: a child requirement further refines a parent requirement, like a noun and an adjective, or a verb and an adverb.

**The first case refines "two connected nodes".** By default, nodes connect directly by the shortest path. The new modifier makes the path connect to the second node at the side opposite its facing, or to some degree of that.

- It is configurable by degree ranges or dot products. A setting can constrain the connection to a right angle from the two nodes' orientation, to the opposite angle, or to any range.
- Several intermediate nodes make the winding path.
- The point is **intentional mazing**: to some degree, the player has to move away from the destination before arriving at it.

## Decisions

- **Facing is the orientation between the two connected nodes.** A straight connection faces roughly the vector between the two nodes' positions, and the modifier reverses that to varying degrees. The prototype measures it as the angle between the direction of travel entering the second node and the vector from the first to the second: 0° straight, 90° a right angle, 180° reversed. Rooms get no orientation of their own.
- **The intermediate nodes are waypoint nodes in the conceptual graph,** not legs under one pathway node and not just a bent chain of atoms. Each waypoint is one atom, and each leg between waypoints is an ordinary passage.
- **A child's priority is capped by its parent's,** as RSP node priority is capped by the parent node's. A child also waits for its parent's decision and is dropped when its parent is.

## Terminology: trial and error, not search

You corrected a wording that had come up before. The rule was never "no searching": it is **no trial and error**. Probing is fine when it is an abstract query of the data, not a query made by doing (building something, testing it and throwing it away). [distilled-creativity.md](../distilled-creativity.md) now states this, and the living docs that said "no search" when they meant trial and error were reworded.

## Built

- [requirements-prototype.md](../requirements-prototype.md#nested-requirements) describes nested requirements, the approach and its waypoints.
- [Task 0011](../../tasks/0011-requirements-prototype.md) has the dated note.
- **One finding while building:** a waypoint's doors fit its bend only if its radius is at least half a door span / tan(bend/2). The route is therefore built so that every bend is at least a right angle:
  - the last waypoint touches the room it enters;
  - the leg before it runs along a tangent;
  - a lone waypoint is used only while a's leg meets it at a right angle or wider.

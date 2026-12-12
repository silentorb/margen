*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-12.*

# Requirements and patterns: a ladder of growing complexity

This follows the [decision queue brainstorm](2026-12-12-rsp-decision-queue-brainstorm.md). Loops were going to be the first prototype of the queue; this session backed up from that to something more basic: a world defined by its requirements, starting from the simplest world a human might design. No code yet; the outcome is the shape of the next prototype.

## Loops, set aside for now

The first answers on the loop prototype still hold as direction:
- Keep using subdivision for looping, driven by loop pattern inputs. It may be dodging the real question of looping with a cheap trick, but this is prototyping, and one part of the system shouldn't hold everything up.
- A **seeding stage** would come first in the flow: the integral seed becomes the seed plus a collection of highest-level requirements that give the final world its distinctive flavour. Prototypes skip it and feed a seed plus preconfigured requirements directly into the rest of generation.
- The new prototype isn't compared with earlier iterations. It is practically starting from scratch, with many lessons learned, to see whether the direction makes sense at the most basic layout, and it needn't have every stage the RSP flow has.

## Growing a world from the simplest design

An idea you've had all along, without fully pursuing it: world generation should be able to start with the simplest possible world a human might design, and incrementally make that design more complex and ambitious. Each incremental change can be described as a pattern. Part of this vision led to subdivision, which has the essence of "take a simple arrangement of nodes and make it more complex".

**The ladder:**
1. **One room,** any size (with a practical minimum for the player to fit). So primitive it may not need specifying; if it does, the requirement is something like "has a single room".
2. **Two connected rooms,** with sizes, orientation and distance very open-ended.
3. From there the iterations branch:
   - **specify** the orientation, shapes, sizes or distances of the two rooms;
   - or keep all that open and **add a third, non-looping room**.
4. **Three rooms forming a loop.**

The prototype should support all of these through different input configurations, verified by a series of tests forming a branching continuum of increasing complexity. A seeding stage could later choose the highest-level requirements at random.

## Terminology: requirements and patterns

You first vacillated between pattern and property: properties sound like the expectations a designer places on a world, and patterns are their implementation. Then **requirements** won over properties, as a tighter fit; properties carry other meanings.

- **Requirements are the problem; patterns are the solution.**
- At its highest level, a world is defined by its requirements: not data fields, but modular requirements.
- "Requirement" already has a narrower meaning in margen (from the [priority and density brainstorm](2026-12-11-rsp-priority-density-brainstorm.md): what must always hold, as opposed to constraints). Rather than two terms, use one, qualified:
  - **essential (hard-coded) requirements:** what margen always keeps, such as a room the player fits in;
  - **definition (configured) requirements:** what a world's design asks for. Unqualified, "requirements" means these.
- As decided earlier, features become patterns once this direction is proved; prototypes may use the new terms without locking them into margen.

From the discussion:
- **A requirement is also its own check.** Each test generates from its requirements and confirms every one holds on the result, with no separate validator to keep in sync.
- **Open means decided by default patterns,** varied by the seed. Tighter requirements further down a branch narrow the same decisions instead of replacing them. Tests check that open aspects really vary across seeds, so "open-ended" can't quietly collapse into one layout.
- **The ladder and subdivision may be one mechanism at two scales:** making the design more complex is the move subdivision makes on a node. Not assumed; the prototype will show.

## Decisions

1. **Rooms are discs.** Rectangles too easily get into right-angle logic, and margen should stay far from that.
2. **Connections** should ultimately have requirements of their own; the first prototype doesn't need them.
3. **Conflicts:** requirements may be weighted, so that in a conflict the lower-priority requirements are dropped.
4. **Output is SVG.** Godot is a little heavy for prototyping; SVGs are quicker both to develop and to look at.
5. **A tracked prototype crate** in margen, outside the real flow and the C ABI.

## Weights and the first vocabulary

Your answers to the questions the decisions raised:
1. **Weight is priority.** One number per requirement both orders the decision queue and decides what gives way in a conflict.
2. **Dropped requirements are reported** (failure as reported state): the world comes out with a list of the requirements it gave up and why. Essential requirements are never dropped; a conflict among them is a reported failure.
3. **The first vocabulary:** room count; connected pair; chain; loop; direction between two rooms (with a tolerance); size range; distance range. Shape waits, since discs have none.

## The ladder is the design's, not the generator's

A correction while planning the prototype: the generation system shouldn't start from the simplest world and grow; **the design of the generation system** should. Part of the motivation is **traceability** from simple to complex design goals. The trail of breadcrumbs gives a degree of accountability: evidence that the more complex scenarios haven't impatiently skipped design steps.

So each ladder step records its parent and the one design goal it adds, and a step's requirements are always its ancestors' increments plus its own.

## Next

The prototype is built: [requirements-prototype.md](../requirements-prototype.md), [task 0011](../../tasks/0011-requirements-prototype.md).

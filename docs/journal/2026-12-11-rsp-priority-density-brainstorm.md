*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-11.*

# Priority and density: a step back from space allocation

This session set out to design space allocation and stepped back instead. The atom prototypes and the space allocation questions showed requirements that hadn't been stated yet, and clarified existing ones. No product code was written. The outcome is a set of principles and open questions, not a design.

## Space allocation answers

The [atom model](../rsp.md#atoms) left most of the world as owned space, and the first space allocation brainstorm asked five questions. Your answers:

1. **Sizing folds into space allocation, but space allocation won't stay one stage.** It is by nature a crowded bottleneck. Space allocation has always been the hardest part of world generation, and your earlier generators were built around taking as much weight off it as possible. A stage dedicated to it is almost scary, but at some point in the flow space allocation is inevitable. Expect it to be subdivided into more stages, through some other abstraction or paradigm.
2. **Loops and shortcuts: eventually, not yet.** The first pass only adds content hanging off the existing graph. Which stages own loops is undecided. Looping is very important: it should be a **macro concern**, and micro loops will probably be a feature too.
3. **"Interesting" means varied complexity instead of uniform emptiness.** A long connection is fine as long as it is treated as part of the world to expand with detail and variety, not as a long, empty hallway.
4. **Tags: only the essential ones for now.** Geometric kinds, with a slot module pools can read later.
5. **The depth-5 statistics don't drive design now.** More fundamental issues come first, and resolving them will change those numbers completely.

## Density

**Density** is an important requirement that hadn't been named: margen should naturally support high density.

The rubber band ([distance resolution](../rsp.md#distance-resolution)) resolves conflicts by moving things further apart, so it works against density. Not completely, though: how much depends on the systems that accompany it.

## Priority

**Requirements have priority.** RSP is built around constraints, and so far they have mostly been treated as equal. Some kinds take precedence over others, but that's all. Abstracted to requirements, or expectations of the final map, some matter more than others.

Recent prototyping gathered useful information, but it was also turning into whack-a-mole: too many conflicting constraints, all expected to hold. Something has to give, and priority decides what.

Node priority had been considered before RSP and deferred as an advanced, second-version feature. It now looks essential to making the whole system work.

**Priority has many dimensions,** applied in different places in different ways:
- **Hierarchical:** a node creates smaller, less important nodes.
- **Horizontal:** nodes on one level of a graph can have different priorities.
- **Between relations:** some orientations between nodes matter more than others. "A and B must be north and south of each other; A and C can be anything that doesn't conflict with A and B."

So priority isn't one ranking of nodes. Every kind of requirement can carry it.

**Red routes.** Density and hierarchy meet in "red routes": the routes that matter most, with density filled in around them.

## Claude's framing (for discussion)

These are proposals, not decisions.

- **Why it became whack-a-mole:** nearly every requirement was effectively hard, and the only way the system could give was distance. Every conflict cost density everywhere above it.
- **Constraint hierarchies** are a known abstraction: a small *required* set that never gives, and the rest with strengths, where the weaker of two conflicting constraints yields (as in solvers like Cassowary). What a low-priority element could yield: its direction, its distance (a tighter gap, a shared wall instead of a route), its size, or its existence (merged or dropped).
- **Space allocation by priority tier:**
  - red routes are placed first and compactly;
  - each lower tier is packed into the space the tiers above leave, yielding rather than pushing them apart.

  That turns one bottleneck stage into the same smaller operation repeated per tier, and the stretch becomes room for content.
- **Long red-route stretches are attachment sites** for lower tiers, which is one concrete form of varied complexity.
- **Tension with "graph first":** the whole hierarchy is currently subdivided before any geometry exists. Tiers suggest a hybrid: red routes graph-first, with how much lower-tier content exists, and where, informed by the space left.

## Trial and error

On reflection, part of your resistance to trial-and-error methods is theoretical: a trial-and-error algorithm should be abstractable into a more general solution. The probing allowed earlier was really querying the current data to decide how to change it; trial and error was a naive way to solve a problem that didn't have a mature solution yet.

The rule: **trial and error is allowed while prototyping and as a short-term solution, with your permission, but in theory every such method should later be replaceable by a more robust abstraction.** It is recorded in [abstract-to-concrete.md](../abstract-to-concrete.md#intentional-steps-never-fix-upstream-problems-downstream) and [distilled-creativity.md](../distilled-creativity.md), and such methods are listed in the [inventory](../fallbacks.md) beside creative fallbacks. A constraint-hierarchy solve is one candidate for that kind of abstraction: it answers "does this change break something more important?" from the data instead of by trying.

## Open questions

1. **Source of priority:** authored in the design, derived from structure (critical path, macro loops, level), or both? Claude leans to both: structural defaults the design can override.
2. **The required floor:** which requirements never give? Candidates: validity, red-route connectivity, door width, convex atoms.
3. **Existence:** may low-priority nodes be merged or dropped?
4. **Graph first:** is the hybrid acceptable, with red routes graph-first and lower tiers informed by the space left?
5. **Macro loops:** should they become explicit and high priority, chosen at or near the design level, instead of `loop_weight`'s uniform loops at every level?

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

## Requirements and constraints

You named two ideas:
- **Requirements** are essential conditions that must always be met. They will likely be built into the algorithms.
- **Constraints** are weighed forces. They will likely be defined in data and vary.

A requirement is a constraint with weight 1, but the distinction is still useful. When several constraints influence one decision, weights can integrate them. Relying on that too much is dangerous, though, because the integration is blind: wildly heterogeneous constraints combined that way produce incongruity.

**Two dimensions of priority:**
- between neighbouring constraints of the same type, such as neighbouring nodes;
- between different types of constraints.

The first is the focus now. The second is less clear and will be formalized later. Claude's corollary: weights only combine constraints of the same type, and how types interact needs explicit rules.

## Decisions on priority

- **Only design sets priority.** No defaults: the stage that generates a graph (the design input, and graph subdivision's patterns) sets its weights.
- **Children are capped by their parent,** like authorization and delegation in security systems: a child's priority stays the same as its parent's or diminishes.
- **Priority governs existence, as a continuum from 0 to 1.** A lower-priority node may be **merged** into a neighbour or **dropped**. That stays deterministic, because existence is a continuum, not a boolean. A graph that needs all its nodes sets them all to 1.
- **Yield instead of stretch.** A weak node merges or drops rather than forcing the rubber band to stretch. The thresholds are subjective, so the first ones are whatever seems reasonable: priority 1 never yields; from 0.4 up to 1 a node may merge; below 0.4 it may be dropped if the rest stays connected.
- **`weight` or `priority`:** not settled. `weight` is the usual computer science term; Claude suggested `priority` for nodes, because a graph edge's weight usually means cost or length, and `weight` for constraints.
- **Filling is horizontal.** Surrounding detail comes both from lower-priority neighbours on the same level and from lower-level nodes, which is the same idea one level down.
- **Interleaved for now:** subdivide a level, place it, let its weak nodes yield, subdivide the survivors. To be revisited if problems show.
- **Orientation priority is independent of node priority.** A high-priority node can have low-priority orientations. Like the parent cap, a high-priority orientation between two low-priority nodes isn't expected (one of them may be low, not both). It's a suggestion, to be used now if it smooths immediate layout problems.
- **Loops come from subdivision.** Every triangular subdivision is a loop: high-level triangles are macro loops and low-level ones micro loops. Depending on configuration, subdivision may already cover all the looping ever wanted.

## Parent shapes are approximations

Children must not be overly bound to their parents' bounds. Binding them limits tight density, and a parent's bounds are only an approximation: only the lowest nodes have precise bounds. It's the same issue as convex and concave shapes: higher-level shapes should be concave, as long as they decompose into atomic convex parts.

Claude's diagnosis: the binding today is **inherited separations**. Every pair of descendants of two separated nodes inherits their separation, so each subtree is confined to a convex region and sibling subtrees can't interlock. The precise requirement belongs only at the bottom (leaves and atoms don't overlap), and coarser separations become constraints that weaken with depth below the split that drew them.

**Packing is a continuum across levels.** Precise packing waits for the lowest level, but packing doesn't: each level performs fuzzy packing, and each lower level's shapes are less of an approximation than its parent's. Packing then happens at every frequency, from the coarse shape down to the detail.

## Open questions (before the decisions above)

1. **Source of priority:** authored in the design, derived from structure (critical path, macro loops, level), or both? Claude leans to both: structural defaults the design can override.
2. **The required floor:** which requirements never give? Candidates: validity, red-route connectivity, door width, convex atoms.
3. **Existence:** may low-priority nodes be merged or dropped?
4. **Graph first:** is the hybrid acceptable, with red routes graph-first and lower tiers informed by the space left?
5. **Macro loops:** should they become explicit and high priority, chosen at or near the design level, instead of `loop_weight`'s uniform loops at every level?

## Prototype results

A throwaway probe on the atom model (gap 10 m; 25 seeds and both designs per depth) compared today's layout with three changes, alone and combined:
- **Interlocking:** inherited separations count a subtree's full extent only for a split's own children, fading by half per level below; exact leaf spacing (one gap) is the precise requirement.
- **Orientation priority:** a relation's priority is the lower of its two nodes' priorities; its direction tolerance widens from 20° at priority 1 to 60° at priority 0.
- **Yield:** interleaved subdivision; a weak node that forces its split's spacing merges into its strongest sibling, or is dropped below 0.4 when the rest stays connected, if that shrinks the spacing by at least 10%.

Node priority came from the patterns: children that carry their parent's connections keep its priority, the others get 0.6 of it.

| Variant | Depth 3: m² per room / owned space | Depth 4: m² per room / owned space | Worst bend | Failed maps |
|---|---|---|---|---|
| Today | 419 / 58% | 1 136 / 81% | 20° | 0 |
| Interlocking | 419 / 58% | 1 133 / 81% | 20° | 0 |
| Orientation priority | 247 / 42% | 469 / 66% | 46° | 0 |
| Interlocking + orientation | 238 / 42% | 455 / 66% | 46° | 0 |
| Interlocking + orientation + yield | 183 / 23% | 359 / 48% | 60–88° | 26 / 50 and 43 / 50 |

Findings:
- **Direction constraints cause the stretch.** On every level above the last, splits are stretched by connections between deep leaves that must keep within 20° of their intended direction; separations only bind the last level. Interlocking alone therefore changes nothing.
- **Orientation priority is the big lever.** It cuts area per room by 40% at depth 3 and 59% at depth 4, with no failures. Interlocking then adds 3–4%, because once directions give, upper splits are bound by leaf spacing.
- **Yield is promising and unsound as probed.** It is the densest, but half or more of the maps fail: merged connections end up with no door-wide path (`NoPassage`), or the layout can't be resolved. Merging into a sibling while keeping the connection's direction is too naive. Yield needs its own design.

Maps: [Priority and density probe](https://claude.ai/artifact/4P8U4QQSS5GemM9KvMaby4).

## Decisions after the prototype

- **Orientation priority is the first density step.** You like how it looks, and bends up to about 45–50° on weak relations are acceptable.
- **Yield drops; it doesn't merge.** A pruned node is dropped. Merging may be nice later where a case supports it, but it isn't a major goal.

**Drop-only, re-run** (same setup; a node is dropped only when the rest stays connected; a prototype id bug that caused the earlier "can't be resolved" failures was fixed):

| Variant | Depth 3: m² per room / owned | Depth 4 | Depth 5 | Failed maps (of 50 per depth) |
|---|---|---|---|---|
| Today | 419 / 58% | 1 136 / 81% | 3 512 / 92% | 0, 0, 0 |
| Orientation priority | 247 / 42% | 469 / 66% | 1 035 / 82% | 0, 0, 0 |
| Orientation + drop | 215 / 30% | 401 / 56% | 883 / 76% | 0, 0, 1 |
| Orientation + drop + interlocking | 208 / 29% | 385 / 55% | 835 / 76% | 2, 3, 10 |

- **Dropping is sound:** with orientation priority it drops about 10–30% of rooms and fails one map in 150 (a connection with no door-wide path).
- **Interlocking isn't worth it yet:** it adds 3–5% but packs rooms exactly one gap apart, too tight for door-wide walls between atoms. Its leaf spacing would have to suit atoms first.

## Next

Plan priority as a product feature: node priority set by design (the design input and subdivision's patterns, capped by the parent), orientation priority from it, and interleaved subdivision with drop-only yield. Interlocking waits until its leaf spacing suits atoms.

Built in [task 0009](../../tasks/0009-rsp-priority.md); see [priority and yield](../rsp.md#priority-and-yield).

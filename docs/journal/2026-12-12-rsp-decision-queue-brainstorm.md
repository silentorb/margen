*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-12.*

# A queue of decisions instead of a pipeline of stages

Work on passages ([passages brainstorm](2026-12-12-rsp-passages-brainstorm.md)) led to a step back from the shape of the whole flow. This entry covers that step back: generation as a queue of locked decisions ordered by priority, descending gradually from abstract to concrete. No code; the direction is still being shaped.

## Terminology

"Space allocation" in [rsp-flow.md](../rsp-flow.md) names the planned stage that decides how the space between nodes is used: room kinds, and connection kinds (corridor, wide opening, merged). Distances belong to distance resolution, which is built. The name confused you: to you, space allocation is the core of layout, and "distance allocation" would be a better name for what distance resolution does. Something like "room and connection kinds" would say what the planned stage does. Renames wait until the flow's shape is settled.

**Features become patterns.** You're thinking of replacing the "feature" terminology with a broader **pattern**:
- A generation design is defined by patterns, and patterns drive generation.
- Potentially any aspect of world generation could be a pattern. In practice there would be types of patterns that act as interfaces, the equivalent of the earlier feature modules idea ([realization brainstorm](2026-12-09-rsp-realization-brainstorm.md)).
- Higher-level patterns can introduce more specific patterns into the design.

Subdivision's split patterns (binary, ternary open, ternary closed) already fit the word: they are one type of pattern, and a pattern introducing its children's patterns is what subdivision does today.

## Priority across levels and stages

Your observation: macro to micro, top down, is a good general approach, but it makes all macro decisions higher priority than all micro ones. A high-priority low-level element can matter more than a low-priority high-level one.

The same holds across stages. Breaking complex operations into uniform steps is generally good, but here the steps may be too uniform. All distances are decided in one stage and all room sizes in another. Whichever goes first drives the other, yet some room sizes matter more than some distances, and some distances matter more than some room sizes.

**How you like to design:** through prioritization, like a jigsaw puzzle. Put together the most obvious pieces first, and save the less obvious ones for last.

**Proposal:** organize world generation as a **queue of decisions** that need resolving. The decisions weave up and down the stack of stages, fleshing out detail until the queue is empty. Resolving a decision may add more decisions, but always bounded: every kind of operation that adds to the queue has a maximum, or the bound is on changes that create decisions (such as adding nodes) rather than on decisions themselves.

**What the current flow already showed.** Ordering by stage gives every decision of one kind priority over every decision of the next, and ordering by level does the same to levels. The density work kept pushing against this:
- yield forced generation to loop per level;
- passages needed decisions from both layout and atoms;
- room sizes against distances is the next place it would bite.

**Relatives:**
- **Blackboard systems:** decision makers post work to a shared agenda ordered by priority.
- **Wave function collapse:** resolve the most constrained, most obvious piece first; your jigsaw rule.
- **Least-commitment planning:** decide only what is needed, as late as possible.
- **Constraint stores** in constraint programming: facts may be added but never retracted (see locking, below).

**Fit with earlier ideas:**
- Priority, which comes only from design, would order every decision, not only drops.
- Requirements would be invariants every decision keeps; constraints would be what decisions weigh.
- Parent shapes as approximations and packing as a continuum: anything undecided is an approximation until a decision makes it precise.
- Bounded growth guarantees the queue empties.

**Where it is hard**, by risk:
1. **Commitment.** Once something is decided, later decisions must stay feasible around it. The current flow gets that for free, because each stage is closed-form over complete input and always succeeds. In a queue, an early high-priority decision could make a later one impossible.
2. **Incremental geometry.** Distance resolution compacts the whole tree bottom-up in one go. In a queue, a split's spacing is decided at some point, from what is already exact and approximations for the rest: still closed-form per decision, but over a partly decided world.
3. **Cross-type priority**, deferred until now, is forced by one queue: whether a room size at priority 0.8 goes before a distance at 0.6 needs a rule, coming from design.
4. **The data model.** The flow is a chain of immutable stage models. A queue needs one shared world model that many kinds of decision read and refine. That can grow gradually, with the queue first driving existing stage functions at a finer grain (per split, per connection, per room).

**Payoff beyond density:** the decision log would be margen's best debugging tool. Stepping through decisions in the Godot graph view would show why a map came out as it did.

## Decisions so far

1. **Every decision is locked,** at least for now. Later decisions can only add, never remove.
2. **Scope:** the queue covers most stages, but probably not the first (design input), at least for now.
3. **Ordering across kinds:** undecided. It hinges on priority and design, which haven't been fleshed out yet; later discussion should answer it.

**Locking works because decisions needn't be concrete.** Each decision is a hard commitment, but it doesn't have to jump straight to a fully concrete one. A room can be committed as "about 120–200 m², somewhere in this region" long before its footprint; later decisions narrow it but never contradict it. The world model becomes a growing set of facts, and an exact value is just the narrowest fact. The invariant that matters is that **every decision leaves the facts completable**: whatever is locked, every pending decision still has a way to succeed. Committing slack (a range, a reserved region) keeps that easy; committing exact values early is what corners later decisions.

**Partial commitments** take all three forms:
- ranges on a value (a minimum spacing, a size range);
- reserved regions (space nobody else may claim);
- topological facts (this room touches that one; this passage runs north of that room).

**Existence is a decision.** Yield currently deletes nodes after subdivision makes them, which clashes with add-only. Instead, subdivision proposes children, and each exists only once a decision commits it. Dropping becomes not committing a proposed node, which is additive, and merging (if it returns) is the same kind of decision.

## A gradual descent

Your vision: the weaving shouldn't usually go straight from abstract to concrete. A good flow is probably a **gradual descent**, oscillating up and down a subrange of levels while working its way down. Some of your earlier world generators prioritized vertically, but went straight to realized slivers, abstract to concrete. This approach could be more powerful by locking in lower-level details without necessarily locking the lowest-level details right away. That's part of why hard commitments are acceptable.

**Levels are one combined detail scale.** Hierarchy depth is a form of abstractness: a city is composed of buildings, and the city's form is more abstract than each building. Some consecutive levels of hierarchy may sit at the same degree of abstractness; at first, lump them together.

**Priority moves the band.** It moves down when the level below has higher-priority decisions than the current level. It gets there by resolving its own higher-priority decisions, which in turn can add nearly as high-priority decisions in the level below.

## Loops as the next prototype

The next prototype focuses on a fourth kind of goal beyond the three forms of partial commitment: **creating a loop**. The subdivision loop technique (ternary closed splits, weighted by `loop_weight`) was effective, but somewhat incidental. The decision queue could make loops intentional: forming a path loop can itself be one of the priorities. This answers the earlier question about macro loops ([priority and density brainstorm](2026-12-11-rsp-priority-density-brainstorm.md)): loops chosen deliberately, with priority, instead of uniformly at every level.

## Open questions

1. **Decision kinds for the loop prototype:** which decisions does the smallest loop slice need (node existence, a loop's span, its connections, rough positions), and at which detail levels?
2. **Where a loop's priority comes from:** a design-level pattern ("this world has a macro loop through these regions"), a pattern rule at each level, or both?
3. **How a loop commits partially:** as a topological fact first (these nodes form a cycle), then a reserved region, then positions?
4. **Comparison:** against what does the prototype measure success: today's ternary-closed loops (count, length, level), density, or both?
5. **Patterns:** when should the feature-to-pattern rename happen in docs and code, and does it start with subdivision's split patterns as the first pattern type?

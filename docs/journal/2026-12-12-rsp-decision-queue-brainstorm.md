*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-12.*

# Passages, and a step back to a queue of decisions

This session built priority ([task 0009](../../tasks/0009-rsp-priority.md)) and then started on the depth-5 passage failures it left ([task 0010](../../tasks/0010-rsp-passages-by-construction.md)). Working on passages led to a step back from the shape of the whole flow. No product code came out of the passage work; task 0010 is paused until the flow's direction is settled.

## Passages: tuning abandoned

About 2 in 100 depth-5 atom maps fail with `NoPassage`: a connection gets neither a shared wall at least a door span (3.2 m) wide nor a route through free atoms. In both failures the rooms were neighbours sharing only walls of 2.4–2.8 m, and the only other way between them went through other rooms.

Changing how room rings seed was tried and abandoned. Failed depth-5 maps, of 100:

| Ring seeding | Failed maps |
|---|---|
| One atom faces the room's first connection (committed) | 2 |
| An atom faces every connection | 8 |
| The ring faces the nearest connected room | 7 |

Small seeding changes swing the result both ways: passages succeed by luck. You pointed out that this was resolving constraints by getting settings just right. Settings should mostly be flexible; some thresholds are needed for congruency, but this was past that.

**The structural problem:** a door-wide passage for every connection is a requirement, yet nothing builds it.
- Layout packs rooms as tightly as the requirements it models allow, and nothing reserves room for passages.
- Atoms seed rooms, fill randomly, relax, and only then search for each passage, one connection at a time.
- The door span, atom spacing and gap work together only statistically.

Task 0010 was reworded around building passages by construction.

## What the layout already guarantees

Measured over depths 3–5, with and without priority (about 50 000 connections):
- **No two connections cross.** The straight lines between connected rooms are planar.
- **Every connection has a clear corridor:** no other room's point comes within 0.87 gaps of the line between two connected rooms. The minimum is identical everywhere, which suggests a property of the patterns (a ternary split's third child sits cos 30° ≈ 0.87 gaps from the opposite side). It isn't proved.

So the corridor for a straight passage exists in the layout, and atoms lose it: room rings reach 5–8 m from their points, and the fill places walls wherever it falls.

**Reserve, then fill**, a model proposed for passages:
1. Reserve shapes for the requirements first: each room's area, and a corridor at least a door span wide along each connection.
2. Build the atoms inside each reserved shape with walls known by construction (a corridor as a chain of atoms with door-wide walls across it; a single wall when the rooms are close).
3. Fill the rest as now; nothing random can block a passage.

One congruency relation would be checked up front, like `DoesNotFit`: a room's extent plus half a door span must fit within the corridor clearance the layout guarantees. With today's numbers it is tight (about 8 m against 8.7 m at a 10 m gap).

Questions this raised and left open: whether a passage becomes an owner of its own (later carrying space allocation's connection kinds), whether it is a stage of its own between absolute scale and ownership, whether rooms get reserved shapes too, and whether the 0.87-gap clearance becomes a stated, validated layout guarantee.

## Terminology

"Space allocation" in [rsp-flow.md](../rsp-flow.md) names the planned stage that decides how the space between nodes is used: room kinds, and connection kinds (corridor, wide opening, merged). Distances belong to distance resolution, which is built. The name confused you: to you, space allocation is the core of layout. Something like "room and connection kinds" would say what that stage does. The rename waits until the flow's shape is settled.

## The step back: priority across levels and stages

Your observation: macro to micro, top down, is a good general approach, but it makes all macro decisions higher priority than all micro ones. A high-priority low-level element can matter more than a low-priority high-level one.

The same holds across stages. Breaking complex operations into uniform steps is generally good, but here the steps may be too uniform. All distances are decided in one stage and all room sizes in another. Whichever goes first drives the other, yet some room sizes matter more than some distances, and some distances matter more than some room sizes.

**How you like to design:** through prioritization, like a jigsaw puzzle. Put together the most obvious pieces first, and save the less obvious ones for last.

**Proposal:** organize world generation as a **queue of decisions** that need resolving. The decisions weave up and down the stack of stages, fleshing out detail until the queue is empty. Resolving a decision may add more decisions, but always bounded: every kind of operation that adds to the queue has a maximum, or the bound is on changes that create decisions (such as adding nodes) rather than on decisions themselves.

## Discussion

**What the current flow already showed.** Ordering by stage gives every decision of one kind priority over every decision of the next, and ordering by level does the same to levels. The density work kept pushing against this:
- yield forced generation to loop per level;
- passages needed decisions from both layout and atoms;
- room sizes against distances is the next place it would bite.

**Relatives:**
- **Blackboard systems:** decision makers post work to a shared agenda ordered by priority.
- **Wave function collapse:** resolve the most constrained, most obvious piece first; your jigsaw rule.
- **Least-commitment planning:** decide only what is needed, as late as possible.

**Fit with earlier ideas:**
- Priority, which comes only from design, would order every decision, not only drops.
- Requirements would be invariants every decision keeps; constraints would be what decisions weigh.
- Parent shapes as approximations and packing as a continuum: anything undecided is an approximation until a decision makes it precise.
- Bounded growth guarantees the queue empties.

**Where it is hard**, by risk:
1. **Commitment.** Once something is decided, later decisions must stay feasible around it. The current flow gets that for free, because each stage is closed-form over complete input and always succeeds. In a queue, an early high-priority decision could make a later one impossible. Either decisions never fail (each reserves what it needs and leaves the rest feasible; reserve, then fill is an instance), or a later, higher-priority decision may revise an earlier, lower-priority one within a budget.
2. **Incremental geometry.** Distance resolution compacts the whole tree bottom-up in one go. In a queue, a split's spacing is decided at some point, from what is already exact and approximations for the rest: still closed-form per decision, but over a partly decided world.
3. **Cross-type priority**, deferred until now, is forced by one queue: whether a room size at priority 0.8 goes before a distance at 0.6 needs a rule, coming from design.
4. **The data model.** The flow is a chain of immutable stage models. A queue needs one shared world model that many kinds of decision read and refine. That can grow gradually, with the queue first driving existing stage functions at a finer grain (per split, per connection, per room).

**Payoff beyond density:** the decision log would be margen's best debugging tool. Stepping through decisions in the Godot graph view would show why a map came out as it did.

**Suggested path** (no rewrite yet):
1. Pause task 0010: passages become one kind of decision ("reserve a passage for this connection"), and the design depends on this.
2. Write the concept down, starting with an inventory of today's stages as decision kinds: what each decides and at what grain, what it needs decided first, and what it could work from as an approximation.
3. Prototype the smallest slice where the tension shows: placement, room sizes and passages for one level, ordered by priority, compared with the current flow.

## Open questions

1. **Commitment:** may a later, higher-priority decision ever revise an earlier one, or is every decision final, with reservations keeping the rest feasible?
2. **Scope:** does the queue cover the whole flow (graph subdivision through realization), or only layout (subdivision to footprints), with ownership and realization staying stages after it?
3. **Ordering across kinds:** do decision kinds have weights defined in data, or does a decision's priority come purely from the priority of the element it concerns, with ties broken by kind?

## Next

Your answers to the open questions, then the inventory of stages as decision kinds.

*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-13.*

# Re-evaluating the requirements prototype

This is the re-evaluation that the [nodes, not discs](2026-12-13-requirements-nodes-not-discs-brainstorm.md) entry left for later. It looks again at the [requirements prototype](../requirements-prototype.md) and the [resolution system](../resolution.md) beside the [RSP flow](../rsp-flow.md). No code changed.

## Oscillation isn't practical

The [decision queue brainstorm](2026-12-12-rsp-decision-queue-brainstorm.md#a-gradual-descent) imagined decisions weaving up and down between high-level and low-level concerns. You now think that may not be practical. That is how exploratory creativity works, but it gets close to one of the problems that ruling out trial and error is meant to avoid: a lack of planning.

The issue becomes clear when low-level decisions bubble up and affect higher-level ones. The higher levels would then have to take input from both directions, and so far all of margen is top down. Bottom up can also be the harder direction, since it can take sophisticated analysis to abstract concrete data.

## Integrated planning instead

What you think is needed instead is more integrated planning. If a low-level concern can affect higher-level decisions, it has to be considered ahead of time, before the lower-level pass. In a way the margen requirements already describe this; you hadn't seen the implications from this angle. Minimum door size, for example, would shape the higher-level layout because it is planned for up front, not because it bubbles up later.

## The resolution flow, kept horizontal

The prototype's unknown, priority and decision flow still looks useful. Now you're thinking of keeping it **horizontal**, so it directs the order of resolution within each level. That was the main original motivation for the flow idea.

## Continue the prototype, or roll it in?

This departs far enough from the prototype's direction that you're wondering whether it's worth continuing the prototype, or whether to roll it into the main system. This isn't decided.

**The agent's recommendation: roll it into the main system.** Much of what is described here, the RSP flow already does:
- The questions from the [last entry](2026-12-13-requirements-nodes-not-discs-brainstorm.md#the-questions-that-matter-are-rsps) are answered there. Graph subdivision decides neighbours. Frozen edge directions and separations decide orientations. Distance resolution decides distances, in closed form, from a minimum gap.
- Planning for a low-level concern ahead of time fits as an input to distance resolution: an essential minimum known before a level is placed, such as door span becoming a minimum gap or a minimum spread between a node's connections.
- `generate_layout` already runs one level at a time, so resolution within a level would order the work inside that loop.

**Suggested to carry over from the prototype:**
- the resolution system (unknowns, priority order, independent solvers, an add-only store, requirements entering in force with a conflict dropping one). It has no margen types, and its doc already plans for it to become its own crate;
- the decision logs and their keys;
- the ladder of design steps, so complex scenarios trace back through smaller verified ones;
- nested requirements, and the approach and winding idea, with waypoints as regular nodes;
- atoms in parts, with door edges locked before the rest of an atom.

**Suggested to leave behind:** disc rooms, radii and the weighted power diagram; positions chosen from a candidate list (already listed in [fallbacks.md](../fallbacks.md)); unknowns of different levels mixed together; and the prototype's separate world model. The prototype isn't part of the C ABI, so it could be frozen and later removed with a note of its last commit, as the previous RSP flow was.

**Risks the agent raised:**
- Distance resolution is one closed-form pass over the split tree, and breaking it into separate decisions per unknown could lose that guarantee. Using the resolution system to order and choose within a level, with compaction kept whole as the solver of the forces rule, seems safer.
- The resolution system's seams were shaped by one domain. RSP would be its second user, which [resolution.md](../resolution.md#watch-items) already expects to reshape them.

**A possible first slice:** choosing split patterns within a level by priority. Today that is a per-level form pool and a shuffle, and choosing forms by context was always planned, so the slice carries no geometry risk. Essential minimum distances could come with it, so that door span shapes the layout before atoms do.

## Open questions

1. Continue the prototype, or roll the resolution system into the RSP flow?
2. If it's rolled in: which unknowns within a level go through it first, and does distance resolution stay one solver?
3. Which low-level concerns need planning ahead of time, and how is each stated as an essential minimum before its level is placed?
4. What becomes of the ladder of design steps in the main flow?

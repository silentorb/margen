# Abstract to concrete

How margen generation moves from abstract design to concrete output. This is a design requirement for every generation feature, experimental ones included. The [late engine boundary](../AGENTS.md) (margen outputs datasets and hosts convert them) is the outermost case of the same idea.

## Abstract first, concrete late

Generation moves from abstract to concrete. Each stage stays as abstract as it can, and concrete concerns enter as late as possible: absolute size and scale, rooms, detailed geometry, meshing, engine data.

## Influence flows one way

Earlier, abstract stages must not be shaped or constrained by what later, concrete stages need. Later stages adapt to what came before.

If a concrete stage cannot work with the abstract output it receives, add an intermediate step that bridges the gap. Do not push concrete requirements upstream.

## Intentional steps: never fix upstream problems downstream

Generation steps, especially early ones, must be very intentional. The early, abstract steps define the vision for a world; each later step gradually realizes that vision.

By default, later steps should not need to clean up, repair or reinterpret earlier output. Fix a problem in the step that causes it; do not compensate for it downstream.

**Creative fallbacks are allowed, with an inventory.** A later step may carry a creative fallback when it earns its place:
- **For robustness:** an earlier step's output can be reasonable, with nothing wrong in it, and a fallback still helps guarantee a good result for every reasonable input.
- **As a deliberate creative fix:** where an upstream solution isn't known yet, or would cost more than it is worth.

The risk is that fallbacks become crutches for earlier steps. So every fallback is listed in [fallbacks.md](fallbacks.md), with what it compensates for and what upstream solution could replace it. The inventory is reviewed periodically, and a fallback is replaced whenever an upstream solution becomes practical.

**Provisional methods are allowed, with the user's permission and the same inventory.** Trial and error (probing by doing, retrying, rejection sampling, bounded trial search) may be used while prototyping, and as a short-term solution when the user allows it. In theory every such method is replaceable by a more robust abstraction: trial and error is usually a naive way of querying the current data to decide how to change it, and a mature step makes that decision from the data directly. Each provisional method in product code is listed in [fallbacks.md](fallbacks.md) with the abstraction that could replace it.

Early steps are low fidelity, but their output must still be logical and practical: sound as it stands, not waiting for refinement (see also [distilled-creativity.md](distilled-creativity.md)). In frequency terms, adding higher frequencies (detail) must not change the lower frequencies (the established shape).

## Many small steps

A seamless transition from abstract to concrete comes from breaking it into many steps, not a few big leaps. The more complex a step is, the more likely it needs to be split into smaller ones. Each step should seem almost primitive in its responsibilities: one concern, with simple inputs and outputs.

[rust-style.md](rust-style.md) asks for the same at code level ("many simple flat steps").

## Call out concrete concepts

When a step introduces a concrete concept, the feature's doc names the step and what it introduces, so leaks into abstract stages stay visible.

## Checklist for a new step

1. Is this step as abstract as it can be?
2. Does it depend on anything a later stage should decide?
3. Can its responsibility be stated in one short sentence, or should it be split?
4. If it introduces a concrete concept, does the feature's doc call it out?
5. Does it correct or reshape earlier output? If so, prefer fixing the earlier step. If a fallback is still the right call, list it in [fallbacks.md](fallbacks.md).

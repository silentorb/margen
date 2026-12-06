# Abstract to concrete

How margen generation moves from abstract design to concrete output. This is a design requirement for every generation feature, experimental ones included. The [late engine boundary](../AGENTS.md) (margen outputs datasets and hosts convert them) is the outermost case of the same idea.

## Abstract first, concrete late

Generation moves from abstract to concrete. Each stage stays as abstract as it can, and concrete concerns enter as late as possible: absolute size and scale, rooms, detailed geometry, meshing, engine data.

## Influence flows one way

Earlier, abstract stages must not be shaped or constrained by what later, concrete stages need. Later stages adapt to what came before.

If a concrete stage cannot work with the abstract output it receives, add an intermediate step that bridges the gap. Do not push concrete requirements upstream.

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

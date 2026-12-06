# Randomness

How margen uses randomness. This is a design requirement for every generation feature, experimental ones included. For the mechanics (seeded `Dice` from `mythic_dice`, deterministic iteration order) see [AGENTS.md](../AGENTS.md) and [rust-style.md](rust-style.md).

## Order first, then chaos

It is far easier to inject bounded chaos into an ordered result than to force order out of chaos.

Prefer deterministic, comprehensive algorithms that produce a sound result on their own, then layer bounded, configurable variation on top. Avoid designs that start from randomness and then try to constrain it into acceptable order. [distilled-creativity.md](distilled-creativity.md) applies the same idea to trial-and-error methods in general.

## Use randomness sparingly

Where practical, structure comes from inputs, constraints and context; randomness only adds variation. Each random choice should have a clear purpose and a bound (an amplitude, range or weight). It should not be an unexplained dice roll that decides structure.

## Exception: randomness as a core driver

Some algorithms genuinely need randomness as a primary input. That is allowed, but the feature's doc must call it out explicitly: what is random, and why a deterministic rule would not do.

## Consider deterministic noise

When randomness is needed, consider whether deterministic noise (e.g. Perlin) fits better than independent rolls. Noise is stable, spatially coherent and more evenly distributed. It is not required everywhere, but it should be weighed whenever a feature reaches for randomness.

`mythic_distribution` (sibling repo mythic-rs) is the home for general distribution functions, including noise and other evenly distributed randomness. Add such helpers there, not in margen.

## Checklist for a new random choice

1. Could a deterministic rule decide this from context?
2. If variation is wanted, is it bounded and configurable, on top of a deterministic result?
3. Would noise fit better than independent rolls?
4. If randomness is a core driver, does the feature's doc call it out?

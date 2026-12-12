# Distilled creativity

What kind of generator margen is, and which algorithms that rules out. This is a design requirement for every generation feature, experimental ones included. It is a concrete case of "order first, then chaos" in [randomness.md](randomness.md), and the reason [abstract-to-concrete.md](abstract-to-concrete.md) requires every step to be sound as it stands.

## Margen does not invent

Exploration, invention and creativity thrive on trial and error: making mistakes, backing up, trying again. That is chaos turning into order. It works well for human-assisted generation, but not for a generator distributed as part of a game, which must produce content reliably.

Margen is distilled creativity. It encodes what happens when someone has created within a domain for so long that the creativity has become routine: a solved problem. Its output may be rote and a little repetitive, but it is dependable and workmanlike. That is an accepted trade, not a flaw to engineer away.

## Depth and breadth

Routine does not mean modest:

- **Depth:** margen is ambitious. It is the latest in a series of generation engines, with very challenging features. The ambition goes into solving hard generation problems dependably, not into inventing.
- **Breadth:** each pattern is predefined, but there is no limit to how many predefined patterns can eventually be added. Variety comes from the breadth of the pattern library, not from improvisation within one pattern.

## What this means for algorithms

- Prefer **constructive** methods that are correct by construction: each step knows how to produce a valid result directly.
- Avoid **generate-and-test** methods: rejection sampling, retry-until-valid loops, backtracking search, stochastic optimisation, and output that is thrown away when it fails a check.
- Every step should finish predictably and succeed for every valid input.
- When a result is unsatisfying, add or refine a pattern. Do not add trial and error that hopes to stumble on something better.
- **Searching is not the problem; trial and error is.** Searching and probing are fine when they query the data abstractly: computing a feasible region, finding the nearest site, a graph search over known structure. What's ruled out is querying by doing: making a change or a candidate, testing it, and throwing it away when it fails.
- **Exception, provisional only:** with the user's permission, trial and error may be used while prototyping and as a short-term solution, as long as it is inventoried and expected to be replaced by a more robust abstraction ([abstract-to-concrete.md](abstract-to-concrete.md#intentional-steps-never-fix-upstream-problems-downstream)).

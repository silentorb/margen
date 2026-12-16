# Fallbacks and provisional methods inventory

Creative fallbacks are steps that compensate, at least partly, for what an earlier step produced. Provisional methods are trial-and-error steps (probing by doing, retrying, rejection sampling, bounded trial search) allowed with the user's permission until a more robust abstraction replaces them. [abstract-to-concrete.md](abstract-to-concrete.md#intentional-steps-never-fix-upstream-problems-downstream) allows both, with this inventory, so that none becomes a hidden crutch.

**Kinds:**
- **Robustness:** the earlier output is reasonable, and the fallback makes the result dependable for every reasonable input.
- **Creative fix:** the earlier step is the real cause, and the fallback stands in until an upstream solution is practical.
- **Provisional method:** trial and error standing in for a decision that could be made from the data directly.

**Review:** go through the list periodically, and whenever an upstream step it names changes. For each entry, ask whether an upstream solution (or, for a provisional method, a robust abstraction) has become practical. If one has, plan it and remove the entry.

## Inventory

| Fallback | Where | Compensates for | Kind | Upstream replacement | Last reviewed |
|---|---|---|---|---|---|
| Near-concurrent lines snap to one point (within 1/10,000 of the gap) | Claims, `snap_concurrent` | Floating-point near-misses of a ternary split's three lines | Robustness | None needed; numeric only | 2026-12-11 |
| Short junctions absorbed by their corners; meeting points around one floor corner form one corner | Articulation, `resolve.rs` | Sliver gaps and junctions too short for a wall | Creative fix | Rounder room cells, with three rooms per corner ([round rooms brainstorm](journal/2026-12-11-rsp-round-rooms-brainstorm.md)). Atoms (the default) leave short atom walls along room outlines, which still merge into corners; kept for both approaches | 2026-12-11 |
| Openings narrower than 2.4 m on short walls | Articulation, baseline segment | Connection walls shorter than a door | Creative fix | **Replaced upstream with atoms:** every door is an atom wall at least 3.2 m wide, and every opening in the sweep is the full 2.4 m. Kept for line-cut claims | 2026-12-11 |
| Acute claim corners filled with long wedge posts | Articulation, baseline corner | Claim corners too sharp to hold floor | Creative fix | **Replaced upstream with atoms:** atoms have practically no corner under 60°. Kept for line-cut claims | 2026-12-11 |
| Atom edges shorter than a billionth of the world merged into their endpoints | Atoms, `drop_tiny_edges` | Rounding where several atom walls nearly meet in one point | Robustness | None needed; numeric only | 2026-12-11 |
| Floor edges of rounding length, and floor edges split at a collinear point, merged | Articulation, `resolve.rs` (atoms only) | Uninset walls inside a room meeting in one point | Robustness | None needed; numeric only | 2026-12-11 |
| Every edge parting at a split runs straight, even past a node closer than half a gap, when no choice of turns leaves every edge clear | Layout, `compact_with_turns` | Subtrees laid out without regard to the edges that will leave them | Robustness | Room for outgoing edges reserved when a subtree is laid out. Not needed by any layout in the sweeps so far | 2026-12-16 |
| Atom fill by Poisson-disk sampling: up to 24 random candidates per point, kept when far enough from every other atom | Atoms, `derive_atoms` (fill step) | — (bounded rejection sampling, seeded and deterministic) | Provisional method | A constructive fill that places each atom from the space around it, such as a front-advancing or lattice-free packing | 2026-12-11 |
| Link candidates from a fixed set of directions and distance steps (shortest first), filtered by the requirements in force and the door fit | Requirements prototype, `solvers/forces.rs` | Computing the shortest links a room may take exactly | Provisional method | The exact feasible region (sectors and minimum-distance circles, minus where doors would be cut), its nearest point taken directly | 2026-12-14 |
| Links with no candidate drop the lowest-priority requirement constraining the room (a given direction, minimum distance or approach, or, for a leaf, a decided separation), then recompute | Requirements prototype, `solvers/forces.rs` | Conflicts that only show once rooms take positions; subtrees placed without room reserved for them | Provisional method | Feasibility of geometric requirements decided when they are committed, so links always have a candidate; for separations, the forces rule over the hierarchy (task 0013, step 5, never built) | 2026-12-14 |
| Space atoms by Poisson-disk sampling (24 random candidates per point, kept if clear of other sites and door edges), and Lloyd moves kept only if they stay clear | Requirements prototype, `atoms.rs` `fill_space` (the `poisson-fill` solver) | Placing space sites directly where they fit | Provisional method | Space sites constructed from the gaps between nodes and corridors (as the RSP fill, still provisional there too) | 2026-12-14 |

# Fallbacks inventory

Creative fallbacks are steps that compensate, at least partly, for what an earlier step produced. [abstract-to-concrete.md](abstract-to-concrete.md#intentional-steps-never-fix-upstream-problems-downstream) allows them, with this inventory, so that none becomes a hidden crutch.

**Kinds:**
- **Robustness:** the earlier output is reasonable, and the fallback makes the result dependable for every reasonable input.
- **Creative fix:** the earlier step is the real cause, and the fallback stands in until an upstream solution is practical.

**Review:** go through the list periodically, and whenever an upstream step it names changes. For each entry, ask whether an upstream solution has become practical. If one has, plan it and remove the entry.

## Inventory

| Fallback | Where | Compensates for | Kind | Upstream replacement | Last reviewed |
|---|---|---|---|---|---|
| Near-concurrent lines snap to one point (within 1/10,000 of the gap) | Claims (E), `snap_concurrent` | Floating-point near-misses of a ternary split's three lines | Robustness | None needed; numeric only | 2026-12-11 |
| Short junctions absorbed by their corners; meeting points around one floor corner form one corner | Articulation, `resolve.rs` | Sliver gaps and junctions too short for a wall | Creative fix | Rounder room cells, with three rooms per corner ([round rooms brainstorm](journal/2026-12-11-rsp-round-rooms-brainstorm.md)). Atoms (the default) leave short atom walls along room outlines, which still merge into corners; kept for both approaches | 2026-12-11 |
| Openings narrower than 2.4 m on short walls | Articulation, baseline segment | Connection walls shorter than a door | Creative fix | **Replaced upstream with atoms:** every door is an atom wall at least 3.2 m wide, and every opening in the sweep is the full 2.4 m. Kept for line-cut claims | 2026-12-11 |
| Acute claim corners filled with long wedge posts | Articulation, baseline corner | Claim corners too sharp to hold floor | Creative fix | **Replaced upstream with atoms:** atoms have practically no corner under 60°. Kept for line-cut claims | 2026-12-11 |
| Atom edges shorter than a billionth of the world merged into their endpoints | Atoms (E), `drop_tiny_edges` | Rounding where several atom walls nearly meet in one point | Robustness | None needed; numeric only | 2026-12-11 |
| Floor edges of rounding length, and floor edges split at a collinear point, merged | Articulation, `resolve.rs` (atoms only) | Uninset walls inside a room meeting in one point | Robustness | None needed; numeric only | 2026-12-11 |

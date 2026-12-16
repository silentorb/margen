*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-16.*

# RSP connections turn through added nodes

The [layout merge](2026-12-16-rsp-layout-merge-brainstorm.md)'s next step was added nodes, for three uses: paths that can't run straight, long connections and leftover space. You approved doing the first on its own, after a comparison of worlds with and without it. The other two became their own steps.

## Why paths that can't run straight come first

Measured before designing anything: what makes deep worlds so empty? With directions ignored and only separations kept, area per room at depth 5 falls from 1 075 to 423 m². So most of the stretch comes from keeping directions, and it causes much of the long connections and leftover space the other two uses are for.

This is the angle resolution you had asked for several times: when two nodes can't be connected in a straight line, nodes are added to make a pathway between them, and then there is nothing to stretch.

## What was tried

- **Turning at the middle of the gap** between the two sides: rejected. The added nodes of different connections landed on top of each other and on nodes of later levels (64 to 100 of 100 maps had a clash).
- **Turning one gap beyond everything on the connection's own side,** with the added node counted as part of that side: no clashes, because the ordinary separations then cover it. This is what was built.
- **Clearance of every leg,** straight ones included: without it, 2 of 100 maps at depth 4 had a straight connection passing too close to a new node, and one had no passage.

## The comparison

50 seeds × both designs per row, atoms at a 10 m gap. Area per room is a median and counts only the rooms subdivision made; added nodes are a mean. "World shrinks by" is the median change of each world against itself, for single-node and then start–end designs.

| Depth | Turns | m² per room | Unowned space | World shrinks by | Added nodes | Longest connection | Failed maps |
|---|---|---|---|---|---|---|---|
| 3 | no | 248 | 42% | | – | 60 m | 0 of 100 |
| 3 | yes | 245 | 37% | 0%, 3% | 1.5 | 35 m | 0 of 100 |
| 4 | no | 497 | 67% | | – | 159 m | 0 of 100 |
| 4 | yes | 400 | 57% | 18%, 27% | 6.0 | 77 m | 0 of 100 |
| 5 | no | 1 080 | 83% | | – | 440 m | 0 of 100 |
| 5 | yes | 632 | 71% | 34%, 47% | 19.0 | 167 m | 0 of 100 |

- **It brings back the density yield gave** at depth 4 and passes it at depth 5 (396 and 788 m² per room), while keeping every room.
- **Depth 3 hardly changes.** 43 of 100 worlds there have no turn at all.
- **Only 2–3% of connections turn,** and no world gets larger.

The plan you approved overstated the world sizes: it said depth 5 worlds halve and depth 4 worlds lose a third. Those were medians over both designs at once, which differ about threefold in size, so the median sat between two groups and jumped with a single map. The figures above replace them. Area per room was right.

## What it leaves open

- **Zigzags:** a turned path can cross almost at right angles to its intended direction, on red routes too. Whether that looks right is yours to judge.
- **Any saving counts:** a connection turns even when that brings its sides only slightly closer.
- **Clear paths are decided split by split.** Across a whole layout they are measured, not guaranteed, and atoms still look for passages by trial and error ([task 0010](../../tasks/0010-rsp-passages-by-construction.md)).
- **Most of a deep world is still unowned,** which the next two steps are for.

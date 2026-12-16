*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-16.*

# RSP drops yield

Yield had been kept out of the [layout merge](2026-12-16-rsp-layout-merge-brainstorm.md), and you had said you might drop it. This settles it before any stage starts adding nodes: you approved dropping it, after a comparison of worlds with and without it.

## The comparison

Three variants: yield after each level (as built), yield once after all subdivision, and none. 50 seeds × both designs per row, atoms at a 10 m gap. Area, unowned space and world size are medians; rooms and layout time are means.

| Depth | Yield | m² per room | Unowned space | Rooms | World, m² | Longest connection | Failed maps | Layout time |
|---|---|---|---|---|---|---|---|---|
| 3 | each level | 213 | 32% | 21.5 | 4 556 | 47 m | 0 of 100 | 1.7 ms |
| 3 | once at the end | 236 | 39% | 28.3 | 5 178 | 60 m | 0 of 100 | 2.4 ms |
| 3 | none | 247 | 40% | 30.5 | 5 557 | 60 m | 0 of 100 | 0.1 ms |
| 4 | each level | 396 | 58% | 57.6 | 21 539 | 123 m | 0 of 100 | 13 ms |
| 4 | once at the end | 451 | 64% | 80.8 | 30 091 | 159 m | 2 of 100 | 24 ms |
| 4 | none | 488 | 67% | 86.0 | 38 435 | 159 m | 0 of 100 | 0.3 ms |
| 5 | each level | 788 | 78% | 155.5 | 119 904 | 354 m | 2 of 100 | 103 ms |
| 5 | once at the end | 909 | 81% | 227.5 | 213 186 | 419 m | 3 of 100 | 213 ms |
| 5 | none | 1 075 | 83% | 243.0 | 249 293 | 440 m | 0 of 100 | 0.9 ms |

Findings:
- **Yield did make worlds denser:** without it, each room takes 16%, 23% and 36% more area at depths 3, 4 and 5.
- **It cost about a third of the rooms.** It dropped only 3–14 nodes itself, but each took its whole future subtree with it.
- **Every failed map had yield on.** Its drops could leave a connection with no door-wide passage.
- **Once at the end isn't a compromise:** little of the density, more failed maps, and the slowest.
- **Typical connections are the same length** either way (median 10 m, 90th percentile 16–17 m). Only the longest stretch.

## Why it was dropped

- It removed nodes between levels, so layout had to run once per level, and graph subdivision couldn't join layout while something outside edited the graph in between.
- It would have worked against added nodes, the next step: one phase removing rooms to shorten long connections, the other adding rooms to fill them.
- It chose its drops by trial and error.

Priority itself stays, and so does letting weak connections bend, which is the larger part of the density gain since the [priority brainstorm](2026-12-11-rsp-priority-density-brainstorm.md).

## What it leaves open

Worlds are sparser until added nodes give long connections and leftover space something to hold. Passages aren't guaranteed either: none failed on the sweeps, but atoms still look for them by trial and error ([task 0010](../../tasks/0010-rsp-passages-by-construction.md)).

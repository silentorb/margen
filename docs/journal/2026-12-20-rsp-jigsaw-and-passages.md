# 2026-12-20: regions as jigsaw pieces, and passages by construction

How steps 5 and 9 of [task 0014](../../tasks/0014-rsp-layout-on-the-decision-system.md) were reached, and why they were done together.

## The rejected question

The step began with "how much space does a region need before its contents are known?", and an answer that measured a bound. That was turned down. Having to measure has been a sign that a design is brittle, which is now a rule ([flexible-settings.md](../flexible-settings.md)). A full calculation of one quantity in one pass was the same mistake in another form.

The better question was which qualities of a region can be decided separately. A region's boundary should be definable one aspect at a time, in any order, like a jigsaw puzzle with more dimensions. That is also RSP's core idea, *Relative* Space Partitioning: defer absolutes as late as possible, and rely less on fixed phases.

## What a region's boundary is made of

- Its **exits**: a connection leaves in this direction.
- The **place** where a connection passes its side. Whichever of two neighbours splits first decides it, and the other turns to fit.
- Its **contents**, and last its **distances**.

Only directions, places and minimums are ever stated, so a region can always be completed by sitting further out. Nothing has to be reserved.

## What the new worlds showed

Splitting in priority order gave different worlds, and 5 of 740 fresh maps had a connection with no wall wide enough for a door. The code before it failed on 1. Nothing new was broken: doors had always been looked for in finished geometry, and usually found. Picking other seeds or adjusting atom sizes would have hidden it again.

Looking at the layouts showed what was missing. No two paths crossed and rooms were never too close, but paths could leave a room 28° apart, and two doors need about 47°. So how an exit **leaves** its region became one more aspect of the region: its way out must be clear. Moving a region's children apart always clears it, since an exit leaves from the child facing it.

With that settled in layout, atoms could be built the other way around: doors first, then atoms along each path, then everything else around them.

## Line-cut claims retired

Kept as an alternative since atoms replaced them, they needed every connection straight and strict. Layout no longer works that way, and they would have constrained each further step, so they were removed.

## Results

Medians over 100 maps per depth, at a 10 m gap. Rooms rose by about 12%, because three-way splits are now dealt closer to their share.

| Depth | m² per room before / after | Added nodes | Longest connection | Failed fresh maps |
|---|---|---|---|---|
| 3 | 245 / 248 | 1.5 / 0.6 | 35 / 35 m | – |
| 4 | 400 / 399 | 6.0 / 5.5 | 77 / 73 m | 1 / 0 of 740, depths 4 and 5 together |
| 5 | 632 / 616 | 19.0 / 17.6 | 167 / 166 m | |

The smallest gap for a 3.2 m door is now 7.3 m, and a smaller one is refused before anything is made.

*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-11.*

# Round rooms: generating without wedges

This session started as space allocation (stage F) and ended as a question about the shape of everything before it. No product code was written. The outcome is a candidate design for room cells, to be prototyped next.

## How we got here

You walked the 4 m baseline world and were impressed overall, but the wedges stood out:
- long, narrow rooms with their doors on the long sides, which only make sense as hallways;
- corners sharper than a right angle.

You generalized that into requirements:
- no room corner under 90°;
- a long, narrow area is fine only as a hallway you walk along;
- dead ends should end in larger rooms;
- facing doorways shouldn't line up, so that you don't see one door straight through another;
- only **atomic areas** (rooms) need to be convex. Groups of rooms at higher levels may have any outline.

You also corrected a requirement I had been treating as a goal. **Minimal spacing is a practical rule of thumb, not an aesthetic aim.** It is a rubber band pulling things together, and the slightest aesthetic reason should stretch it. Generation should not strive for spacing as small as possible.

Finally, the direction you named: the flow felt geared towards wedges, and the fixes I first proposed beat the wedges out after the fact. You wanted algorithms that don't make wedges in the first place, keeping the organic roundness that RSP subdivision already has, which the hex grids had too.

## Measurements

All at the default depth 3 (50 seeds × 2 designs = 3,050 rooms) unless noted. The probes were throwaway tests; their diff is not kept in the repo.

**The baseline world:**

| Requirement | Today |
|---|---|
| Rooms with a floor corner under 90° | 94 % (a third of all corners; median 63°) |
| Rooms over 2:1 / 3:1 | 62 % / 31 % |
| Long rooms with doors only at the ends (hallway-like) | 0 of 1,884 |
| Dead ends smaller than their map's median room | 68 % |
| Rooms with two doors facing each other | 68 % (median 5.1 m apart) |
| Sliver gaps (always equilateral) | median height 0.26 m |

**Where the shape comes from.** Each candidate was measured by its rooms over 2:1, using "neighbour cells" (Voronoi: each room owns the area nearest to it) wherever today's claims weren't the subject:

| Layout | Rooms over 2:1 |
|---|---|
| Today's claims | 59 % (floors 62 %) |
| Neighbour cells, today's positions | 52 % |
| Stretching each split by up to 2× (one pass) | unchanged; the map only grows |
| One stretch per split, searched for roundness | 52 % |
| Each room moved individually, every current rule kept (separations, 20°) | 27 % |
| …directions loosened to 35° | 6 % |
| Free relaxation, ignoring the graph | 0 % (but 58 % of connections more than 20° off) |

What this shows:
- **The rubber band is pulled tight everywhere.** Half of all connections are exactly one gap long. Connected rooms sit as close as allowed while their other neighbours sit farther off, which makes slabs with doors on the long sides.
- **One spacing per split can't fix it.** Children sit at the pattern's fixed directions, so a split of two or three cuts its parent like a pie (halves and 120° slices) at any spacing.
- **Positions per room help a lot, and separation lines cost almost nothing.** The direction tolerance is the binding limit: rounder layouts use all of it.
- **Line-cut claims throw that away.** With the improved positions, today's claims were still 66 % over 2:1. Long straight lines crossing a parent make pie slices whatever the positions, so only neighbour-shaped cells benefit.
- **Neighbour cells lose a guarantee.** Today connected rooms always share a door-wide wall. Under neighbour cells, 11–25 % didn't.

## The candidate: rooms as faces of a rubber-band drawing

Your rubber-band image turns out to be a known construction with exactly the guarantees we need.

**Tutte's embedding.** Take a 3-connected planar graph, pin its outer face to a convex polygon, and let every other vertex sit at a weighted average of its neighbours: rubber bands in equilibrium. The result is a planar drawing in which **every face is convex**. It holds for any positive weights (Floater's generalization), and finding it is one sparse linear solve: no search, and it always succeeds.

So rooms should be the **faces**, not the vertices:
1. **Triangulate the rooms.** Take C's positions (C's straight-line drawing has no crossings) and build a constrained triangulation that contains every connection. The extra edges are adjacencies that become walls. One outside vertex closes the hull.
2. **Take the dual.** Each triangle becomes a corner where three rooms meet. Each room becomes a face, and each triangulation edge becomes a wall between its two rooms. The dual of a triangulation is 3-connected and cubic.
3. **Draw the dual with rubber bands.** Pin the corners along the outside to the world outline and solve for the rest.

What that guarantees by construction:
- **Every room is convex.**
- **Every connection is a shared wall**, because every connection is a triangulation edge. Its length is positive, but not yet guaranteed to be door-wide.
- **Every corner joins exactly three rooms.** There are no gap claims, no slivers, and no four-way corners to fatten.
- **Groups are contiguous.** A subtree's rooms are connected through its connections, so their faces form one region with an organic outline.

**What stays a matter of quality, not guarantee:**
- room corner angles (each corner sits inside the triangle of its three neighbours, so no angle reaches 180°, but some can be under 90°);
- room proportions and sizes;
- how far directions drift from C's;
- wall lengths at connections.

These are steered by the **weights**, and any positive weights stay valid. That matches [distilled-creativity.md](../distilled-creativity.md): choosing weights is a pattern choice, never a search. Weights can be derived from a reference shape (C's positions, or neighbour cells), so the solve stays close to C's layout, and then blended towards even weights for roundness. Weights by role are also the natural home for sizing: a dead end pulls harder for space.

**Known risk:** plain rubber-band drawings shrink towards the middle, leaving deep faces tiny. Reference-derived weights are the standard counter. The prototype has to show whether that is enough.

## Directions become contextual

You suggested making the direction limit dynamic and contextual rather than a fixed 20°. In this design directions are emergent: the edge between two room centres follows from the solve. So the tolerance becomes **stiffness**, a weight pulling a connection back to its intended direction, set by context. For example:
- coarse levels' directions (the design, the first splits) stiff, fine levels loose;
- the main path stiffer than branches;
- patterns declaring their own tolerance per sibling edge.

A measured deviation then reports how far each connection drifted, rather than enforcing a hard limit up front.

## What it changes in the flow

- **C (distance resolution)** becomes the reference drawing: it supplies a planar skeleton and group coherence. Its tightness matters less, since the cells redistribute space. Separations may still be needed to keep C's drawing planar.
- **E (claims)** is the big change: final-level claims become the faces of the rubber-band drawing. Higher levels become unions of rooms, and gap claims disappear. The world outline is the pinned boundary.
- **Junctions:** one per pair of adjacent rooms, and every meeting point joins three rooms. A higher-level junction is a chain of room walls, not one straight segment. Ownership by level (where two rooms part) needs no geometry.
- **Articulation** keeps its mechanism. It assumed the clearance C guaranteed around each node, though, so a minimum room size must now come from the cells (and later from sizing, G).
- **Earlier fixes:** the sliver snap becomes unnecessary. Footprint trimming falls back to rare cases. Door placement (offsetting facing doors) is still needed.

## Alternatives considered

- **Neighbour cells (Voronoi) of evenly placed rooms:** convex by construction, and corners under 90° correspond exactly to obtuse triangles in the Delaunay triangulation, which is a crisp placement rule. But connections are only guaranteed walls if the placement keeps each connection's neighbourhood clear, and an even placement has no constructive algorithm yet.
- **Power diagrams with prescribed areas:** convex cells with exact room sizes from a convex solve, which suits sizing well. Adjacency isn't guaranteed. It may come back as a sizing step on top of the rubber-band topology.
- **Contact representations from graph drawing** (every planar graph has one with convex polygons of at most six sides): the same guarantees, but the known constructions tend to give skewed shapes, with no handle on roundness.

## Prototype results

The same day, a throwaway prototype built the rubber-band cells:
1. a greedy triangulation of C's room positions, keeping every connection;
2. its dual;
3. outside corners pinned half a gap beyond the hull;
4. a Gauss–Seidel solve.

"Rounds" re-solve with each band's strength scaled by its length, so long bands stiffen. Every round is still a valid Tutte drawing.

| Depth 3 (50 maps) | Today's claims | Equal bands | Equal bands, 10 rounds |
|---|---|---|---|
| Non-convex rooms | 0 | **0** | **0** |
| Corners under 90° | 30 % | 26 % | 29 % |
| Rooms over 2:1 | 59 % | 60 % | **38 %** |
| Rooms narrower than 3.2 m | — | 45 % | 9 % |
| Room area, 10th percentile ÷ mean | — | 0.04 | 0.28 |
| Connections without a door-wide wall | 0 % | 60 % | 5 % |
| Dead-end area ÷ mean | below median | 2.8 | 1.7 |
| Direction drift between room centres, median (90th percentile) | 14° (45°) | 27° (64°) | 29° (68°) |

At depth 5 (20 maps), 30 rounds reach 56 % over 2:1 (today 71 %) with 33° median drift (today 22°).

What it shows:
- **The guarantees hold.** Not one room out of about 11,000 was non-convex, and every connection had a wall.
- **Equal bands squeeze badly,** as predicted: the smallest rooms were 0.2 % of the mean at depth 5. Length-feedback rounds fix most of that and make walls door-wide.
- **Roundness improves, but less than the positions-only ceiling.** At depth 3, letting rooms move within all current rules reached 27 % over 2:1 with drift capped at 20°; the cells reached 38 % at 29° drift.
- **The drift comes from the positions, not the bands.** Faces drawn straight around C's positions, before any solve, already drift 26°. C's points sit lopsided in the space their neighbours leave them, so any round cell around them is centred elsewhere.
- **Tethering corners to reference positions doesn't work.** It breaks convexity (a corner is no longer an average of its neighbours), and it doesn't reduce drift.
- **Today's rooms already drift.** Their centres are 14° off the intended directions at depth 3 and 22° at depth 5, even though C keeps its points within 20°. The direction a player perceives (centre to centre, or door to door) was never held to the tolerance.

So the cell construction is the right backbone for guarantees, but it can't create evenness on its own. Its quality follows the room positions, and even, direction-respecting positions remain the unsolved part. The prototype code is not kept.

## What direction is for

Shown the drift numbers, you clarified the purpose of directions. They turn a completely abstract graph into a spatially concrete one, and protect that first realization from impossible geometry. Node orientation can be as flexible as it needs to be, as long as those two goals are met. So drift is not a cost. What has to be kept is the concrete graph C produces (its topology, without crossings), not its angles.

## Second round of prototypes

With directions free, three more throwaway probes ran at depth 3:
- **Rubber-band cells with stronger shaping** (a circular world edge, local length rules, more rounds): no better, and the circular edge was worse.
- **Rubber-band cells with topology updates:** rooms moved by a rubber-band solve on the rooms themselves (so connections can't cross), then re-triangulated. There were no crossings, but no improvement either. The faces of a rubber-band drawing are not round in general, whatever the positions. The cell construction itself caps roundness at about 38 % over 2:1.
- **Neighbour cells with a guard:** rooms moved towards rounder Voronoi cells. A move was refused if it would leave any connection without a door-wide (3.2 m) shared wall, or put two rooms closer than the gap. Directions were not constrained.

| Depth 3 (20 maps) | Today's positions | Free within 20° | **Guarded, no directions** |
|---|---|---|---|
| Rooms over 2:1 | 52 % | 26 % | **2 %** |
| Corners under 60° | 7.8 % | 4.7 % | **0.9 %** |
| Corners under 90° (mostly at the world's edge) | 24 % | 22 % | 16 % |
| Connections without a door-wide wall | 6 of 400 | 45 | **0** |
| Median connection length (gaps) | 1.0 | 1.55 | 1.95 |
| Direction drift, median (90th percentile) | 0° (20°) | 19° (20°) | 28° (61°) |

This is the first layout that meets the requirements: round rooms, no sharp corners away from the edge, and every connection a door-wide wall. It starts from C's drawing, so it keeps C's concrete arrangement. Because it relaxes from there, it is not a fresh layout.

**The catch is the method.** The probe was a greedy search: it tried moves and kept those that improved roundness and stayed valid. That is exactly what [distilled-creativity.md](../distilled-creativity.md) rules out for a product. A shippable version needs the same outcome from a deterministic relaxation (Lloyd's algorithm: each room moves to its cell's centre, for a fixed number of rounds) whose steps are shortened so that every iterate stays valid. Then every intermediate layout is a valid world and the result is reproducible. That is closer to a solver than to generate-and-test, but it is still an iteration whose guard can stall it, which is how the previous flow's relaxation went wrong. It needs your judgment.

Depth 5 was not measured: the search is too slow there.

## Searching is allowed, with bounded guarantees

You answered the question about distilled creativity: at this point you're open to searching, especially if it comes with bounded guarantees. That loosens [distilled-creativity.md](../distilled-creativity.md) for this step, and the doc should be updated when the step is built.

## Deterministic guarded relaxation

The last probe made the search deterministic and bounded. It runs a fixed number of rounds. In each round, rooms in a fixed order try a move to their Voronoi cell's centre, at full length, then a half, a quarter and an eighth. A move is kept only if:
- no connection's shared wall drops below its floor, which is 3.2 m, or the starting wall if that was shorter;
- no two rooms come closer than the gap.

Cells are Voronoi cells inside the world outline, which stays fixed. Every intermediate layout is valid, and the cost is bounded by the number of rounds.

| | Depth 3, today | Depth 3, 5 rounds | Depth 3, 15 rounds | Depth 5, today | Depth 5, 5 rounds | Depth 5, 15 rounds |
|---|---|---|---|---|---|---|
| Rooms over 2:1 | 51 % | 8.3 % | 6.1 % | 65 % | 13 % | 11 % |
| Rooms over 3:1 | 15 % | 0.4 % | 0.2 % | 34 % | 2.0 % | 1.7 % |
| Corners under 60° | 7.7 % | 1.6 % | 1.0 % | 10.7 % | 1.7 % | 1.2 % |
| Corners under 30° | 0.7 % | 0 % | 0 % | 2.4 % | 0.1 % | 0.1 % |
| Corners under 90° (mostly at the world's edge) | 24 % | 17 % | 16 % | 25 % | 14 % | 13 % |
| Non-convex rooms | 0 | 0 | 0 | 0 | 0 | 0 |
| Connection walls under 3.2 m | 35 | 1 | 3 | 7 | 1 | 1 |
| Smallest room ÷ mean (1st percentile) | 0.22 | 0.30 | 0.33 | 0.03 | 0.06 | 0.07 |
| Time per map | — | 2 ms | 8 ms | — | 0.18 s | 0.64 s |

(Depth 3: 100 maps; depth 5: 20 maps. The walls still under 3.2 m started shorter, and the guard kept them from shrinking.)

What it shows:
- **Most of the gain comes in the first few rounds.** After 5, refused moves outnumber kept ones and the numbers barely change.
- **It's fast enough as it stands,** with an O(n²) cell construction that a neighbour search would speed up.
- **Sizes are still uneven at depth 5.** C leaves dense and sparse regions, and Lloyd's algorithm evens them only slowly; one large outer room reached 15× the mean. Even sizes, and larger dead ends (still 0.7–0.9× the mean here), belong to sizing: weighted cells (power diagrams) on the same relaxation.
- **Directions drift** about 20–28° (median), which is acceptable under the new framing.

## Convex atoms, composite rooms

Before planning, you clarified the goal further. Only **atomic** parts need to be convex. Concave shapes made of convex parts are wanted, and concave rooms are fine, even cool, as long as the data knows their convex parts. Almost any realization step should be free to subdivide a node into more nodes to resolve constraints, room nodes included. And the roundness you meant from the hex grids isn't circles. It's organic shapes, convex and concave, with smooth, wavy angles, structured as very low-resolution meshes, like rooms built from a handful of hexes. This is now a principle in [rsp-realization.md](../rsp-realization.md#convex-atoms-composite-shapes).

That reframes the relaxation result. Its Voronoi cells shouldn't be rooms; they should be **atoms**, the hexes of a world without a grid. A room is a cluster of atoms:
- **Subdivide every final node into atoms.** The number of atoms per room is its size: a dead end gets more, a closet one. This is where sizing lives, with no weighted cells needed.
- **Relax all atoms together,** with the guard extended:
  - atoms of one room stay contiguous, so the room stays one piece;
  - each connection keeps a door-wide wall between some atom of each room;
  - atoms stay apart by a minimum spacing.
- **Rooms are unions of atoms,** with wavy, organic outlines, convex or concave. Walls between atoms of the same room build nothing.
- **Higher levels are unions of rooms,** the same way.
- **Elongated rooms become natural:** a hallway is a chain of atoms, and a hall is a blob. Allocation can choose either by how a room's atoms are arranged.

Open points:
- **How atoms are seeded per room:** a small pattern around the room's point, or a recursive split of the node.
- **What atom size means:** probably a fixed size in metres, so atoms are the world's resolution, the way the gap is today.
- **What a junction between rooms becomes:** a chain of atom walls, articulated as a whole.
- **What the guard becomes** once rooms are clusters.

## Atoms prototype

The prototype:
- **Atoms per room:** 5 for a dead end, 4 for a room with four or more connections, and 3 otherwise.
- **World scale:** C's layout and world outline are scaled so that each atom has one hexagon of area.
- **Seeding:** each room's atoms start as a tight cluster at the room's point, so every room starts in one piece.
- **Relaxation:** the guarded rounds from before, over atoms. Each atom aims at its cell's centroid, pulled a quarter of the way towards its room's centre (cohesion).
- **The guard:** a move is refused if it would
  - split a room;
  - shrink a connection's widest atom-to-atom wall below 3.2 m, or below its starting width if that was shorter;
  - bring atoms closer than 0.6 of the spacing, or than they already were.

**Atom size and door width are linked.** A hexagon on a 4 m spacing has 2.3 m edges, so a 3.2 m door wall can't sit on one atom edge. A 6 m spacing (3.5 m edges) fits it. The first run had scattered seeds and the 4 m spacing; it left 771 rooms in pieces and was discarded.

Depth 3, 100 maps, 6 m atoms, cohesion 0.25:

| | Start | 5 rounds | 15 rounds |
|---|---|---|---|
| Atoms over 2:1 | 48 % | 2.5 % | 1.5 % |
| Atom corners under 60° | 8.8 % | 0.9 % | 0.5 % |
| Rooms in pieces | 0 | 0 | 0 |
| Rooms pinched (an atom joined only through a wall under 2 m) | 3 | 29 | 26 |
| Room roundness (4πA/P², median) | 0.68 | 0.70 | 0.72 |
| Concave rooms (area under 95 % of hull) | 5 % | 76 % | 75 % |
| Rooms whose hull is over 2:1 / 3:1 | 50 % / 14 % | 19 % / 0.6 % | 15 % / 0.2 % |
| Connections without a 3.2 m wall | 634 | 244 | 220 |
| Dead-end area ÷ mean (median) | 0.48 | 0.60 | 0.73 |
| Time per map | | 10 ms | 29 ms |

Without cohesion, rooms spread into thin chains: 564 were pinched, and 97 % were concave. Cohesion 0.5 gave rounder but often convex rooms (44 % concave) and less hex-like atoms. A quarter is a good middle.

**At depth 3 it works.** Atoms are hex-like, rooms are wavy blobs, mostly gently concave, and no room is ever split. The connections still short are mostly ones that started short, because the guard only stops walls shrinking; it doesn't grow them.

**At depth 5 it doesn't yet** (10 maps, 15 rounds):
- a third of rooms were pinched;
- 40 % of connections had no door-wide wall;
- atom areas ranged from 0.03 to 12 times the mean.

C's layout at depth 5 is very uneven in density, with crowded clusters and large empty regions, and local relaxation can't move that much area. Dead ends are also still smaller than other rooms, for the same reason: 5 atoms seeded where C left a small room stay small.

So the remaining problem is global density. **Each subtree needs space in proportion to its atoms before atoms are seeded.** That is the earlier idea of sizing feeding distance resolution: C's rubber band stretching for a reason, here atom counts. A first attempt is C's spread target with atom counts in place of leaf counts.

## Density at depth 5

Two follow-ups at depth 5, with 6 m atoms, cohesion 0.25 and 15 rounds (10 maps each):
- **Stretching C's splits** (the spread target) changed nothing. It scales the layout uniformly, so the uneven density survives.
- **Loosening C's direction tolerance** helped a lot. Deep layouts are uneven because C places upper-level splits very far apart to keep the edges crossing them within 20°, leaving voids between tight clusters.

| C's tolerance | 20° | 35° | 50° | 70° |
|---|---|---|---|---|
| Pinched rooms | 857 | 300 | 103 | 46 |
| Connections without a 3.2 m wall | 1,338 | 963 | 740 | 563 |
| Atoms over 2:1 | 8.7 % | 3.4 % | 1.9 % | 1.5 % |
| Rooms whose hull is over 2:1 | 22 % | 19 % | 17 % | 14 % |
| Smallest atoms ÷ mean (10th percentile) | 0.07 | 0.19 | 0.27 | 0.33 |
| Dead-end area ÷ other rooms (medians) | 2.3 | 2.4 | 2.5 | 2.4 |

(About 2,430 rooms and 3,300 connections in each column. Dead ends come out large at depth 5 because they sit at the sparse outside.)

At 70°, depth 5 approaches depth 3 on shape, but about 17 % of connections still lack a door-wide wall and density is still uneven (the largest atoms are 17× the mean). What remains:
- **Doors:** the guard stops walls shrinking but never grows them. Connections need a pull: atoms of connected rooms drawn towards each other until the wall reaches door width.
- **Density:** C's tolerance as a contextual stiffness (deep levels loose), as discussed; possibly a coarse room-level relaxation before seeding atoms.
- **C's guarantees at looser tolerance:** planarity, separations and claims haven't been checked above 20°. Atoms don't need C's claims, but the arrangement should stay free of crossings.

## Long gaps are content, and the hierarchy owns everything

Two refinements of your vision.

**The stretch is room for content.** Long gaps from the rubber band are fine. They are room to fill with interesting content, and the requirement is that the filling is interesting. The flow so far hadn't used that. It treated space as rooms or waste: gaps became mass by default, layouts were tightened, and the last probe loosened C's tolerance to close voids.

**Atoms are subdivisions, not paint.** I first proposed atomizing the world and painting rooms on afterwards. You pointed back to the hierarchy instead. A node subdivided to resolve constraints still is, in one sense, that node: a room node split into several nodes is a complex room. And interpretation is free. So many nodes may be needed in some case that it reads better as two rooms than as one.

Together:
- **Subdivision continues below rooms.** Resolving constraints (size, shape, doors, filling space) subdivides nodes, down to convex atoms at the finest level. Every atom has an ancestry.
- **Voids belong to an ancestor.** The space between two sibling subtrees that the rubber band stretched apart belongs to their parent, as gap claims did. Filling it means that parent gets more children: a hall between two wings belongs to the region above both. A connection's route belongs to the lowest common ancestor of its ends.
- **Grouping is a separate interpretation step.** Which descendants read as one room is decided by patterns over the hierarchy. A room node's eight atoms may become one complex room, or two rooms joined by an opening.
- **"Interesting" lives in the pattern library** for filling and grouping (allocation, F). It covers corridors and chains of small rooms along long routes, halls the route crosses, alcoves, courtyards, pockets, shortcuts, secrets and swollen dead ends. Whatever isn't filled is mass.

**Long, narrow nodes are fine.** You clarified that the complaint about wedges was specific: long, narrow rooms used densely, with their doorways along the long sides rather than at the far ends. A long, narrow node that bridges a gap caused by other constraints is fine, and its doors naturally sit at its ends. So elongation is judged by use, not shape.

## Creative fallbacks

You also relaxed a requirement. "Never fix upstream problems downstream" stays the default, but creative fallback solutions aren't ruled out:
- some steps receive reasonable input and still benefit from fallbacks that guarantee robustness;
- a creative fix can stand in where an upstream solution isn't known yet.

The concern is crutches. So fallbacks are listed in an inventory, [fallbacks.md](../fallbacks.md), and reviewed periodically for upstream replacements. [abstract-to-concrete.md](../abstract-to-concrete.md) says so now.

## Hierarchy-owned atoms prototype

The prototype:
- **Scale:** the layout from D was stretched 2.5× so that the gap (now 10 m) spans about two atoms.
- **Atoms:** a hex lattice at 6 m inside the world outline, evened with three Lloyd rounds.
- **Rooms:** each claimed a cluster of 3–5 atoms near its point, round-robin.
- **Connections:** each claimed the cheapest atom route between its rooms' clusters. Routes avoided other rooms and hugged the straight line.
- **Everything else:** owned by the lowest common ancestor of the two nearest rooms.

Maps were rendered in a private artifact page for review.

| | Depth 3 (50 maps) | Depth 4 (50 maps) |
|---|---|---|
| Atoms per map | 416 | 3,292 |
| Share held by rooms / routes / unfilled space | 26 % / 7 % / 67 % | 9 % / 5 % / 86 % |
| Unfilled regions per map, and their median and largest size (atoms) | 46: 4, up to 81 | 153: 6, up to 711 |
| Unfilled space owned by the deepest level (parents of rooms) | 68 % | 74 % |
| Unfilled space owned above the design | 3 % | 1 % |
| Route length (atoms): median, 90th percentile, longest | 0, 2, 12 | 0, 2, 43 |
| Blocked connections | 0 | 0 |

What it shows:
- **There is plenty of space for content,** most of it unfilled, and it grows with depth: deep layouts stretch the most.
- **Most of it belongs to the deepest groups,** the space between sibling rooms. That is where room patterns (complex rooms, side rooms, alcoves) would fill.
- **Most connections need no route,** because their rooms' clusters touch. The few long routes are the bridging nodes you described, with doors at their ends.
- **How much is unfilled depends on the stretch factor and the atoms per room,** which were picked by hand here. They are levers for density, not fixed facts of the layout.

## Without the lattice

The lattice in that prototype was a shortcut, and it brought back a regular hex grid. You had been using hexes as an example: "hex-like" means the qualities of hex cells (convex, about six neighbours, corners near 120°, no strong elongation), not the grid with its rows, single orientation and single size.

The next probe grew atoms from the hierarchy instead:
- **Room atoms:** each room seeds a small ring of 3–5 atoms around its point, at its own random turn.
- **The rest:** filled outward from the rooms by Poisson-disk sampling (Bridson). The minimum distance at each new atom follows the node that owns its location: 6 m near rooms, 35 % larger per level higher.
- **Relaxation:** two light Lloyd rounds.

Ownership, routes and rendering were as before.

| | Depth 3 (50 maps) | Depth 4 (50 maps) |
|---|---|---|
| Atom neighbours (10th / 50th / 90th percentile) | 4 / 6 / 7 | 5 / 6 / 7 |
| Atom corners under 60° | 0.1 % | 0.0 % |
| Atoms over 2:1 | 0.3 % | 0.1 % |
| Atom size (√area): room atoms, then unfilled space by owner height | 6.7 m; 7.9 to 9.1 m | 6.7 m; 7.8 to 9.4 m |
| Share held by rooms / routes / unfilled space | 44 % / 6 % / 50 % | 18 % / 5 % / 76 % |
| Route steps across a wall narrower than a door (3.2 m) | 7.9 % | 10.3 % |

The atoms are hex-like without a grid, with no rows or shared orientation, and sizes follow the hierarchy. Irregular atoms have some short edges, so about a tenth of route steps cross a wall narrower than a door. Routes, or the atoms along them, will need to respect door width, through a guard or by merging atoms. The size gradient is mild here and is a lever.

## Outcome

The maps were approved, and the atom model was built as stage E's default the same day ([task 0008](../../tasks/0008-rsp-atoms.md), [rsp.md](../rsp.md#atoms-stage-e)): hierarchy-seeded atoms without a lattice, room clusters, routes, and ownership by level. Line-cut claims stay selectable. Next is space allocation (F), where the patterns that fill owned space live.

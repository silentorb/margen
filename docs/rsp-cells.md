# RSP cells

A design for the middle of RSP's flow, written to be proved on paper before any of it is built. [rsp-reasoning.md](rsp-reasoning.md) found that the front of the flow (structure and directions) and the back (junctions to scene) are proved, while the middle (clear paths, turns, reach, atoms) rests on arguments, searches and sweeps. The middle is hard because it keeps continuous things apart from each other in pairs. This design replaces that with **containment**: every node owns a convex cell, a split divides its cell among its children, and a connection is a stretch of side two cells share.

Nothing here is built yet. Each claim is marked **Proved** (an argument on paper, given here), **From the code** (proved here, resting on what the code is checked to do), or **Open**. Nothing rests on sampling.

The scope is the simplest configurations with doors: graph subdivision by Binary, Ternary Open and Ternary Closed splits under a design ([continuum](rsp-reasoning.md#the-continuum-of-configurations) steps 1–2), without turns, reach or wide bending.

## Summary

1. **Every graph RSP makes is planar.** That holds for each level's graph, by induction over splits, in the very order its intended directions give. Proved for every split. At the design level it is argued from the arrangement's rules.
2. **Every split can be made as a cut of a convex cell into convex children**, with every connection on a side the two cells share, by one straight cut (Binary) or three cuts from a point inside (Ternary). Proved, by induction, from four invariants of a cell.
3. **Connections need no routing.** A connection between rooms deep in different subtrees is one stretch of the side made at the split where they part, and it stays whole on both rooms' boundaries all the way down. Proved.
4. **Rooms are one convex piece, and every connection fits once the world is scaled.** Every length condition is "at least a constant", the configuration has every length positive, and one closed-form scale meets them all. Proved. How dense that leaves the world is Open.
5. **The design's rooms get their cells from the same cuts**, under one new rule on designs: a loop with k sides shares at most k − 3 of them with other loops. Proved; the rule is what limits it, not convex cells.
6. **Doors become a requirement with a priority.** A connection is open by default, and only needs a passable opening. A door is one more length condition on one side, never a condition between pairs, and when it doesn't fit it gives way.

## Planarity

A graph's **rotation** at a node is the cyclic order of its edges around it. Here, it is the order of their intended directions. A set of rotations is **planar** when the graph can be drawn without crossings with exactly those orders around every node. Every claim below is about that, the combinatorial order, not about positions.

### The design level

**Argued**, from the [arrangement](rsp.md#arrangement)'s rules. Positions aren't needed, only the order of directions round each room.
- A design graph is made of **blocks**: loop groups, and single connections (branches and joining connections). Blocks meet only at rooms, and they hang from the centre as a tree.
- A loop group is one convex shape whose shared sides are chords that don't cross. The order of its connections round each of its rooms is the order in that convex drawing, so each loop group on its own is planar.
- At a room, a loop group takes one contiguous corner (its loops' corners together, at most 180°) and a branch one direction, all at least 60° apart. So the blocks at a room take disjoint arcs of directions, and no block's edges come between another block's.
- Rotations built from planar blocks that don't interleave at the rooms they share are planar: the blocks can be drawn one by one, each in the angle left free for it at the room where it hangs.
- A joining connection leaves its room in a free direction and is a block of its own (a branch), so the same holds.

What this rests on: that the arrangement really gives each loop group a contiguous corner, and that every direction it chooses is the edge's intended direction. Both are the arrangement's stated rules, and the code is checked against them (`Arcs`, and the requirement tests over random designs). That makes this an argument from those rules, not one re-derived from the code.

### One split

**Proved, from the code** (`graph_subdivision.rs`). A split replaces a parent by two or three children:
- Each exit of the parent goes to the child whose direction is nearest (`assign_exits`).
- The pattern is turned only within its slack (`orient_pattern`, `jitter_rotation`, `aim_rotation`), which never changes where an exit goes.
- Sibling edges take the directions between the children's pattern positions (`sibling_angle`).

**Lemma (contiguous runs).** Each child's exits are one contiguous run of the parent's rotation.

*Proof.* With `n` children at directions `r + 2πk/n`, the directions nearest child `k` form the arc of width `2π/n` centred on it. These arcs partition the circle, in the order of the children. So each child gets the exits in one arc, and arcs are contiguous in cyclic order. Ties go to the lowest index, and since ties fall exactly on the arc boundaries, every exit with one direction goes to one child. Exits at the same direction can only share a child. ∎

**Lemma (sibling edges lie outside, in order).** At every child, its sibling edges point into the part of the circle its own exits don't use, in the order of the children round the pattern.
- *Binary.* With the children at 0 and π, child 0's exits lie within 90° of 0, and its sibling edge points at π. Child 1 mirrors this.
- *Ternary.* With the children at 90°, 210° and 330°, child 0's exits lie in [30°, 150°]. Its sibling edges point at 240° (towards child 1, from the pattern positions) and 300° (towards child 2). Both lie outside its arc, and counter-clockwise after its exits they come in the order child 1, then child 2. That is the order the children come round the pattern after child 0. The other children are the same, turned by 120°.

The pattern's turn moves every direction together, so it changes none of this.

**Theorem (a split keeps the graph planar).** If a level's rotations are planar, so are the next level's, in the order of intended directions.

*Proof.* The split is a **vertex expansion**. Draw the parent's neighbourhood as a small disc. The children sit inside it in pattern order, each joined to the exits on its own arc of the disc's boundary (the first lemma). The sibling edges are a path or a triangle inside the disc. Nothing crosses: each child's exits leave through its own arc, and its sibling edges run inward between the arcs. Every child's order (its exits, then its sibling edges) is the order the second lemma gives, which is the order of its intended directions. Outside the disc nothing changes, and every inherited edge keeps its angle, so the rotation at its other end is unchanged. ∎

**The rest of the split:**
- **Ternary Open** leaves out one sibling edge. Removing an edge keeps rotations planar.
- **Line up** and **jitter** only turn the pattern within its slack. They change no assignment, so neither changes the graph.
- **Edges crossing a high split** are inherited edges like any other. At each level each end is expanded by the theorem, and their angle never changes.
- **Turns** (outside this scope) would subdivide an edge with two nodes. That keeps rotations planar too.

**By induction:** the design's rotations are planar (argued above), and every split keeps them planar (proved). So every level of every world RSP makes is planar, with each node's edges in the order of their intended directions.

This is the combinatorial half of what layout needs. The other half is turning it into cells.

## Cells

A **cell** is a convex polygon. A **window** is a stretch of a cell's side where one connection passes. Between windows the boundary is wall. Each connection is one window. It lies on the boundary of both cells it joins, which sit on opposite sides of it.

### The invariants

Every cell of every level keeps:

1. **Convex:** it is a convex polygon with positive area.
2. **Windows in order:** its windows, in order round its boundary, follow its node's rotation.
3. **At most one window per side.**
4. **Positive lengths:** every window, and every stretch of wall between two windows, has positive length.

At the start, the world is one cell with no windows. Invariant 3 is the one that makes splits always possible. Its use comes from one fact:

**Fact (a corner in every gap).** On a cell that keeps invariant 3, the wall between two neighbouring windows contains at least one corner. They lie on different sides, so the boundary between them turns.

### Binary: one straight cut

The parent's windows fall into two contiguous runs, one per child (the first lemma; one run may be empty). Between the runs there are two stretches of wall.

**Lemma.** A straight cut with one end in each of those stretches gives two children that keep all four invariants. Such a cut always exists, and the sibling connection is a window on the cut.

*Proof.*
- **Two convex children.** A straight line cuts a convex polygon into two convex polygons. Each has positive area provided the cut's ends are not on the same side.
- **The ends can be on different sides.** If both runs have windows, each stretch contains a corner (the fact above), so each touches two sides. Choose one end on one of the first stretch's sides, and the other on a side of the second stretch that isn't the first end's side. If a run is empty, the remaining wall stretch still touches at least two sides when there are any windows, and when there are none every point is free.
- **Each window stays whole on one child.** Each run's windows lie on the boundary between the cut's ends on its side, and the cut ends only in wall.
- **Windows in order.** A child's boundary is its run, in the parent's order, then the cut. Its rotation is its exits, then its sibling edge, which points away from them (the sibling lemma). These match.
- **One window per side.** Every side of a child is part of a side of the parent, so it has at most the one window that side had, or it is the cut, which has exactly one, the sibling connection.
- **Positive lengths.** The cut has positive length, so its window can have positive length with wall on both sides of it. The parent's windows and walls are unchanged, apart from walls shortened at the cut's ends, which stay positive since the cut ends inside them. ∎

### Ternary: three cuts from a point inside

There are three runs (some may be empty), and three stretches of wall between them. Choose a point `p₁`, `p₂`, `p₃` in each, not all on one side of the cell, and a point `c` inside the triangle they make. The three cuts run from `c` to each `pᵢ`.

**Lemma.** The three children keep all four invariants, and such points always exist. In Ternary Closed every pair of children shares a cut, with its window. In Ternary Open, the dropped pair still shares a cut, with no window, only wall.

*Proof.*
- **The points exist.** Every stretch of wall touches at least two sides:
  - a stretch between two windows contains a corner (the fact above);
  - a stretch running from the only window round to itself touches every other side;
  - with no windows, any points will do.

  So in every case two of the points can be put inside two different sides, away from corners. A convex polygon's different sides are never in line. So the line through those two points meets the boundary only at them, the third point is off it, and the triangle has positive area. When a run is empty, two of the points share a stretch, which the argument allows.
- **Convex.** With `c` strictly inside the triangle, every angle at `c` between two cuts is under 180°. Each child is the parent cut down to such a wedge: two convex sets, so convex. Each contains a triangle `c pᵢ pⱼ` of positive area.
- **Windows in order and one per side.** Each child's boundary is its run, then its two cuts, each shared with one sibling, in pattern order (the sibling lemma for Ternary). Each cut is a new side with one window (none for the dropped pair in Ternary Open). Every other side is part of one of the parent's.
- **Positive lengths:** as for Binary. ∎

Every split is one of these, so **by induction every cell of every level keeps all four invariants.**

### Connections need no routing

A connection between two rooms deep in different subtrees is a sibling edge where their ancestors part. Its window is placed on that split's cut. From then on:
- At every later split on either side, the cuts end only in wall. So the window stays whole, on the boundary of the child that inherits the connection. Which child that is, is exactly the child `assign_exits` gives it, because each child's boundary carries exactly its own run.
- At the bottom, it is on the boundaries of both rooms. They are on opposite sides of the same stretch, so they share it.

The connection reaches its rooms by **containment**: no path, no clearance and no route are needed. Each side is cut independently, and neither side's cuts can cross the other, since each is inside its own cell.

### Cells for the design's rooms

The design's rooms get their cells from the same two cuts, so the four invariants hold for every design room before graph subdivision starts. That needs one new rule on designs.

**The rule: a loop with k sides shares at most k − 3 of them with other loops.** A triangle shares none, a square one, a pentagon two. A loop that would share more gives way as it enters, like a loop group that wouldn't make one convex shape. This is a new conflict, to be added to the [design conflicts](rsp.md#designs) when cells are built. All seven sample designs keep it. In `loops`, each square shares one side, and the triangle shares only room 5.

**The construction** has three steps:

1. **Collapse every shared side.** Each side two loops share is merged into one room, from its two ends. The design becomes a tree of single loops and branches meeting at rooms.
2. **Build that tree from the centre outward.** The world starts as the centre room's cell, with no windows. Each block hanging from a room `v` is cut from `v`'s cell, in the stretch of wall where the block's directions fall among `v`'s windows:
   - a **branch**: one straight cut, where the new room's run is empty (the Binary lemma);
   - a **loop of k rooms**: three cuts from a point inside, where `v` keeps every window and both new rooms' runs are empty (the Ternary lemma). Then k − 3 straight cuts follow, each splitting a room of the loop that has two windows into two rooms with one window each (the Binary lemma, with both runs non-empty). Each such cut lengthens the loop by one.
3. **Split the merged rooms back, in reverse order.** Each is one straight cut, which gives each end its own connections and puts the shared side's window on the cut. Both runs are non-empty, since every room of a loop has at least two connections (the Binary lemma).

**Proved:**
- **Each step is one of the two cuts,** so every cell keeps the four invariants.
- **Order.** A collapse merges a room's neighbours as two contiguous runs, in the order the planar arrangement gives ([planarity](#the-design-level)), and splitting the room back gives the same runs. So the windows round each room stay in the order of its connections' directions.
- **No two connections between one pair of rooms.** Two convex cells can share only one side, so this has to hold. Collapsing a shared side would join two connections into one pair only if both of its ends have a common neighbour, which in a loop group means a triangle on that side. With the rule, a loop with c shared sides still has k − c ≥ 3 sides once all of them are collapsed. So while one of its shared sides is still uncollapsed, it has at least four, and it is never a triangle on a shared side.
- **Each collapse leaves single loops.** A loop group's graph stays outerplanar under collapsing, where every triangle is a loop of its own. Once every shared side is collapsed, the loops meet only at rooms.

**What the rule limits.** It limits the construction, not what convex cells can represent. A strip of three squares, or a triangle on the side of a square, can be drawn as convex cells with one connection per side, as two rows of rectangles for instance. But neither can be built one room at a time. Building them would mean cutting between groups of rooms, whose cells, until the build is finished, have several connections on one side. Three ways round this were explored, and none is proved:
- **A rule based on directions in place of one connection per side.** It requires every connection's direction to be within 90° of its side's outward direction, turning with the sides round the boundary. It keeps both cuts possible, which is proved. But a new cut can't always keep it for its own connection: there are cells where every cut separating the two children faces more than 90° away from the direction between them. Tightening the bound makes this more common.
- **Voronoi cells of the arranged design rooms.** These are convex, with one neighbour per side and in order, whenever no other room lies inside the circle whose diameter is a connection. Within a loop of regular sides that is proved. Across a design it is a condition between pairs of rooms, which scaling doesn't change, and nothing in the arrangement keeps it.
- **A loop group's cells built from its own drawing:** cuts from each loop's centre to its sides' midpoints, continued outward at right angles. Each cell is then convex and each connection its own side. But an outer room is left only the region between its two outward cuts, while its other blocks may leave it as little as 60° from the group. Fitting the two together isn't proved.

### Directions

The intended directions decide everything combinatorial: which child gets each exit, and the order of windows round every cell. The cells keep that order exactly.

The geometric angle is a preference. Among the cut points that keep the invariants, layout prefers the cuts the pattern's own directions would give, such as the cut perpendicular to a Binary pattern, or cuts along the edges of a Ternary pattern's arcs. Layout chooses among options already known to work, so this is a search over valid choices, not trial and error.

At the design level, a direction requirement can still decide its cut: a Binary design region whose connection points east is cut perpendicular to east, and its two children lie on either side. Below the design, no condition depends on angles. This is the main change of meaning: below the design, directions become order, not angles. **Open:** how far within its preference a cut can be guaranteed to stay. A bound would need lengths, which come next.

## Sizes

Everything so far is relative: sides, which side each window is on, order, and points between other points. Absolute lengths come last.

**Scaling.** Every absolute condition says that some length is at least a constant:
- a door's side is at least the door's width plus a wall piece at each end;
- an open connection's side is at least a passable width;
- a room's sides are at least a minimum, if one is wanted.

The construction gives every length positive (invariant 4). Scaling the whole world by `s` multiplies every length by `s` and keeps every invariant. So `s = max(required / actual)` over the finitely many conditions meets them all.

**Proved:** every configuration can be made to fit, by one closed-form factor, with no search and nothing sampled.

**What scaling doesn't fix:**
- **Density.** One short side scales the whole world. Better is to give each cell the length its own windows need, from the bottom up: with one window per side, each side's need is a single number. A cell's minimum size then follows from its sides' needs and its corners. **Open:** a closed form for that, and how a parent's cuts are placed to give each child its share.
- **Shape.** Angles don't change with scale. A cell with a very sharp corner stays sharp. Choosing cut points so that no corner is sharper than a bound would be a rule on where cuts go. **Open:** a bound that can always be kept. The cell's corner angles are known exactly when each cut is chosen, so this is a condition on the choice, not one checked afterwards.

## Rooms and doors

**Rooms.** At the bottom, a room is its leaf cell: one convex piece, by construction. It needs no atoms for that, and its floor is one convex prism. Junctions take the shared sides by provenance, as now. A room's walls are its sides apart from its windows. Two neighbouring rooms with no connection between them share only wall.

**Concave rooms.** As set out so far, every room is convex. Today's rooms can be concave, since a room is a union of convex atoms: wedges round its point, and chains along its reach. Cells can bring that back without changing any proof, because every proof is about cells, not rooms:
- **A room is a group of cells with one owner.** Each cell keeps the four invariants, and only the label saying which room owns it changes. An L-shaped room, for example, is two cells.
- **Its convex hull is already in the tree.** Cells are nested, so the lowest cell that contains all of a room's cells is convex and contains its hull. The room is concave where that cell's other descendants belong to other rooms.
- **Downstream already handles it.** Junctions skip walls between atoms of one owner, and articulation gives those walls no inset. Leaf cells handed on as atoms with one room owner read as one space.

**Open:** where concave rooms come from. Two ways fit the model:
- **A room that owns a subtree.** A node above the bottom is the room, and its descendants' cells are its parts. Deciding which node is the room becomes a choice in layout.
- **Open connections that take a whole side.** Two cells joined along all of their shared side read as one space, even when they are two rooms. This is the same open question as how wide an open connection should be.

Which shapes are worth aiming for is a design choice, not a proof obligation.

**Connections are open by default.** Today every connection has a 3.2 m door. Those doors are what set the clearance angles, atom spacing and much of the gap. Here an **open** connection is a wide opening in the side two rooms share, at least passable width and as much of the side as the design wants. It always fits once the world is scaled.

**Doors by priority.** A **door** is a requirement with a priority, like the others in a design.
- Designs mark the key places where a door matters (a high priority). Elsewhere a door is a low priority, a nice-to-have.
- A door's condition is a single length on a single side: at least its width plus a wall piece at each end. With one window per side, nothing else shares that side, so **a door never interacts with another door, or with anything apart from its own side.**
- Doors of high priority count in the sizes: they make their cells grow (or count in the scale).
- A door of low priority is kept wherever its side is already long enough. Otherwise it gives way to an open connection, by the same rule as every other requirement. That is a requirement giving way, not a fallback.
- **Doors everywhere**, where every door has a high priority, stays available as the hardest step and as a stress test. Even then it is only one length condition per side.

**Open:** how wide an open connection's opening should be, from a passable minimum up to the whole side, and whether that is a choice of the design.

## What this replaces, and what it defers

**Replaced, within this scope:**

| Today | In cells |
|---|---|
| Separations and spacings | Containment: children divide their parent's cell |
| Clear paths, and the door fit's angles and atom spacing | Windows: a connection is a stretch of a shared side |
| Passages, routes and the atom fill | A room is its cell, and a connection is its window |
| "A clear spacing always exists" (argued) | Every split always has valid cuts (proved) |
| The clear-path search, and the Poisson fill | Scaling by a closed-form factor |
| Node positions as the main output | Cells as the output; a room's point (for example, its centroid) is derived from its cell |

**Unchanged:** designs and their requirements (with one new conflict, the [loop rule](#cells-for-the-designs-rooms)), the arrangement, graph subdivision's patterns and assignment, priorities and the order regions split in, junctions, articulation and the scene.

**Deferred:**
- **Loop groups beyond the rule** (a strip of squares, a triangle on a square's side). See [what the rule limits](#cells-for-the-designs-rooms). **Open.**
- **Reach:** would become a cell's minimum extent per side, as a length condition. **Open.**
- **Turns:** not needed. A connection never has to bend round anything, because it doesn't travel.
- **Wide bending:** has no meaning here. Directions decide order, not angles.
- **Owned space:** cells of high-level regions are divided completely, so nothing is left over. If solid space is still wanted, it would come from a choice, such as leaving a child as mass. **Open.**
- **Density and shape:** see [Sizes](#sizes).

## Proof obligations, and their tests

Each step of the arguments above is one obligation. When this is built, each gets a test of one case, checking that the code does what the argument says, not a sweep standing in for the argument:
- `assign_exits` gives contiguous runs, and the pattern's turn never changes them. Partly tested today.
- Sibling angles lie outside each child's arc, in pattern order, for Binary and Ternary.
- A Binary cut between two runs keeps the four invariants. One case per kind of run: both full, one empty, no windows.
- A Ternary cut keeps them. One case for each count of empty runs.
- A window placed at a split is whole on both leaves at the bottom.
- The scale factor meets every condition.
- A low-priority door that doesn't fit gives way to an open connection.
- A loop that would share more than k − 3 sides gives way.
- Collapsing the shared sides of `loops` gives single loops, and splitting them back gives its connections, in order.

A small smoke sweep over sample designs stays, to catch wiring mistakes, not to establish truths.

## Continuum

Read against [the continuum](rsp-reasoning.md#the-continuum-of-configurations):
- **Step 1, with doors:** Binary and Ternary splits, open connections, and doors of high priority. Playable and proved, which today's step 1 isn't.
- **Step 2:** design loops (within the rule) and directions. Proved.
- **Later steps:** reach as minimum extents, density, and shape bounds, each added as its own length or angle condition, which keeps each a local, single-side or single-cell condition.

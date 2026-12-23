# RSP reasoning

How each of RSP's guarantees is justified today, which features make them hard to reason about, and directions for making the whole flow provable on paper. It is a design document for deciding what to restructure next. It records and proposes; it decides nothing.

## The principle

**Margen's algorithms should be provable on paper, without running them.** That a world is sound (rooms in one piece, doors door-wide, nothing overlapping, layout always finishing) should follow from an argument anyone can check by reading. Tests then check that the code matches the argument; they don't establish that the argument is true.

When a guarantee needs sweeps to be believed, or needs a new argument every time a feature is added, the design is too tangled. This is the same warning sign as needing to measure ([flexible-settings.md](flexible-settings.md)).

**Every feature and requirement is open to re-evaluation.** When a feature brings chaos into the flow, removing it or cutting it back may be better than defending it upstream. The **continuum of configurations** runs from a simple configuration that is easy to reason about, through steps that each add one feature, to the full flow ([below](#the-continuum-of-configurations)).

## Kinds of justification

| Kind | Meaning | Example |
|---|---|---|
| **Proved** | A complete argument from the construction | Junctions cover each owner's boundary, because they are derived from atom walls by provenance |
| **Argued** | An argument on paper that covers the cases, but informally: no case is known to fail, though not every one is written out | A clear spacing exists for straight edges |
| **Formula, evaluated** | A closed form exists, but that it holds over the settings is shown by evaluating it | The door angle across door widths |
| **Search** | The result is whatever an algorithm finds; that it is right rests on the search, not on a formula | The clear spacing, found by stepping |
| **Sampled** | The argument has a known gap, and sweeps stand in for it | A path keeping clear of its own room |

Search is allowed in margen ([trial and error, not search](distilled-creativity.md)), but a searched result is harder to reason about than a constructed one, so the map marks it.

## The map

Every guarantee RSP's docs claim, stage by stage, with how it is justified today and what checks it.

| Stage | Guarantee | Today | Check |
|---|---|---|---|
| [Designs](rsp.md#designs) | A requirement that conflicts with stronger ones gives way as it enters; every other one holds | Proved: each conflict is a local rule checked on entry | Random designs |
| [Arrangement](rsp.md#arrangement) | Every choice fits round its room (`Arcs`, worked up from the outermost rooms, chosen from the centre out) | Proved | Random designs |
| [Arrangement](rsp.md#arrangement) | A part nothing joins can always be joined | Proved: in any direction, the room furthest out has it free | Random designs |
| [Graph subdivision](rsp.md#graph-subdivision) | Each exit goes to the child closest to it, and the bounded turn never changes which | Proved: closed form (largest gap, slack) | `validate_priorities` |
| [Graph subdivision](rsp.md#graph-subdivision) | Inherited directions never drift | Proved | Drift test |
| [Separations](rsp.md#separations) | Complete, one per child pair, and consistent with every edge's angle | Proved | Exact angle test |
| [Spacings](rsp.md#spacings) | Every bound is finite, so layout always finishes | Proved: the denominators are positive | `validate_placement` |
| [Spacings](rsp.md#spacings) | Each split's spacing is the smallest the bounds allow | Proved for the closed-form bounds (the largest lower bound); with clear paths, as small as the search finds | The 1% shrink test |
| [Clear paths](rsp.md#clear-paths) | A clear spacing exists when every edge runs straight | Argued: exits leave from their closest child, keep 60° apart, and edges approach their intended direction as children part | `validate_clear_paths` |
| [Clear paths](rsp.md#clear-paths) | A clear spacing exists when several edges turn at one split | Sampled. Layout still finishes, because a choice of turns that never clears isn't used, and all-straight always clears | `every_setting_keeps_paths_clear` |
| [Clear paths](rsp.md#clear-paths) | The clear spacing itself | Search: stepping up from the closed-form bounds, then narrowing (a listed [provisional method](fallbacks.md)) | `validate_clear_paths` |
| [Turns](rsp.md#turns) | The chosen turns give the smallest spacing | Search over every choice at a split; greedy, one at a time, at a design region | — |
| [Clear paths](rsp.md#clear-paths) (door fit) | Two legs meeting at the door's angle keep both their doors | Formula, evaluated: `RspDoorFit::angle` is a closed form, and that it clears every door is evaluated across door widths | `every_door_up_to_the_widest_fits`, `legs_at_the_smallest_angle_keep_their_doors` |
| [Reach](rsp.md#reach) | A region reaches at least as far as its arms | Proved: arms pass down at full length | `any_design_with_reach_lays_out` |
| [Reach](rsp.md#reach) | Reach doesn't stop a clear spacing existing | Argued: a reach is a minimum, so parting children still clears | Random reach designs |
| [Reach](rsp.md#reach) | A path keeps clear of its own room away from where it starts | Sampled. A path skips every point of its own room; the argument covers atoms inside a convex outline and the room's other paths, but not outlines that bend in at the room's point | `reach_fills_with_atoms` |
| [Atoms](rsp.md#atoms) | The atoms are convex and tile the world | Proved: clipped Voronoi cells. Edges of rounding length are merged (a listed numeric fallback) | `validate_atoms` |
| [Atoms](rsp.md#atoms) | No passage cuts another's doors | Argued from clear paths and the door fit | `validate_atoms` |
| [Atoms](rsp.md#atoms) | Every room is one piece | Argued for rooms whose paths all leave their point (hubs and chains); sampled where reach meets clearance | `validate_atoms` (`RoomSplit`) |
| [Atoms](rsp.md#atoms) | The fill | Search: Poisson sampling with rejection, and relaxation moves skipped when they would break a rule (a listed [provisional method](fallbacks.md)) | `validate_atoms` |
| [Junctions](rsp.md#junctions) | Each owner's boundary is covered exactly; every final constraint is realized; parents are right | Proved: matched by provenance, never by geometry; one weld allowance for rounding | `validate_junctions` |
| [Articulation](rsp.md#articulation-baseline) | Forms and floors don't overlap, and the room-side shell is closed | Proved: walls and posts partition the rims | `validate_articulation` |
| [Articulation](rsp.md#articulation-baseline) | Every connection gets its opening | Sampled: a wall with no length left is a reported failure (`NoRoomForOpening`); short junctions merge into corners (a listed fallback) | The realization sweep |
| [Scene](rsp.md#baseline-modules-and-scene) | Every mesh is closed, and every module stays in its contract | Proved: convex prisms; the contract is checked and violations are reported | `validate_scene` |

**The pattern.** The front of the flow (designs, arrangement, subdivision, separations and the closed-form spacings) is proved, and so is the back (junctions, articulation's shell, the scene). The middle is where proof gives way to argument, search and sampling: clear paths, turns, reach and atoms. That is where continuous things (points and the paths between them) must keep apart from everything else, so each guarantee there is a pairwise condition over everything in a region. Every feature that changes where a path runs or what it must avoid (bending, turns, reach) adds cases to all of them at once.

## Directions for the middle

These are principles, each with what it would replace. [rsp-cells.md](rsp-cells.md) designs the first of them, cells and containment, for the simplest configurations with doors, with its proofs.

- **Induction over splits.** State a few invariants that hold for a region, and show that one split keeps them in its children. The split tree then carries the proof to every depth, and no depth sweep is needed to believe it.
- **Cells and containment, not points and clearance.** Every node owns a convex cell, and its children's cells divide it exactly. Things in different cells can't cross or crowd each other, by containment alone, so the pairwise "keeps half a gap from everything" conditions go away. This is the relative BSP that separations already are, given sides.
- **Doors as reserved windows** on the side two cells share. A door is wide when that side is long enough: one length condition, not a distance argument about atoms.
- **Atoms that subdivide each room's cell,** not Voronoi cells around sampled points. A room is one piece because its atoms divide its own cell. A door is door-wide because it is cut from a shared side.
- **Closed-form, conservative sizes** rather than the smallest that works. "The spacing is the sum of these worst cases" is provable; "the smallest spacing that clears" needs search. If density suffers, a later tightening step that provably keeps the invariants can recover it.
- **Finite choices where possible:** fixed direction sets (intended directions are already multiples of 60° in patterns and the arrangement) and lengths in whole steps. Conditions then become case analyses, with exact arithmetic where decisions are made.
- **Tests per proof obligation:** each guarantee gets a test for each step of its argument, checking that the code does what the argument says, plus small smoke sweeps. Sweeps stop standing in for proofs, which also keeps the suite fast.

All of this keeps RSP's relative principle. A cell can stay abstract (its sides, what it is next to, their order, which side a door sits on) until late, and get its sizes from closed forms at the end.

## Features rated

Each feature is rated on three things:
- **Comprehension:** how easily it can be understood and argued about on its own.
- **Integration:** whether it stays within its stage, or reaches into neighbouring ones. The second kind has effects that multiply when combined with other features.
- **Justification:** the kinds from [the map](#the-map).

Ordered from simplest to hardest:

| # | Feature | Comprehension | Integration | Justification |
|---|---|---|---|---|
| 1 | Graph subdivision by pattern (Binary, Ternary Open), inherited directions, separations | Easy | Local: each split reads only its own exits | Proved |
| 2 | Closed-form spacings (separations and edge-direction bounds) | Easy | Local per split | Proved |
| 3 | Absolute scale; owned space; junctions; scene | Easy | Local: derived from what comes before, by provenance | Proved |
| 4 | Priority from the design, and the off-route factor | Easy | Feeds edge tolerance, and the order regions split in | Proved (its rules are checked) |
| 5 | Design requirements (rooms, connections, directions), conflicts, arrangement by `Arcs`, joining | Medium | Local to the design level | Proved |
| 6 | Loops: Ternary Closed in subdivision, and loop groups in designs (one convex shape of regular loops) | Medium | Design level and edges; in subdivision, a closed child loop gives a region more crossing edges | Proved for the shapes; adds cases to clear paths |
| 7 | Articulation (baseline) | Medium | Local; one listed fallback | Proved closed; openings sampled |
| 8 | Door fit (`RspDoorFit`) | Medium | **Cross-cutting:** the door's width sets the angle between legs, atom spacing along paths, and every clearance | Formula, evaluated |
| 9 | Clear paths (straight edges) | Hard | **Global:** pairwise over every path, way out and node of a region | Argued, found by search |
| 10 | Atoms: passage chains, hubs, fill, relaxation | Hard | Depends on clear paths' distances for doors, and on reach for rooms | Argued, search and sampled |
| 11 | Wide bending for low-priority edges (tolerance up to 60°) | Easy on its own | **Cross-cutting:** a bent edge is what makes paths come close to other nodes, so it drives clear paths and the door angle | Proved for the bounds; its effect lands in clear paths |
| 12 | Turns (two added nodes per turning edge; choices compared) | Hard | **Combinatorial**, and bound up with clear paths | Search; sampled when several turn |
| 13 | Reach (arms, passing down, outlines, today's sizes as arms, design requests) | Hard | **Cross-cutting:** separations, clear paths, turns and atoms all count arms; one exemption for a room's own points | Argued in part; sampled for a room's own paths |

**What the order shows:**
- Features 1–7 each stay within their stage. They could be added in any order and stay easy to argue about.
- Features 8–10 are the one hard step the flow can't do without. Any playable world needs doors, so it needs clear paths and atoms. Today that step is a pairwise clearance model, which is why it is hard; under [cells and containment](#directions-for-the-middle) it could move up the list.
- Features 11–13 each make the hard step harder, and they compound: a bent edge, a turn and a long arm can all meet at one room.

### The continuum of configurations

The order above, read as configurations, each adding one step:

| Step | Configuration | What it adds | Provable today? |
|---|---|---|---|
| 1 | One room, or start and end; Binary and Ternary Open splits only; strict directions (`off_route_priority = 1`); no turns; no reach | The backbone | Yes, but with `turns = false` nothing keeps paths clear, so doors may not fit: today there is no provable configuration with doors |
| 2 | + Ternary Closed loops; + design loops and directions | Richer graphs | Yes for the structure |
| 3 | + clear paths, door fit and atoms (straight edges) | Doors and rooms that work | Argued, by search |
| 4 | + wide bending | Denser worlds (301 rather than 384 m² per room at depth 3) | As step 3, with more cases |
| 5 | + turns | Fewer stretched layouts | Sampled when several edges turn |
| 6 | + reach: today's sizes as short arms | Rooms that can't be cut short | Argued |
| 7 | + reach: long arms and arms toward connections | Sizes in designs | Sampled |

Today the switches for this continuum are scattered: `turns`, `off_route_priority`, `loop_weight`, the direction counts, and the sample designs. They don't yet line up with these steps. Step 1 also shows the main gap: doors only arrive with the hard step.

## Candidates to simplify or remove

These come from the bottom of the order. For each, what removing or cutting it back would cost and what it would simplify.

| Candidate | Cost | Gain |
|---|---|---|
| **Reach, cut back to short arms** (today's sizes only; no long arms, no arms toward connections) | Designs can't ask for size (the `sizes` design goes); size in designs waits for the cells model, where reach could be a cell's minimum extent per side | Every path leaves its room's point again, so the own-room case, the exemption and `LONG_ARM` go; a room's atoms all lie on legs from its point |
| **Reach, removed** | As above, and rooms are no longer reserved, so a passing path can cut a room short again (the "fewer atoms" fallback would return) | Arms leave separations, clear paths, turns and atoms entirely |
| **Wide bending** (tolerance of weak edges back toward 20°) | Worlds spread out: about 384 rather than 301 m² per room at depth 3, more added nodes | Paths stay nearer their intended directions, so fewer near-misses; this simplifies the arguments less than the other candidates, since clear paths stay pairwise |
| **Turns** (as a mechanism; the need for regular nodes on hard links stays) | Layouts stretch where an edge's ends sit far sideways inside their subtrees | The combinatorial choice and its informal case go; a node added on a long link could come from subdivision instead, as a regular node, before distances |
| **The clear-path search** | Work: each condition solved for the spacing directly (where they change are roots of low-degree polynomials), or a conservative closed form | The search goes; the spacing becomes a formula |
| **The sampled atom fill** | Work: a constructive fill, or a subdivision of each room's cell | The fill becomes constructed; with cells, one piece and door-wide follow from the subdivision |
| **A door on every connection** (doors become a requirement with a priority; connections are open by default) | Fewer doors, except where designs ask for them, which is what games want anyway | Where a connection is open, the door fit's angles and atom spacing don't apply, so clear paths and atoms have fewer and looser conditions; in cells, a door is one length condition on one side ([rsp-cells.md](rsp-cells.md#rooms-and-doors)) |

## Open questions

- **Routing through cells.** A connection crossing a high split enters a child's cell through a window and must reach its room further down. How it is routed through the cells below, without crossing other routes, is the hard part of the cells model. Passing it down as a window on each child's side, as exits pass down today, is the likely start. [rsp-cells.md](rsp-cells.md#connections-need-no-routing) shows that this needs no routing at all: the window stays whole down to both rooms.
- **Reach in cells.** Does reach become a cell's minimum extent per side?
- **Turns.** Do they survive as a mechanism, or become regular nodes made in subdivision?
- **Density.** How much do conservative closed-form sizes cost, and can a provable tightening step win it back?
- **Doors from the start.** Should the simplest configuration already have doors, so that every step of the continuum is a playable world? In cells, step 1 has them ([rsp-cells.md](rsp-cells.md#continuum)).

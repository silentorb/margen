# RSP skinning

> **Out of the build.** This describes skinning on the [previous RSP flow](rsp-flow.md#previous-flow-removed): it reads that flow's convex cells, room radii and metric layout, which were removed. `crates/margen_rsp_skinning` is kept as source only (excluded from the workspace; it does not compile), and its C ABI and margen-godot node (`MargenRspWorldMesh`) are gone. It stays as reference until skinning is rebuilt on the new flow (stages H–K in [rsp-flow.md](rsp-flow.md)), following the direction in [rsp-realization.md](rsp-realization.md).

`margen_rsp_skinning` turns a laid-out RSP layer ([rsp.md](rsp.md)) into floor slabs enclosed by walls and ceilings:

- every node becomes a **room**: a low-poly cylinder, flat on top, with the radius it rolled at creation ([rsp.md](rsp.md#room-radii-and-weighted-leaf-splits));
- every constraint becomes a **pathway** of width `w`, attached to a room side that faces it;
- connected rooms that end up close together merge into one **composite room**: their pathway becomes a wide **neck** that is part of the floor (see [Composite rooms](#composite-rooms)).

Floors have depth and all tops are at z = 0. Every piece is enclosed by an inward-facing shell of walls and a ceiling (see [Enclosure](#enclosure)).

The RSP proof covers zero-width edge drawings only. Real floors need margins the plain layout does not have:

- pathways can leave a node only 5° apart;
- a doorway can sit 4 units from its node while nodes are 60 apart;
- doorways can sit right at cell corners.

Skinning therefore fits the footprints into the partition with explicit margins, so they are overlap-free **by construction**. It returns an error when no fit exists.

## Pipeline

These are steps 4–7 of the RSP flow ([rsp-flow.md](rsp-flow.md)).

1. **`center_rooms`** moves each node point to the centre of the largest circle inscribed in its cell.
   - That point is strictly inside the cell, so every partition invariant still holds.
   - This gives each room the most space its cell allows. It cuts the scale needed at depth 3 from a median of about 4.4 to about 1.
2. **`fit_floor_plan`** finds a uniform scale `s ≥ 1` and builds the footprints at that scale (see below). It runs twice when rooms merge into composites.
3. **`assign_skinners`** picks a skinner per floor piece. This is the delegation seam for region- or biome-specific meshing. Today every piece gets `RspPieceSkinner::Slab`, with an enclosure at `ceiling_height` unless the debug settings turn it off.
4. **`skin_floor_plan`** emits triangles: one `RspMeshPiece` range per surface (`Floor`, then `Wall` and `Ceiling`) of every floor piece.

`skin_rsp_layer(layer, config, debug)` runs all four. `validate_floor_plan` independently re-checks the result with separating-axis tests.

## Construction at a fixed scale

Inputs: convex counter-clockwise cells `C_v` with disjoint interiors, node points `x_v` strictly inside them, rolled radii `r_v`, and one doorway per constraint on the wall its two cells share. Each realised constraint `e` has a door width `w_e`: `w` for a pathway, wider for a neck. All lengths below are at scale `s`, except the radii, which are absolute.

1. **Shared walls.**
   - Two cells with disjoint interiors meet in a convex set, so their shared wall `S_ab` is one segment.
   - It is found from the existing doorway: take the edge line both cells have there, clip it to each cell, and intersect the two intervals.
   - If the cells only touch at a point → `NoSharedWall`.
2. **Door slots.**
   - The `k` constraints between one cell pair split `S_ab` into `k` equal slots, ordered by their old doorways.
   - Each constraint's **door** `D_e` is the middle `w_e` of its slot.
   - Requires: slot length ≥ `w_e + 2·gap` (`SlotTooShort`).
   - The door centre becomes the new doorway and is inserted as a collinear vertex of both cells. The RSP invariants still hold, so `validate_rsp_embedding` passes on the fitted layer.
3. **Sectors.**
   - Seen from `x_v`, each door covers an angular interval around its centre direction `θ_e`. Those directions are distinct, because a ray from an interior point leaves a convex cell exactly once.
   - The circle is cut at the middle of each gap between consecutive doors. `angular_gap / 2` is kept free on each side of a cut.
   - Requires: every gap ≥ `angular_gap` (`DoorsTooClose`).
   - A node with one exit gets the whole circle.
4. **Room radius.**
   - A side of width `w_e` on a circle of radius `R` spans `2α_e`, with `α_e = asin(w_e / 2R)`.
   - `R_req` is the smallest radius ≥ `0.51·w` whose side `w_e` fits each exit's sector.
   - `R = max(R_req, min(r_v, d_v − gap))`, where `d_v` is the distance from `x_v` to the cell boundary. A room keeps its rolled radius unless its cell is too thin for it, and grows only where its exits crowd it.
   - Requires: `R + gap ≤ d_v` (`RoomTooLarge`), i.e. `R_req` fits.
5. **Faces.**
   - Each exit gets the chord `φ_e ± α_e` of the room circle, where `φ_e` is `θ_e` clamped so the chord stays inside its sector.
   - That chord is exactly `w_e` wide and perpendicular to `φ_e`.
   - Requires: both door ends lie at least `gap` beyond the chord's line (`DoorBehindFace`).
   - Requires: the angular hull of chord and door is narrower than π (`WedgeTooWide`).
6. **Room polygon.** Face chords, with arc points filling each gap at least every `2π / target_sides`. There is no cap on the vertex count. All vertices lie on one circle, so the polygon is convex. A node with no exits is a regular `target_sides`-gon.
7. **Half-pathways.** `Q = conv(face ∪ door)`: the quad from the room side to the door. The two halves of a pathway meet at its door.

## Why footprints cannot overlap

All pieces are convex.

- **Containment.**
  - The room lies inside the interior of its cell, because `R + gap ≤ d_v`.
  - The face lies in the room and the door lies on the cell wall. The cell is convex, so the quad lies in the cell.
  - A convex combination that puts weight on an interior point is interior. So the quad meets the cell boundary only in its door.
- **Different cells.**
  - Cell interiors are disjoint, so pieces of different cells can meet only on cell boundaries. By containment, those meeting points are door segments.
  - Slots are disjoint, so the only cross-cell contact is the two halves of one pathway, along their door.
- **Same cell.**
  - Each quad lies inside its wedge: the convex cone from `x_v` through its four points, narrower than π.
  - Wedges sit in disjoint sectors at least `angular_gap` apart, so quads of one room are disjoint.
  - The room lies on the inner side of each face line, and the door lies strictly beyond it. So a quad meets its room only along that face.

Pieces therefore have disjoint interiors and touch only along declared joins: room side ↔ half-pathway, and half-pathway ↔ half-pathway at the door. Join edges share bit-identical endpoints. Slabs emit side walls only on non-join edges, so the whole mesh is a closed, consistently oriented surface (tested).

None of the arguments above uses a common width: they hold for any per-constraint `w_e`.

## Enclosure

Each piece's `Slab` skinner can carry `enclosure: Some(height)`. On top of the floor slab, this adds:

- a **wall** on every edge that is not a join: a quad from z = 0 to `height`, facing into the footprint;
- a **ceiling**: the footprint at `height`, facing down.

The shell has no thickness. Footprints can sit close together: two pathways leaving one room are only `angular_gap` apart. Walls thickened outward would overlap there, while zero-thickness faces stay inside their footprints, so the overlap-free argument above still holds.

Joins get no wall, so doors and room↔pathway joins stay open. Ceilings meet along the same bit-identical join edges as the floors. The floor tops, walls and ceilings therefore form one closed, consistently oriented interior surface, facing inward. The floor slabs on their own remain a closed solid. Both properties are tested across seeds; an edge at z = 0 belongs to both surfaces, so each is checked separately.

## Debug settings

`RspSkinDebug` holds debug-only switches. It is kept apart from `RspSkinConfig`:

- it never changes the floor plan, only which geometry is emitted;
- it is read in exactly one place, `assign_skinners`; `fit_floor_plan` never sees it.

| Field | Default | Effect |
|---|---|---|
| `walls_and_ceilings` | `true` | `false` emits floor slabs only |

The C ABI mirrors it as `MargenRspSkinDebugConfig`, a separate argument (see [C ABI](#c-abi)).

## Composite rooms

Rooms that sit close together read better as one room than as two rooms and a short corridor.

1. Fit once with every constraint a plain pathway.
2. For each cell pair `(a, b)` joined by constraints, measure the gap between the room circles in that plan: `|x_a − x_b| − R_a − R_b`.
   - Merge the pair when the gap is at most `composite_threshold`.
   - Merged pairs form composites by union-find (chains merge). A composite is named by its lowest node id.
3. Fit again (`composite_links` → `fit_floor_plan_with`):
   - the lowest constraint of each merged pair becomes a **neck** of width `max(w, composite_width_ratio · 2·min(r_a, r_b))`;
   - any other constraint between the same pair is **absorbed**: it keeps its old doorway in the layer but gets no door or pieces.

The second fit uses the same construction with wider doors, so every guarantee above still holds. It can only need a larger scale, so a merged pair may end up a little farther apart than the threshold; it stays merged.

`composite_width_ratio` is capped at sin 60°. Every room radius is at least the smaller rolled radius, so `α_e ≤ 60°` for every neck side, and the sector and wedge margins stay reachable by scaling.

Necks are emitted as `RspPieceKind::Neck` pieces. Every piece carries `group`, the composite id of its room. Neck sides and doors are joins like any pathway's, so neither slab sides nor enclosure walls are emitted there, and a composite is one closed, seamless slab under one seamless ceiling.

**Trade-off.** Merges are decided on the final geometry. A map that needed a large skin scale (see below) has long gaps everywhere, so it merges few rooms or none.

## Choosing the scale

`fit_floor_plan` tries `s = 1, 2, 4, …`, then bisects 8 steps between the last failure and the first success. Only scales whose construction succeeded are returned.

The search always terminates. As `s` grows:

- each door's angular size shrinks toward 0, while the directions between doors do not depend on scale;
- so the sectors approach fixed positive widths, and `R_req` approaches a finite limit;
- meanwhile `d_v`, slot lengths and door distances grow without bound;
- and the face clamp moves a face at most `α < π/2` from its door.

Every requirement therefore holds at some finite scale. Past `MAX_SKIN_SCALE` (2²⁰) the result is `ScaleLimit { blocker }`, carrying the last requirement that failed.

Scale needed with defaults (loop weight 2/3; 60 seeds, 20 at depth 5). The last columns count rooms shrunk below their rolled radius, and maps with at least one composite:

| depth | median | p90 | max | rooms shrunk | maps with composites |
|---|---|---|---|---|---|
| 2 | 1.00 | 1.00 | 1.2 | 10 / 480 | 38 / 60 |
| 3 | 1.34 | 2.03 | 5.9 | 31 / 1320 | 39 / 60 |
| 4 | 2.27 | 5.55 | 9.3 | 19 / 3720 | 14 / 60 |
| 5 | 3.11 | 5.52 | 9.9 | 3 / 3500 | 0 / 20 |

The scale is uniform, so one crowded room (many exits, so a large `R_req`) or one short slot spreads the whole map.

## Defaults (layout units; `preferred_edge_length` = 120)

| Field | Default |
|---|---|
| `pathway_width` | 24 |
| `gap` | 2.4 |
| room radius range (`RspRoomRadius`, rolled in generation) | 18–42 |
| `composite_threshold` | 30 (`0` disables) |
| `composite_width_ratio` | 0.85 (max sin 60°) |
| `floor_thickness` | 6 |
| `ceiling_height` | 36 |
| `target_sides` | 6 |
| `angular_gap` | 2° |

`sanitize_config` replaces values that are not finite and positive (including `ceiling_height`), clamps `composite_threshold` to ≥ 0, and clamps `composite_width_ratio` to `[0, sin 60°]`.

## C ABI

- `margen_generate_rsp_skin(seed, subdivisions, loop_weight, config, debug, out_handle)` takes the same graph and layout as `margen_generate_rsp_skeletal`, then skins it.
  - `config` (generation settings) and `debug` (`MargenRspSkinDebugConfig`, debug-only switches) may each be NULL.
  - `debug->omit_walls_and_ceilings` non-zero emits floors only. All-zero means the defaults.
  - `ceiling_height`: `0` means the default.
  - `room_radius_min` / `room_radius_max` set the range radii are rolled from during generation.
  - `composite_threshold`: `0` means the default, and a negative value disables merging.
  - Failure → `MARGEN_ERR_GENERATION_FAILED` plus `margen_last_error`.
- `margen_rsp_skin_mesh` returns positions and normals in margen XYZ (Z up, flat shaded), CCW-outward triangle indices, and `MargenRspSkinPiece` triangle ranges.
  - Every piece has a `surface`: `MARGEN_RSP_SURFACE_FLOOR`, `_WALL` or `_CEILING`. Each floor piece yields a floor range, then wall and ceiling ranges (a range is left out when it is empty).
  - Rooms (`MARGEN_RSP_PIECE_ROOM`): `id` = node.
  - Pathways (`MARGEN_RSP_PIECE_PATHWAY`) and necks (`MARGEN_RSP_PIECE_NECK`): `id` = constraint and `node` = the room each half leaves.
  - Every piece: `group` = composite id (lowest merged node id, or the room's own id).
- `margen_rsp_skin_rooms` returns room node ids, centres and radii (for spawn points and annotations).
- `margen_rsp_skin_scale` returns the scale that was applied.
- `margen_rsp_skin_composite_count` returns the number of composites.
- Free the handle with `margen_rsp_skin_free`.
- Debug builds assert `validate_floor_plan` and `validate_rsp_embedding` before export.

## Not yet

- Height variation (the ceiling is one shared height).
- Per-region skinner assignment.
- Exposing the fitted partition (cells, moved doorways) over the ABI.

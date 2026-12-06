#ifndef MARGEN_H
#define MARGEN_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct MargenStoryGrid MargenStoryGrid;
typedef struct MargenWorldFaces MargenWorldFaces;
typedef struct MargenRspGraph MargenRspGraph;

typedef int MargenStatus;

enum {
	MARGEN_OK = 0,
	MARGEN_ERR_INVALID_ARGUMENT = 1,
	MARGEN_ERR_GENERATION_FAILED = 2
};

typedef struct MargenCell {
	int32_t x;
	int32_t y;
	int32_t z;
	int64_t attributes;
	uint32_t paths;
	uint32_t biome_id;
	int16_t sector;
	int16_t _pad;
} MargenCell;

typedef struct MargenPortal {
	int16_t from;
	int16_t to;
} MargenPortal;

typedef struct MargenVec2 {
	float x;
	float y;
} MargenVec2;

/* Right-handed Z-up: +X right, +Y north/forward, +Z up. Hosts convert at the boundary. */
typedef struct MargenVec3 {
	float x;
	float y;
	float z;
} MargenVec3;

typedef struct MargenIVec3 {
	int32_t x;
	int32_t y;
	int32_t z;
} MargenIVec3;

enum {
	MARGEN_HEX_CELL_CORNER_COUNT = 14
};

typedef struct MargenRenderFaceInfo {
	int32_t location_x;
	int32_t location_y;
	int32_t location_z;
	int32_t material_id;
	uint32_t point_count;
	uint32_t uv_count;
} MargenRenderFaceInfo;

typedef struct MargenMaterialSlot {
	uint32_t placeable_id;
	int32_t slot_index;
} MargenMaterialSlot;

/* Contiguous face descriptor for bulk buffer export (indices into points/uvs). */
typedef struct MargenBulkFaceDesc {
	uint32_t point_begin;
	uint32_t point_count;
	uint32_t uv_begin;
	uint32_t uv_count;
	int32_t location_x;
	int32_t location_y;
	int32_t location_z;
	int32_t material_id;
} MargenBulkFaceDesc;

/* Abstract actor placement (first cell location). Hosts instantiate after mesh apply. */
typedef struct MargenActorPlacement {
	uint32_t placeable_id;
	int32_t location_x;
	int32_t location_y;
	int32_t location_z;
	uint32_t biome_id;
	int16_t sector;
	int16_t _pad;
} MargenActorPlacement;

enum {
	MARGEN_PLACEABLE_PLAYER_SPAWN = 1
};

const char *margen_version(void);
const char *margen_last_error(void);

/* biome_ids may be NULL when biome_count is 0 (defaults to a single biome id 0). */
MargenStatus margen_generate_story_grid(
	int32_t seed,
	int16_t node_count,
	int32_t origin_x,
	int32_t origin_y,
	int32_t origin_z,
	int32_t biome_count,
	const uint32_t *biome_ids,
	MargenStoryGrid **out_handle);

void margen_story_grid_free(MargenStoryGrid *handle);
int margen_story_grid_success(const MargenStoryGrid *handle);
size_t margen_story_grid_cell_count(const MargenStoryGrid *handle);
MargenStatus margen_story_grid_get_cell(
	const MargenStoryGrid *handle,
	size_t index,
	MargenCell *out_cell);
size_t margen_story_grid_portal_count(const MargenStoryGrid *handle);
MargenStatus margen_story_grid_get_portal(
	const MargenStoryGrid *handle,
	size_t index,
	MargenPortal *out_portal);

/* One-shot production grid + Surfacing face IR (empty corner maps). */
MargenStatus margen_generate_world_faces(
	int32_t seed,
	int32_t max_blocks,
	MargenWorldFaces **out_handle);

void margen_world_faces_free(MargenWorldFaces *handle);
size_t margen_world_faces_count(const MargenWorldFaces *handle);
MargenStatus margen_world_faces_get_face(
	const MargenWorldFaces *handle,
	size_t face_index,
	MargenRenderFaceInfo *out_face);
MargenStatus margen_world_faces_get_point(
	const MargenWorldFaces *handle,
	size_t face_index,
	size_t point_index,
	MargenVec3 *out_point);
MargenStatus margen_world_faces_get_uv(
	const MargenWorldFaces *handle,
	size_t face_index,
	size_t uv_index,
	MargenVec2 *out_uv);

/*
 * Bulk export: contiguous points/uvs plus face descriptors. Pointers remain valid
 * until margen_world_faces_free. Prefer this over per-point getters for hosts.
 */
MargenStatus margen_world_faces_bulk(
	const MargenWorldFaces *handle,
	const MargenVec3 **out_points,
	size_t *out_point_count,
	const MargenVec2 **out_uvs,
	size_t *out_uv_count,
	const MargenBulkFaceDesc **out_faces,
	size_t *out_face_count);

size_t margen_world_faces_material_count(const MargenWorldFaces *handle);
MargenStatus margen_world_faces_get_material(
	const MargenWorldFaces *handle,
	size_t material_index,
	MargenMaterialSlot *out_material);
MargenStatus margen_world_faces_player_start(
	const MargenWorldFaces *handle,
	int32_t *out_x,
	int32_t *out_y,
	int32_t *out_z);

/*
 * Bulk export of abstract actor placements. Pointers remain valid until
 * margen_world_faces_free. Prefer this over chatty getters.
 */
MargenStatus margen_world_faces_placements_bulk(
	const MargenWorldFaces *handle,
	const MargenActorPlacement **out_placements,
	size_t *out_placement_count);

/*
 * Bulk export of production grid cells (incl. path bits). Pointers remain valid
 * until margen_world_faces_free.
 */
MargenStatus margen_world_faces_cells_bulk(
	const MargenWorldFaces *handle,
	const MargenCell **out_cells,
	size_t *out_cell_count);

uint32_t margen_placeable_player_spawn(void);

MargenStatus margen_resolve_cell_center(
	int32_t location_x,
	int32_t location_y,
	int32_t location_z,
	float cell_size_x,
	float cell_size_y,
	float cell_size_z,
	MargenVec3 *out_center);

/* Unit face direction for path spokes (RH Z-up). direction in [0, 20). */
MargenStatus margen_resolve_direction_vector(
	int32_t direction,
	MargenVec3 *out_direction);

/*
 * Ideal hex prism corners (empty SharedCellVertexOffsets) for cell-boundary wires.
 * Writes MARGEN_HEX_CELL_CORNER_COUNT absolute positions into out_corners.
 */
MargenStatus margen_resolve_default_cell_corners(
	int32_t location_x,
	int32_t location_y,
	int32_t location_z,
	float cell_size_x,
	float cell_size_y,
	float cell_size_z,
	MargenVec3 *out_corners);

/* Grid neighbor offset for flat directions 0..5 (and full table 0..19). */
MargenStatus margen_resolve_grid_direction(
	int32_t direction,
	MargenIVec3 *out_offset);

/* --- Relative Space Partitioning (RSP); parallel to hex pipeline --- */

/*
 * Planar constraint angle in radians (margen XY): 0 = +X east, pi/2 = +Y north.
 * Subject lies at `angle` relative to reference.
 */
typedef struct MargenRspConstraint {
	uint32_t subject;
	uint32_t reference;
	float angle;
} MargenRspConstraint;

/*
 * Skeletal seed: one node at `subdivisions` level (clamped >= 0), fully
 * subdivided to level-0 leaves. `seed` feeds Dice; leaf count varies with depth
 * and ternary split forms. `loop_weight` in [0, 1] is the TernaryClosed share of
 * each per-level form pool (default hosts use 2/3); Binary and TernaryOpen split
 * the remainder equally. Non-finite values fall back to 2/3 inside the generator.
 */
MargenStatus margen_generate_rsp_skeletal(
	int32_t seed,
	int32_t subdivisions,
	float loop_weight,
	MargenRspGraph **out_handle);
void margen_rsp_graph_free(MargenRspGraph *handle);

/*
 * Bulk node ids (sorted), immediate parent ids (parallel to node ids;
 * UINT32_MAX = no parent / root), constraints, and metric layout positions
 * (margen XY, +Y north; parallel to node ids). Layout relaxes each point with
 * soft angle bands and stretchable lengths while keeping it strictly inside its
 * node's cell (see margen_rsp_graph_geometry). Pointers valid until
 * margen_rsp_graph_free.
 */
MargenStatus margen_rsp_graph_bulk(
	const MargenRspGraph *handle,
	const uint32_t **out_node_ids,
	const uint32_t **out_parent_ids,
	size_t *out_node_count,
	const MargenRspConstraint **out_constraints,
	size_t *out_constraint_count,
	const MargenVec2 **out_layout,
	size_t *out_layout_count);

/*
 * Partition geometry (same margen XY space as the layout):
 * - doorways: parallel to constraints; each edge is drawn
 *   subject -> doorway -> reference, which never overlaps another edge.
 * - cells: parallel to node ids; convex counter-clockwise polygons with disjoint
 *   interiors, read as cell_vertices[cell_offsets[i] .. + cell_counts[i]].
 * Pointers valid until margen_rsp_graph_free.
 */
MargenStatus margen_rsp_graph_geometry(
	const MargenRspGraph *handle,
	const MargenVec2 **out_doorways,
	size_t *out_doorway_count,
	const uint32_t **out_cell_offsets,
	const uint32_t **out_cell_counts,
	size_t *out_cell_count,
	const MargenVec2 **out_cell_vertices,
	size_t *out_cell_vertex_count);

/* --- RSP target flow (docs/rsp-flow.md): design input -> graph subdivision ->
 * separations -> distance resolution. Parallel to margen_generate_rsp_skeletal. --- */

typedef struct MargenRspTarget MargenRspTarget;

/*
 * design: 0 = single node, 1 = start -> end (end east of start); anything else is
 * MARGEN_ERR_INVALID_ARGUMENT. subdivisions: level of the design nodes (clamped >= 0).
 * Values that are not finite or out of range fall back to defaults: loop_weight 2/3
 * (clamped to [0, 1]), orientation_jitter 15 degrees (radians, >= 0), gap 1 (relative
 * units, > 0), angle_tolerance 20 degrees (radians, in (0, pi/2)).
 */
typedef struct MargenRspTargetConfig {
	int32_t design;
	int32_t subdivisions;
	float loop_weight;
	float orientation_jitter;
	float gap;
	float angle_tolerance;
} MargenRspTargetConfig;

MargenStatus margen_generate_rsp_target(
	int32_t seed,
	const MargenRspTargetConfig *config,
	MargenRspTarget **out_handle);
void margen_rsp_target_free(MargenRspTarget *handle);

/*
 * Every node of every level, sorted by id, with parallel parent ids (UINT32_MAX for
 * design nodes), levels and positions (relative units, margen XY, +Y north). Split nodes
 * sit at the anchor their children are placed around. Pointers valid until
 * margen_rsp_target_free.
 */
MargenStatus margen_rsp_target_nodes(
	const MargenRspTarget *handle,
	const uint32_t **out_node_ids,
	const uint32_t **out_parent_ids,
	const int32_t **out_levels,
	const MargenVec2 **out_positions,
	size_t *out_node_count);

/*
 * Each level's graph, design first and leaves last. Level k's node ids are
 * layer_node_ids[node_offsets[k] .. + node_counts[k]]; its constraints (intended angles)
 * are layer_constraints[constraint_offsets[k] .. + constraint_counts[k]].
 * Pointers valid until margen_rsp_target_free.
 */
MargenStatus margen_rsp_target_layers(
	const MargenRspTarget *handle,
	size_t *out_layer_count,
	const uint32_t **out_node_offsets,
	const uint32_t **out_node_counts,
	const uint32_t **out_layer_node_ids,
	const uint32_t **out_constraint_offsets,
	const uint32_t **out_constraint_counts,
	const MargenRspConstraint **out_layer_constraints);

/* --- RSP skinning: floor slabs for rooms (nodes) and pathways (constraints), enclosed by
 * walls and ceilings --- */

typedef struct MargenRspSkin MargenRspSkin;

/*
 * Skinning parameters in layout units. Any value that is not finite and positive falls
 * back to its default (pathway_width 24, gap 2.4, room radii 18 / 42, floor_thickness 6,
 * ceiling_height 36, angular_gap 2 degrees in radians); target_sides < 3 falls back to 6.
 * Debug-only switches are in MargenRspSkinDebugConfig, not here.
 */
/*
 * room_radius_min / room_radius_max: range each room's radius is rolled from when its node
 * is created; the radii also weight the final cell split and the layout. A room shrinks
 * below its rolled radius only when its cell cannot hold it.
 * composite_threshold: connected rooms whose circles are at most this far apart merge into
 * one composite room joined by a wide neck (0 = default, negative = never merge).
 * composite_width_ratio: neck width as a fraction of the smaller merged room's diameter,
 * clamped to [0, sin 60 deg] (0 = default).
 * ceiling_height: height of the walls and ceilings above the floor tops (0 = default).
 */
typedef struct MargenRspSkinConfig {
	float pathway_width;
	float gap;
	float room_radius_min;
	float room_radius_max;
	float floor_thickness;
	float angular_gap;
	float composite_threshold;
	float composite_width_ratio;
	int32_t target_sides;
	float ceiling_height;
} MargenRspSkinConfig;

/*
 * Debug-only skinning switches, kept apart from MargenRspSkinConfig: they never change the
 * floor plan, only which geometry is emitted. All-zero (or NULL) is the default.
 * omit_walls_and_ceilings: non-zero emits floors only.
 */
typedef struct MargenRspSkinDebugConfig {
	int32_t omit_walls_and_ceilings;
} MargenRspSkinDebugConfig;

enum {
	MARGEN_RSP_PIECE_ROOM = 0,
	MARGEN_RSP_PIECE_PATHWAY = 1,
	MARGEN_RSP_PIECE_NECK = 2
};

/*
 * Which geometry of a piece a range holds: its floor slab (a closed solid, top at z = 0),
 * the inward-facing walls on its open (non-join) edges, or its downward-facing ceiling.
 * Floor tops, walls and ceilings together form one closed interior surface.
 */
enum {
	MARGEN_RSP_SURFACE_FLOOR = 0,
	MARGEN_RSP_SURFACE_WALL = 1,
	MARGEN_RSP_SURFACE_CEILING = 2
};

/*
 * Triangle range of one surface of one floor piece: [index_begin, index_begin + index_count)
 * in the index buffer. Each floor piece has a FLOOR range, followed by WALL and CEILING
 * ranges unless the debug config omits them (a WALL range is absent when every edge is a
 * join). Rooms: id = node id. Pathways and necks: id = constraint index, node = the
 * room the half leaves (each is two pieces joined at its door). A neck is the wide join
 * of a composite room and belongs to its floor. group = composite id: the lowest node id
 * of the merged rooms (the room's own id when it is not merged).
 */
typedef struct MargenRspSkinPiece {
	uint32_t kind;
	uint32_t surface;
	uint32_t id;
	uint32_t node;
	uint32_t group;
	uint32_t index_begin;
	uint32_t index_count;
} MargenRspSkinPiece;

/*
 * Skeletal RSP (same graph and layout as margen_generate_rsp_skeletal) turned into
 * floor slabs: a low-poly cylinder per node with one side facing each pathway, and a
 * pathway of pathway_width per constraint, each enclosed by walls and a ceiling. The layout is uniformly scaled until every
 * footprint fits with margins, so footprints never overlap (see docs/rsp-skinning.md).
 * config (generation) and debug (debug-only switches) may each be NULL. Returns MARGEN_ERR_GENERATION_FAILED (margen_last_error) when no
 * fitting scale exists.
 */
MargenStatus margen_generate_rsp_skin(
	int32_t seed,
	int32_t subdivisions,
	float loop_weight,
	const MargenRspSkinConfig *config,
	const MargenRspSkinDebugConfig *debug,
	MargenRspSkin **out_handle);
void margen_rsp_skin_free(MargenRspSkin *handle);

/*
 * Slab, wall and ceiling mesh in margen XYZ (Z up, floor tops at z = 0). Flat shaded: normals parallel to
 * positions. Triangles are counter-clockwise seen from outside (right-handed outward).
 * Pointers valid until margen_rsp_skin_free.
 */
MargenStatus margen_rsp_skin_mesh(
	const MargenRspSkin *handle,
	const MargenVec3 **out_positions,
	const MargenVec3 **out_normals,
	size_t *out_vertex_count,
	const uint32_t **out_indices,
	size_t *out_index_count,
	const MargenRspSkinPiece **out_pieces,
	size_t *out_piece_count);

/* Room circles (margen XY, mesh space), sorted by node id. */
MargenStatus margen_rsp_skin_rooms(
	const MargenRspSkin *handle,
	const uint32_t **out_node_ids,
	const MargenVec2 **out_centers,
	const float **out_radii,
	size_t *out_room_count);

/* Uniform scale applied to the layout (>= 1); 0 for a NULL handle. */
float margen_rsp_skin_scale(const MargenRspSkin *handle);

/* Number of composite rooms (two or more rooms merged through necks); 0 for NULL. */
uint32_t margen_rsp_skin_composite_count(const MargenRspSkin *handle);

#ifdef __cplusplus
}
#endif

#endif /* MARGEN_H */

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

/* RSP graph (docs/rsp-flow.md): design input -> layout ->
 * absolute scale -> atoms -> junctions -> articulation -> scene. Every
 * output is in metres. */

/*
 * design: one of margen's sample designs (docs/rsp.md, Designs): 0 = single room,
 * 1 = start -> end (end east of start), 2 = branching, 3 = loop, 4 = loops, 5 = conflict,
 * 6 = sizes; anything else is MARGEN_ERR_INVALID_ARGUMENT. Requirements that conflict with stronger ones
 * give way (margen_rsp_graph_dropped_requirements). subdivisions: level of the design rooms
 * (clamped >= 0).
 * Values that are not finite or out of range fall back to defaults: loop_weight 2/3
 * (clamped to [0, 1]), orientation_jitter 15 degrees (radians, >= 0), gap (metres
 * between the two sides of every separation, > 0; absolute scale; default 10;
 * one too small for a door, under about 7.3, fails with DoesNotFit),
 * angle_tolerance 20 degrees (largest deviation of a priority-1 edge; radians,
 * in (0, pi/2)). off_route_priority 0.6 (in (0, 1]): priority of a child that carries none of its
 * parent's connections, as a fraction of the parent's; 1 gives every node priority 1 (no
 * bending). weak_angle_tolerance 60 degrees (largest
 * deviation of a priority-0 edge; radians, in (0, pi/2), raised to angle_tolerance if
 * below it). A zero-initialised config takes every default.
 */
typedef struct MargenRspGraphConfig {
	int32_t design;
	int32_t subdivisions;
	float loop_weight;
	float orientation_jitter;
	float gap;
	float angle_tolerance;
	float off_route_priority;
	float weak_angle_tolerance;
} MargenRspGraphConfig;

MargenStatus margen_generate_rsp_graph(
	int32_t seed,
	const MargenRspGraphConfig *config,
	MargenRspGraph **out_handle);
void margen_rsp_graph_free(MargenRspGraph *handle);

/*
 * Every node of every level, sorted by id, with parallel parent ids (UINT32_MAX for
 * design nodes), levels and positions (metres, margen XY, +Y north). Split nodes
 * sit at the anchor their children are placed around. Layout may add nodes
 * where a connection turns: only the last layer holds them, and their parent is the split
 * the connection crosses (UINT32_MAX for a connection between design rooms). Pointers valid
 * until margen_rsp_graph_free.
 */
MargenStatus margen_rsp_graph_nodes(
	const MargenRspGraph *handle,
	const uint32_t **out_node_ids,
	const uint32_t **out_parent_ids,
	const int32_t **out_levels,
	const MargenVec2 **out_positions,
	size_t *out_node_count);

/*
 * Each node's priority (0-1), parallel to margen_rsp_graph_nodes. Pointer valid until
 * margen_rsp_graph_free.
 */
MargenStatus margen_rsp_graph_node_priorities(
	const MargenRspGraph *handle,
	const float **out_priorities,
	size_t *out_count);

/*
 * Each node's reach outline (docs/rsp.md, Reach), parallel to margen_rsp_graph_nodes: its
 * vertices in order, in metres, at reach_points[offsets[i] .. + counts[i]]. It runs through its
 * arms' ends, and through the node's own point where a connection without an arm leaves or
 * neighbouring arms are half a turn or more apart; the node reaches half a gap beyond it. A node
 * without arms has none: it reaches half a gap round its point. Pointers valid until
 * margen_rsp_graph_free.
 */
MargenStatus margen_rsp_graph_reach(
	const MargenRspGraph *handle,
	const uint32_t **out_offsets,
	const uint32_t **out_counts,
	const MargenVec2 **out_points,
	size_t *out_node_count);

/* How many of the design's requirements gave way to stronger ones they conflict with. */
MargenStatus margen_rsp_graph_dropped_requirements(
	const MargenRspGraph *handle,
	size_t *out_count);

/*
 * Each level's graph, design first and leaves last. The last level includes the nodes layout
 * added, and a connection that turns is three constraints there. Level k's node ids are
 * layer_node_ids[node_offsets[k] .. + node_counts[k]]; its constraints (intended angles)
 * are layer_constraints[constraint_offsets[k] .. + constraint_counts[k]].
 * Pointers valid until margen_rsp_graph_free.
 */
MargenStatus margen_rsp_graph_layers(
	const MargenRspGraph *handle,
	size_t *out_layer_count,
	const uint32_t **out_node_offsets,
	const uint32_t **out_node_counts,
	const uint32_t **out_layer_node_ids,
	const uint32_t **out_constraint_offsets,
	const uint32_t **out_constraint_counts,
	const MargenRspConstraint **out_layer_constraints);

/* Claim owner kinds (margen_rsp_graph_claims). */
#define MARGEN_RSP_CLAIM_NODE 0u /* owner id = node id (any level) */
#define MARGEN_RSP_CLAIM_GAP 1u  /* owner id = id of the split whose spacing left the space */
#define MARGEN_RSP_CLAIM_ROUTE 3u  /* owner id = final-layer constraint index the route realizes */
#define MARGEN_RSP_CLAIM_DESIGN 4u /* space between design rooms; owner id = 0 */

/*
 * Claims (docs/rsp.md, Atoms): the convex world outline (counter-clockwise,
 * metres), then every claim with its owner kind and id and its convex
 * counter-clockwise points at points[point_offsets[k] .. + point_counts[k]]. One claim per
 * atom (final-level owners: rooms, routes, owned space); a room is several atoms.
 * Pointers valid until margen_rsp_graph_free.
 */
MargenStatus margen_rsp_graph_claims(
	const MargenRspGraph *handle,
	const MargenVec2 **out_world_points,
	size_t *out_world_count,
	const uint32_t **out_owner_kinds,
	const uint32_t **out_owner_ids,
	const uint32_t **out_point_offsets,
	const uint32_t **out_point_counts,
	const MargenVec2 **out_points,
	size_t *out_claim_count);

/* Junction owner kind beside MARGEN_RSP_CLAIM_NODE / _GAP: beyond the world outline. */
#define MARGEN_RSP_OUTSIDE 2u
/* Junction source kinds: the line a junction lies on. */
#define MARGEN_RSP_SOURCE_WORLD 1u      /* source_index = world edge (point i to i + 1) */
#define MARGEN_RSP_SOURCE_ATOM 2u       /* source_index = wall between two atoms */

/* Where two owners meet on one line. Indices are UINT32_MAX when absent. */
typedef struct MargenRspJunction {
	int32_t level;           /* level whose tiling it belongs to (0 = design) */
	uint32_t owner_kinds[2]; /* NODE, GAP, ROUTE, DESIGN or OUTSIDE; owner 0 is left of ends[0] -> ends[1] */
	uint32_t owner_ids[2];   /* node or split id; 0 for the outside */
	uint32_t ends[2];        /* meeting point indices */
	uint32_t source_kind;
	uint32_t source_index;
	uint32_t connection; /* final level: realized constraint index in the last layer (two
	                        junctions, a route's ends, when the rooms don't touch) */
	uint32_t parent;     /* containing junction one level up */
} MargenRspJunction;

/* Where junctions end. */
typedef struct MargenRspMeetingPoint {
	int32_t level;
	uint32_t owner_count; /* counting the outside: 3+ is a corner, 2 a bend of the world */
	MargenVec2 position;
} MargenRspMeetingPoint;

/*
 * Junction topology of every level (docs/rsp.md, Junctions): every junction, then every
 * meeting point, ordered by level, design first. Pointers valid until margen_rsp_graph_free.
 */
MargenStatus margen_rsp_graph_junctions(
	const MargenRspGraph *handle,
	const MargenRspJunction **out_junctions,
	size_t *out_junction_count,
	const MargenRspMeetingPoint **out_points,
	size_t *out_point_count);

/* Articulation form kinds and owner kinds (margen_rsp_graph_articulation). */
#define MARGEN_RSP_FORM_WALL 0u
#define MARGEN_RSP_FORM_POST 1u
#define MARGEN_RSP_FORM_LINTEL 2u
#define MARGEN_RSP_FORM_COVER 3u
#define MARGEN_RSP_FORM_THRESHOLD 4u /* floor under an opening, z <= 0 */
#define MARGEN_RSP_FORM_OWNER_JUNCTION 0u /* owner_index = junction index */
#define MARGEN_RSP_FORM_OWNER_CORNER 1u   /* owner_index = corner index */

/* A convex footprint with a height range; points at points[point_offset .. + point_count]. */
typedef struct MargenRspForm {
	uint32_t kind;
	uint32_t owner_kind;
	uint32_t owner_index;
	float z_low;
	float z_high;
	uint32_t point_offset;
	uint32_t point_count;
} MargenRspForm;

/* A space claim's floor contract (MARGEN_RSP_CLAIM_NODE / _GAP and the node or split id). */
typedef struct MargenRspFloor {
	uint32_t owner_kind;
	uint32_t owner_id;
	uint32_t point_offset;
	uint32_t point_count;
} MargenRspFloor;

/* A connection's opening contract. */
typedef struct MargenRspOpening {
	uint32_t junction;
	uint32_t connection; /* realized constraint index in the last layer */
	MargenVec2 center;
	float width;
	float height;
} MargenRspOpening;

/*
 * Baseline articulation of the final level (docs/rsp.md, Articulation): every form (walls,
 * posts, lintels, cover forms, thresholds), every space claim's floor (one per
 * atom of a room or route), and every connection's openings (by constraint index:
 * two when it runs through a route). Forms and floors index the shared points
 * (counter-clockwise, metres). Pointers valid until margen_rsp_graph_free.
 */
MargenStatus margen_rsp_graph_articulation(
	const MargenRspGraph *handle,
	const MargenRspForm **out_forms,
	size_t *out_form_count,
	const MargenRspFloor **out_floors,
	size_t *out_floor_count,
	const MargenVec2 **out_points,
	size_t *out_point_count,
	const MargenRspOpening **out_openings,
	size_t *out_opening_count);

/* Scene chunk owner kinds and surfaces (margen_rsp_graph_scene). */
#define MARGEN_RSP_CHUNK_ROOM 0u /* owner_id = the room claim's node or split id */
#define MARGEN_RSP_CHUNK_FORM 1u /* owner_id = form index (margen_rsp_graph_articulation) */
#define MARGEN_RSP_SURFACE_FLOOR 0u
#define MARGEN_RSP_SURFACE_CEILING 1u
#define MARGEN_RSP_SURFACE_WALL 2u
#define MARGEN_RSP_SURFACE_POST 3u
#define MARGEN_RSP_SURFACE_LINTEL 4u
#define MARGEN_RSP_SURFACE_THRESHOLD 5u
#define MARGEN_RSP_SURFACE_COVER 6u

/* One owner's triangles of one surface: indices[index_begin .. + index_count]. */
typedef struct MargenRspChunk {
	uint32_t owner_kind;
	uint32_t owner_id;
	uint32_t claim_kind; /* rooms: MARGEN_RSP_CLAIM_NODE / _GAP; forms: 0 */
	uint32_t surface;
	uint32_t index_begin;
	uint32_t index_count;
} MargenRspChunk;

/*
 * The realized final level (docs/rsp.md, Baseline modules and scene): a flat-shaded
 * triangle mesh in margen XYZ (Z up, metres, counter-clockwise outward; floor tops at
 * z = 0), its chunks, and the player spawn on the start room's floor (*out_has_spawn = 0
 * when there is none). Pointers valid until margen_rsp_graph_free.
 */
MargenStatus margen_rsp_graph_scene(
	const MargenRspGraph *handle,
	const MargenVec3 **out_positions,
	const MargenVec3 **out_normals,
	size_t *out_vertex_count,
	const uint32_t **out_indices,
	size_t *out_index_count,
	const MargenRspChunk **out_chunks,
	size_t *out_chunk_count,
	MargenVec3 *out_spawn,
	int32_t *out_has_spawn);

#ifdef __cplusplus
}
#endif

#endif /* MARGEN_H */

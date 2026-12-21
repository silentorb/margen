//! C ABI for margen world generation.

use margen_generation::{
	biome_from_id, get_actual_direction_vector, get_grid_direction_vector,
	resolve_absolute_cell_corner_coordinates, resolve_cell_coordinates_scaled,
	surface_default_biome, MaterialPlaceableId, SharedCellVertexOffsets, WorldCell,
	ALL_DIRECTIONS_COUNT, HEX_CELL_CORNER_COUNT,
};
use margen_generation_graphing::DagNodeId;
use margen_generation_population::{
	populate_world, ActorPlacements, PopulateInput, PLACEABLE_PLAYER_SPAWN,
};
use margen_generation_structure::{
	apply_path_slopes, generate_story_grid_with_config, generate_world_grid, StoryGridConfig,
	StoryGridResult, WorldGridConfig,
};
use margen_generation_surfacing::{generate_render_faces, RenderFaces, UsedMaterials};
use margen_rsp::{RspNodeId, RspPoint};
use margen_rsp_generation::{
	apply_absolute_scale, clamp_off_route_priority, derive_atoms, generate_layout, sample_design, validate_atoms,
	validate_clear_paths, validate_junctions, validate_placement, validate_priorities, RspAtomConfig, derive_junctions, RspClaimOwner, RspDistanceConfig, RspEdgeSource, RspGraphSubdivisionConfig,
	RspJunctionOwner, outline, RspOutlineVertex, RspPlacement, DEFAULT_LOOP_WEIGHT, SAMPLE_DESIGNS,
};
use margen_rsp_realization::{
	articulate, baseline_modules, baseline_pool, realize_scene, validate_articulation, validate_scene,
	RspArticulationConfig, RspChunkOwner, RspFormKind, RspFormOwner, RspPoint3, RspSurface,
};
use mythic_dice::Dice;
use mythic_math::{Vector3, Vector3i};
use std::cell::RefCell;
use std::ffi::{c_char, CString};
use std::os::raw::c_int;
use std::ptr;
use std::slice;

thread_local! {
	static LAST_ERROR: RefCell<Option<CString>> = const { RefCell::new(None) };
}

fn set_last_error(message: &str) {
	LAST_ERROR.with(|slot| {
		*slot.borrow_mut() = Some(CString::new(message).unwrap_or_else(|_| {
			CString::new("invalid error message").expect("static")
		}));
	});
}

fn clear_last_error() {
	LAST_ERROR.with(|slot| {
		*slot.borrow_mut() = None;
	});
}

/// Opaque story-grid handle.
pub struct MargenStoryGrid {
	result: StoryGridResult,
	cells: Vec<(Vector3i, WorldCell)>,
	portals: Vec<(DagNodeId, DagNodeId)>,
}

impl MargenStoryGrid {
	fn from_result(result: StoryGridResult) -> Self {
		let mut cells: Vec<_> = result
			.grid
			.iter()
			.map(|(loc, cell)| (*loc, cell.clone()))
			.collect();
		cells.sort_by_key(|(loc, _)| (loc.x, loc.y, loc.z));
		let portals: Vec<_> = result.portal_connections.iter().copied().collect();
		Self {
			result,
			cells,
			portals,
		}
	}
}

#[repr(C)]
pub struct MargenCell {
	pub x: i32,
	pub y: i32,
	pub z: i32,
	pub attributes: i64,
	pub paths: u32,
	pub biome_id: u32,
	pub sector: i16,
	pub _pad: i16,
}

#[repr(C)]
pub struct MargenPortal {
	pub from: i16,
	pub to: i16,
}

#[repr(C)]
pub struct MargenVec2 {
	pub x: f32,
	pub y: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MargenVec3 {
	pub x: f32,
	pub y: f32,
	pub z: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MargenIVec3 {
	pub x: i32,
	pub y: i32,
	pub z: i32,
}

#[repr(C)]
pub struct MargenRenderFaceInfo {
	pub location_x: i32,
	pub location_y: i32,
	pub location_z: i32,
	pub material_id: i32,
	pub point_count: u32,
	pub uv_count: u32,
}

#[repr(C)]
pub struct MargenMaterialSlot {
	pub placeable_id: u32,
	pub slot_index: i32,
}

#[repr(C)]
pub struct MargenBulkFaceDesc {
	pub point_begin: u32,
	pub point_count: u32,
	pub uv_begin: u32,
	pub uv_count: u32,
	pub location_x: i32,
	pub location_y: i32,
	pub location_z: i32,
	pub material_id: i32,
}

/// Abstract actor placement for host instantiation (first location only in this pass).
#[repr(C)]
pub struct MargenActorPlacement {
	pub placeable_id: u32,
	pub location_x: i32,
	pub location_y: i32,
	pub location_z: i32,
	pub biome_id: u32,
	pub sector: i16,
	pub _pad: i16,
}

struct WorldFacesBulk {
	points: Vec<MargenVec3>,
	uvs: Vec<MargenVec2>,
	faces: Vec<MargenBulkFaceDesc>,
}

/// Opaque world-faces handle (production grid + RenderFace IR + placements + cells).
pub struct MargenWorldFaces {
	render_faces: RenderFaces,
	materials: Vec<(MaterialPlaceableId, i32)>,
	player_start: Vector3i,
	placements: Vec<MargenActorPlacement>,
	cells: Vec<MargenCell>,
	bulk: WorldFacesBulk,
}

fn placements_to_c(placements: &ActorPlacements) -> Vec<MargenActorPlacement> {
	placements
		.iter()
		.map(|placement| {
			let location = placement
				.locations
				.first()
				.copied()
				.unwrap_or_else(Vector3i::zero);
			MargenActorPlacement {
				placeable_id: placement.placeable_id,
				location_x: location.x,
				location_y: location.y,
				location_z: location.z,
				biome_id: placement.biome_id,
				sector: placement.sector,
				_pad: 0,
			}
		})
		.collect()
}

fn cells_to_c(grid: &margen_generation::CellGrid) -> Vec<MargenCell> {
	let mut cells: Vec<_> = grid
		.iter()
		.map(|(loc, cell)| MargenCell {
			x: loc.x,
			y: loc.y,
			z: loc.z,
			attributes: cell.attributes,
			paths: cell.paths,
			biome_id: cell.biome_id(),
			sector: cell.sector,
			_pad: 0,
		})
		.collect();
	cells.sort_by_key(|c| (c.x, c.y, c.z));
	cells
}

impl MargenWorldFaces {
	fn from_parts(
		render_faces: RenderFaces,
		used_materials: UsedMaterials,
		player_start: Vector3i,
		placements: ActorPlacements,
		cells: Vec<MargenCell>,
	) -> Self {
		let mut materials: Vec<_> = used_materials.into_iter().collect();
		materials.sort_by_key(|(_, slot)| *slot);
		let bulk = Self::build_bulk(&render_faces);
		Self {
			render_faces,
			materials,
			player_start,
			placements: placements_to_c(&placements),
			cells,
			bulk,
		}
	}

	fn build_bulk(render_faces: &RenderFaces) -> WorldFacesBulk {
		let mut points = Vec::new();
		let mut uvs = Vec::new();
		let mut faces = Vec::with_capacity(render_faces.len());
		for face in render_faces {
			let point_begin = points.len() as u32;
			for p in &face.points {
				points.push(MargenVec3 {
					x: p.x,
					y: p.y,
					z: p.z,
				});
			}
			let uv_begin = uvs.len() as u32;
			for uv in &face.uvs {
				uvs.push(MargenVec2 { x: uv.x, y: uv.y });
			}
			faces.push(MargenBulkFaceDesc {
				point_begin,
				point_count: face.points.len() as u32,
				uv_begin,
				uv_count: face.uvs.len() as u32,
				location_x: face.location.x,
				location_y: face.location.y,
				location_z: face.location.z,
				material_id: face.material_id,
			});
		}
		WorldFacesBulk { points, uvs, faces }
	}
}

pub type MargenStatus = c_int;

pub const MARGEN_OK: MargenStatus = 0;
pub const MARGEN_ERR_INVALID_ARGUMENT: MargenStatus = 1;
pub const MARGEN_ERR_GENERATION_FAILED: MargenStatus = 2;

fn biomes_from_ids(biome_count: i32, biome_ids: *const u32) -> Result<StoryGridConfig, &'static str> {
	let mut config = StoryGridConfig::default();
	if biome_count < 0 {
		return Err("biome_count must be non-negative");
	}
	if biome_count == 0 {
		return Ok(config);
	}
	if biome_ids.is_null() {
		return Err("biome_ids is null while biome_count > 0");
	}
	let ids = unsafe { slice::from_raw_parts(biome_ids, biome_count as usize) };
	config.biomes = ids.iter().copied().map(biome_from_id).collect();
	Ok(config)
}

#[no_mangle]
pub extern "C" fn margen_version() -> *const c_char {
	static VERSION: &[u8] = b"0.1.0\0";
	VERSION.as_ptr().cast()
}

#[no_mangle]
pub extern "C" fn margen_last_error() -> *const c_char {
	LAST_ERROR.with(|slot| match slot.borrow().as_ref() {
		Some(msg) => msg.as_ptr(),
		None => ptr::null(),
	})
}

/// Generate a story grid. On success writes a non-null handle and returns `MARGEN_OK`.
///
/// Pass `biome_count == 0` and a null `biome_ids` for the default single biome.
#[no_mangle]
pub unsafe extern "C" fn margen_generate_story_grid(
	seed: i32,
	node_count: i16,
	origin_x: i32,
	origin_y: i32,
	origin_z: i32,
	biome_count: i32,
	biome_ids: *const u32,
	out_handle: *mut *mut MargenStoryGrid,
) -> MargenStatus {
	clear_last_error();
	if out_handle.is_null() {
		set_last_error("out_handle is null");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	if node_count < 0 {
		set_last_error("node_count must be non-negative");
		*out_handle = ptr::null_mut();
		return MARGEN_ERR_INVALID_ARGUMENT;
	}

	let config = match biomes_from_ids(biome_count, biome_ids) {
		Ok(config) => config,
		Err(message) => {
			set_last_error(message);
			*out_handle = ptr::null_mut();
			return MARGEN_ERR_INVALID_ARGUMENT;
		}
	};

	let mut dice = Dice::new(seed);
	let origin = Vector3i::new(origin_x, origin_y, origin_z);
	let result = generate_story_grid_with_config(&mut dice, node_count, origin, &config);
	if !result.success {
		set_last_error("story grid generation failed");
		*out_handle = ptr::null_mut();
		return MARGEN_ERR_GENERATION_FAILED;
	}

	let handle = Box::new(MargenStoryGrid::from_result(result));
	*out_handle = Box::into_raw(handle);
	MARGEN_OK
}

#[no_mangle]
pub unsafe extern "C" fn margen_story_grid_free(handle: *mut MargenStoryGrid) {
	if !handle.is_null() {
		drop(Box::from_raw(handle));
	}
}

#[no_mangle]
pub unsafe extern "C" fn margen_story_grid_success(handle: *const MargenStoryGrid) -> c_int {
	if handle.is_null() {
		return 0;
	}
	if (*handle).result.success {
		1
	} else {
		0
	}
}

#[no_mangle]
pub unsafe extern "C" fn margen_story_grid_cell_count(handle: *const MargenStoryGrid) -> usize {
	if handle.is_null() {
		return 0;
	}
	(*handle).cells.len()
}

#[no_mangle]
pub unsafe extern "C" fn margen_story_grid_get_cell(
	handle: *const MargenStoryGrid,
	index: usize,
	out_cell: *mut MargenCell,
) -> MargenStatus {
	if handle.is_null() || out_cell.is_null() {
		set_last_error("null handle or out_cell");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let grid = &*handle;
	let Some((loc, cell)) = grid.cells.get(index) else {
		set_last_error("cell index out of range");
		return MARGEN_ERR_INVALID_ARGUMENT;
	};
	*out_cell = MargenCell {
		x: loc.x,
		y: loc.y,
		z: loc.z,
		attributes: cell.attributes,
		paths: cell.paths,
		biome_id: cell.biome_id(),
		sector: cell.sector,
		_pad: 0,
	};
	MARGEN_OK
}

#[no_mangle]
pub unsafe extern "C" fn margen_story_grid_portal_count(handle: *const MargenStoryGrid) -> usize {
	if handle.is_null() {
		return 0;
	}
	(*handle).portals.len()
}

#[no_mangle]
pub unsafe extern "C" fn margen_story_grid_get_portal(
	handle: *const MargenStoryGrid,
	index: usize,
	out_portal: *mut MargenPortal,
) -> MargenStatus {
	if handle.is_null() || out_portal.is_null() {
		set_last_error("null handle or out_portal");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let grid = &*handle;
	let Some(&(from, to)) = grid.portals.get(index) else {
		set_last_error("portal index out of range");
		return MARGEN_ERR_INVALID_ARGUMENT;
	};
	*out_portal = MargenPortal { from, to };
	MARGEN_OK
}

fn generate_world_faces_internal(seed: i32, max_blocks: i32) -> Result<MargenWorldFaces, &'static str> {
	if max_blocks < 1 {
		return Err("max_blocks must be at least 1");
	}
	let mut dice = Dice::new(seed);
	let config = WorldGridConfig {
		max_blocks,
		biomes: vec![surface_default_biome()],
		..Default::default()
	};
	let world = generate_world_grid(&mut dice, &config);
	let placements = populate_world(&PopulateInput {
		player_start: world.player_start,
	});
	let cells = cells_to_c(&world.grid);
	let corner_offsets = SharedCellVertexOffsets::new();
	let hex_map = apply_path_slopes(&world.grid);
	let (render_faces, used_materials) =
		generate_render_faces(&mut dice, &world.grid, &corner_offsets, &hex_map);
	if render_faces.is_empty() {
		return Err("world faces generation produced no faces");
	}
	Ok(MargenWorldFaces::from_parts(
		render_faces,
		used_materials,
		world.player_start,
		placements,
		cells,
	))
}

/// Generate a production world grid and Surfacing face IR (path slopes applied).
#[no_mangle]
pub unsafe extern "C" fn margen_generate_world_faces(
	seed: i32,
	max_blocks: i32,
	out_handle: *mut *mut MargenWorldFaces,
) -> MargenStatus {
	clear_last_error();
	if out_handle.is_null() {
		set_last_error("out_handle is null");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	match generate_world_faces_internal(seed, max_blocks) {
		Ok(faces) => {
			*out_handle = Box::into_raw(Box::new(faces));
			MARGEN_OK
		}
		Err(message) => {
			set_last_error(message);
			*out_handle = ptr::null_mut();
			if message == "max_blocks must be at least 1" {
				MARGEN_ERR_INVALID_ARGUMENT
			} else {
				MARGEN_ERR_GENERATION_FAILED
			}
		}
	}
}

#[no_mangle]
pub unsafe extern "C" fn margen_world_faces_free(handle: *mut MargenWorldFaces) {
	if !handle.is_null() {
		drop(Box::from_raw(handle));
	}
}

#[no_mangle]
pub unsafe extern "C" fn margen_world_faces_count(handle: *const MargenWorldFaces) -> usize {
	if handle.is_null() {
		return 0;
	}
	(*handle).render_faces.len()
}

#[no_mangle]
pub unsafe extern "C" fn margen_world_faces_get_face(
	handle: *const MargenWorldFaces,
	face_index: usize,
	out_face: *mut MargenRenderFaceInfo,
) -> MargenStatus {
	if handle.is_null() || out_face.is_null() {
		set_last_error("null handle or out_face");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let faces = &(*handle).render_faces;
	let Some(face) = faces.get(face_index) else {
		set_last_error("face index out of range");
		return MARGEN_ERR_INVALID_ARGUMENT;
	};
	*out_face = MargenRenderFaceInfo {
		location_x: face.location.x,
		location_y: face.location.y,
		location_z: face.location.z,
		material_id: face.material_id,
		point_count: face.points.len() as u32,
		uv_count: face.uvs.len() as u32,
	};
	MARGEN_OK
}

#[no_mangle]
pub unsafe extern "C" fn margen_world_faces_get_point(
	handle: *const MargenWorldFaces,
	face_index: usize,
	point_index: usize,
	out_point: *mut MargenVec3,
) -> MargenStatus {
	if handle.is_null() || out_point.is_null() {
		set_last_error("null handle or out_point");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let faces = &(*handle).render_faces;
	let Some(face) = faces.get(face_index) else {
		set_last_error("face index out of range");
		return MARGEN_ERR_INVALID_ARGUMENT;
	};
	let Some(point) = face.points.get(point_index) else {
		set_last_error("point index out of range");
		return MARGEN_ERR_INVALID_ARGUMENT;
	};
	*out_point = MargenVec3 {
		x: point.x,
		y: point.y,
		z: point.z,
	};
	MARGEN_OK
}

#[no_mangle]
pub unsafe extern "C" fn margen_world_faces_bulk(
	handle: *const MargenWorldFaces,
	out_points: *mut *const MargenVec3,
	out_point_count: *mut usize,
	out_uvs: *mut *const MargenVec2,
	out_uv_count: *mut usize,
	out_faces: *mut *const MargenBulkFaceDesc,
	out_face_count: *mut usize,
) -> MargenStatus {
	clear_last_error();
	if handle.is_null()
		|| out_points.is_null()
		|| out_point_count.is_null()
		|| out_uvs.is_null()
		|| out_uv_count.is_null()
		|| out_faces.is_null()
		|| out_face_count.is_null()
	{
		set_last_error("null bulk export argument");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let bulk = &(*handle).bulk;
	*out_points = bulk.points.as_ptr();
	*out_point_count = bulk.points.len();
	*out_uvs = bulk.uvs.as_ptr();
	*out_uv_count = bulk.uvs.len();
	*out_faces = bulk.faces.as_ptr();
	*out_face_count = bulk.faces.len();
	MARGEN_OK
}

#[no_mangle]
pub unsafe extern "C" fn margen_world_faces_get_uv(
	handle: *const MargenWorldFaces,
	face_index: usize,
	uv_index: usize,
	out_uv: *mut MargenVec2,
) -> MargenStatus {
	if handle.is_null() || out_uv.is_null() {
		set_last_error("null handle or out_uv");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let faces = &(*handle).render_faces;
	let Some(face) = faces.get(face_index) else {
		set_last_error("face index out of range");
		return MARGEN_ERR_INVALID_ARGUMENT;
	};
	let Some(uv) = face.uvs.get(uv_index) else {
		set_last_error("uv index out of range");
		return MARGEN_ERR_INVALID_ARGUMENT;
	};
	*out_uv = MargenVec2 { x: uv.x, y: uv.y };
	MARGEN_OK
}

#[no_mangle]
pub unsafe extern "C" fn margen_world_faces_material_count(handle: *const MargenWorldFaces) -> usize {
	if handle.is_null() {
		return 0;
	}
	(*handle).materials.len()
}

#[no_mangle]
pub unsafe extern "C" fn margen_world_faces_get_material(
	handle: *const MargenWorldFaces,
	material_index: usize,
	out_material: *mut MargenMaterialSlot,
) -> MargenStatus {
	if handle.is_null() || out_material.is_null() {
		set_last_error("null handle or out_material");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let materials = &(*handle).materials;
	let Some(&(placeable_id, slot_index)) = materials.get(material_index) else {
		set_last_error("material index out of range");
		return MARGEN_ERR_INVALID_ARGUMENT;
	};
	*out_material = MargenMaterialSlot {
		placeable_id,
		slot_index,
	};
	MARGEN_OK
}

#[no_mangle]
pub unsafe extern "C" fn margen_world_faces_player_start(
	handle: *const MargenWorldFaces,
	out_x: *mut i32,
	out_y: *mut i32,
	out_z: *mut i32,
) -> MargenStatus {
	if handle.is_null() || out_x.is_null() || out_y.is_null() || out_z.is_null() {
		set_last_error("null handle or player_start output");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	*out_x = (*handle).player_start.x;
	*out_y = (*handle).player_start.y;
	*out_z = (*handle).player_start.z;
	MARGEN_OK
}

/// Bulk export of abstract actor placements. Pointers remain valid until
/// `margen_world_faces_free`. Hosts instantiate actors after mesh realization.
#[no_mangle]
pub unsafe extern "C" fn margen_world_faces_placements_bulk(
	handle: *const MargenWorldFaces,
	out_placements: *mut *const MargenActorPlacement,
	out_placement_count: *mut usize,
) -> MargenStatus {
	clear_last_error();
	if handle.is_null() || out_placements.is_null() || out_placement_count.is_null() {
		set_last_error("null placements bulk export argument");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let placements = &(*handle).placements;
	*out_placements = placements.as_ptr();
	*out_placement_count = placements.len();
	MARGEN_OK
}

/// Bulk export of production grid cells (incl. path bits). Pointers remain valid
/// until `margen_world_faces_free`.
#[no_mangle]
pub unsafe extern "C" fn margen_world_faces_cells_bulk(
	handle: *const MargenWorldFaces,
	out_cells: *mut *const MargenCell,
	out_cell_count: *mut usize,
) -> MargenStatus {
	clear_last_error();
	if handle.is_null() || out_cells.is_null() || out_cell_count.is_null() {
		set_last_error("null cells bulk export argument");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let cells = &(*handle).cells;
	*out_cells = cells.as_ptr();
	*out_cell_count = cells.len();
	MARGEN_OK
}

/// Well-known placeable id for the player spawn location marker.
#[no_mangle]
pub extern "C" fn margen_placeable_player_spawn() -> u32 {
	PLACEABLE_PLAYER_SPAWN
}

#[no_mangle]
pub unsafe extern "C" fn margen_resolve_cell_center(
	location_x: i32,
	location_y: i32,
	location_z: i32,
	cell_size_x: f32,
	cell_size_y: f32,
	cell_size_z: f32,
	out_center: *mut MargenVec3,
) -> MargenStatus {
	if out_center.is_null() {
		set_last_error("out_center is null");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let location = Vector3i::new(location_x, location_y, location_z);
	let cell_size = Vector3::new(cell_size_x, cell_size_y, cell_size_z);
	let center = resolve_cell_coordinates_scaled(cell_size, location);
	*out_center = MargenVec3 {
		x: center.x,
		y: center.y,
		z: center.z,
	};
	MARGEN_OK
}

/// Unit face direction for path connection spokes (RH Z-up). `direction` in `[0, 20)`.
#[no_mangle]
pub unsafe extern "C" fn margen_resolve_direction_vector(
	direction: i32,
	out_direction: *mut MargenVec3,
) -> MargenStatus {
	if out_direction.is_null() {
		set_last_error("out_direction is null");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	if direction < 0 || direction >= ALL_DIRECTIONS_COUNT as i32 {
		set_last_error("direction out of range");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let v = get_actual_direction_vector(direction as i8);
	*out_direction = MargenVec3 {
		x: v.x,
		y: v.y,
		z: v.z,
	};
	MARGEN_OK
}

/// Ideal hex prism corners (empty shared offsets) for cell-boundary visualization.
///
/// Writes [`HEX_CELL_CORNER_COUNT`] absolute positions into `out_corners`.
#[no_mangle]
pub unsafe extern "C" fn margen_resolve_default_cell_corners(
	location_x: i32,
	location_y: i32,
	location_z: i32,
	cell_size_x: f32,
	cell_size_y: f32,
	cell_size_z: f32,
	out_corners: *mut MargenVec3,
) -> MargenStatus {
	if out_corners.is_null() {
		set_last_error("out_corners is null");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let location = Vector3i::new(location_x, location_y, location_z);
	let cell_size = Vector3::new(cell_size_x, cell_size_y, cell_size_z);
	let empty = SharedCellVertexOffsets::new();
	let corners =
		resolve_absolute_cell_corner_coordinates(cell_size, cell_size * 0.5, &empty, location);
	let out = slice::from_raw_parts_mut(out_corners, HEX_CELL_CORNER_COUNT);
	for (dst, src) in out.iter_mut().zip(corners.iter()) {
		*dst = MargenVec3 {
			x: src.x,
			y: src.y,
			z: src.z,
		};
	}
	MARGEN_OK
}

/// Integer grid neighbor offset. `direction` in `[0, 20)`.
#[no_mangle]
pub unsafe extern "C" fn margen_resolve_grid_direction(
	direction: i32,
	out_offset: *mut MargenIVec3,
) -> MargenStatus {
	if out_offset.is_null() {
		set_last_error("out_offset is null");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	if direction < 0 || direction >= ALL_DIRECTIONS_COUNT as i32 {
		set_last_error("direction out of range");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let v = get_grid_direction_vector(direction as i8);
	*out_offset = MargenIVec3 {
		x: v.x,
		y: v.y,
		z: v.z,
	};
	MARGEN_OK
}

fn rsp_vec2(p: RspPoint) -> MargenVec2 {
	MargenVec2 {
		x: p.x as f32,
		y: p.y as f32,
	}
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MargenRspConstraint {
	pub subject: u32,
	pub reference: u32,
	pub angle: f32,
}

const RSP_NO_PARENT: u32 = u32::MAX;
/// "None" for indices in [`MargenRspJunction`].
const RSP_NONE: u32 = u32::MAX;

/// A junction ([`margen_rsp_graph_junctions`]): where two owners meet, on one line.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MargenRspJunction {
	/// Level whose tiling it belongs to (0 = design).
	pub level: i32,
	/// `MARGEN_RSP_CLAIM_NODE`, `MARGEN_RSP_CLAIM_GAP` or `MARGEN_RSP_OUTSIDE`; the first owner
	/// is on the left of `ends[0] → ends[1]`.
	pub owner_kinds: [u32; 2],
	/// Node or split id; 0 for the outside.
	pub owner_ids: [u32; 2],
	/// Meeting point indices.
	pub ends: [u32; 2],
	/// `MARGEN_RSP_SOURCE_WORLD` (index of the world edge, from world point i to i + 1) or
	/// `MARGEN_RSP_SOURCE_ATOM` (index of the wall between two atoms).
	pub source_kind: u32,
	pub source_index: u32,
	/// Final level: index of the realized constraint in the last layer, else `UINT32_MAX`.
	pub connection: u32,
	/// The containing junction one level up, else `UINT32_MAX`.
	pub parent: u32,
}

/// A form ([`margen_rsp_graph_articulation`]): a convex footprint with a height range.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MargenRspForm {
	/// `MARGEN_RSP_FORM_WALL`, `_POST`, `_LINTEL`, `_COVER` or `_THRESHOLD`.
	pub kind: u32,
	/// `MARGEN_RSP_FORM_OWNER_JUNCTION` (index into the junctions) or `_CORNER`.
	pub owner_kind: u32,
	pub owner_index: u32,
	pub z_low: f32,
	pub z_high: f32,
	/// Counter-clockwise footprint at `points[point_offset .. + point_count]`.
	pub point_offset: u32,
	pub point_count: u32,
}

/// A space claim's floor contract ([`margen_rsp_graph_articulation`]).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MargenRspFloor {
	/// `MARGEN_RSP_CLAIM_NODE` or `MARGEN_RSP_CLAIM_GAP`, and the node or split id.
	pub owner_kind: u32,
	pub owner_id: u32,
	pub point_offset: u32,
	pub point_count: u32,
}

/// A connection's opening contract ([`margen_rsp_graph_articulation`]).
#[repr(C)]
pub struct MargenRspOpening {
	pub junction: u32,
	/// Index of the realized constraint in the last layer.
	pub connection: u32,
	pub center: MargenVec2,
	pub width: f32,
	pub height: f32,
}

/// One owner's triangles of one surface ([`margen_rsp_graph_scene`]).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MargenRspChunk {
	/// `MARGEN_RSP_CHUNK_ROOM` (a room feature) or `MARGEN_RSP_CHUNK_FORM`.
	pub owner_kind: u32,
	/// Room: the claim's node or split id. Form: index into the articulation's forms.
	pub owner_id: u32,
	/// Room: `MARGEN_RSP_CLAIM_NODE` or `MARGEN_RSP_CLAIM_GAP`; form: 0.
	pub claim_kind: u32,
	/// `MARGEN_RSP_SURFACE_*`.
	pub surface: u32,
	pub index_begin: u32,
	pub index_count: u32,
}

/// A meeting point ([`margen_rsp_graph_junctions`]): where junctions end.
#[repr(C)]
pub struct MargenRspMeetingPoint {
	pub level: i32,
	/// Owners meeting here (counting the outside): 3+ is a corner, 2 a bend of the world.
	pub owner_count: u32,
	pub position: MargenVec2,
}

/// Configuration for [`margen_generate_rsp_graph`] (design input,
/// graph subdivision, layout and absolute scale). Values that are not finite or
/// are out of range fall back to their defaults.
///
/// - `design`: a sample design, by its index in [`margen_rsp_generation::SAMPLE_DESIGNS`]: 0 =
///   a single room, 1 = start → end (the end east of the start), 2 = branching, 3 = loop,
///   4 = loops, 5 = conflict, 6 = sizes; anything else is an error.
/// - `subdivisions`: level of the design rooms (clamped to `>= 0`).
/// - `loop_weight`: TernaryClosed share of each per-level form pool (default 2/3).
/// - `orientation_jitter`: largest random pattern turn, radians (default 15°, `>= 0`).
/// - `gap`: metres between the two sides of every separation (absolute scale; default 10,
///   `> 0`). Every output is in metres.
/// - `angle_tolerance`: largest deviation of a priority-1 edge from its intended direction,
///   radians (default 20°, in `(0, π/2)`).
/// - `off_route_priority`: priority of a child that carries none of its parent's connections,
///   as a fraction of the parent's (default 0.6, in `(0, 1]`). 1 gives every node priority 1:
///   no bending, the layout before priority.
/// - `weak_angle_tolerance`: largest deviation of a priority-0 edge, radians (default 60°, in
///   `[angle_tolerance, π/2)`; below `angle_tolerance` it is raised to it).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct MargenRspGraphConfig {
	pub design: i32,
	pub subdivisions: i32,
	pub loop_weight: f32,
	pub orientation_jitter: f32,
	pub gap: f32,
	pub angle_tolerance: f32,
	pub off_route_priority: f32,
	pub weak_angle_tolerance: f32,
}

/// Opaque handle: every node of every level with its position, plus each level's graph.
pub struct MargenRspGraph {
	node_ids: Vec<u32>,
	/// Parallel to `node_ids`; `u32::MAX` for design nodes.
	parent_ids: Vec<u32>,
	levels: Vec<i32>,
	positions: Vec<MargenVec2>,
	/// Parallel to `node_ids`: each node's priority (0–1).
	priorities: Vec<f32>,
	/// Parallel to `node_ids`: ranges into `reach_points`, each node's reach outline.
	reach_offsets: Vec<u32>,
	reach_counts: Vec<u32>,
	reach_points: Vec<MargenVec2>,
	/// Per level (design first, leaves last): ranges into `layer_node_ids`.
	layer_node_offsets: Vec<u32>,
	layer_node_counts: Vec<u32>,
	layer_node_ids: Vec<u32>,
	/// Per level: ranges into `layer_constraints` (intended angles).
	layer_constraint_offsets: Vec<u32>,
	layer_constraint_counts: Vec<u32>,
	layer_constraints: Vec<MargenRspConstraint>,
	/// Ownership: the world outline, then each claim's owner and points.
	world_points: Vec<MargenVec2>,
	claim_owner_kinds: Vec<u32>,
	claim_owner_ids: Vec<u32>,
	claim_point_offsets: Vec<u32>,
	claim_point_counts: Vec<u32>,
	claim_points: Vec<MargenVec2>,
	/// Junction topology of every level.
	junctions: Vec<MargenRspJunction>,
	meeting_points: Vec<MargenRspMeetingPoint>,
	/// Baseline articulation of the final level.
	forms: Vec<MargenRspForm>,
	floors: Vec<MargenRspFloor>,
	articulation_points: Vec<MargenVec2>,
	openings: Vec<MargenRspOpening>,
	/// Realized final level: flat-shaded mesh, chunks and the player spawn.
	scene_positions: Vec<MargenVec3>,
	scene_normals: Vec<MargenVec3>,
	scene_indices: Vec<u32>,
	scene_chunks: Vec<MargenRspChunk>,
	spawn: Option<MargenVec3>,
	/// How many of the design's requirements gave way.
	dropped_requirements: usize,
}

/// [`margen_rsp_graph_claims`] owner kind: a node of any level (`owner_id` = node id).
pub const MARGEN_RSP_CLAIM_NODE: u32 = 0;
/// [`margen_rsp_graph_claims`] owner kind: space a split leaves to none of its children
/// (`owner_id` = split node id).
pub const MARGEN_RSP_CLAIM_GAP: u32 = 1;
/// [`MargenRspJunction`] owner kind: beyond the world outline (`owner_id` = 0).
pub const MARGEN_RSP_OUTSIDE: u32 = 2;
/// [`margen_rsp_graph_claims`] owner kind: a route realizing a final-graph connection
/// (`owner_id` = its index in the final level's constraints).
pub const MARGEN_RSP_CLAIM_ROUTE: u32 = 3;
/// [`margen_rsp_graph_claims`] owner kind: space between the design rooms, owned by
/// the design (`owner_id` = 0).
pub const MARGEN_RSP_CLAIM_DESIGN: u32 = 4;
/// [`MargenRspJunction`] source kind: an edge of the world outline.
pub const MARGEN_RSP_SOURCE_WORLD: u32 = 1;
/// [`MargenRspJunction`] source kind: a wall between two atoms.
pub const MARGEN_RSP_SOURCE_ATOM: u32 = 2;
/// [`MargenRspForm`] kinds.
pub const MARGEN_RSP_FORM_WALL: u32 = 0;
pub const MARGEN_RSP_FORM_POST: u32 = 1;
pub const MARGEN_RSP_FORM_LINTEL: u32 = 2;
pub const MARGEN_RSP_FORM_COVER: u32 = 3;
pub const MARGEN_RSP_FORM_THRESHOLD: u32 = 4;
/// [`MargenRspForm`] owner kinds.
pub const MARGEN_RSP_FORM_OWNER_JUNCTION: u32 = 0;
pub const MARGEN_RSP_FORM_OWNER_CORNER: u32 = 1;
/// [`MargenRspChunk`] owner kinds.
pub const MARGEN_RSP_CHUNK_ROOM: u32 = 0;
pub const MARGEN_RSP_CHUNK_FORM: u32 = 1;
/// [`MargenRspChunk`] surfaces.
pub const MARGEN_RSP_SURFACE_FLOOR: u32 = 0;
pub const MARGEN_RSP_SURFACE_CEILING: u32 = 1;
pub const MARGEN_RSP_SURFACE_WALL: u32 = 2;
pub const MARGEN_RSP_SURFACE_POST: u32 = 3;
pub const MARGEN_RSP_SURFACE_LINTEL: u32 = 4;
pub const MARGEN_RSP_SURFACE_THRESHOLD: u32 = 5;
pub const MARGEN_RSP_SURFACE_COVER: u32 = 6;

fn rsp_vec3(p: RspPoint3) -> MargenVec3 {
	MargenVec3 {
		x: p.x as f32,
		y: p.y as f32,
		z: p.z as f32,
	}
}

/// A claim owner's kind and id.
fn rsp_claim_owner(owner: RspClaimOwner) -> (u32, u32) {
	match owner {
		RspClaimOwner::Node(id) => (MARGEN_RSP_CLAIM_NODE, id.0),
		RspClaimOwner::Gap { split } => (MARGEN_RSP_CLAIM_GAP, split.0),
		RspClaimOwner::Route { connection } => (MARGEN_RSP_CLAIM_ROUTE, connection as u32),
		RspClaimOwner::Design => (MARGEN_RSP_CLAIM_DESIGN, 0),
	}
}

fn rsp_junction_owner(owner: RspJunctionOwner) -> (u32, u32) {
	match owner {
		RspJunctionOwner::Claim(claim) => rsp_claim_owner(claim),
		RspJunctionOwner::Outside => (MARGEN_RSP_OUTSIDE, 0),
	}
}

/// The default gap in metres: about two atoms between separated subtrees.
const RSP_DEFAULT_GAP_METRES: f64 = 10.0;

fn rsp_graph_from_config(seed: i32, config: &MargenRspGraphConfig) -> Result<MargenRspGraph, String> {
	let levels = config.subdivisions.max(0);
	let design = u32::try_from(config.design).ok().and_then(|index| sample_design(index, levels)).ok_or_else(|| {
		let names: Vec<String> = SAMPLE_DESIGNS.iter().enumerate().map(|(i, name)| format!("{i} = {name}")).collect();
		format!("unknown RSP design {} ({})", config.design, names.join(", "))
	})?;
	let loop_weight = if config.loop_weight.is_finite() {
		config.loop_weight.clamp(0.0, 1.0)
	} else {
		DEFAULT_LOOP_WEIGHT
	};
	let subdivision_defaults = RspGraphSubdivisionConfig::default();
	let jitter = f64::from(config.orientation_jitter);
	let subdivision = RspGraphSubdivisionConfig {
		orientation_jitter: if jitter.is_finite() && jitter >= 0.0 {
			jitter
		} else {
			subdivision_defaults.orientation_jitter
		},
		off_route_priority: clamp_off_route_priority(config.off_route_priority),
		line_up: subdivision_defaults.line_up,
	};
	let distance_defaults = RspDistanceConfig::default();
	let gap = f64::from(config.gap);
	let gap = if gap.is_finite() && gap > 0.0 {
		gap
	} else {
		RSP_DEFAULT_GAP_METRES
	};
	let tolerance = f64::from(config.angle_tolerance);
	let angle_tolerance = if tolerance.is_finite() && tolerance > 0.0 && tolerance < std::f64::consts::FRAC_PI_2 {
		tolerance
	} else {
		distance_defaults.angle_tolerance
	};
	let weak = f64::from(config.weak_angle_tolerance);
	let weak_angle_tolerance = if weak.is_finite() && weak > 0.0 && weak < std::f64::consts::FRAC_PI_2 {
		weak.max(angle_tolerance)
	} else {
		distance_defaults.weak_angle_tolerance.max(angle_tolerance)
	};
	let atom_config = RspAtomConfig::default();
	// Graph subdivision and layout run at gap 1; absolute scale converts to metres.
	let distance = RspDistanceConfig {
		gap: distance_defaults.gap,
		angle_tolerance,
		weak_angle_tolerance,
		door: atom_config.door_share(gap).map_err(|e| format!("RSP atoms failed: {e:?}"))?,
		..distance_defaults
	};

	let mut dice = Dice::new(seed);
	let layout = generate_layout(design, &mut dice, loop_weight, &subdivision, &distance)
		.map_err(|e| format!("RSP layout failed: {e:?}"))?;
	let dropped_requirements = layout.dropped.len();
	let (history, separations, relative) = (layout.history, layout.separations, layout.placement);
	debug_assert_eq!(validate_priorities(&history), Ok(()));
	debug_assert_eq!(validate_placement(&history, &separations, &relative, &distance), Ok(()));
	debug_assert_eq!(validate_clear_paths(&history, &relative, &distance), Ok(()));
	let placement = apply_absolute_scale(&relative, gap);
	let claims = derive_atoms(&history, &placement, &atom_config, &mut dice)
		.map_err(|e| format!("RSP atoms failed: {e:?}"))?;
	debug_assert_eq!(validate_atoms(&history, &claims), Ok(()));
	let junctions = derive_junctions(&history, &claims);
	debug_assert_eq!(validate_junctions(&history, &claims, &junctions), Ok(()));
	let articulation_config = RspArticulationConfig::default();
	let articulation = articulate(&history, &placement, &claims, &junctions, &articulation_config)
		.map_err(|e| format!("RSP articulation failed: {e:?}"))?;
	debug_assert_eq!(
		validate_articulation(&history, &claims, &junctions, &articulation),
		Ok(())
	);
	let scene = realize_scene(
		&history,
		&placement,
		&junctions,
		&articulation,
		seed,
		&articulation_config,
		&baseline_pool(),
		&baseline_modules(),
	)
	.map_err(|e| format!("RSP realization failed: {e:?}"))?;
	debug_assert_eq!(validate_scene(&articulation, &scene, &articulation_config), Ok(()));

	let mut nodes: std::collections::BTreeMap<u32, (u32, i32, f32)> = std::collections::BTreeMap::new();
	let mut outlines: std::collections::BTreeMap<u32, Vec<RspPoint>> = std::collections::BTreeMap::new();
	for graph in &history.graphs {
		for node in graph.nodes.values() {
			nodes.insert(node.id.0, (node.parent.map_or(RSP_NO_PARENT, |p| p.0), node.level, node.priority));
			outlines.insert(node.id.0, reach_outline(&placement, graph, node.id));
		}
	}
	let mut target = MargenRspGraph {
		node_ids: Vec::with_capacity(nodes.len()),
		parent_ids: Vec::with_capacity(nodes.len()),
		levels: Vec::with_capacity(nodes.len()),
		positions: Vec::with_capacity(nodes.len()),
		priorities: Vec::with_capacity(nodes.len()),
		reach_offsets: Vec::with_capacity(nodes.len()),
		reach_counts: Vec::with_capacity(nodes.len()),
		reach_points: Vec::new(),
		dropped_requirements,
		layer_node_offsets: Vec::new(),
		layer_node_counts: Vec::new(),
		layer_node_ids: Vec::new(),
		layer_constraint_offsets: Vec::new(),
		layer_constraint_counts: Vec::new(),
		layer_constraints: Vec::new(),
		world_points: claims.world.points.iter().map(|p| rsp_vec2(*p)).collect(),
		claim_owner_kinds: Vec::with_capacity(claims.claims.len()),
		claim_owner_ids: Vec::with_capacity(claims.claims.len()),
		claim_point_offsets: Vec::with_capacity(claims.claims.len()),
		claim_point_counts: Vec::with_capacity(claims.claims.len()),
		claim_points: Vec::new(),
		junctions: junctions
			.junctions
			.iter()
			.map(|j| {
				let owners = j.owners.map(rsp_junction_owner);
				let (source_kind, source_index) = match j.source {
					RspEdgeSource::World(i) => (MARGEN_RSP_SOURCE_WORLD, i as u32),
					RspEdgeSource::Atom(i) => (MARGEN_RSP_SOURCE_ATOM, i as u32),
				};
				MargenRspJunction {
					level: j.level as i32,
					owner_kinds: owners.map(|o| o.0),
					owner_ids: owners.map(|o| o.1),
					ends: j.ends.map(|e| e as u32),
					source_kind,
					source_index,
					connection: j.connection.map_or(RSP_NONE, |c| c as u32),
					parent: j.parent.map_or(RSP_NONE, |p| p as u32),
				}
			})
			.collect(),
		meeting_points: junctions
			.points
			.iter()
			.map(|p| MargenRspMeetingPoint {
				level: p.level as i32,
				owner_count: p.owners.len() as u32,
				position: rsp_vec2(p.position),
			})
			.collect(),
		forms: Vec::with_capacity(articulation.forms.len()),
		floors: Vec::with_capacity(articulation.floors.len()),
		articulation_points: Vec::new(),
		scene_positions: scene.positions.iter().map(|p| rsp_vec3(*p)).collect(),
		scene_normals: scene.normals.iter().map(|p| rsp_vec3(*p)).collect(),
		scene_indices: scene.indices.clone(),
		scene_chunks: scene
			.chunks
			.iter()
			.map(|c| {
				let (owner_kind, owner_id, claim_kind) = match c.owner {
					RspChunkOwner::Room(claim) => {
						let (kind, id) = rsp_claim_owner(claim);
						(MARGEN_RSP_CHUNK_ROOM, id, kind)
					}
					RspChunkOwner::Form(f) => (MARGEN_RSP_CHUNK_FORM, f as u32, 0),
				};
				MargenRspChunk {
					owner_kind,
					owner_id,
					claim_kind,
					surface: match c.surface {
						RspSurface::Floor => MARGEN_RSP_SURFACE_FLOOR,
						RspSurface::Ceiling => MARGEN_RSP_SURFACE_CEILING,
						RspSurface::Wall => MARGEN_RSP_SURFACE_WALL,
						RspSurface::Post => MARGEN_RSP_SURFACE_POST,
						RspSurface::Lintel => MARGEN_RSP_SURFACE_LINTEL,
						RspSurface::Threshold => MARGEN_RSP_SURFACE_THRESHOLD,
						RspSurface::Cover => MARGEN_RSP_SURFACE_COVER,
					},
					index_begin: c.index_begin as u32,
					index_count: c.index_count as u32,
				}
			})
			.collect(),
		spawn: scene.spawn.map(rsp_vec3),
		openings: articulation
			.openings
			.iter()
			.map(|o| MargenRspOpening {
				junction: o.junction as u32,
				connection: o.connection as u32,
				center: rsp_vec2(o.center),
				width: o.width as f32,
				height: o.height as f32,
			})
			.collect(),
	};
	for form in &articulation.forms {
		let (owner_kind, owner_index) = match form.owner {
			RspFormOwner::Junction(j) => (MARGEN_RSP_FORM_OWNER_JUNCTION, j as u32),
			RspFormOwner::Corner(c) => (MARGEN_RSP_FORM_OWNER_CORNER, c as u32),
		};
		target.forms.push(MargenRspForm {
			kind: match form.kind {
				RspFormKind::Wall => MARGEN_RSP_FORM_WALL,
				RspFormKind::Post => MARGEN_RSP_FORM_POST,
				RspFormKind::Lintel => MARGEN_RSP_FORM_LINTEL,
				RspFormKind::Cover => MARGEN_RSP_FORM_COVER,
				RspFormKind::Threshold => MARGEN_RSP_FORM_THRESHOLD,
			},
			owner_kind,
			owner_index,
			z_low: form.z.0 as f32,
			z_high: form.z.1 as f32,
			point_offset: target.articulation_points.len() as u32,
			point_count: form.footprint.points.len() as u32,
		});
		target.articulation_points.extend(form.footprint.points.iter().map(|p| rsp_vec2(*p)));
	}
	for floor in &articulation.floors {
		let (owner_kind, owner_id) = rsp_claim_owner(floor.claim);
		target.floors.push(MargenRspFloor {
			owner_kind,
			owner_id,
			point_offset: target.articulation_points.len() as u32,
			point_count: floor.region.points.len() as u32,
		});
		target.articulation_points.extend(floor.region.points.iter().map(|p| rsp_vec2(*p)));
	}
	for claim in &claims.claims {
		let (kind, id) = rsp_claim_owner(claim.owner);
		target.claim_owner_kinds.push(kind);
		target.claim_owner_ids.push(id);
		target.claim_point_offsets.push(target.claim_points.len() as u32);
		target.claim_point_counts.push(claim.region.points.len() as u32);
		target.claim_points.extend(claim.region.points.iter().map(|p| rsp_vec2(*p)));
	}
	for (id, (parent, level, priority)) in &nodes {
		target.node_ids.push(*id);
		target.parent_ids.push(*parent);
		target.levels.push(*level);
		target.priorities.push(*priority);
		target.positions.push(rsp_vec2(placement.positions[&RspNodeId(*id)]));
		let outline = outlines.get(id).map_or(&[][..], Vec::as_slice);
		target.reach_offsets.push(target.reach_points.len() as u32);
		target.reach_counts.push(outline.len() as u32);
		target.reach_points.extend(outline.iter().map(|p| rsp_vec2(*p)));
	}
	for graph in &history.graphs {
		target.layer_node_offsets.push(target.layer_node_ids.len() as u32);
		target.layer_node_counts.push(graph.nodes.len() as u32);
		target.layer_node_ids.extend(graph.nodes.keys().map(|id| id.0));
		target.layer_constraint_offsets.push(target.layer_constraints.len() as u32);
		target.layer_constraint_counts.push(graph.constraints.len() as u32);
		target.layer_constraints.extend(graph.constraints.iter().map(|c| MargenRspConstraint {
			subject: c.subject.0,
			reference: c.reference.0,
			angle: c.angle,
		}));
	}
	Ok(target)
}

/// A node's reach outline in metres ([`margen_rsp_generation::outline`]): empty without arms.
/// Its connections without an arm are those of its level whose direction no arm takes.
fn reach_outline(placement: &RspPlacement, graph: &margen_rsp::RspGraph, node: RspNodeId) -> Vec<RspPoint> {
	let arms = placement.arms(node);
	let Some(at) = placement.positions.get(&node).copied() else {
		return Vec::new();
	};
	let takes = |angle: f64| arms.iter().any(|arm| arm.toward.is_some() && (angle - arm.angle).rem_euclid(std::f64::consts::TAU).min((arm.angle - angle).rem_euclid(std::f64::consts::TAU)) < 1e-6);
	let bare: Vec<f64> = graph
		.constraints
		.iter()
		.filter_map(|c| {
			let angle = f64::from(c.angle);
			match (c.reference == node, c.subject == node) {
				(true, _) => Some(angle),
				(_, true) => Some(angle + std::f64::consts::PI),
				_ => None,
			}
		})
		.filter(|angle| !takes(*angle))
		.collect();
	outline(arms, &bare)
		.into_iter()
		.map(|vertex| match vertex {
			RspOutlineVertex::Point => at,
			RspOutlineVertex::Arm(k) => arms[k].end(at, placement.gap),
		})
		.collect()
}

/// RSP graph: design input → graph subdivision → separations → distance
/// resolution. Positions are in metres after absolute scale (margen XY). Free with
/// [`margen_rsp_graph_free`].
#[no_mangle]
pub unsafe extern "C" fn margen_generate_rsp_graph(
	seed: i32,
	config: *const MargenRspGraphConfig,
	out_handle: *mut *mut MargenRspGraph,
) -> MargenStatus {
	clear_last_error();
	if config.is_null() || out_handle.is_null() {
		set_last_error("null pointer in margen_generate_rsp_graph");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	match rsp_graph_from_config(seed, &*config) {
		Ok(target) => {
			*out_handle = Box::into_raw(Box::new(target));
			MARGEN_OK
		}
		Err(message) => {
			set_last_error(&message);
			if !(0..SAMPLE_DESIGNS.len() as i32).contains(&(*config).design) {
				MARGEN_ERR_INVALID_ARGUMENT
			} else {
				MARGEN_ERR_GENERATION_FAILED
			}
		}
	}
}

#[no_mangle]
pub unsafe extern "C" fn margen_rsp_graph_free(handle: *mut MargenRspGraph) {
	if handle.is_null() {
		return;
	}
	drop(Box::from_raw(handle));
}

/// Every node of every level, sorted by id, with parallel parent ids (`UINT32_MAX` for
/// design nodes), levels and positions. Pointers valid until `margen_rsp_graph_free`.
#[no_mangle]
pub unsafe extern "C" fn margen_rsp_graph_nodes(
	handle: *const MargenRspGraph,
	out_node_ids: *mut *const u32,
	out_parent_ids: *mut *const u32,
	out_levels: *mut *const i32,
	out_positions: *mut *const MargenVec2,
	out_node_count: *mut usize,
) -> MargenStatus {
	clear_last_error();
	if handle.is_null()
		|| out_node_ids.is_null()
		|| out_parent_ids.is_null()
		|| out_levels.is_null()
		|| out_positions.is_null()
		|| out_node_count.is_null()
	{
		set_last_error("null pointer in margen_rsp_graph_nodes");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let target = &*handle;
	*out_node_ids = target.node_ids.as_ptr();
	*out_parent_ids = target.parent_ids.as_ptr();
	*out_levels = target.levels.as_ptr();
	*out_positions = target.positions.as_ptr();
	*out_node_count = target.node_ids.len();
	MARGEN_OK
}

/// Each node's priority (0–1), parallel to [`margen_rsp_graph_nodes`]. Pointer valid until
/// `margen_rsp_graph_free`.
#[no_mangle]
pub unsafe extern "C" fn margen_rsp_graph_node_priorities(
	handle: *const MargenRspGraph,
	out_priorities: *mut *const f32,
	out_count: *mut usize,
) -> MargenStatus {
	clear_last_error();
	if handle.is_null() || out_priorities.is_null() || out_count.is_null() {
		set_last_error("null pointer in margen_rsp_graph_node_priorities");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let target = &*handle;
	*out_priorities = target.priorities.as_ptr();
	*out_count = target.priorities.len();
	MARGEN_OK
}

/// Each node's reach outline (`docs/rsp.md`, Reach), parallel to [`margen_rsp_graph_nodes`]:
/// its vertices in order, in metres, at `reach_points[offsets[i] .. + counts[i]]`. It runs
/// through its arms' ends, and through the node's own point where a connection without an arm
/// leaves or neighbouring arms are half a turn or more apart; the node reaches half a gap beyond
/// it. A node without arms has none: it reaches half a gap round its point. Pointers valid until
/// `margen_rsp_graph_free`.
#[no_mangle]
pub unsafe extern "C" fn margen_rsp_graph_reach(
	handle: *const MargenRspGraph,
	out_offsets: *mut *const u32,
	out_counts: *mut *const u32,
	out_points: *mut *const MargenVec2,
	out_node_count: *mut usize,
) -> MargenStatus {
	clear_last_error();
	if handle.is_null() || out_offsets.is_null() || out_counts.is_null() || out_points.is_null() || out_node_count.is_null() {
		set_last_error("null pointer in margen_rsp_graph_reach");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let target = &*handle;
	*out_offsets = target.reach_offsets.as_ptr();
	*out_counts = target.reach_counts.as_ptr();
	*out_points = target.reach_points.as_ptr();
	*out_node_count = target.reach_offsets.len();
	MARGEN_OK
}

/// How many of the design's requirements gave way to stronger ones they conflict with.
#[no_mangle]
pub unsafe extern "C" fn margen_rsp_graph_dropped_requirements(handle: *const MargenRspGraph, out_count: *mut usize) -> MargenStatus {
	clear_last_error();
	if handle.is_null() || out_count.is_null() {
		set_last_error("null pointer in margen_rsp_graph_dropped_requirements");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	*out_count = (*handle).dropped_requirements;
	MARGEN_OK
}

/// Each level's graph (design first, leaves last): node ids at
/// `layer_node_ids[node_offsets[k] .. + node_counts[k]]` and constraints (intended angles) at
/// `layer_constraints[constraint_offsets[k] .. + constraint_counts[k]]`.
#[no_mangle]
pub unsafe extern "C" fn margen_rsp_graph_layers(
	handle: *const MargenRspGraph,
	out_layer_count: *mut usize,
	out_node_offsets: *mut *const u32,
	out_node_counts: *mut *const u32,
	out_layer_node_ids: *mut *const u32,
	out_constraint_offsets: *mut *const u32,
	out_constraint_counts: *mut *const u32,
	out_layer_constraints: *mut *const MargenRspConstraint,
) -> MargenStatus {
	clear_last_error();
	if handle.is_null()
		|| out_layer_count.is_null()
		|| out_node_offsets.is_null()
		|| out_node_counts.is_null()
		|| out_layer_node_ids.is_null()
		|| out_constraint_offsets.is_null()
		|| out_constraint_counts.is_null()
		|| out_layer_constraints.is_null()
	{
		set_last_error("null pointer in margen_rsp_graph_layers");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let target = &*handle;
	*out_layer_count = target.layer_node_offsets.len();
	*out_node_offsets = target.layer_node_offsets.as_ptr();
	*out_node_counts = target.layer_node_counts.as_ptr();
	*out_layer_node_ids = target.layer_node_ids.as_ptr();
	*out_constraint_offsets = target.layer_constraint_offsets.as_ptr();
	*out_constraint_counts = target.layer_constraint_counts.as_ptr();
	*out_layer_constraints = target.layer_constraints.as_ptr();
	MARGEN_OK
}

/// Claims (ownership): the convex world outline (counter-clockwise), then every claim with its
/// owner (`MARGEN_RSP_CLAIM_NODE` and a node id, or `MARGEN_RSP_CLAIM_GAP` and a split id) and
/// its convex counter-clockwise points at `points[point_offsets[k] .. + point_counts[k]]`.
/// Node claims come first by node id, then gap claims by split id. Pointers valid until
/// `margen_rsp_graph_free`.
#[no_mangle]
pub unsafe extern "C" fn margen_rsp_graph_claims(
	handle: *const MargenRspGraph,
	out_world_points: *mut *const MargenVec2,
	out_world_count: *mut usize,
	out_owner_kinds: *mut *const u32,
	out_owner_ids: *mut *const u32,
	out_point_offsets: *mut *const u32,
	out_point_counts: *mut *const u32,
	out_points: *mut *const MargenVec2,
	out_claim_count: *mut usize,
) -> MargenStatus {
	clear_last_error();
	if handle.is_null()
		|| out_world_points.is_null()
		|| out_world_count.is_null()
		|| out_owner_kinds.is_null()
		|| out_owner_ids.is_null()
		|| out_point_offsets.is_null()
		|| out_point_counts.is_null()
		|| out_points.is_null()
		|| out_claim_count.is_null()
	{
		set_last_error("null pointer in margen_rsp_graph_claims");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let target = &*handle;
	*out_world_points = target.world_points.as_ptr();
	*out_world_count = target.world_points.len();
	*out_owner_kinds = target.claim_owner_kinds.as_ptr();
	*out_owner_ids = target.claim_owner_ids.as_ptr();
	*out_point_offsets = target.claim_point_offsets.as_ptr();
	*out_point_counts = target.claim_point_counts.as_ptr();
	*out_points = target.claim_points.as_ptr();
	*out_claim_count = target.claim_owner_kinds.len();
	MARGEN_OK
}

/// Junction topology of every level (docs/rsp.md, Junctions): each junction (two owners
/// meeting on one line, with its meeting points, the final-level constraint it realizes and
/// its parent one level up), then every meeting point. Ordered by level, design first.
/// Pointers valid until `margen_rsp_graph_free`.
#[no_mangle]
pub unsafe extern "C" fn margen_rsp_graph_junctions(
	handle: *const MargenRspGraph,
	out_junctions: *mut *const MargenRspJunction,
	out_junction_count: *mut usize,
	out_points: *mut *const MargenRspMeetingPoint,
	out_point_count: *mut usize,
) -> MargenStatus {
	clear_last_error();
	if handle.is_null()
		|| out_junctions.is_null()
		|| out_junction_count.is_null()
		|| out_points.is_null()
		|| out_point_count.is_null()
	{
		set_last_error("null pointer in margen_rsp_graph_junctions");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let target = &*handle;
	*out_junctions = target.junctions.as_ptr();
	*out_junction_count = target.junctions.len();
	*out_points = target.meeting_points.as_ptr();
	*out_point_count = target.meeting_points.len();
	MARGEN_OK
}

/// Baseline articulation of the final level (docs/rsp.md, Articulation): every form (walls,
/// posts, lintels, cover forms) with its owner, heights and footprint; every space claim's
/// floor contract; and every connection's opening contract, by constraint index. Footprints
/// and floors index the shared `points`. Pointers valid until `margen_rsp_graph_free`.
#[no_mangle]
pub unsafe extern "C" fn margen_rsp_graph_articulation(
	handle: *const MargenRspGraph,
	out_forms: *mut *const MargenRspForm,
	out_form_count: *mut usize,
	out_floors: *mut *const MargenRspFloor,
	out_floor_count: *mut usize,
	out_points: *mut *const MargenVec2,
	out_point_count: *mut usize,
	out_openings: *mut *const MargenRspOpening,
	out_opening_count: *mut usize,
) -> MargenStatus {
	clear_last_error();
	if handle.is_null()
		|| out_forms.is_null()
		|| out_form_count.is_null()
		|| out_floors.is_null()
		|| out_floor_count.is_null()
		|| out_points.is_null()
		|| out_point_count.is_null()
		|| out_openings.is_null()
		|| out_opening_count.is_null()
	{
		set_last_error("null pointer in margen_rsp_graph_articulation");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let target = &*handle;
	*out_forms = target.forms.as_ptr();
	*out_form_count = target.forms.len();
	*out_floors = target.floors.as_ptr();
	*out_floor_count = target.floors.len();
	*out_points = target.articulation_points.as_ptr();
	*out_point_count = target.articulation_points.len();
	*out_openings = target.openings.as_ptr();
	*out_opening_count = target.openings.len();
	MARGEN_OK
}

/// The realized final level (docs/rsp.md, Baseline modules and scene): a flat-shaded triangle
/// mesh in margen XYZ (Z up, metres, counter-clockwise outward; floors' tops at z = 0),
/// its chunks (one owner's triangles of one surface), and the player spawn on the start
/// room's floor (`out_has_spawn` 0 when there is none). Pointers valid until
/// `margen_rsp_graph_free`.
#[no_mangle]
pub unsafe extern "C" fn margen_rsp_graph_scene(
	handle: *const MargenRspGraph,
	out_positions: *mut *const MargenVec3,
	out_normals: *mut *const MargenVec3,
	out_vertex_count: *mut usize,
	out_indices: *mut *const u32,
	out_index_count: *mut usize,
	out_chunks: *mut *const MargenRspChunk,
	out_chunk_count: *mut usize,
	out_spawn: *mut MargenVec3,
	out_has_spawn: *mut i32,
) -> MargenStatus {
	clear_last_error();
	if handle.is_null()
		|| out_positions.is_null()
		|| out_normals.is_null()
		|| out_vertex_count.is_null()
		|| out_indices.is_null()
		|| out_index_count.is_null()
		|| out_chunks.is_null()
		|| out_chunk_count.is_null()
		|| out_spawn.is_null()
		|| out_has_spawn.is_null()
	{
		set_last_error("null pointer in margen_rsp_graph_scene");
		return MARGEN_ERR_INVALID_ARGUMENT;
	}
	let target = &*handle;
	*out_positions = target.scene_positions.as_ptr();
	*out_normals = target.scene_normals.as_ptr();
	*out_vertex_count = target.scene_positions.len();
	*out_indices = target.scene_indices.as_ptr();
	*out_index_count = target.scene_indices.len();
	*out_chunks = target.scene_chunks.as_ptr();
	*out_chunk_count = target.scene_chunks.len();
	match target.spawn {
		Some(p) => {
			*out_spawn = p;
			*out_has_spawn = 1;
		}
		None => {
			*out_spawn = MargenVec3 { x: 0.0, y: 0.0, z: 0.0 };
			*out_has_spawn = 0;
		}
	}
	MARGEN_OK
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn ffi_off_route_priority_one_gives_every_node_priority_one() {
		unsafe {
			for design in [0, 1] {
				let config = MargenRspGraphConfig {
					design,
					subdivisions: 3,
					loop_weight: 2.0 / 3.0,
					orientation_jitter: f32::NAN,
					gap: 10.0,
					angle_tolerance: 0.0,
					off_route_priority: 1.0,
					weak_angle_tolerance: 0.0,
				};
				let mut handle: *mut MargenRspGraph = ptr::null_mut();
				assert_eq!(margen_generate_rsp_graph(4, &config, &mut handle), MARGEN_OK);
				let target = &*handle;
				assert!(target.priorities.iter().all(|p| *p == 1.0));

				let graph_design = sample_design(design as u32, 3).unwrap();
				let subdivision = RspGraphSubdivisionConfig {
					off_route_priority: 1.0,
					..RspGraphSubdivisionConfig::default()
				};
				let layout =
					generate_layout(graph_design, &mut Dice::new(4), DEFAULT_LOOP_WEIGHT, &subdivision, &RspDistanceConfig::default()).unwrap();
				let placement = apply_absolute_scale(&layout.placement, 10.0);
				assert_eq!(target.node_ids.len(), placement.positions.len());
				for (id, p) in target.node_ids.iter().zip(&target.positions) {
					let q = rsp_vec2(placement.positions[&RspNodeId(*id)]);
					assert_eq!((p.x, p.y), (q.x, q.y));
				}
				margen_rsp_graph_free(handle);
			}
		}
	}

	#[test]
	fn ffi_rsp_graph_smoke() {
		unsafe {
			for design in 0..SAMPLE_DESIGNS.len() as i32 {
				let config = MargenRspGraphConfig {
					design,
					subdivisions: 3,
					loop_weight: 2.0 / 3.0,
					orientation_jitter: f32::NAN,
					gap: -1.0,
					angle_tolerance: 0.0,
					off_route_priority: 0.0,
					weak_angle_tolerance: 0.0,
				};
				let mut handle: *mut MargenRspGraph = ptr::null_mut();
				assert_eq!(margen_generate_rsp_graph(5, &config, &mut handle), MARGEN_OK);
				assert!(!handle.is_null());

				let mut ids: *const u32 = ptr::null();
				let mut parents: *const u32 = ptr::null();
				let mut levels: *const i32 = ptr::null();
				let mut positions: *const MargenVec2 = ptr::null();
				let mut count = 0usize;
				assert_eq!(
					margen_rsp_graph_nodes(handle, &mut ids, &mut parents, &mut levels, &mut positions, &mut count),
					MARGEN_OK
				);
				let ids = slice::from_raw_parts(ids, count);
				let parents = slice::from_raw_parts(parents, count);
				let levels = slice::from_raw_parts(levels, count);
				let positions = slice::from_raw_parts(positions, count);
				assert!(ids.windows(2).all(|w| w[0] < w[1]));
				assert!(positions.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
				assert!(levels.iter().all(|l| (0..=3).contains(l)));

				let mut priorities: *const f32 = ptr::null();
				let mut priority_count = 0usize;
				assert_eq!(margen_rsp_graph_node_priorities(handle, &mut priorities, &mut priority_count), MARGEN_OK);
				assert_eq!(priority_count, count);
				let priorities = slice::from_raw_parts(priorities, priority_count);
				assert!(priorities.iter().all(|p| (0.0..=1.0).contains(p)));
				if design < 2 {
					assert!(parents.iter().zip(priorities).filter(|(p, _)| **p == RSP_NO_PARENT).all(|(_, q)| *q == 1.0));
				}

				let (mut offsets, mut counts, mut points): (*const u32, *const u32, *const MargenVec2) = (ptr::null(), ptr::null(), ptr::null());
				let mut reach_count = 0usize;
				assert_eq!(margen_rsp_graph_reach(handle, &mut offsets, &mut counts, &mut points, &mut reach_count), MARGEN_OK);
				assert_eq!(reach_count, count);
				let (offsets, counts) = (slice::from_raw_parts(offsets, count), slice::from_raw_parts(counts, count));
				let total = counts.iter().sum::<u32>() as usize;
				let points = slice::from_raw_parts(points, total);
				assert!(offsets.iter().zip(counts).all(|(o, c)| (*o + *c) as usize <= total));
				assert!(points.iter().all(|p| p.x.is_finite() && p.y.is_finite()));
				// Every room has today's size as arms; the sizes design's rooms reach from the top.
				assert!(levels.iter().zip(counts).any(|(l, c)| *l == 0 && *c > 0));
				if SAMPLE_DESIGNS[design as usize] == "sizes" {
					assert!(parents.iter().zip(counts).any(|(p, c)| *p == RSP_NO_PARENT && *c > 0));
				}
				let mut dropped = usize::MAX;
				assert_eq!(margen_rsp_graph_dropped_requirements(handle, &mut dropped), MARGEN_OK);
				assert_eq!(dropped, if SAMPLE_DESIGNS[design as usize] == "conflict" { 2 } else { 0 });
				assert!(priorities.iter().any(|p| *p < 1.0), "default off-route priority is 0.6");

				let mut layer_count = 0usize;
				let mut node_offsets: *const u32 = ptr::null();
				let mut node_counts: *const u32 = ptr::null();
				let mut layer_nodes: *const u32 = ptr::null();
				let mut constraint_offsets: *const u32 = ptr::null();
				let mut constraint_counts: *const u32 = ptr::null();
				let mut layer_constraints: *const MargenRspConstraint = ptr::null();
				assert_eq!(
					margen_rsp_graph_layers(
						handle,
						&mut layer_count,
						&mut node_offsets,
						&mut node_counts,
						&mut layer_nodes,
						&mut constraint_offsets,
						&mut constraint_counts,
						&mut layer_constraints,
					),
					MARGEN_OK
				);
				assert_eq!(layer_count, 4);
				assert_eq!(*node_counts, [1, 2, 7, 8, 9, 2, 4][design as usize], "rooms of design {design}");
				let node_offsets = slice::from_raw_parts(node_offsets, layer_count);
				let node_counts = slice::from_raw_parts(node_counts, layer_count);
				let constraint_offsets = slice::from_raw_parts(constraint_offsets, layer_count);
				let constraint_counts = slice::from_raw_parts(constraint_counts, layer_count);
				let total_nodes = (node_offsets[layer_count - 1] + node_counts[layer_count - 1]) as usize;
				let total_constraints =
					(constraint_offsets[layer_count - 1] + constraint_counts[layer_count - 1]) as usize;
				let layer_nodes = slice::from_raw_parts(layer_nodes, total_nodes);
				let layer_constraints = slice::from_raw_parts(layer_constraints, total_constraints);
				for k in 0..layer_count {
					let nodes = &layer_nodes[node_offsets[k] as usize..][..node_counts[k] as usize];
					assert!(nodes.iter().all(|n| ids.binary_search(n).is_ok()));
					let constraints =
						&layer_constraints[constraint_offsets[k] as usize..][..constraint_counts[k] as usize];
					for c in constraints {
						assert!(nodes.contains(&c.subject) && nodes.contains(&c.reference));
					}
					if k + 1 == layer_count {
						assert!(nodes.iter().all(|n| levels[ids.binary_search(n).unwrap()] == 0));
					}
				}

				let mut world: *const MargenVec2 = ptr::null();
				let mut world_count = 0usize;
				let mut kinds: *const u32 = ptr::null();
				let mut owners: *const u32 = ptr::null();
				let mut point_offsets: *const u32 = ptr::null();
				let mut point_counts: *const u32 = ptr::null();
				let mut points: *const MargenVec2 = ptr::null();
				let mut claim_count = 0usize;
				assert_eq!(
					margen_rsp_graph_claims(
						handle,
						&mut world,
						&mut world_count,
						&mut kinds,
						&mut owners,
						&mut point_offsets,
						&mut point_counts,
						&mut points,
						&mut claim_count,
					),
					MARGEN_OK
				);
				assert!(world_count >= 3);
				let kinds = slice::from_raw_parts(kinds, claim_count);
				let owners = slice::from_raw_parts(owners, claim_count);
				let point_counts = slice::from_raw_parts(point_counts, claim_count);
				let node_claims: Vec<u32> = kinds
					.iter()
					.zip(owners)
					.filter(|(k, _)| **k == MARGEN_RSP_CLAIM_NODE)
					.map(|(_, id)| *id)
					.collect();
				// Rooms own several atoms each; the rest is routes and owned space.
				assert!(kinds.iter().all(|k| *k <= MARGEN_RSP_CLAIM_DESIGN && *k != MARGEN_RSP_OUTSIDE));
				let rooms: std::collections::BTreeSet<u32> = node_claims.iter().copied().collect();
				assert!(rooms.iter().all(|id| ids.contains(id)));
				assert!(node_claims.len() > rooms.len(), "rooms are made of several atoms");
				assert!(point_counts.iter().all(|c| *c >= 3));

				let mut junctions: *const MargenRspJunction = ptr::null();
				let mut junction_count = 0usize;
				let mut meeting: *const MargenRspMeetingPoint = ptr::null();
				let mut meeting_count = 0usize;
				assert_eq!(
					margen_rsp_graph_junctions(
						handle,
						&mut junctions,
						&mut junction_count,
						&mut meeting,
						&mut meeting_count
					),
					MARGEN_OK
				);
				let junctions = slice::from_raw_parts(junctions, junction_count);
				let meeting = slice::from_raw_parts(meeting, meeting_count);
				let last = layer_count - 1;
				let last_edges = constraint_counts[last] as usize;
				let mut connected = vec![0; last_edges];
				for j in junctions {
					assert!(j.owner_kinds.iter().all(|k| *k <= MARGEN_RSP_CLAIM_DESIGN));
					assert!(j.ends.iter().all(|e| (*e as usize) < meeting_count));
					assert!([MARGEN_RSP_SOURCE_WORLD, MARGEN_RSP_SOURCE_ATOM].contains(&j.source_kind));
					assert!(j.parent == RSP_NONE || junctions[j.parent as usize].level + 1 == j.level);
					if j.connection != RSP_NONE {
						assert_eq!(j.level as usize, last);
						connected[j.connection as usize] += 1;
					}
				}
				// One junction per edge, or two through a route.
				assert!(connected.iter().all(|c| *c == 1 || *c == 2), "every final edge realized");
				assert!(meeting.iter().all(|p| p.owner_count >= 2));

				let mut forms: *const MargenRspForm = ptr::null();
				let mut floors: *const MargenRspFloor = ptr::null();
				let mut art_points: *const MargenVec2 = ptr::null();
				let mut openings: *const MargenRspOpening = ptr::null();
				let (mut form_count, mut floor_count, mut art_point_count, mut opening_count) = (0usize, 0usize, 0usize, 0usize);
				assert_eq!(
					margen_rsp_graph_articulation(
						handle,
						&mut forms,
						&mut form_count,
						&mut floors,
						&mut floor_count,
						&mut art_points,
						&mut art_point_count,
						&mut openings,
						&mut opening_count
					),
					MARGEN_OK
				);
				let forms = slice::from_raw_parts(forms, form_count);
				let floors = slice::from_raw_parts(floors, floor_count);
				let openings = slice::from_raw_parts(openings, opening_count);
				for f in forms {
					assert!(f.kind <= MARGEN_RSP_FORM_THRESHOLD && f.owner_kind <= MARGEN_RSP_FORM_OWNER_CORNER);
					assert!(f.point_count >= 3 && (f.point_offset + f.point_count) as usize <= art_point_count);
					assert!(f.z_low < f.z_high);
				}
				for f in floors {
					assert!(f.point_count >= 3 && (f.point_offset + f.point_count) as usize <= art_point_count);
				}
				// An opening per realizing junction, sorted by connection.
				assert_eq!(opening_count, connected.iter().sum::<usize>(), "one opening per door");
				assert!(openings.windows(2).all(|w| w[0].connection <= w[1].connection));
				assert!(openings.iter().all(|o| (o.connection as usize) < last_edges && o.width > 0.0));

				let mut positions: *const MargenVec3 = ptr::null();
				let mut normals: *const MargenVec3 = ptr::null();
				let mut indices: *const u32 = ptr::null();
				let mut chunks: *const MargenRspChunk = ptr::null();
				let (mut vertex_count, mut index_count, mut chunk_count) = (0usize, 0usize, 0usize);
				let mut spawn = MargenVec3 { x: 0.0, y: 0.0, z: 0.0 };
				let mut has_spawn = 0i32;
				assert_eq!(
					margen_rsp_graph_scene(
						handle,
						&mut positions,
						&mut normals,
						&mut vertex_count,
						&mut indices,
						&mut index_count,
						&mut chunks,
						&mut chunk_count,
						&mut spawn,
						&mut has_spawn
					),
					MARGEN_OK
				);
				let indices = slice::from_raw_parts(indices, index_count);
				let chunks = slice::from_raw_parts(chunks, chunk_count);
				assert!(index_count > 0 && index_count % 3 == 0 && indices.iter().all(|i| (*i as usize) < vertex_count));
				assert!(chunks.iter().all(|c| (c.index_begin + c.index_count) as usize <= index_count
					&& c.surface <= MARGEN_RSP_SURFACE_COVER
					&& c.owner_kind <= MARGEN_RSP_CHUNK_FORM));
				let rooms = chunks.iter().filter(|c| c.owner_kind == MARGEN_RSP_CHUNK_ROOM).count();
				let form_chunks = chunks.iter().filter(|c| c.owner_kind == MARGEN_RSP_CHUNK_FORM).count();
				assert_eq!(rooms, 2 * floor_count, "a floor and a ceiling per room");
				assert_eq!(form_chunks, form_count, "one chunk per form");
				assert_eq!(has_spawn, 1);
				assert_eq!(spawn.z, 0.0);
				margen_rsp_graph_free(handle);
			}

			// Walls (0.8 m) as thick as a 0.5 m gap can't fit: a reported failure.
			let tight = MargenRspGraphConfig {
				design: 1,
				subdivisions: 2,
				loop_weight: 0.5,
				orientation_jitter: 0.0,
				gap: 0.5,
				angle_tolerance: 0.3,
				off_route_priority: 0.6,
				weak_angle_tolerance: 1.0,
			};
			let mut handle: *mut MargenRspGraph = ptr::null_mut();
			assert_eq!(margen_generate_rsp_graph(1, &tight, &mut handle), MARGEN_ERR_GENERATION_FAILED);
			assert!(handle.is_null());
			let message = std::ffi::CStr::from_ptr(margen_last_error()).to_string_lossy().into_owned();
			assert!(message.contains("DoesNotFit"), "{message}");

			let bad = MargenRspGraphConfig {
				design: 7,
				subdivisions: 1,
				loop_weight: 0.5,
				orientation_jitter: 0.0,
				gap: 1.0,
				angle_tolerance: 0.3,
				off_route_priority: 0.6,
				weak_angle_tolerance: 1.0,
			};
			let mut handle: *mut MargenRspGraph = ptr::null_mut();
			assert_eq!(margen_generate_rsp_graph(1, &bad, &mut handle), MARGEN_ERR_INVALID_ARGUMENT);
			assert!(handle.is_null());
			assert_eq!(
				margen_generate_rsp_graph(1, ptr::null(), &mut handle),
				MARGEN_ERR_INVALID_ARGUMENT
			);
			let mut count = 0usize;
			let mut ids: *const u32 = ptr::null();
			let mut parents: *const u32 = ptr::null();
			let mut levels: *const i32 = ptr::null();
			let mut positions: *const MargenVec2 = ptr::null();
			assert_eq!(
				margen_rsp_graph_nodes(ptr::null(), &mut ids, &mut parents, &mut levels, &mut positions, &mut count),
				MARGEN_ERR_INVALID_ARGUMENT
			);
			margen_rsp_graph_free(ptr::null_mut());
		}
	}

	#[test]
	fn ffi_story_grid_smoke() {
		unsafe {
			let mut handle: *mut MargenStoryGrid = ptr::null_mut();
			let status = margen_generate_story_grid(1, 5, 0, 0, 0, 0, ptr::null(), &mut handle);
			assert_eq!(status, MARGEN_OK);
			assert!(!handle.is_null());
			assert_eq!(margen_story_grid_success(handle), 1);
			assert!(margen_story_grid_cell_count(handle) > 5);
			assert_eq!(margen_story_grid_portal_count(handle), 0);

			let mut cell = MargenCell {
				x: 0,
				y: 0,
				z: 0,
				attributes: 0,
				paths: 0,
				biome_id: 0,
				sector: 0,
				_pad: 0,
			};
			assert_eq!(margen_story_grid_get_cell(handle, 0, &mut cell), MARGEN_OK);

			margen_story_grid_free(handle);
		}
	}

	#[test]
	fn ffi_multi_biome_smoke() {
		unsafe {
			let ids = [1u32, 2, 3];
			let mut handle: *mut MargenStoryGrid = ptr::null_mut();
			let status =
				margen_generate_story_grid(42, 8, 0, 0, 0, ids.len() as i32, ids.as_ptr(), &mut handle);
			assert_eq!(status, MARGEN_OK);
			assert!(!handle.is_null());
			let count = margen_story_grid_cell_count(handle);
			assert!(count > 0);
			let mut seen = std::collections::BTreeSet::new();
			let mut cell = MargenCell {
				x: 0,
				y: 0,
				z: 0,
				attributes: 0,
				paths: 0,
				biome_id: 0,
				sector: 0,
				_pad: 0,
			};
			for i in 0..count {
				assert_eq!(margen_story_grid_get_cell(handle, i, &mut cell), MARGEN_OK);
				seen.insert(cell.biome_id);
			}
			assert!(seen.len() > 1, "expected multiple biome ids, got {seen:?}");
			margen_story_grid_free(handle);
		}
	}

	#[test]
	fn version_is_nul_terminated() {
		let ptr = margen_version();
		assert!(!ptr.is_null());
	}

	#[test]
	fn ffi_world_faces_smoke() {
		unsafe {
			let mut handle: *mut MargenWorldFaces = ptr::null_mut();
			let status = margen_generate_world_faces(7, 12, &mut handle);
			assert_eq!(status, MARGEN_OK);
			assert!(!handle.is_null());
			let face_count = margen_world_faces_count(handle);
			assert!(face_count > 0);

			let mut face = MargenRenderFaceInfo {
				location_x: 0,
				location_y: 0,
				location_z: 0,
				material_id: -1,
				point_count: 0,
				uv_count: 0,
			};
			let mut has_material = false;
			let mut has_points = false;
			for i in 0..face_count {
				assert_eq!(margen_world_faces_get_face(handle, i, &mut face), MARGEN_OK);
				if face.material_id >= 0 {
					has_material = true;
				}
				if face.point_count > 0 {
					has_points = true;
					let mut point = MargenVec3 {
						x: 0.0,
						y: 0.0,
						z: 0.0,
					};
					assert_eq!(
						margen_world_faces_get_point(handle, i, 0, &mut point),
						MARGEN_OK
					);
				}
			}
			assert!(has_material);
			assert!(has_points);

			let mut points_ptr: *const MargenVec3 = ptr::null();
			let mut uvs_ptr: *const MargenVec2 = ptr::null();
			let mut faces_ptr: *const MargenBulkFaceDesc = ptr::null();
			let mut point_count = 0usize;
			let mut uv_count = 0usize;
			let mut bulk_face_count = 0usize;
			assert_eq!(
				margen_world_faces_bulk(
					handle,
					&mut points_ptr,
					&mut point_count,
					&mut uvs_ptr,
					&mut uv_count,
					&mut faces_ptr,
					&mut bulk_face_count,
				),
				MARGEN_OK
			);
			assert_eq!(bulk_face_count, face_count);
			assert!(!points_ptr.is_null());
			assert!(point_count > 0);
			assert!(!faces_ptr.is_null());

			let material_count = margen_world_faces_material_count(handle);
			assert!(material_count > 0);
			let mut slot = MargenMaterialSlot {
				placeable_id: 0,
				slot_index: -1,
			};
			assert_eq!(
				margen_world_faces_get_material(handle, 0, &mut slot),
				MARGEN_OK
			);
			assert!(slot.slot_index >= 0);

			let mut px = 0;
			let mut py = 0;
			let mut pz = 0;
			assert_eq!(
				margen_world_faces_player_start(handle, &mut px, &mut py, &mut pz),
				MARGEN_OK
			);

			let mut center = MargenVec3 {
				x: 0.0,
				y: 0.0,
				z: 0.0,
			};
			assert_eq!(
				margen_resolve_cell_center(px, py, pz, 2.0, 2.0, 2.0, &mut center),
				MARGEN_OK
			);

			let mut placements_ptr: *const MargenActorPlacement = ptr::null();
			let mut placement_count = 0usize;
			assert_eq!(
				margen_world_faces_placements_bulk(
					handle,
					&mut placements_ptr,
					&mut placement_count,
				),
				MARGEN_OK
			);
			assert_eq!(placement_count, 1);
			assert!(!placements_ptr.is_null());
			let placement = &*placements_ptr;
			assert_eq!(placement.placeable_id, margen_placeable_player_spawn());
			assert_eq!(placement.location_x, px);
			assert_eq!(placement.location_y, py);
			assert_eq!(placement.location_z, pz);

			let mut cells_ptr: *const MargenCell = ptr::null();
			let mut cell_count = 0usize;
			assert_eq!(
				margen_world_faces_cells_bulk(handle, &mut cells_ptr, &mut cell_count),
				MARGEN_OK
			);
			assert!(cell_count > 0);
			assert!(!cells_ptr.is_null());
			let mut has_paths = false;
			for i in 0..cell_count {
				if (*cells_ptr.add(i)).paths != 0 {
					has_paths = true;
					break;
				}
			}
			assert!(has_paths, "expected at least one cell with path bits");

			let mut dir = MargenVec3 {
				x: 0.0,
				y: 0.0,
				z: 0.0,
			};
			assert_eq!(margen_resolve_direction_vector(0, &mut dir), MARGEN_OK);
			assert!((dir.y - 1.0).abs() < 1e-5);

			let mut grid_dir = MargenIVec3 { x: 0, y: 0, z: 0 };
			assert_eq!(margen_resolve_grid_direction(0, &mut grid_dir), MARGEN_OK);
			assert_eq!(grid_dir, MargenIVec3 { x: 0, y: 1, z: 0 });

			let mut corners = [MargenVec3 {
				x: 0.0,
				y: 0.0,
				z: 0.0,
			}; HEX_CELL_CORNER_COUNT];
			assert_eq!(
				margen_resolve_default_cell_corners(0, 0, 0, 2.0, 2.0, 2.0, corners.as_mut_ptr()),
				MARGEN_OK
			);
			let mut center = MargenVec3 {
				x: 0.0,
				y: 0.0,
				z: 0.0,
			};
			assert_eq!(
				margen_resolve_cell_center(0, 0, 0, 2.0, 2.0, 2.0, &mut center),
				MARGEN_OK
			);
			assert!((corners[12].x - center.x).abs() < 1e-5);
			assert!((corners[12].y - center.y).abs() < 1e-5);
			assert!(corners[12].z < center.z);
			assert!(corners[13].z > center.z);
			for i in 0..6 {
				assert!((corners[i].z - corners[12].z).abs() < 1e-5);
				assert!((corners[i + 6].z - corners[13].z).abs() < 1e-5);
			}

			margen_world_faces_free(handle);
		}
	}

	#[test]
	fn ffi_grid_direction_rejects_out_of_range() {
		unsafe {
			let mut grid_dir = MargenIVec3 { x: 0, y: 0, z: 0 };
			assert_eq!(
				margen_resolve_grid_direction(-1, &mut grid_dir),
				MARGEN_ERR_INVALID_ARGUMENT
			);
			assert_eq!(
				margen_resolve_grid_direction(20, &mut grid_dir),
				MARGEN_ERR_INVALID_ARGUMENT
			);
		}
	}

	#[test]
	fn ffi_world_faces_rejects_invalid_max_blocks() {
		unsafe {
			let mut handle: *mut MargenWorldFaces = ptr::null_mut();
			let status = margen_generate_world_faces(1, 0, &mut handle);
			assert_eq!(status, MARGEN_ERR_INVALID_ARGUMENT);
			assert!(handle.is_null());
		}
	}

}

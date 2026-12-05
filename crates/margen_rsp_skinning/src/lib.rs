//! RSP skinning: turn a laid-out RSP layer into floor slabs enclosed by walls and ceilings.
//!
//! Each node becomes a low-poly cylindrical room of (at least) its rolled radius and each
//! constraint a pathway of fixed width. Rooms within `composite_threshold` of each other
//! merge into one composite room joined by a wide neck instead. The flow has two stages:
//!
//! 1. [`fit_floor_plan`] scales the partition and fits room and pathway footprints into it
//!    with margins. Every footprint lies inside its node's cell and pathways cross walls
//!    only through dedicated door slots, so the footprints have disjoint interiors and touch
//!    only along declared joins (proof in `docs/rsp-skinning.md`).
//! 2. [`skin_floor_plan`] hands every footprint to the skinner chosen by
//!    [`assign_skinners`]. Today that is always a flat slab under an inward-facing shell of
//!    walls and ceiling; region- or biome-specific skinners plug in there.
//!
//! Debug-only switches ([`RspSkinDebug`]) travel separately from [`RspSkinConfig`] and are
//! read only by [`assign_skinners`].

mod extrude;
mod fit;
mod validate;
mod walls;

pub use extrude::{assign_skinners, extrude_piece, skin_floor_plan, RspPieceSkinner};
pub use fit::{
	center_rooms, composite_links, fit_floor_plan, fit_floor_plan_at_scale, fit_floor_plan_with,
};
pub use margen_rsp::inscribed_circle;
pub use validate::{validate_floor_plan, RspFloorPlanError};

use margen_rsp::{RspLayer, RspNodeId, RspPoint};
use mythic_math::Vector3;

/// Skinning parameters in layout units (see `RspLayoutConfig::preferred_edge_length`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspSkinConfig {
	/// Walkable width of every pathway (and of the room side it attaches to).
	pub pathway_width: f32,
	/// Clearance kept between a room and its cell wall, and around door slots.
	pub gap: f32,
	/// Rooms whose circles are at most this far apart (after a first fit) merge into one
	/// composite room. `0` (or less) disables merging.
	pub composite_threshold: f32,
	/// Neck width as a fraction of the smaller merged room's rolled diameter (never
	/// narrower than `pathway_width`). Clamped to `[0, sin 60°]`, so a neck side spans at
	/// most ±60° of its room circle.
	pub composite_width_ratio: f32,
	/// Depth of every floor slab.
	pub floor_thickness: f32,
	/// Height of the walls and ceiling above the floor tops.
	pub ceiling_height: f32,
	/// Arc resolution: room outlines get a vertex at least every `2π / target_sides`.
	pub target_sides: u32,
	/// Smallest angle kept between the wedges of two pathways leaving the same room (radians).
	pub angular_gap: f32,
}

impl Default for RspSkinConfig {
	fn default() -> Self {
		let pathway_width = 24.0;
		Self {
			pathway_width,
			gap: pathway_width * 0.1,
			composite_threshold: pathway_width * 1.25,
			composite_width_ratio: 0.85,
			floor_thickness: pathway_width * 0.25,
			ceiling_height: pathway_width * 1.5,
			target_sides: 6,
			angular_gap: 2.0_f32.to_radians(),
		}
	}
}

/// Debug-only switches, kept apart from [`RspSkinConfig`]. They never change the floor
/// plan, only which geometry is emitted for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RspSkinDebug {
	/// Emit the walls and ceilings of the enclosure (on by default).
	pub walls_and_ceilings: bool,
}

impl Default for RspSkinDebug {
	fn default() -> Self {
		Self {
			walls_and_ceilings: true,
		}
	}
}

/// Why skinning failed.
#[derive(Clone, Debug, PartialEq)]
pub enum RspSkinError {
	/// A graph node has no cell or point.
	MissingGeometry(RspNodeId),
	/// A graph node has no rolled room radius in `RspLayer::radii`.
	MissingRadius(RspNodeId),
	/// The endpoint cells of a constraint touch only at a point, so there is no wall to
	/// cut a door into.
	NoSharedWall { constraint: usize },
	/// No scale up to [`MAX_SKIN_SCALE`] satisfied every margin; `blocker` is the last
	/// requirement that failed.
	ScaleLimit { blocker: RspSkinBlocker },
}

/// A margin requirement that fails at a particular scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RspSkinBlocker {
	/// The constraint's door slot is shorter than its door width plus `2·gap`.
	SlotTooShort { constraint: usize },
	/// Two doors seen from the node are closer than `angular_gap`.
	DoorsTooClose { node: RspNodeId },
	/// The room the node needs does not fit inside its cell with `gap` to spare.
	RoomTooLarge { node: RspNodeId },
	/// The door is not at least `gap` beyond the room side facing it.
	DoorBehindFace { node: RspNodeId, constraint: usize },
	/// The pathway wedge from the room side to the door is π or wider.
	WedgeTooWide { node: RspNodeId, constraint: usize },
}

/// Largest `composite_width_ratio`: sin 60°, so a neck side spans at most ±60° of a room
/// circle at least as large as the smaller rolled radius.
pub const MAX_COMPOSITE_WIDTH_RATIO: f32 = 0.866_025_4;

/// Largest uniform scale [`fit_floor_plan`] tries before giving up.
pub const MAX_SKIN_SCALE: f64 = (1u64 << 20) as f64;

/// What a floor piece represents.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum RspPieceKind {
	Room(RspNodeId),
	/// The half of `constraint`'s pathway inside `node`'s cell (room side to door).
	Pathway { constraint: usize, node: RspNodeId },
	/// The half of a composite's neck inside `node`'s cell: like a pathway, but wide and
	/// part of the composite room's floor.
	Neck { constraint: usize, node: RspNodeId },
}

/// How one constraint is realised.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RspLink {
	/// A pathway of `pathway_width`.
	Pathway,
	/// The wide neck of a composite room (layout units).
	Neck { width: f64 },
	/// Another constraint between the same merged pair; its neck realises it.
	Absorbed,
}

impl RspLink {
	/// Door width, or `None` when absorbed.
	pub fn width(self, pathway_width: f32) -> Option<f64> {
		match self {
			RspLink::Pathway => Some(f64::from(pathway_width)),
			RspLink::Neck { width } => Some(width),
			RspLink::Absorbed => None,
		}
	}
}

/// Rooms merged through necks into one composite room.
#[derive(Clone, Debug, PartialEq)]
pub struct RspComposite {
	/// Lowest node id of the composite.
	pub id: RspNodeId,
	/// Member nodes, ascending.
	pub nodes: Vec<RspNodeId>,
	/// Constraints realised by necks (including absorbed ones), ascending.
	pub constraints: Vec<usize>,
}

/// Convex counter-clockwise footprint at floor level.
#[derive(Clone, Debug, PartialEq)]
pub struct RspFloorPiece {
	pub kind: RspPieceKind,
	pub polygon: Vec<RspPoint>,
	/// Indices `i` of polygon edges `polygon[i] → polygon[i + 1]` that join another piece
	/// (a room side or a door). Joined edges share bit-identical endpoints.
	pub joins: Vec<usize>,
	/// Composite of the room this piece belongs to or leaves: its lowest node id (the
	/// room's own id when it is not merged).
	pub group: RspNodeId,
}

/// Room circle (all room vertices lie on it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspRoom {
	pub node: RspNodeId,
	pub center: RspPoint,
	pub radius: f64,
}

/// Footprints fitted into a scaled partition.
///
/// `layer` is the input layer scaled by `scale`, with each realised doorway moved to the
/// centre of its door; its partition invariants still hold.
#[derive(Clone, Debug, PartialEq)]
pub struct RspFloorPlan {
	pub layer: RspLayer,
	pub scale: f64,
	pub rooms: Vec<RspRoom>,
	pub pieces: Vec<RspFloorPiece>,
	/// Composites of two or more rooms, by id.
	pub composites: Vec<RspComposite>,
}

/// Which part of a piece's geometry a mesh range holds.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RspSurface {
	/// The floor slab (closed solid, top at z = 0).
	Floor,
	/// Inward-facing walls on the footprint's open (non-join) edges.
	Wall,
	/// Downward-facing ceiling over the footprint.
	Ceiling,
}

/// Triangle range of one surface of one floor piece in an [`RspMesh`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspMeshPiece {
	pub kind: RspPieceKind,
	pub surface: RspSurface,
	/// See [`RspFloorPiece::group`].
	pub group: RspNodeId,
	/// First index into [`RspMesh::indices`] (a multiple of 3).
	pub index_begin: u32,
	pub index_count: u32,
}

/// Triangle mesh in margen XYZ (Z up). Flat shaded: vertices are not shared between faces.
/// Triangles are counter-clockwise seen from outside.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspMesh {
	pub positions: Vec<Vector3>,
	pub normals: Vec<Vector3>,
	pub indices: Vec<u32>,
	pub pieces: Vec<RspMeshPiece>,
}

/// Fit footprints and build slabs (and, unless `debug` turns them off, walls and ceilings)
/// for a laid-out layer.
pub fn skin_rsp_layer(
	layer: &RspLayer,
	config: &RspSkinConfig,
	debug: &RspSkinDebug,
) -> Result<(RspFloorPlan, RspMesh), RspSkinError> {
	let config = sanitize_config(config);
	let plan = fit_floor_plan(layer, &config)?;
	let mesh = skin_floor_plan(&plan, &assign_skinners(&plan, &config, debug));
	Ok((plan, mesh))
}

/// Replace unusable values with defaults and keep the radii consistent with the width.
pub fn sanitize_config(config: &RspSkinConfig) -> RspSkinConfig {
	let defaults = RspSkinConfig::default();
	let positive = |value: f32, fallback: f32| {
		if value.is_finite() && value > 0.0 {
			value
		} else {
			fallback
		}
	};
	let pathway_width = positive(config.pathway_width, defaults.pathway_width);
	let gap = positive(config.gap, pathway_width * 0.1);
	let composite_threshold = if config.composite_threshold.is_finite() {
		config.composite_threshold.max(0.0)
	} else {
		pathway_width * 1.25
	};
	let composite_width_ratio = if config.composite_width_ratio.is_finite() {
		config.composite_width_ratio.clamp(0.0, MAX_COMPOSITE_WIDTH_RATIO)
	} else {
		defaults.composite_width_ratio
	};
	RspSkinConfig {
		pathway_width,
		gap,
		composite_threshold,
		composite_width_ratio,
		floor_thickness: positive(config.floor_thickness, pathway_width * 0.25),
		ceiling_height: positive(config.ceiling_height, pathway_width * 1.5),
		target_sides: config.target_sides.max(3),
		angular_gap: positive(config.angular_gap, defaults.angular_gap).min(0.5),
	}
}

#[cfg(test)]
mod tests;

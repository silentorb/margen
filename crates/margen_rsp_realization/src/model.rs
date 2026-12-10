//! Articulation output: forms (what junctions and corners own) and contracts (what features
//! build to).

use margen_rsp::{RspNodeId, RspPoint, RspRegion};
use margen_rsp_generation::RspClaimOwner;

use crate::articulation::RspJunctionCase;

/// Baseline numbers, in gap units until stage D sets absolute scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspArticulationConfig {
	/// Wall band thickness.
	pub wall_thickness: f64,
	/// Widest baseline opening; narrower when the wall is short.
	pub opening_width: f64,
	/// One ceiling height everywhere (the baseline's).
	pub ceiling_height: f64,
	/// Opening height as a share of the ceiling height.
	pub opening_height: f64,
	/// Floor slab thickness: floors and thresholds reach this far below z = 0.
	pub floor_thickness: f64,
}

impl Default for RspArticulationConfig {
	fn default() -> Self {
		Self {
			wall_thickness: 0.2,
			opening_width: 0.6,
			ceiling_height: 1.0,
			opening_height: 0.75,
			floor_thickness: 0.1,
		}
	}
}

/// The config in absolute relative-units (scaled by the gap).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspArticulationScale {
	pub thickness: f64,
	pub opening_width: f64,
	pub ceiling: f64,
	pub opening_height: f64,
	pub floor: f64,
}

impl RspArticulationConfig {
	pub fn scaled(&self, gap: f64) -> RspArticulationScale {
		RspArticulationScale {
			thickness: self.wall_thickness * gap,
			opening_width: self.opening_width * gap,
			ceiling: self.ceiling_height * gap,
			opening_height: self.opening_height * self.ceiling_height * gap,
			floor: self.floor_thickness * gap,
		}
	}
}

/// What a form is.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RspFormKind {
	/// A piece of a wall band.
	Wall,
	/// A corner piece.
	Post,
	/// The band above an opening.
	Lintel,
	/// Hides a mismatch the sides' capabilities couldn't resolve.
	Cover,
	/// The band under an opening, at floor level: the floor you cross between two rooms.
	Threshold,
}

/// Who owns a form.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RspFormOwner {
	/// A final-level junction, by index into `RspJunctions::junctions`.
	Junction(usize),
	/// A corner, by index into [`RspArticulation::corners`].
	Corner(usize),
}

/// A convex footprint with a height range.
#[derive(Clone, Debug, PartialEq)]
pub struct RspForm {
	pub kind: RspFormKind,
	pub owner: RspFormOwner,
	pub footprint: RspRegion,
	/// Bottom and top.
	pub z: (f64, f64),
}

/// A space claim's contract: the region it may build in, inside its walls.
#[derive(Clone, Debug, PartialEq)]
pub struct RspFloor {
	pub claim: RspClaimOwner,
	pub region: RspRegion,
}

/// A connected junction's opening contract.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspOpening {
	/// Final-level junction index.
	pub junction: usize,
	/// Index of the constraint it realizes in the final graph.
	pub connection: usize,
	pub center: RspPoint,
	pub width: f64,
	pub height: f64,
}

/// The articulation chosen for a junction of any level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspChoice {
	pub case: RspJunctionCase,
	/// The split that drew the junction's line; `None` for the root (design lines and world
	/// edges).
	pub owner: Option<RspNodeId>,
	pub articulation: &'static str,
}

/// Final-level meeting points that act as one corner: those joined by a junction shorter
/// than the wall band.
#[derive(Clone, Debug, PartialEq)]
pub struct RspCorner {
	/// Meeting point indices.
	pub points: Vec<usize>,
	/// The finest split whose line meets here (the T-corner rule); `None` for the root.
	pub owner: Option<RspNodeId>,
	pub articulation: &'static str,
	/// Walls arriving here: (junction, which end).
	pub walls: Vec<(usize, usize)>,
}

/// Everything articulation decides.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspArticulation {
	/// Per junction of every level, parallel to `RspJunctions::junctions`.
	pub choices: Vec<RspChoice>,
	pub corners: Vec<RspCorner>,
	pub forms: Vec<RspForm>,
	pub floors: Vec<RspFloor>,
	pub openings: Vec<RspOpening>,
}

/// Articulation that can't produce a valid result: a reported failure, never a silent skip.
#[derive(Clone, Debug, PartialEq)]
pub enum RspArticulationError {
	/// A connection's wall has no room left for an opening once its corners are placed.
	NoRoomForOpening { connection: usize, junction: usize },
	/// A space claim has nothing left inside its walls.
	FloorVanished(RspClaimOwner),
	/// An articulation couldn't realize its junction or corner.
	Failed { articulation: &'static str, owner: RspFormOwner, reason: String },
}

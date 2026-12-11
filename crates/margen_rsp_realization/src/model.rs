//! Articulation output: forms (what junctions and corners own) and contracts (what features
//! build to).

use margen_rsp::{RspNodeId, RspPoint, RspRegion};
use margen_rsp_generation::RspClaimOwner;

use crate::articulation::RspJunctionCase;

/// Baseline sizes, in metres (after absolute scale). The defaults are the proportions proven by
/// the property sweep at a 4 m gap.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspArticulationConfig {
	/// Wall band thickness.
	pub wall_thickness: f64,
	/// Widest baseline opening; narrower when the wall is short.
	pub opening_width: f64,
	/// One ceiling height everywhere (the baseline's).
	pub ceiling_height: f64,
	/// Height of an opening (its lintel's underside).
	pub opening_height: f64,
	/// Floor slab thickness: floors and thresholds reach this far below z = 0.
	pub floor_thickness: f64,
}

impl Default for RspArticulationConfig {
	fn default() -> Self {
		Self {
			wall_thickness: 0.8,
			opening_width: 2.4,
			ceiling_height: 4.0,
			opening_height: 3.0,
			floor_thickness: 0.4,
		}
	}
}

impl RspArticulationConfig {
	/// Whether these sizes can articulate a placement with this `gap`: every size positive,
	/// the opening under the ceiling, and the wall band thinner than the gap, so every node
	/// keeps clear floor around it.
	pub fn check_fit(&self, gap: f64) -> Result<(), RspArticulationError> {
		let fail = |size: &'static str, value: f64| Err(RspArticulationError::DoesNotFit { size, value, gap });
		for (size, value) in [
			("wall_thickness", self.wall_thickness),
			("opening_width", self.opening_width),
			("ceiling_height", self.ceiling_height),
			("opening_height", self.opening_height),
			("floor_thickness", self.floor_thickness),
		] {
			if !(value.is_finite() && value > 0.0) {
				return fail(size, value);
			}
		}
		if self.opening_height >= self.ceiling_height {
			return fail("opening_height", self.opening_height);
		}
		if !(gap.is_finite() && self.wall_thickness < gap) {
			return fail("wall_thickness", self.wall_thickness);
		}
		Ok(())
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
	/// Atoms: the atom (claim index) this floor lies in; a room has one floor per atom.
	pub atom: Option<usize>,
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
	/// A configured size can't work with the placement's gap (see
	/// [`RspArticulationConfig::check_fit`]).
	DoesNotFit { size: &'static str, value: f64, gap: f64 },
	/// An articulation couldn't realize its junction or corner.
	Failed { articulation: &'static str, owner: RspFormOwner, reason: String },
}

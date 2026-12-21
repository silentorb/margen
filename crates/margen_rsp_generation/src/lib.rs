//! Relative Space Partitioning (RSP) generation.
//!
//! The flow in `docs/rsp-flow.md`. Layout ([`resolve_layout`]) zooms a design in until level 0
//! and places it, as decisions in priority order: each region splits into a pattern of children
//! with every intended direction frozen, its connections line up with the regions at their other
//! ends, its children are separated, and they sit as close as that and their edges' directions
//! allow, in relative units. Absolute scale ([`apply_absolute_scale`]) turns that placement into
//! metres. Atoms ([`derive_atoms`]) then divide a convex world into convex claims, so all space
//! inside it is owned, and junctions ([`derive_junctions`]) say where those owners meet.
//!
//! Hosts generate with [`generate_layout`], from a design's prioritized requirements
//! ([`RspDesign`]). Node priority ([`margen_rsp::RspNode::priority`]) comes from design, orders the
//! decisions, and widens weak edges' direction tolerance.

mod arcs;
mod atoms;
mod claims;
mod clearance;
mod design;
mod distances;
mod graph_subdivision;
mod junctions;
mod layout;
mod layout_decisions;
mod passages;
mod reach;
mod scale;
mod separations;

pub use atoms::{
	atom_wall_lengths, atom_walls, derive_atoms, validate_atoms, RspAtomConfig, RspAtomEdge, RspAtomLayout, RspAtomsError,
	RspPassage,
};
pub use claims::{source_distance, world_outline, RspClaim, RspClaimOwner, RspClaims, RspEdgeSource};
pub use design::{
	sample_design, sample_designs, single_node_design, start_end_design, RspDesign, RspReachToward, RspRequirement, RspRequirementKind, RspRoom, MAX_DESIGN_ROOMS, MIN_CONNECTION_ANGLE,
	SAMPLE_DESIGNS,
};
pub use distances::{
	crossing_edges, design_anchors, edge_priority, place_from_spacings, validate_clear_paths, validate_placement, RspBinding, RspBound,
	RspCrossingEdge, RspDesignRegion, RspDistanceConfig, RspPlacement, RspPlacementError, DEFAULT_DOOR, DEFAULT_WEAK_ANGLE_TOLERANCE,
};
pub use graph_subdivision::{
	aim_rotation, assign_exits, clamp_off_route_priority, crossing_place, inherited_direction_drift, inherited_exits, jitter_rotation, open_drop,
	orient_pattern, pattern_for, sibling_angle, split_exits, split_graph_node, wrap_angle, RspAim, RspExit,
	RspGraphHistory, RspGraphSplit, RspGraphSubdivisionConfig, RspOrientation, RspPattern,
	DEFAULT_OFF_ROUTE_PRIORITY,
};
pub use junctions::{
	derive_junctions, level_tiling, validate_junctions, LevelOwners, RspJunction, RspJunctionOwner, RspJunctions,
	RspJunctionsError, RspMeetingPoint,
};
pub use layout::{
	generate_layout, validate_priorities, RspLayout, RspLayoutError, RspPriorityError,
};
pub use layout_decisions::{
	layout_decisions_markdown, resolve_layout, RspLayoutDecisions, RspLayoutState, RspLayoutStatement, RspLayoutUnknown,
};
pub use passages::{RspDoorFit, MAX_DOOR};
pub use reach::{outline, outline_edges, reach_beyond, RspArm, RspOutlineVertex, LONG_ARM};
pub use scale::apply_absolute_scale;
pub use separations::{
	index_separations, separating_direction, separations_of_split, RspSeparation, RspSeparationIndex,
};

use mythic_dice::Dice;

/// Default share of splits that are [`RspSplitForm::TernaryClosed`].
///
/// Double the original equal-share `1/3`. Binary and TernaryOpen split the remainder.
pub const DEFAULT_LOOP_WEIGHT: f32 = 2.0 / 3.0;

/// The designs tests run at `depth`: every sample design up to depth 2, and deeper only the two
/// smallest, to keep the tests quick. A design's rooms all subdivide, so a sample design of nine
/// rooms at depth 3 costs about as much as the start and end at depth 5.
#[cfg(test)]
pub(crate) fn test_designs(depth: i32) -> Vec<RspDesign> {
	if depth <= 2 {
		sample_designs(depth)
	} else {
		vec![single_node_design(depth), start_end_design(depth)]
	}
}

/// Subdivision shape applied to one parent node.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RspSplitForm {
	Binary,
	TernaryOpen,
	TernaryClosed,
}

impl RspSplitForm {
	/// Number of children this form produces.
	pub fn child_count(self) -> usize {
		match self {
			RspSplitForm::Binary => 2,
			RspSplitForm::TernaryOpen | RspSplitForm::TernaryClosed => 3,
		}
	}
}

fn clamp_loop_weight(loop_weight: f32) -> f32 {
	if !loop_weight.is_finite() {
		return DEFAULT_LOOP_WEIGHT;
	}
	loop_weight.clamp(0.0, 1.0)
}

/// The forms of one level's splits, dealt one at a time without knowing how many there will be.
/// Each takes the next point of an evenly spread sequence (steps of the golden ratio), so the
/// shares given by `loop_weight` hold closely after any number of splits. Where the sequence
/// starts is the only randomness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FormSequence {
	at: f64,
}

impl FormSequence {
	pub(crate) fn new(dice: &mut Dice) -> Self {
		Self { at: f64::from(dice.get_float_range(0.0, 1.0)).rem_euclid(1.0) }
	}

	pub(crate) fn deal(&mut self, loop_weight: f32) -> RspSplitForm {
		const GOLDEN: f64 = 0.618_033_988_749_894_9;
		let closed = f64::from(clamp_loop_weight(loop_weight));
		let at = self.at;
		self.at = (at + GOLDEN).fract();
		if at < closed {
			RspSplitForm::TernaryClosed
		} else if at < closed + (1.0 - closed) * 0.5 {
			RspSplitForm::Binary
		} else {
			RspSplitForm::TernaryOpen
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn count_forms(pool: &[RspSplitForm]) -> [usize; 3] {
		let mut counts = [0usize; 3];
		for form in pool {
			let idx = match form {
				RspSplitForm::Binary => 0,
				RspSplitForm::TernaryOpen => 1,
				RspSplitForm::TernaryClosed => 2,
			};
			counts[idx] += 1;
		}
		counts
	}

	#[test]
	fn dealt_forms_keep_their_shares_at_every_point() {
		for seed in 0..50 {
			for loop_weight in [0.0, 0.2, 0.5, DEFAULT_LOOP_WEIGHT, 1.0] {
				let mut forms = FormSequence::new(&mut Dice::new(seed));
				let shares = [(1.0 - loop_weight) / 2.0, (1.0 - loop_weight) / 2.0, loop_weight];
				let mut dealt = Vec::new();
				for n in 1..=300 {
					dealt.push(forms.deal(loop_weight));
					for (count, share) in count_forms(&dealt).into_iter().zip(shares) {
						let off = (count as f32 - share * n as f32).abs();
						assert!(off < 3.0, "seed {seed} weight {loop_weight}: {count} of {n}");
					}
				}
			}
		}
	}
}

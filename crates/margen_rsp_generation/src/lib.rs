//! Relative Space Partitioning (RSP) generation.
//!
//! The flow in `docs/rsp-flow.md`: a design input is subdivided until level 0 using
//! per-level pools of binary / ternary-open / ternary-closed forms weighted by
//! [`DEFAULT_LOOP_WEIGHT`] (or a caller-supplied `loop_weight`), with every intended
//! direction frozen ([`subdivide_graph_fully`]). Separations ([`derive_separations`])
//! then fix which side of each other any two nodes lie on, and distance resolution
//! ([`resolve_distances`]) places every node as close as those constraints allow, in relative
//! units, and absolute scale ([`apply_absolute_scale`]) turns that placement into metres. Claims
//! ([`derive_claims`]) then give every node of every level a convex region of a convex world,
//! so all space inside it is owned, and junctions ([`derive_junctions`]) say where those
//! owners meet.
//!
//! Hosts generate with [`generate_layout`], which interleaves subdivision, separations and
//! distance resolution one level at a time and lets weak nodes yield (be dropped) after
//! each level. Node priority ([`margen_rsp::RspNode::priority`]) comes from design and
//! widens weak edges' direction tolerance.

mod atoms;
mod claims;
mod distances;
mod graph_subdivision;
mod junctions;
mod layout;
mod layout_decisions;
mod scale;
mod separations;

pub use atoms::{
	atom_cell, atom_wall_lengths, atom_walls, derive_atoms, validate_atoms, RspAtomConfig, RspAtomEdge, RspAtomLayout, RspAtomsError,
	RspPassage,
};
pub use claims::{
	derive_claims, separation_lines, source_distance, validate_claims, world_outline, RspClaim,
	RspClaimOwner, RspClaims, RspClaimsError, RspEdgeSource, RspSeparationLine,
};
pub use distances::{
	crossing_edges, edge_priority, place_from_spacings, resolve_distance_decisions, resolve_distances,
	resolve_with_bindings, validate_placement, RspBinding, RspBound, RspCrossingEdge, RspDistanceConfig,
	RspDistanceDecisions, RspDistanceError, RspPlacement,
	RspPlacementError, DEFAULT_WEAK_ANGLE_TOLERANCE,
};
pub use graph_subdivision::{
	assign_exits, clamp_off_route_priority, inherited_direction_drift, inherited_exits, jitter_rotation, open_drop,
	orient_pattern, pattern_for, sibling_angle, single_node_design, split_graph_node,
	start_end_design, subdivide_graph_fully, subdivide_graph_pass, wrap_angle, RspExit,
	RspGraphHistory, RspGraphSplit, RspGraphSubdivisionConfig, RspOrientation, RspPattern,
	DEFAULT_OFF_ROUTE_PRIORITY,
};
pub use junctions::{
	derive_junctions, level_tiling, validate_junctions, LevelOwners, RspJunction, RspJunctionOwner, RspJunctions,
	RspJunctionsError, RspMeetingPoint,
};
pub use layout::{
	generate_layout, validate_priorities, RspLayout, RspLayoutError, RspPriorityError, YIELD_SHRINK,
};
pub use layout_decisions::{layout_decisions_markdown, RspLayoutState, RspLayoutStatement, RspLayoutUnknown};
pub use scale::apply_absolute_scale;
pub use separations::{
	derive_separations, design_separations, index_separations, separating_direction,
	split_separations, RspSeparation, RspSeparationError, RspSeparationIndex,
};

use mythic_dice::Dice;

/// Default share of each per-level form pool for [`RspSplitForm::TernaryClosed`].
///
/// Double the original equal-share `1/3`. Binary and TernaryOpen split the remainder.
pub const DEFAULT_LOOP_WEIGHT: f32 = 2.0 / 3.0;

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

const POOL_FORMS: [RspSplitForm; 3] = [
	RspSplitForm::Binary,
	RspSplitForm::TernaryOpen,
	RspSplitForm::TernaryClosed,
];

fn clamp_loop_weight(loop_weight: f32) -> f32 {
	if !loop_weight.is_finite() {
		return DEFAULT_LOOP_WEIGHT;
	}
	loop_weight.clamp(0.0, 1.0)
}

/// Build a pool of `count` forms from `loop_weight` (TernaryClosed share; Binary and
/// TernaryOpen each get `(1 - w) / 2`), using largest-remainder integer allocation,
/// then shuffle with `dice`. Remainder ties break in Binary → TernaryOpen → TernaryClosed order.
pub fn allocate_split_forms(count: usize, dice: &mut Dice, loop_weight: f32) -> Vec<RspSplitForm> {
	if count == 0 {
		return Vec::new();
	}
	let w_closed = clamp_loop_weight(loop_weight);
	let w_side = (1.0 - w_closed) * 0.5;
	let weights = [w_side, w_side, w_closed];

	let mut floors = [0usize; 3];
	let mut fracs = [0.0f32; 3];
	let mut assigned = 0usize;
	for i in 0..3 {
		let exact = (count as f32) * weights[i];
		floors[i] = exact.floor() as usize;
		fracs[i] = exact - floors[i] as f32;
		assigned += floors[i];
	}
	let mut rem = count - assigned;
	// Prefer strictly larger fractional parts; near-ties keep the lower form index
	// (Binary → TernaryOpen → TernaryClosed) so equal weights stay stable in f32.
	const FRAC_TIE_EPS: f32 = 1e-5;
	while rem > 0 {
		let mut best = 0usize;
		for i in 1..3 {
			if fracs[i] > fracs[best] + FRAC_TIE_EPS {
				best = i;
			}
		}
		floors[best] += 1;
		fracs[best] = f32::NEG_INFINITY;
		rem -= 1;
	}

	let mut pool = Vec::with_capacity(count);
	for (i, form) in POOL_FORMS.iter().enumerate() {
		for _ in 0..floors[i] {
			pool.push(*form);
		}
	}
	debug_assert_eq!(pool.len(), count);
	shuffle_forms(&mut pool, dice);
	pool
}

fn shuffle_forms(pool: &mut [RspSplitForm], dice: &mut Dice) {
	for i in (1..pool.len()).rev() {
		let j = dice.get_int_range(0, i as i32) as usize;
		pool.swap(i, j);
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
	fn allocate_split_forms_equal_third_is_balanced() {
		for n in 0..=6 {
			let mut dice = Dice::new(7);
			let pool = allocate_split_forms(n, &mut dice, 1.0 / 3.0);
			assert_eq!(pool.len(), n);
			let counts = count_forms(&pool);
			if n > 0 {
				let min = *counts.iter().min().unwrap();
				let max = *counts.iter().max().unwrap();
				assert!(max - min <= 1, "n={n} counts={counts:?}");
			}
		}
	}

	#[test]
	fn allocate_split_forms_equal_third_remainder_to_binary() {
		let mut dice = Dice::new(0);
		// N=4 with equal thirds: floors 1,1,1 then largest-remainder tie → Binary.
		let pool = allocate_split_forms(4, &mut dice, 1.0 / 3.0);
		assert_eq!(count_forms(&pool), [2, 1, 1]);
	}

	#[test]
	fn allocate_split_forms_default_loop_weight_n6() {
		let mut dice = Dice::new(0);
		let pool = allocate_split_forms(6, &mut dice, DEFAULT_LOOP_WEIGHT);
		assert_eq!(count_forms(&pool), [1, 1, 4]);
	}

	#[test]
	fn allocate_split_forms_extremes() {
		let mut dice = Dice::new(1);
		let none = allocate_split_forms(5, &mut dice, 0.0);
		assert_eq!(count_forms(&none)[2], 0);
		assert_eq!(count_forms(&none)[0] + count_forms(&none)[1], 5);

		let mut dice = Dice::new(1);
		let all = allocate_split_forms(5, &mut dice, 1.0);
		assert_eq!(count_forms(&all), [0, 0, 5]);
	}
}

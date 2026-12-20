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
//! Hosts generate with [`generate_layout`]. Node priority ([`margen_rsp::RspNode::priority`])
//! comes from design, orders the decisions, and widens weak edges' direction tolerance.

mod atoms;
mod claims;
mod clearance;
mod distances;
mod graph_subdivision;
mod junctions;
mod layout;
mod layout_decisions;
mod passages;
mod scale;
mod separations;

pub use atoms::{
	atom_cell, atom_wall_lengths, atom_walls, derive_atoms, validate_atoms, RspAtomConfig, RspAtomEdge, RspAtomLayout, RspAtomsError,
	RspPassage,
};
pub use claims::{source_distance, world_outline, RspClaim, RspClaimOwner, RspClaims, RspEdgeSource};
pub use distances::{
	crossing_edges, edge_priority, place_from_spacings, validate_clear_paths, validate_placement, RspBinding, RspBound,
	RspCrossingEdge, RspDistanceConfig, RspPlacement,
	RspPlacementError, DEFAULT_DOOR, DEFAULT_WEAK_ANGLE_TOLERANCE,
};
pub use graph_subdivision::{
	aim_rotation, assign_exits, clamp_off_route_priority, crossing_place, inherited_direction_drift, inherited_exits, jitter_rotation, open_drop,
	orient_pattern, pattern_for, sibling_angle, single_node_design, split_exits, split_graph_node,
	start_end_design, wrap_angle, RspAim, RspExit,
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
pub use passages::{cuts_segment, RspDoorFit, MAX_DOOR};
pub use scale::apply_absolute_scale;
pub use separations::{
	index_separations, separating_direction, separations_of_split, RspSeparation, RspSeparationIndex,
};

use mythic_dice::Dice;

/// Default share of splits that are [`RspSplitForm::TernaryClosed`].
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

/// Used by the requirements prototype only; layout deals its forms with [`FormSequence`].
///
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

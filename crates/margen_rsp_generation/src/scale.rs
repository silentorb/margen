//! Absolute scale (`docs/rsp-flow.md`). Graph subdivision and layout are relative;
//! absolute scale turns their placement into metres once, so every later stage works in metres with no scale to pass.

use crate::distances::{RspDesignRegion, RspPlacement};

/// Scale `placement` so its gap becomes `gap` (metres): every position and spacing (the design
/// regions' too) grow by the same factor; arm lengths are in gaps, so they keep. Layout is linear in the gap, so this
/// equals resolving at that gap. A `gap` that isn't finite and positive changes nothing.
pub fn apply_absolute_scale(placement: &RspPlacement, gap: f64) -> RspPlacement {
	if !(gap.is_finite() && gap > 0.0 && placement.gap > 0.0) {
		return placement.clone();
	}
	let factor = gap / placement.gap;
	RspPlacement {
		positions: placement.positions.iter().map(|(id, p)| (*id, *p * factor)).collect(),
		spacings: placement.spacings.iter().map(|(id, s)| (*id, s * factor)).collect(),
		design: placement.design.iter().map(|r| RspDesignRegion { spacing: r.spacing * factor, ..r.clone() }).collect(),
		gap,
		reaches: placement.reaches.clone(),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		resolve_layout, start_end_design, RspDistanceConfig, RspGraphSubdivisionConfig, RspLayoutDecisions,
		DEFAULT_LOOP_WEIGHT,
	};
	use mythic_dice::Dice;

	fn layout(depth: i32, seed: i32, config: &RspDistanceConfig) -> RspLayoutDecisions {
		let subdivision = RspGraphSubdivisionConfig::default();
		resolve_layout(&start_end_design(depth), &mut Dice::new(seed), DEFAULT_LOOP_WEIGHT, &subdivision, config).unwrap()
	}

	#[test]
	fn resolving_at_a_gap_equals_scaling_the_unit_placement() {
		for depth in [1, 3, 4] {
			for seed in 0..5 {
				let unit = layout(depth, seed, &RspDistanceConfig::default()).placement;
				let at = |gap: f64| {
					layout(depth, seed, &RspDistanceConfig { gap, ..RspDistanceConfig::default() }).placement
				};
				for gap in [0.5, 4.0, 12.0] {
					let direct = at(gap);
					let scaled = apply_absolute_scale(&unit, gap);
					assert_eq!(scaled.gap, gap);
					let tolerance = 1e-9 * gap * (1.0 + direct.design.iter().map(|r| r.spacing).fold(0.0, f64::max));
					for (id, p) in &direct.positions {
						let q = scaled.positions[id];
						assert!((p.x - q.x).abs() <= tolerance && (p.y - q.y).abs() <= tolerance, "depth {depth} seed {seed} gap {gap}");
					}
				}
			}
		}
	}

	#[test]
	fn a_bad_gap_changes_nothing() {
		let unit = layout(2, 0, &RspDistanceConfig::default()).placement;
		for gap in [0.0, -1.0, f64::NAN] {
			assert_eq!(apply_absolute_scale(&unit, gap), unit);
		}
	}
}

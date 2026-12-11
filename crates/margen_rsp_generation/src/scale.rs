//! Absolute scale (`docs/rsp-flow.md`). Graph subdivision through distance resolution are relative;
//! absolute scale turns their placement into metres once, so every later stage works in metres with no scale to pass.

use crate::distances::RspPlacement;

/// Scale `placement` so its gap becomes `gap` (metres): every position, spacing and the
/// design spacing grow by the same factor. Distance resolution is linear in the gap, so this
/// equals resolving at that gap. A `gap` that isn't finite and positive changes nothing.
pub fn apply_absolute_scale(placement: &RspPlacement, gap: f64) -> RspPlacement {
	if !(gap.is_finite() && gap > 0.0 && placement.gap > 0.0) {
		return placement.clone();
	}
	let factor = gap / placement.gap;
	RspPlacement {
		positions: placement.positions.iter().map(|(id, p)| (*id, *p * factor)).collect(),
		spacings: placement.spacings.iter().map(|(id, s)| (*id, s * factor)).collect(),
		design_spacing: placement.design_spacing * factor,
		gap,
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		derive_claims, derive_separations, resolve_distances, start_end_design, subdivide_graph_fully,
		RspDistanceConfig, RspGraphSubdivisionConfig, DEFAULT_LOOP_WEIGHT,
	};
	use mythic_dice::Dice;

	#[test]
	fn resolving_at_a_gap_equals_scaling_the_unit_placement() {
		for depth in [1, 3, 4] {
			for seed in 0..5 {
				let mut dice = Dice::new(seed);
				let history =
					subdivide_graph_fully(start_end_design(depth), &mut dice, DEFAULT_LOOP_WEIGHT, &RspGraphSubdivisionConfig::default());
				let separations = derive_separations(&history).unwrap();
				let unit = resolve_distances(&history, &separations, &RspDistanceConfig::default()).unwrap();
				let at = |gap: f64| {
					resolve_distances(&history, &separations, &RspDistanceConfig { gap, ..RspDistanceConfig::default() }).unwrap()
				};
				for gap in [0.5, 4.0, 12.0] {
					let direct = at(gap);
					let scaled = apply_absolute_scale(&unit, gap);
					assert_eq!(scaled.gap, gap);
					let tolerance = 1e-9 * gap * (1.0 + direct.design_spacing);
					for (id, p) in &direct.positions {
						let q = scaled.positions[id];
						assert!((p.x - q.x).abs() <= tolerance && (p.y - q.y).abs() <= tolerance, "depth {depth} seed {seed} gap {gap}");
					}
					// Claims of the scaled placement are the unit claims, scaled.
					let small = derive_claims(&history, &separations, &unit);
					let big = derive_claims(&history, &separations, &scaled);
					assert_eq!(small.claims.len(), big.claims.len());
					for (a, b) in small.claims.iter().zip(&big.claims) {
						assert_eq!(a.owner, b.owner);
						assert_eq!(a.region.points.len(), b.region.points.len(), "depth {depth} seed {seed} gap {gap}");
						for (p, q) in a.region.points.iter().zip(&b.region.points) {
							assert!(((*p * gap) - *q).x.abs() <= tolerance * 10.0 && ((*p * gap) - *q).y.abs() <= tolerance * 10.0);
						}
					}
				}
			}
		}
	}

	#[test]
	fn a_bad_gap_changes_nothing() {
		let mut dice = Dice::new(0);
		let history = subdivide_graph_fully(start_end_design(2), &mut dice, DEFAULT_LOOP_WEIGHT, &RspGraphSubdivisionConfig::default());
		let separations = derive_separations(&history).unwrap();
		let unit = resolve_distances(&history, &separations, &RspDistanceConfig::default()).unwrap();
		for gap in [0.0, -1.0, f64::NAN] {
			assert_eq!(apply_absolute_scale(&unit, gap), unit);
		}
	}
}

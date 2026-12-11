//! Baseline articulations: one per case, the lowest common denominator every module
//! supports (`docs/rsp-realization.md`, Junction cases and the baseline; Baseline
//! parameters).


use crate::articulation::{
	RspArticulationPool, RspBand, RspCornerArticulation, RspCornerContext, RspCornerResult,
	RspJunctionCase, RspSegmentArticulation, RspSegmentContext, RspSegmentResult,
};
use crate::capability::{intersect_accepts, pick, RspAccept};
use crate::geometry::band_region;
use crate::mesh::{prism, RspMeshPart, RspSurface};
use crate::model::{RspForm, RspFormKind};
use crate::roles::BASELINE;

const EPS: f64 = 1e-9;

/// Intersect every side's thickness with the preferred one. With no common value, the band
/// takes the thickest side's value and is realized as a cover form.
pub fn baseline_band(sides: &[RspAccept], preferred: f64) -> RspBand {
	match intersect_accepts(sides) {
		Some(accept) => RspBand {
			thickness: pick(&accept, preferred),
			covered: false,
		},
		None => RspBand {
			thickness: sides.iter().map(|a| pick(a, preferred)).fold(preferred, f64::max),
			covered: true,
		},
	}
}

/// A wall between its corners; on a connected junction, an opening with a lintel above and a
/// threshold below, at the point nearest the line between the two nodes, as wide as the wall
/// allows up to the configured width.
pub fn baseline_wall(ctx: &RspSegmentContext) -> Result<RspSegmentResult, String> {
	let span = ctx.to - ctx.from;
	let length = margen_rsp::length_point(span);
	let direction = span * (1.0 / length);
	let (a, b) = (ctx.ends[0], length - ctx.ends[1]);
	let [left, right] = ctx.reach;
	let kind = if ctx.band.covered { RspFormKind::Cover } else { RspFormKind::Wall };
	let full = (0.0, ctx.sizes.ceiling_height);
	let piece = |from: f64, to: f64, kind: RspFormKind, z: (f64, f64)| {
		(kind, band_region(ctx.from, direction, from, to, right, left), z)
	};
	let mut result = RspSegmentResult::default();
	if b - a <= EPS {
		return match ctx.opening_at {
			Some(_) => Err("no room for an opening between the corners".into()),
			None => Ok(result),
		};
	}
	match ctx.opening_at {
		None => result.forms.push(piece(a, b, kind, full)),
		Some(at) => {
			let width = ctx.sizes.opening_width.min(b - a);
			let center = if b - a <= width { (a + b) * 0.5 } else { at.clamp(a + width * 0.5, b - width * 0.5) };
			let (open_from, open_to) = (center - width * 0.5, center + width * 0.5);
			if open_from - a > EPS {
				result.forms.push(piece(a, open_from, kind, full));
			}
			result
				.forms
				.push(piece(open_from, open_to, RspFormKind::Lintel, (ctx.sizes.opening_height, ctx.sizes.ceiling_height)));
			result.forms.push(piece(open_from, open_to, RspFormKind::Threshold, (-ctx.sizes.floor_thickness, 0.0)));
			if b - open_to > EPS {
				result.forms.push(piece(open_to, b, kind, full));
			}
			result.opening = Some((center, width));
		}
	}
	Ok(result)
}

/// Space beside an open drop needs heights; nothing presents open yet.
pub fn baseline_edge(_: &RspSegmentContext) -> Result<RspSegmentResult, String> {
	Err("space beside open needs heights, which aren't built yet".into())
}

/// A post: the corner's whole rim, so the room-side shell closes.
pub fn baseline_post(ctx: &RspCornerContext) -> Result<RspCornerResult, String> {
	let z = (0.0, ctx.sizes.ceiling_height);
	Ok(RspCornerResult {
		forms: ctx.rim.iter().map(|r| (RspFormKind::Post, r.clone(), z)).collect(),
	})
}

/// Every baseline form is a solid: its footprint over its height range.
pub fn baseline_form_mesh(form: &RspForm) -> Vec<RspMeshPart> {
	vec![RspMeshPart {
		surface: RspSurface::of_form(form.kind),
		triangles: prism(&form.footprint, form.z.0, form.z.1),
	}]
}

/// The baseline pool: one articulation per case, none for the empty case.
pub fn baseline_pool() -> RspArticulationPool {
	let wall = RspSegmentArticulation {
		name: BASELINE,
		band: baseline_band,
		build: baseline_wall,
		mesh: baseline_form_mesh,
	};
	let edge = RspSegmentArticulation {
		name: BASELINE,
		band: baseline_band,
		build: baseline_edge,
		mesh: baseline_form_mesh,
	};
	let nothing = RspSegmentArticulation {
		name: BASELINE,
		band: baseline_band,
		build: |_| Ok(RspSegmentResult::default()),
		mesh: baseline_form_mesh,
	};
	RspArticulationPool {
		segment: [
			(RspJunctionCase::SpaceSpaceConnected, wall),
			(RspJunctionCase::SpaceSpace, wall),
			(RspJunctionCase::SpaceMass, wall),
			(RspJunctionCase::SpaceOutside, wall),
			(RspJunctionCase::SpaceOpen, edge),
			(RspJunctionCase::Empty, nothing),
		]
		.into_iter()
		.map(|(case, a)| (case, vec![a]))
		.collect(),
		corner: vec![RspCornerArticulation {
			name: BASELINE,
			build: baseline_post,
			mesh: baseline_form_mesh,
		}],
	}
}

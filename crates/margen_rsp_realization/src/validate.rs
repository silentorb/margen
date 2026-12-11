//! Independent check of articulation.

use margen_rsp::{cross_point, dot_point, length_point, region_contains, region_depth, region_is_convex, regions_disjoint, RspPoint, RspRegion};
use margen_rsp_generation::{RspClaimOwner, RspClaims, RspEdgeSource, RspGraphHistory, RspJunctionOwner, RspJunctions, RspPlacement};
use std::collections::BTreeSet;

use crate::articulation::RspJunctionCase;
use crate::geometry::segment_span_in_region;
use crate::model::{RspArticulation, RspArticulationConfig, RspFormKind, RspFormOwner};

/// Articulation that breaks an invariant (see [`validate_articulation`]).
#[derive(Clone, Debug, PartialEq)]
pub enum RspArticulationCheckError {
	/// A form or floor isn't convex.
	NotConvex(String),
	/// Two forms, or a form and a floor, overlap.
	Overlap(String, String),
	/// A floor leaves its claim, or a leaf isn't clear inside it.
	FloorOutOfPlace(RspClaimOwner),
	/// A floor edge isn't lined end to end by forms.
	ShellOpen { claim: RspClaimOwner, edge: usize, covered: f64 },
	/// A final constraint has no opening, more than one, or one out of place.
	BadOpening(usize),
	/// A form belongs to a junction that shouldn't realize anything.
	BadOwner(usize),
	/// An opening has no threshold under it.
	MissingThreshold(usize),
}

fn bounds(region: &RspRegion) -> (RspPoint, RspPoint) {
	region.points.iter().fold(
		(RspPoint::new(f64::INFINITY, f64::INFINITY), RspPoint::new(f64::NEG_INFINITY, f64::NEG_INFINITY)),
		|(lo, hi), p| (RspPoint::new(lo.x.min(p.x), lo.y.min(p.y)), RspPoint::new(hi.x.max(p.x), hi.y.max(p.y))),
	)
}

/// Independent check of the final level's articulation:
/// - every form and floor is convex;
/// - no two forms overlap (in plan and in height), and no form overlaps a floor in plan;
/// - each floor lies inside its claim, with its leaf at least the placement's `gap / 2` less the band's half
///   thickness (and the concurrent snap) inside;
/// - the room-side shell is closed: every floor edge is lined end to end by forms;
/// - every final constraint has exactly one opening, of positive width, on the junction
///   between its two nodes (atoms: one per passage door, between a room and its route), and a threshold of that junction under its centre;
/// - only realizing junctions of the final level own forms.
#[allow(clippy::too_many_arguments)]
pub fn validate_articulation(
	history: &RspGraphHistory,
	placement: &RspPlacement,
	claims: &RspClaims,
	junctions: &RspJunctions,
	articulation: &RspArticulation,
	config: &RspArticulationConfig,
) -> Result<(), RspArticulationCheckError> {
	let gap = placement.gap;
	let extent = claims.world.points.iter().map(|p| p.x.abs().max(p.y.abs())).fold(1.0, f64::max);
	let tolerance = 1e-7 * extent;
	let final_level = history.graphs.len().saturating_sub(1);

	// Owners.
	for form in &articulation.forms {
		if let RspFormOwner::Junction(j) = form.owner {
			let ok = junctions.junctions.get(j).is_some_and(|x| x.level == final_level)
				&& articulation.choices.get(j).is_some_and(|c| c.case != RspJunctionCase::Empty);
			if !ok {
				return Err(RspArticulationCheckError::BadOwner(j));
			}
		}
	}

	// Convexity, then overlaps by a sweep over bounding boxes.
	// Floors have no height range here: they meet forms in plan only.
	let mut items: Vec<(String, &RspRegion, Option<(f64, f64)>)> = Vec::new();
	for (i, form) in articulation.forms.iter().enumerate() {
		items.push((format!("form {i} {:?} {:?}", form.kind, form.owner), &form.footprint, Some(form.z)));
	}
	for floor in &articulation.floors {
		items.push((format!("floor {:?}", floor.claim), &floor.region, None));
	}
	for (name, region, _) in &items {
		if !region_is_convex(region, 1e-9) {
			return Err(RspArticulationCheckError::NotConvex(name.clone()));
		}
	}
	let mut boxed: Vec<(RspPoint, RspPoint, usize)> =
		items.iter().enumerate().map(|(i, (_, r, _))| { let (lo, hi) = bounds(r); (lo, hi, i) }).collect();
	boxed.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
	for a in 0..boxed.len() {
		let (lo_a, hi_a, ia) = boxed[a];
		for &(lo_b, hi_b, ib) in boxed[a + 1..].iter().take_while(|(lo_b, _, _)| lo_b.x < hi_a.x - tolerance) {
			if lo_b.y >= hi_a.y - tolerance || lo_a.y >= hi_b.y - tolerance || hi_b.x <= lo_a.x + tolerance {
				continue;
			}
			match (items[ia].2, items[ib].2) {
				(None, None) => continue, // floors sit inside disjoint claims
				(Some(za), Some(zb)) if za.1 <= zb.0 + tolerance || zb.1 <= za.0 + tolerance => continue,
				_ => {}
			}
			if !regions_disjoint(items[ia].1, items[ib].1, tolerance) {
				return Err(RspArticulationCheckError::Overlap(items[ia].0.clone(), items[ib].0.clone()));
			}
		}
	}

	// Floors: in place, and lined by forms.
	let forms_boxed: Vec<(RspPoint, RspPoint, &RspRegion)> =
		articulation.forms.iter().map(|f| { let (lo, hi) = bounds(&f.footprint); (lo, hi, &f.footprint) }).collect();
	for floor in &articulation.floors {
		let claim = match floor.atom {
			Some(atom) => claims.claims.get(atom).filter(|c| c.owner == floor.claim),
			None => claims.claim(floor.claim),
		};
		let Some(claim) = claim else {
			return Err(RspArticulationCheckError::FloorOutOfPlace(floor.claim));
		};
		if floor.region.points.iter().any(|p| !region_contains(&claim.region, *p, -tolerance)) {
			return Err(RspArticulationCheckError::FloorOutOfPlace(floor.claim));
		}
		// Atoms: a room point may sit where its atoms meet, so clearance is a line-cut check.
		if let (RspClaimOwner::Node(id), None) = (floor.claim, floor.atom) {
			let clearance = gap * 0.5 - config.wall_thickness * 0.5 - 1e-4 * gap - tolerance;
			if placement.positions.get(&id).is_none_or(|p| region_depth(&floor.region, *p) < clearance) {
				return Err(RspArticulationCheckError::FloorOutOfPlace(floor.claim));
			}
		}
		// Atoms: a floor edge on a wall to another atom of the same owner is open to that
		// atom's floor, not lined by forms.
		let inner = |a: RspPoint, b: RspPoint| -> bool {
			let Some(layout) = (floor.atom.is_some()).then_some(claims.atoms.as_ref()).flatten() else {
				return false;
			};
			let atom = floor.atom.unwrap_or(0);
			claim.sources.iter().any(|source| match source {
				RspEdgeSource::Atom(w) => {
					let edge = layout.edges[*w];
					let other = if edge.atoms[0] == atom { edge.atoms[1] } else { edge.atoms[0] };
					let off = |p: RspPoint| cross_point(edge.direction, p - edge.origin).abs();
					claims.claims[other].owner == floor.claim && off(a) <= tolerance && off(b) <= tolerance
				}
				_ => false,
			})
		};
		let n = floor.region.points.len();
		for edge in 0..n {
			let (a, b) = (floor.region.points[edge], floor.region.points[(edge + 1) % n]);
			if inner(a, b) {
				continue;
			}
			let length = length_point(b - a);
			let (lo, hi) = (RspPoint::new(a.x.min(b.x), a.y.min(b.y)), RspPoint::new(a.x.max(b.x), a.y.max(b.y)));
			let mut spans: Vec<(f64, f64)> = forms_boxed
				.iter()
				.filter(|(flo, fhi, _)| flo.x <= hi.x + tolerance && fhi.x >= lo.x - tolerance && flo.y <= hi.y + tolerance && fhi.y >= lo.y - tolerance)
				.filter_map(|(_, _, region)| segment_span_in_region(region, a, b, tolerance))
				.collect();
			spans.sort_by(|x, y| x.0.total_cmp(&y.0));
			let step = tolerance / length.max(tolerance);
			let mut reach = 0.0f64;
			for (s0, s1) in spans {
				if s0 > reach + step {
					break;
				}
				reach = reach.max(s1);
			}
			if reach < 1.0 - step {
				return Err(RspArticulationCheckError::ShellOpen { claim: floor.claim, edge, covered: reach });
			}
		}
	}

	// Openings.
	if let Some(last) = history.graphs.last() {
		for (edge, c) in last.constraints.iter().enumerate() {
			let found: Vec<_> = articulation.openings.iter().filter(|o| o.connection == edge).collect();
			let node = |id| RspJunctionOwner::Claim(RspClaimOwner::Node(id));
			let route = RspJunctionOwner::Claim(RspClaimOwner::Route { connection: edge });
			// Each opening's two sides: the rooms, or (through a route) a room and the route.
			let wanted: Vec<BTreeSet<RspJunctionOwner>> =
				match claims.atoms.as_ref().and_then(|layout| layout.passages.get(edge)) {
					Some(passage) if !passage.route.is_empty() => vec![
						[node(c.reference), route].into_iter().collect(),
						[route, node(c.subject)].into_iter().collect(),
					],
					_ => vec![[node(c.reference), node(c.subject)].into_iter().collect()],
				};
			let ok = found.len() == wanted.len() && found.iter().all(|o| {
				let junction = &junctions.junctions[o.junction];
				let owners: BTreeSet<RspJunctionOwner> = junction.owners.iter().copied().collect();
				let (p0, p1) = (junctions.points[junction.ends[0]].position, junctions.points[junction.ends[1]].position);
				let length = length_point(p1 - p0);
				let direction = (p1 - p0) * (1.0 / length);
				let along = dot_point(direction, o.center - p0);
				let off = length_point(o.center - (p0 + direction * along));
				wanted.contains(&owners)
					&& o.width > tolerance
					&& off <= tolerance
					&& along - o.width * 0.5 >= -tolerance
					&& along + o.width * 0.5 <= length + tolerance
			});
			if !ok {
				return Err(RspArticulationCheckError::BadOpening(edge));
			}
			for o in &found {
				let floored = articulation.forms.iter().any(|f| {
					f.kind == RspFormKind::Threshold
						&& f.owner == RspFormOwner::Junction(o.junction)
						&& f.z.1.abs() <= tolerance
						&& region_contains(&f.footprint, o.center, -tolerance)
				});
				if !floored {
					return Err(RspArticulationCheckError::MissingThreshold(edge));
				}
			}
		}
	}
	Ok(())
}

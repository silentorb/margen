//! Placement geometry: whether a room at a candidate point keeps every requirement in force with
//! the rooms already placed, and the shared segment helpers. The links solver
//! (`solvers::forces`) offers the candidates.

use margen_rsp::{cross_point, dot_point, length_point, RspPoint};

use crate::atoms::realization_fits;
use crate::model::{angle_difference, RequirementsConfig, RoomId};
use crate::route::{layout_violation, route_of, Route};
use crate::statements::{directions_between, minimum_distance, View};

const EPSILON: f64 = 1e-6;

/// Placed rooms, in placement order.
pub type Placed = Vec<(RoomId, RspPoint)>;

/// Whether `room` at `candidate` keeps every requirement in force with the rooms already placed:
/// minimum distances and directions, and, when the rooms are `realized` (the leaves), the layout
/// rules of every route among them and door fit.
pub fn is_valid(room: RoomId, candidate: RspPoint, placed: &Placed, view: &View, realized: bool, config: &RequirementsConfig) -> bool {
	for (other, point) in placed {
		if length_point(candidate - *point) < minimum_distance(view, room, *other, config) - EPSILON {
			return false;
		}
		for (angle, tolerance, _) in directions_between(view, *other, room) {
			let delta = candidate - *point;
			if angle_difference(delta.y.atan2(delta.x), angle).abs() > tolerance + EPSILON {
				return false;
			}
		}
	}
	if !realized {
		return true;
	}
	if separation_violated(room, candidate, placed, view, config.min_distance) {
		return false;
	}
	let mut rooms: Placed = placed.clone();
	rooms.push((room, candidate));
	let routes = routes_among(&rooms, view, config);
	layout_violation(&rooms, &routes, config).is_none() && realization_fits(&rooms, view, config)
}

/// Whether `node` at `candidate` breaks a separation in force with a placed node: each
/// separation between a subtree holding `node` and one holding a placed node needs the subject
/// side's node at least `gap` beyond the reference side's along the separation's angle.
pub fn separation_violated(node: usize, candidate: RspPoint, placed: &Placed, view: &View, gap: f64) -> bool {
	if view.separations.is_empty() {
		return false;
	}
	let mine = crate::hierarchy::ancestry(&view.parents, node);
	for (other, point) in placed {
		let theirs = crate::hierarchy::ancestry(&view.parents, *other);
		for s in &view.separations {
			let (subject, reference) = if mine.contains(&s.subject) && theirs.contains(&s.reference) {
				(candidate, *point)
			} else if mine.contains(&s.reference) && theirs.contains(&s.subject) {
				(*point, candidate)
			} else {
				continue;
			};
			let across = (subject - reference).x * s.angle.cos() + (subject - reference).y * s.angle.sin();
			if across < gap - EPSILON {
				return true;
			}
		}
	}
	false
}

/// The routes of every connection whose two rooms are both among `rooms`.
pub fn routes_among(rooms: &[(RoomId, RspPoint)], view: &View, config: &RequirementsConfig) -> Vec<Route> {
	let point = |id: RoomId| rooms.iter().find(|(r, _)| *r == id).map(|(_, p)| *p);
	view
		.connections
		.keys()
		.filter_map(|(a, b)| Some(route_of(*a, point(*a)?, *b, point(*b)?, view, config)))
		.collect()
}

pub fn point_segment_distance(p: RspPoint, a: RspPoint, b: RspPoint) -> f64 {
	let d = b - a;
	let len2 = dot_point(d, d);
	if len2 < EPSILON * EPSILON {
		return length_point(p - a);
	}
	let t = (dot_point(p - a, d) / len2).clamp(0.0, 1.0);
	length_point(p - (a + d * t))
}

/// Proper crossing of two segments (touching endpoints and zero-length segments don't count).
pub fn segments_cross(a: RspPoint, b: RspPoint, c: RspPoint, d: RspPoint) -> bool {
	let r = b - a;
	let s = d - c;
	let denominator = cross_point(r, s);
	if denominator.abs() < EPSILON || length_point(r) < EPSILON || length_point(s) < EPSILON {
		return false;
	}
	let t = cross_point(c - a, s) / denominator;
	let u = cross_point(c - a, r) / denominator;
	t > EPSILON && t < 1.0 - EPSILON && u > EPSILON && u < 1.0 - EPSILON
}

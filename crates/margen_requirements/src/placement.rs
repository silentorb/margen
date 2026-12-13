//! Placement geometry: whether a room placed at a candidate disc keeps every requirement in force
//! with the rooms already placed, and the shared segment helpers. The placement solver
//! (`solvers::placement`) offers the candidates.

use margen_rsp::{cross_point, dot_point, length_point, RspPoint};

use crate::atoms::realization_fits;
use crate::model::{angle_difference, RequirementsConfig, Room, RoomId};
use crate::route::{layout_violation, route_of, Route};
use crate::statements::{directions_between, gap_range, View};

const EPSILON: f64 = 1e-6;

/// Placed rooms, in placement order.
pub type Placed = Vec<(RoomId, Room)>;

/// Whether `room` placed as `candidate` keeps every requirement in force with the rooms already placed.
pub fn is_valid(room: RoomId, candidate: Room, placed: &Placed, view: &View, config: &RequirementsConfig) -> bool {
	for (other, placed_room) in placed {
		let (lo, hi) = gap_range(view, room, *other, config);
		let gap = edge_gap(candidate, *placed_room);
		if gap < lo - EPSILON || gap > hi + EPSILON {
			return false;
		}
		for (angle, tolerance, _) in directions_between(view, *other, room) {
			let delta = candidate.center - placed_room.center;
			if angle_difference(delta.y.atan2(delta.x), angle).abs() > tolerance + EPSILON {
				return false;
			}
		}
	}
	let mut rooms: Vec<(RoomId, Room)> = placed.clone();
	rooms.push((room, candidate));
	let routes = routes_among(&rooms, view, config);
	layout_violation(&rooms, &routes, config).is_none() && realization_fits(&rooms, view, config)
}

/// The routes of every connection whose two rooms are both among `rooms`.
pub fn routes_among(rooms: &[(RoomId, Room)], view: &View, config: &RequirementsConfig) -> Vec<Route> {
	let room = |id: RoomId| rooms.iter().find(|(r, _)| *r == id).map(|(_, room)| *room);
	view
		.connections
		.keys()
		.filter_map(|(a, b)| Some(route_of(*a, room(*a)?, *b, room(*b)?, view, config)))
		.collect()
}

/// Gap between two discs' edges (negative: they overlap).
pub fn edge_gap(a: Room, b: Room) -> f64 {
	length_point(a.center - b.center) - a.radius - b.radius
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

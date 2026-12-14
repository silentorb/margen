//! Routes: the path a connection takes from one room to the other. Straight by default; with an
//! approach, it winds through waypoint nodes around the room it arrives at, so the path enters
//! that room at the committed angle from the vector between the rooms.
//!
//! The waypoints are constructed directly from the geometry (the tangent from the first room, the
//! orbit around the second, the committed angle); nothing is tried and thrown away. The same
//! layout rules check every route, during placement and on the finished world.

use margen_rsp::{length_point, RspPoint};

use crate::model::{pair, RequirementsConfig, RoomId};
use crate::placement::{point_segment_distance, segments_cross};
use crate::statements::{approach_of, View};

const EPSILON: f64 = 1e-6;
const TOLERANCE: f64 = 1e-4;

/// A connection's route: its rooms (lower id first) and its waypoints, from the first room to the
/// second. No waypoints: one straight leg.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
	pub rooms: (RoomId, RoomId),
	pub waypoints: Vec<RspPoint>,
}

/// The route of connection `a`–`b` from the statements in force.
pub fn route_of(a: RoomId, point_a: RspPoint, b: RoomId, point_b: RspPoint, view: &View, config: &RequirementsConfig) -> Route {
	let rooms = pair(a, b);
	let (first, second) = if rooms.0 == a { (point_a, point_b) } else { (point_b, point_a) };
	let Some(approach) = approach_of(view, a, b) else {
		return Route { rooms, waypoints: Vec::new() };
	};
	let mut waypoints = if approach.to == rooms.1 {
		winding(first, second, approach.angle, approach.side, config)
	} else {
		winding(second, first, approach.angle, approach.side, config)
	};
	if approach.to != rooms.1 {
		waypoints.reverse();
	}
	Route { rooms, waypoints }
}

/// The distance an approach needs between its rooms: the orbit its waypoints wind on, plus the
/// minimum distance beyond it.
pub fn approach_distance(config: &RequirementsConfig) -> f64 {
	2.0 * config.min_distance + config.waypoint_orbit_gap
}

/// Waypoints, in order from `from` to `to`, that make the path arrive at `to` at `angle` from the
/// vector `from → to`, winding round `to` on `side`. Every waypoint is a node, so every two keep
/// the minimum distance, as they do from `to`.
///
/// - **The last waypoint is a neighbour of `to`**, the minimum distance away at `angle`, so the
///   path enters `to` in that direction.
/// - **Alone,** it is reached straight from `from` while that leg meets it at a right angle or
///   wider, which also keeps the leg off `to`.
/// - **Otherwise the route winds round an orbit** `waypoint_orbit_gap` beyond the minimum
///   distance. The first leg runs straight from `from` as far round as the clear circle allows
///   (its tangent). The clear circle keeps legs half the minimum distance plus half an atom
///   spacing (room for a corridor atom) from `to`. The route then steps round the orbit at the
///   largest step whose chord still clears that circle, and drops to the last waypoint along the
///   tangent of the circle it sits on: a right angle.
pub fn winding(from: RspPoint, to: RspPoint, angle: f64, side: f64, config: &RequirementsConfig) -> Vec<RspPoint> {
	let inner = config.min_distance;
	let orbit = inner + config.waypoint_orbit_gap;
	let clear = (0.5 * config.min_distance + 0.5 * config.atom_spacing).min(orbit - EPSILON);
	let toward_from = from - to;
	let distance = length_point(toward_from).max(inner + EPSILON);
	let unit = toward_from * (1.0 / length_point(toward_from).max(EPSILON));
	let at = |theta: f64, radius: f64| {
		let (sin, cos) = (side * theta).sin_cos();
		to + RspPoint::new(unit.x * cos - unit.y * sin, unit.x * sin + unit.y * cos) * radius
	};
	// Alone: the leg from `from` meets the last waypoint at a right angle at most this far round.
	if angle <= (inner / distance).min(1.0).acos() {
		return vec![at(angle, inner)];
	}
	// The drop from the orbit to the last waypoint, along the inner circle's tangent.
	let drop = (inner / orbit).acos();
	// The largest orbit step whose chord clears the clear circle; the smallest that keeps two
	// waypoints the minimum distance apart; and how far round a straight leg from `from` reaches
	// while clearing it.
	let max_step = 2.0 * (clear / orbit).acos();
	let min_step = 2.0 * (0.5 * config.min_distance / orbit).min(1.0).asin();
	let reach = (clear / distance).min(1.0).acos() + 0.5 * max_step;
	let end = angle - drop;
	let mut angles: Vec<f64> = if end <= reach {
		vec![end]
	} else {
		let span = end - reach;
		let count = (span / max_step).ceil().max(1.0);
		let step = (span / count).max(min_step);
		(0..=count as usize).map(|k| end - (count - k as f64) * step).collect()
	};
	let mut waypoints: Vec<RspPoint> = angles.drain(..).map(|theta| at(theta, orbit)).collect();
	waypoints.push(at(angle, inner));
	waypoints
}

/// The route as a polyline: from the first room, through the waypoints, to the second room.
pub fn polyline(route: &Route, point_a: RspPoint, point_b: RspPoint) -> Vec<RspPoint> {
	let mut points = vec![point_a];
	points.extend(route.waypoints.iter().copied());
	points.push(point_b);
	points
}

pub fn polyline_distance(points: &[RspPoint], p: RspPoint) -> f64 {
	points.windows(2).map(|w| point_segment_distance(p, w[0], w[1])).fold(f64::INFINITY, f64::min)
}

fn polylines_cross(p: &[RspPoint], q: &[RspPoint]) -> bool {
	p.windows(2).any(|s| q.windows(2).any(|t| segments_cross(s[0], s[1], t[0], t[1])))
}

/// Layout rules every route keeps, given the rooms (any subset by id) and the routes among them:
/// - every two nodes (rooms and waypoints) keep the minimum distance;
/// - a leg keeps half the minimum distance from every node it doesn't join;
/// - legs don't cross.
///
/// Returns the first violation.
pub fn layout_violation(rooms: &[(RoomId, RspPoint)], routes: &[Route], config: &RequirementsConfig) -> Option<String> {
	let room = |id: RoomId| rooms.iter().find(|(r, _)| *r == id).map(|(_, p)| *p);
	let floor = config.min_distance - TOLERANCE;
	let margin = 0.5 * config.min_distance - TOLERANCE;
	let lines: Vec<Vec<RspPoint>> = routes.iter().map(|r| polyline(r, room(r.rooms.0).unwrap(), room(r.rooms.1).unwrap())).collect();
	for (i, (a, p)) in rooms.iter().enumerate() {
		for (b, q) in rooms.iter().skip(i + 1) {
			if length_point(*p - *q) < floor {
				return Some(format!("rooms {a} and {b} are too close"));
			}
		}
	}
	for (k, route) in routes.iter().enumerate() {
		let (a, b) = route.rooms;
		for (r, point) in rooms {
			// Its own rooms only meet their first and last legs.
			let legs = lines[k].len() - 1;
			let passes = lines[k].windows(2).enumerate().any(|(leg, s)| {
				let joins = (*r == a && leg == 0) || (*r == b && leg == legs - 1);
				!joins && point_segment_distance(*point, s[0], s[1]) < margin
			});
			if passes {
				return Some(format!("route {a}–{b} passes room {r}"));
			}
		}
		for (i, waypoint) in route.waypoints.iter().enumerate() {
			for (r, point) in rooms {
				if length_point(*waypoint - *point) < floor {
					return Some(format!("waypoint {i} of {a}–{b} is too close to room {r}"));
				}
			}
			for (j, other) in route.waypoints.iter().enumerate().skip(i + 1) {
				if length_point(*waypoint - *other) < floor {
					return Some(format!("waypoints {i} and {j} of {a}–{b} are too close"));
				}
			}
			// The legs of its own route that don't join it.
			let own = &lines[k];
			for (leg, segment) in own.windows(2).enumerate() {
				if leg != i && leg != i + 1 && point_segment_distance(*waypoint, segment[0], segment[1]) < margin {
					return Some(format!("a leg of {a}–{b} passes its waypoint {i}"));
				}
			}
		}
		for (l, other) in routes.iter().enumerate().skip(k + 1) {
			let (c, d) = other.rooms;
			if polylines_cross(&lines[k], &lines[l]) {
				return Some(format!("routes {a}–{b} and {c}–{d} cross"));
			}
			for (mine, theirs, line) in [(route, other, &lines[l]), (other, route, &lines[k])] {
				for waypoint in &mine.waypoints {
					if polyline_distance(line, *waypoint) < margin {
						return Some(format!("route {}–{} passes a waypoint of {}–{}", theirs.rooms.0, theirs.rooms.1, mine.rooms.0, mine.rooms.1));
					}
				}
			}
			for w in &route.waypoints {
				for v in &other.waypoints {
					if length_point(*w - *v) < floor {
						return Some(format!("waypoints of {a}–{b} and {c}–{d} are too close"));
					}
				}
			}
		}
	}
	None
}

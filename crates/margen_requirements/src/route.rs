//! Routes: the path a connection takes from one room's disc to the other's. Straight by default;
//! with an approach, it winds through waypoint discs around the room it arrives at, so the path
//! enters that room at the committed angle from the vector between the rooms.
//!
//! The waypoints are constructed directly from the geometry (the tangent from the first room, the
//! clear circle around the second, the committed angle); nothing is tried and thrown away. The
//! same layout rules check every route, during placement and on the finished world.

use margen_rsp::{length_point, RspPoint};

use crate::statements::{approach_of, View};
use crate::model::{pair, RequirementsConfig, Room, RoomId, Site};
use crate::placement::{point_segment_distance, segments_cross};

const EPSILON: f64 = 1e-6;
const TOLERANCE: f64 = 1e-4;

/// A connection's route: its rooms (lower id first) and its waypoints, from the first room to the
/// second. No waypoints: a straight corridor.
#[derive(Clone, Debug, PartialEq)]
pub struct Route {
	pub rooms: (RoomId, RoomId),
	pub waypoints: Vec<Site>,
}

/// The route of connection `a`–`b` from the statements in force.
pub fn route_of(a: RoomId, room_a: Room, b: RoomId, room_b: Room, view: &View, config: &RequirementsConfig) -> Route {
	let rooms = pair(a, b);
	let (first, second) = if rooms.0 == a { (room_a, room_b) } else { (room_b, room_a) };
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

/// Waypoints, in order from `from` to `to`, that make the path arrive at `to` at `angle` from the
/// vector `from → to`, winding round `to` on `side`.
///
/// Every bend is at least a right angle. A waypoint's two doors lie where its neighbours' cells
/// meet its own, so they fit a bend β when the radius is at least half a door span / tan(β/2):
/// half a span for a right angle. `waypoint_radius` must be at least that.
///
/// - **The last waypoint touches `to`** (a direct door) at `angle`, so the path enters `to` in
///   that direction.
/// - **Alone,** it is reached straight from `from` while that leg meets it at a right angle or
///   wider, which also keeps the leg off `to`.
/// - **Otherwise the route winds round an orbit** `waypoint_orbit_gap` off `to`'s edge. The first
///   leg runs straight from `from` as far round as the clear circle allows (its tangent). The clear
///   circle is `to` plus half an atom spacing (the largest corridor disc) plus the clearance. The
///   route then steps round the orbit at the largest step whose chord still clears that circle,
///   and drops to the last waypoint along the tangent of the circle it sits on: a right angle.
pub fn winding(from: Room, to: Room, angle: f64, side: f64, config: &RequirementsConfig) -> Vec<Site> {
	let r = config.waypoint_radius;
	let inner = to.radius + r;
	let orbit = inner + config.waypoint_orbit_gap;
	let clear = (to.radius + 0.5 * config.atom_spacing + config.clearance).min(orbit - EPSILON);
	let toward_from = from.center - to.center;
	let distance = length_point(toward_from).max(inner + EPSILON);
	let unit = toward_from * (1.0 / length_point(toward_from).max(EPSILON));
	let at = |theta: f64, radius: f64| {
		let (sin, cos) = (side * theta).sin_cos();
		Site { center: to.center + RspPoint::new(unit.x * cos - unit.y * sin, unit.x * sin + unit.y * cos) * radius, radius: r }
	};
	// Alone: the leg from `from` meets the last waypoint at a right angle at most this far round.
	if angle <= (inner / distance).min(1.0).acos() {
		return vec![at(angle, inner)];
	}
	// The drop from the orbit to the last waypoint, along the inner circle's tangent.
	let drop = (inner / orbit).acos();
	// The largest orbit step whose chord clears the clear circle; the smallest whose discs don't
	// overlap; and how far round a straight leg from `from` reaches while clearing it.
	let max_step = 2.0 * (clear / orbit).acos();
	let min_step = 2.0 * (r / orbit).min(1.0).asin();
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
	let mut waypoints: Vec<Site> = angles.drain(..).map(|theta| at(theta, orbit)).collect();
	waypoints.push(at(angle, inner));
	waypoints
}

/// The route as a polyline: from the first room's edge, through the waypoints' centres, to the
/// second room's edge.
pub fn polyline(route: &Route, room_a: Room, room_b: Room) -> Vec<RspPoint> {
	let first_target = route.waypoints.first().map_or(room_b.center, |w| w.center);
	let last_source = route.waypoints.last().map_or(room_a.center, |w| w.center);
	let mut points = vec![edge_toward(room_a, first_target)];
	points.extend(route.waypoints.iter().map(|w| w.center));
	points.push(edge_toward(room_b, last_source));
	points
}

fn edge_toward(room: Room, target: RspPoint) -> RspPoint {
	let delta = target - room.center;
	let d = length_point(delta);
	if d < EPSILON {
		return room.center;
	}
	room.center + delta * (room.radius / d)
}

pub fn polyline_distance(points: &[RspPoint], p: RspPoint) -> f64 {
	points.windows(2).map(|w| point_segment_distance(p, w[0], w[1])).fold(f64::INFINITY, f64::min)
}

fn polylines_cross(p: &[RspPoint], q: &[RspPoint]) -> bool {
	p.windows(2).any(|s| q.windows(2).any(|t| segments_cross(s[0], s[1], t[0], t[1])))
}

fn disc_gap(a: Site, b: Site) -> f64 {
	length_point(a.center - b.center) - a.radius - b.radius
}

/// Layout rules every route keeps, given the rooms (any subset by id) and the routes among them:
/// - a route doesn't pass through a room other than its own two, or another route's waypoint;
/// - routes don't cross;
/// - waypoints keep the clearance from every disc they aren't connected to (their neighbours on
///   the route may touch them).
///
/// Returns the first violation.
pub fn layout_violation(rooms: &[(RoomId, Room)], routes: &[Route], config: &RequirementsConfig) -> Option<String> {
	let room = |id: RoomId| rooms.iter().find(|(r, _)| *r == id).map(|(_, room)| *room);
	let margin = 0.5 * config.clearance;
	let lines: Vec<Vec<RspPoint>> = routes.iter().map(|r| polyline(r, room(r.rooms.0).unwrap(), room(r.rooms.1).unwrap())).collect();
	for (k, route) in routes.iter().enumerate() {
		let (a, b) = route.rooms;
		for (r, other) in rooms {
			if *r != a && *r != b && polyline_distance(&lines[k], other.center) < other.radius + margin - TOLERANCE {
				return Some(format!("corridor {a}–{b} passes through room {r}"));
			}
		}
		let last = route.waypoints.len().saturating_sub(1);
		for (i, waypoint) in route.waypoints.iter().enumerate() {
			for (r, other) in rooms {
				let connected = (*r == a && i == 0) || (*r == b && i == last);
				let floor = if connected { 0.0 } else { config.clearance };
				if disc_gap(*waypoint, Site { center: other.center, radius: other.radius }) < floor - TOLERANCE {
					return Some(format!("waypoint {i} of {a}–{b} is too close to room {r}"));
				}
			}
			for (j, other) in route.waypoints.iter().enumerate().skip(i + 1) {
				let floor = if j == i + 1 { 0.0 } else { config.clearance };
				if disc_gap(*waypoint, *other) < floor - TOLERANCE {
					return Some(format!("waypoints {i} and {j} of {a}–{b} are too close"));
				}
			}
		}
		for (l, other) in routes.iter().enumerate().skip(k + 1) {
			let (c, d) = other.rooms;
			if polylines_cross(&lines[k], &lines[l]) {
				return Some(format!("corridors {a}–{b} and {c}–{d} cross"));
			}
			for (mine, theirs, line) in [(route, other, &lines[l]), (other, route, &lines[k])] {
				for waypoint in &mine.waypoints {
					if polyline_distance(line, waypoint.center) < waypoint.radius + margin - TOLERANCE {
						return Some(format!("corridor {}–{} passes through a waypoint of {}–{}", theirs.rooms.0, theirs.rooms.1, mine.rooms.0, mine.rooms.1));
					}
				}
			}
			for w in &route.waypoints {
				for v in &other.waypoints {
					if disc_gap(*w, *v) < config.clearance - TOLERANCE {
						return Some(format!("waypoints of {a}–{b} and {c}–{d} are too close"));
					}
				}
			}
		}
	}
	None
}

//! Placement: a room's concrete radius and position, from the committed facts.
//!
//! Provisional (inventoried in `docs/fallbacks.md`): candidates come from a fixed set of
//! directions and gaps rather than from the exact feasible region, and a placement with no
//! candidate drops the lowest-priority requirement constraining it and recomputes. Candidates
//! must also leave every passage realizable (`realization_fits`: doors fit).

use std::f64::consts::PI;

use margen_rsp::{cross_point, dot_point, length_point, RspPoint};
use mythic_dice::Dice;

use crate::atoms::realization_fits;
use crate::facts::{directions_between, gap_range, is_active, is_connected, radius_range, Facts};
use crate::model::{angle_difference, Dropped, GenerationError, Requirement, RequirementKind, RequirementsConfig, Room, RoomId};

const EPSILON: f64 = 1e-6;

/// A placed room, in placement order.
pub type Placed = Vec<(RoomId, Room)>;

/// Place `room` among the rooms already placed. Returns the room and the requirements dropped to
/// make it fit (added to `facts.dropped`).
pub fn place_room(
	room: RoomId,
	placed: &Placed,
	facts: &mut Facts,
	requirements: &[Requirement],
	config: &RequirementsConfig,
	dice: &mut Dice,
) -> Result<(Room, Vec<Dropped>), GenerationError> {
	let mut dropped = Vec::new();
	loop {
		let (lo, hi) = radius_range(facts, room, config);
		let radius = uniform(dice, lo, hi);
		let candidates = candidates(room, radius, placed, facts, config, dice);
		let valid: Vec<RspPoint> = candidates.into_iter().filter(|p| is_valid(room, Room { center: *p, radius }, placed, facts, config)).collect();
		if !valid.is_empty() {
			let center = dice.from_slice(&valid);
			return Ok((Room { center, radius }, dropped));
		}
		let Some(weakest) = weakest_constraint(room, placed, facts, requirements) else {
			return Err(GenerationError::NoPlacement { room });
		};
		facts.dropped.insert(weakest);
		dropped.push(Dropped { requirement: weakest, reason: format!("no placement for room {room}") });
	}
}

fn uniform(dice: &mut Dice, lo: f64, hi: f64) -> f64 {
	if hi <= lo {
		lo
	} else {
		lo + (hi - lo) * dice.get_float(1.0) as f64
	}
}

/// Positions to test: around the first placed neighbour, or (with two placed neighbours) at
/// the intersections of the circles their gap ranges allow.
fn candidates(room: RoomId, radius: f64, placed: &Placed, facts: &Facts, config: &RequirementsConfig, dice: &mut Dice) -> Vec<RspPoint> {
	if placed.is_empty() {
		return vec![RspPoint::new(0.0, 0.0)];
	}
	let neighbours: Vec<&(RoomId, Room)> = placed.iter().filter(|(other, _)| is_connected(facts, room, *other)).collect();
	let Some((anchor_id, anchor)) = neighbours.first().copied() else {
		return Vec::new();
	};
	let anchor_gaps = gap_values(gap_range(facts, room, *anchor_id, config), config);
	if let Some((second_id, second)) = neighbours.get(1).copied() {
		let second_gaps = gap_values(gap_range(facts, room, *second_id, config), config);
		let mut points = Vec::new();
		for g1 in &anchor_gaps {
			for g2 in &second_gaps {
				points.extend(circle_intersections(anchor.center, anchor.radius + radius + g1, second.center, second.radius + radius + g2));
			}
		}
		return points;
	}
	let mut points = Vec::new();
	for angle in direction_values(*anchor_id, room, facts, config, dice) {
		let unit = RspPoint::new(angle.cos(), angle.sin());
		for gap in &anchor_gaps {
			points.push(anchor.center + unit * (anchor.radius + radius + gap));
		}
	}
	points
}

fn gap_values((lo, hi): (f64, f64), config: &RequirementsConfig) -> Vec<f64> {
	let count = config.gap_candidates.max(1);
	if hi <= lo || count == 1 {
		return vec![lo];
	}
	(0..count).map(|i| lo + (hi - lo) * i as f64 / (count - 1) as f64).collect()
}

/// Directions from `from` to `room`: spread over the first direction constraint's sector, or
/// over a full turn from a random phase.
fn direction_values(from: RoomId, room: RoomId, facts: &Facts, config: &RequirementsConfig, dice: &mut Dice) -> Vec<f64> {
	let step = 2.0 * PI / config.direction_candidates.max(1) as f64;
	match directions_between(facts, from, room).first() {
		Some((angle, tolerance, _)) => {
			let count = ((2.0 * tolerance / step).ceil() as usize).max(2) + 1;
			(0..count).map(|i| angle - tolerance + 2.0 * tolerance * i as f64 / (count - 1) as f64).collect()
		}
		None => {
			let phase = dice.get_float(1.0) as f64 * step;
			(0..config.direction_candidates.max(1)).map(|i| phase + step * i as f64).collect()
		}
	}
}

fn circle_intersections(c1: RspPoint, r1: f64, c2: RspPoint, r2: f64) -> Vec<RspPoint> {
	let delta = c2 - c1;
	let d = length_point(delta);
	if d < EPSILON || d > r1 + r2 || d < (r1 - r2).abs() {
		return Vec::new();
	}
	let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
	let h = (r1 * r1 - a * a).max(0.0).sqrt();
	let unit = delta * (1.0 / d);
	let normal = RspPoint::new(-unit.y, unit.x);
	let base = c1 + unit * a;
	vec![base + normal * h, base - normal * h]
}

/// Whether `room` placed as `candidate` keeps every committed fact with the rooms already placed.
pub fn is_valid(room: RoomId, candidate: Room, placed: &Placed, facts: &Facts, config: &RequirementsConfig) -> bool {
	for (other, placed_room) in placed {
		let (lo, hi) = gap_range(facts, room, *other, config);
		let gap = edge_gap(candidate, *placed_room);
		if gap < lo - EPSILON || gap > hi + EPSILON {
			return false;
		}
		for (angle, tolerance, _) in directions_between(facts, *other, room) {
			let delta = candidate.center - placed_room.center;
			if angle_difference(delta.y.atan2(delta.x), angle).abs() > tolerance + EPSILON {
				return false;
			}
		}
	}
	let existing = corridors_among(placed, facts);
	let new: Vec<(RoomId, RoomId, Room, Room)> = placed
		.iter()
		.filter(|(other, _)| is_connected(facts, room, *other))
		.map(|(other, placed_room)| (room, *other, candidate, *placed_room))
		.collect();
	let margin = 0.5 * config.clearance;
	for (a, b, room_a, room_b) in &new {
		let (start, end) = corridor(*room_a, *room_b);
		for (other, placed_room) in placed {
			if other != a && other != b && point_segment_distance(placed_room.center, start, end) < placed_room.radius + margin - EPSILON {
				return false;
			}
		}
		for (c, d, room_c, room_d) in &existing {
			let shares = c == a || c == b || d == a || d == b;
			let (s2, e2) = corridor(*room_c, *room_d);
			if !shares && segments_cross(start, end, s2, e2) {
				return false;
			}
		}
	}
	for (_, _, room_a, room_b) in &existing {
		let (start, end) = corridor(*room_a, *room_b);
		if point_segment_distance(candidate.center, start, end) < candidate.radius + margin - EPSILON {
			return false;
		}
	}
	let mut rooms: Vec<(RoomId, Room)> = placed.clone();
	rooms.push((room, candidate));
	let connections: Vec<(RoomId, RoomId)> = facts.connections.keys().copied().collect();
	realization_fits(&rooms, &connections, config)
}

fn corridors_among(placed: &Placed, facts: &Facts) -> Vec<(RoomId, RoomId, Room, Room)> {
	let mut corridors = Vec::new();
	for (i, (a, room_a)) in placed.iter().enumerate() {
		for (b, room_b) in &placed[i + 1..] {
			if is_connected(facts, *a, *b) {
				corridors.push((*a, *b, *room_a, *room_b));
			}
		}
	}
	corridors
}

/// The lowest-priority active requirement constraining this placement: sizes of the room, and
/// directions and distances between it and placed rooms. Ties drop the later requirement.
fn weakest_constraint(room: RoomId, placed: &Placed, facts: &Facts, requirements: &[Requirement]) -> Option<usize> {
	let placed_ids: Vec<RoomId> = placed.iter().map(|(id, _)| *id).collect();
	let involves = |a: RoomId, b: RoomId| (a == room && placed_ids.contains(&b)) || (b == room && placed_ids.contains(&a));
	requirements
		.iter()
		.enumerate()
		.filter(|(index, _)| is_active(facts, *index))
		.filter(|(_, requirement)| match &requirement.kind {
			RequirementKind::SizeRange { room: sized, .. } => *sized == room,
			RequirementKind::Direction { from, to, .. } => involves(*from, *to),
			RequirementKind::DistanceRange { a, b, .. } => involves(*a, *b),
			_ => false,
		})
		.min_by(|(ia, a), (ib, b)| a.priority.total_cmp(&b.priority).then(ib.cmp(ia)))
		.map(|(index, _)| index)
}

/// Gap between two discs' edges (negative: they overlap).
pub fn edge_gap(a: Room, b: Room) -> f64 {
	length_point(a.center - b.center) - a.radius - b.radius
}

/// A connection's corridor: the straight segment between the two discs' edges.
pub fn corridor(a: Room, b: Room) -> (RspPoint, RspPoint) {
	let delta = b.center - a.center;
	let d = length_point(delta);
	if d < EPSILON {
		return (a.center, a.center);
	}
	let unit = delta * (1.0 / d);
	(a.center + unit * a.radius, b.center - unit * b.radius)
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

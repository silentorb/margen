//! Requirements are their own checks: each can be verified on a finished world.

use std::collections::BTreeSet;

use crate::model::{angle_difference, requirement_connections, Requirement, RequirementKind, RequirementsConfig, World};
use crate::placement::{corridor, edge_gap, point_segment_distance, segments_cross};

const TOLERANCE: f64 = 1e-4;

/// Whether a definition requirement holds on the world.
pub fn holds(requirement: &Requirement, world: &World) -> bool {
	let connected = |edge: &(usize, usize)| world.connections.contains(edge);
	let room = |id: usize| world.rooms.get(id);
	match &requirement.kind {
		RequirementKind::RoomCount(n) => world.rooms.len() == *n,
		RequirementKind::Connected(..) | RequirementKind::Chain(_) | RequirementKind::Loop(_) => requirement_connections(&requirement.kind).iter().all(connected),
		RequirementKind::Direction { from, to, angle, tolerance } => match (room(*from), room(*to)) {
			(Some(a), Some(b)) => {
				let delta = b.center - a.center;
				angle_difference(delta.y.atan2(delta.x), *angle).abs() <= tolerance + TOLERANCE
			}
			_ => false,
		},
		RequirementKind::SizeRange { room: id, min, max } => room(*id).is_some_and(|r| r.radius >= min - TOLERANCE && r.radius <= max + TOLERANCE),
		RequirementKind::DistanceRange { a, b, min, max } => match (room(*a), room(*b)) {
			(Some(a), Some(b)) => {
				let gap = edge_gap(*a, *b);
				gap >= min - TOLERANCE && gap <= max + TOLERANCE
			}
			_ => false,
		},
	}
}

/// Essential requirements, which always hold: at least one room; every radius at least the
/// minimum; connected rooms don't overlap and others keep the clearance; every room reachable;
/// corridors don't cross each other or pass through other rooms.
pub fn check_essential(world: &World, config: &RequirementsConfig) -> Result<(), String> {
	if world.rooms.is_empty() {
		return Err("no rooms".into());
	}
	for (i, room) in world.rooms.iter().enumerate() {
		if room.radius < config.min_radius - TOLERANCE {
			return Err(format!("room {i} is smaller than the minimum"));
		}
	}
	for i in 0..world.rooms.len() {
		for j in i + 1..world.rooms.len() {
			let floor = if world.connections.contains(&(i, j)) { 0.0 } else { config.clearance };
			if edge_gap(world.rooms[i], world.rooms[j]) < floor - TOLERANCE {
				return Err(format!("rooms {i} and {j} are too close"));
			}
		}
	}
	let mut reached = BTreeSet::from([0]);
	let mut stack = vec![0];
	while let Some(room) = stack.pop() {
		for (a, b) in &world.connections {
			let other = if *a == room { *b } else if *b == room { *a } else { continue };
			if reached.insert(other) {
				stack.push(other);
			}
		}
	}
	if reached.len() != world.rooms.len() {
		return Err("not every room is reachable".into());
	}
	let margin = 0.5 * config.clearance;
	for (k, (a, b)) in world.connections.iter().enumerate() {
		let (start, end) = corridor(world.rooms[*a], world.rooms[*b]);
		for (i, room) in world.rooms.iter().enumerate() {
			if i != *a && i != *b && point_segment_distance(room.center, start, end) < room.radius + margin - TOLERANCE {
				return Err(format!("corridor {a}–{b} passes through room {i}"));
			}
		}
		for (c, d) in &world.connections[k + 1..] {
			if [c, d].iter().any(|r| *r == a || *r == b) {
				continue;
			}
			let (s2, e2) = corridor(world.rooms[*c], world.rooms[*d]);
			if segments_cross(start, end, s2, e2) {
				return Err(format!("corridors {a}–{b} and {c}–{d} cross"));
			}
		}
	}
	Ok(())
}

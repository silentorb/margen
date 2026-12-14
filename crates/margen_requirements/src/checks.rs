//! Requirements are their own checks: each can be verified on a finished world.

use std::collections::BTreeSet;

use margen_rsp::{length_point, region_depth, RspPoint};
use margen_rsp_generation::validate_atoms;

use crate::model::{angle_difference, requirement_connections, Requirement, RequirementKind, RequirementsConfig, World};
use crate::route::{layout_violation, Route};

const TOLERANCE: f64 = 1e-4;

/// Whether definition requirement `index` holds on the world (a child is read through its parent).
pub fn holds(requirements: &[Requirement], index: usize, world: &World) -> bool {
	let requirement = &requirements[index];
	let connected = |edge: &(usize, usize)| world.connection(edge.0, edge.1).is_some();
	let room = |id: usize| (id < world.rooms).then(|| world.room(id));
	match &requirement.kind {
		RequirementKind::RoomCount(n) => world.rooms == *n,
		RequirementKind::Connected(..) | RequirementKind::Chain(_) | RequirementKind::Loop(_) => requirement_connections(&requirement.kind).iter().all(connected),
		RequirementKind::Direction { from, to, angle, tolerance } => match (room(*from), room(*to)) {
			(Some(a), Some(b)) => {
				let delta = b - a;
				angle_difference(delta.y.atan2(delta.x), *angle).abs() <= tolerance + TOLERANCE
			}
			_ => false,
		},
		RequirementKind::MinimumDistance { a, b, min } => match (room(*a), room(*b)) {
			(Some(a), Some(b)) => length_point(a - b) >= min - TOLERANCE,
			_ => false,
		},
		RequirementKind::Approach { min_angle, max_angle } => {
			let Some(RequirementKind::Connected(a, b)) = requirement.parent.map(|p| &requirements[p].kind) else {
				return false;
			};
			match arrival_angle(world, *a, *b) {
				Some(angle) => angle >= min_angle - TOLERANCE && angle <= max_angle + TOLERANCE,
				None => false,
			}
		}
	}
}

/// The angle between the direction of travel as connection `a`–`b`'s path enters `b` and the
/// vector from `a` to `b`.
pub fn arrival_angle(world: &World, a: usize, b: usize) -> Option<f64> {
	let connection = world.connection(a, b)?;
	let (point_a, point_b) = (world.room(a), world.room(b));
	let before = if b == connection.rooms.1 { connection.waypoints.last() } else { connection.waypoints.first() };
	let source = before.map_or(point_a, |w| world.position(*w));
	let travel = point_b - source;
	let axis = point_b - point_a;
	Some(angle_difference(travel.y.atan2(travel.x), axis.y.atan2(axis.x)).abs())
}

/// Each connection's route, from its waypoint nodes.
pub fn world_routes(world: &World) -> Vec<Route> {
	world.connections.iter().map(|c| Route { rooms: c.rooms, waypoints: c.waypoints.iter().map(|w| world.position(*w)).collect() }).collect()
}

/// Essential requirements, which always hold: at least one room; every two nodes the minimum
/// distance apart; every room reachable; legs that don't cross or pass other nodes; and the
/// atoms (see [`check_atoms`]).
pub fn check_essential(world: &World, config: &RequirementsConfig) -> Result<(), String> {
	check_layout(world, config)?;
	check_atoms(world, config)
}

fn check_layout(world: &World, config: &RequirementsConfig) -> Result<(), String> {
	if world.rooms == 0 {
		return Err("no rooms".into());
	}
	let points: Vec<(u32, RspPoint)> = world.placement.positions.iter().map(|(id, p)| (id.0, *p)).collect();
	for (i, (a, p)) in points.iter().enumerate() {
		for (b, q) in points.iter().skip(i + 1) {
			if length_point(*p - *q) < config.min_distance - TOLERANCE {
				return Err(format!("nodes {a} and {b} are too close"));
			}
		}
	}
	let mut reached = BTreeSet::from([0]);
	let mut stack = vec![0];
	while let Some(room) = stack.pop() {
		for c in &world.connections {
			let (a, b) = c.rooms;
			let other = if a == room { b } else if b == room { a } else { continue };
			if reached.insert(other) {
				stack.push(other);
			}
		}
	}
	if reached.len() != world.rooms {
		return Err("not every room is reachable".into());
	}
	let rooms: Vec<(usize, RspPoint)> = (0..world.rooms).map(|r| (r, world.room(r))).collect();
	match layout_violation(&rooms, &world_routes(world), config) {
		Some(violation) => Err(violation),
		None => Ok(()),
	}
}

/// Atoms: RSP's own atom validation (convex atoms tiling the world, every node's atoms one
/// piece, every leg's passage door-wide through its route); plus every connection's legs a chain
/// from one room to the other, and every locked door edge door-wide on both its atoms.
pub fn check_atoms(world: &World, config: &RequirementsConfig) -> Result<(), String> {
	validate_atoms(&world.history, &world.claims).map_err(|e| format!("atoms: {e:?}"))?;
	let graph = world.graph();
	for c in &world.connections {
		let mut at = c.rooms.0 as u32;
		for leg in &c.legs {
			let constraint = graph.constraints[*leg];
			if constraint.reference.0 != at {
				return Err(format!("connection {}–{} is broken", c.rooms.0, c.rooms.1));
			}
			at = constraint.subject.0;
		}
		if at != c.rooms.1 as u32 {
			return Err(format!("connection {}–{} doesn't reach room {}", c.rooms.0, c.rooms.1, c.rooms.1));
		}
	}
	let scale = world.claims.world.points.iter().map(|p| length_point(*p)).fold(1.0, f64::max);
	let eps = 1e-7 * scale;
	for (k, door) in world.doors.iter().enumerate() {
		if length_point(door.end - door.start) < config.door_span - eps {
			return Err(format!("door {k} is narrower than a door"));
		}
		for atom in [door.atoms.0, door.atoms.1] {
			let region = &world.claims.claims[atom].region;
			if region_depth(region, door.start) < -eps || region_depth(region, door.end) < -eps {
				return Err(format!("door {k} isn't on atom {atom}"));
			}
		}
	}
	Ok(())
}

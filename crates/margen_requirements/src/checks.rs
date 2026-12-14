//! Requirements are their own checks: each can be verified on a finished world.

use std::collections::BTreeSet;

use margen_rsp::{length_point, region_depth, RspPoint};
use margen_rsp_generation::{inherited_direction_drift, validate_atoms, validate_priorities};

use crate::model::{angle_difference, requirement_connections, Requirement, RequirementKind, RequirementsConfig, World};
use crate::route::{layout_violation, Route};

const TOLERANCE: f64 = 1e-4;

/// Whether definition requirement `index` holds on the world (a child is read through its parent).
pub fn holds(requirements: &[Requirement], index: usize, world: &World) -> bool {
	let requirement = &requirements[index];
	let connected = |edge: &(usize, usize)| world.connection(edge.0, edge.1).is_some();
	// Between two rooms, a requirement holds on the leaves carrying their connection (with no
	// depth, the rooms themselves).
	let ends = |a: usize, b: usize| -> Option<(RspPoint, RspPoint)> {
		if a >= world.rooms || b >= world.rooms {
			return None;
		}
		if world.levels.len() <= 1 {
			return Some((world.room(a), world.room(b)));
		}
		Some((world.position(world.carrier_end(a, b)?), world.position(world.carrier_end(b, a)?)))
	};
	match &requirement.kind {
		RequirementKind::RoomCount(n) => world.rooms == *n,
		RequirementKind::Depth(n) => world.levels.len() == n + 1 && world.history.graphs.len() == n + 1,
		RequirementKind::Connected(..) | RequirementKind::Chain(_) | RequirementKind::Loop(_) => requirement_connections(&requirement.kind).iter().all(connected),
		RequirementKind::Direction { from, to, angle, tolerance } => match ends(*from, *to) {
			Some((a, b)) => {
				let delta = b - a;
				angle_difference(delta.y.atan2(delta.x), *angle).abs() <= tolerance + TOLERANCE
			}
			_ => false,
		},
		RequirementKind::MinimumDistance { a, b, min } => match ends(*a, *b) {
			Some((a, b)) => length_point(a - b) >= min - TOLERANCE,
			_ => false,
		},
		RequirementKind::Separation { reference, subject, angle } => separation_holds(world, *reference, *subject, *angle, 0.0),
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

/// Whether every leaf under `subject` lies at least `gap` beyond every leaf under `reference`
/// along `angle`.
pub fn separation_holds(world: &World, reference: usize, subject: usize, angle: f64, gap: f64) -> bool {
	let parents: std::collections::BTreeMap<usize, usize> =
		world.history.graphs.iter().flat_map(|g| g.nodes.values()).filter_map(|n| n.parent.map(|p| (n.id.0 as usize, p.0 as usize))).collect();
	let under = |root: usize| -> Vec<RspPoint> {
		world.leaves.iter().filter(|l| crate::hierarchy::ancestry(&parents, l.0 as usize).contains(&root)).map(|l| world.position(*l)).collect()
	};
	let normal = RspPoint::new(angle.cos(), angle.sin());
	let along = |p: RspPoint| p.x * normal.x + p.y * normal.y;
	let near = under(subject).into_iter().map(along).fold(f64::INFINITY, f64::min);
	let far = under(reference).into_iter().map(along).fold(f64::NEG_INFINITY, f64::max);
	near - far >= gap - TOLERANCE
}

/// The angle between the direction of travel as design connection `a`–`b`'s path enters `b`
/// (the leaf carrying it) and the vector from `a`'s leaf to `b`'s.
pub fn arrival_angle(world: &World, a: usize, b: usize) -> Option<f64> {
	let connection = world.connection(a, b)?;
	let (leaf_a, leaf_b) = (world.carrier_end(a, b)?, world.carrier_end(b, a)?);
	let (point_a, point_b) = (world.position(leaf_a), world.position(leaf_b));
	let before = if leaf_b.0 as usize == connection.rooms.1 { connection.waypoints.last() } else { connection.waypoints.first() };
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
/// distance apart; every leaf reachable; legs that don't cross or pass other nodes; the
/// hierarchy (see [`check_hierarchy`]); and the atoms (see [`check_atoms`]).
pub fn check_essential(world: &World, config: &RequirementsConfig) -> Result<(), String> {
	check_layout(world, config)?;
	check_hierarchy(world, config)?;
	check_atoms(world, config)
}

/// The hierarchy: RSP's priority rules (children within their parent's priority, splits that
/// match their patterns, no reused ids); no level turning an inherited edge (zero drift); every
/// leaf edge within the edge tolerance of its frozen direction; and every separation in force
/// keeping its subtrees the minimum distance apart across its line.
pub fn check_hierarchy(world: &World, config: &RequirementsConfig) -> Result<(), String> {
	for statement in world.statements.iter().filter(|s| s.status == margen_resolution::Status::Active) {
		if let crate::statements::StatementKind::Requirement(RequirementKind::Separation { reference, subject, angle }) = statement.requirement {
			if !separation_holds(world, reference, subject, angle, config.min_distance) {
				return Err(format!("node {subject}'s subtree isn't beyond node {reference}'s at {:.0}°", angle.to_degrees()));
			}
		}
	}
	validate_priorities(&world.history).map_err(|e| format!("priorities: {e:?}"))?;
	let drift = inherited_direction_drift(&world.levels);
	if drift > TOLERANCE {
		return Err(format!("an inherited edge turned by {:.1}°", drift.to_degrees()));
	}
	if world.levels.len() > 1 {
		let leaves = world.levels.last().unwrap();
		for c in &leaves.constraints {
			let delta = world.position(c.subject) - world.position(c.reference);
			if angle_difference(delta.y.atan2(delta.x), f64::from(c.angle)).abs() > config.leaf_edge_tolerance(leaves, c) + TOLERANCE {
				return Err(format!("leaf edge {}–{} left its frozen direction", c.reference.0, c.subject.0));
			}
		}
	}
	Ok(())
}

fn check_layout(world: &World, config: &RequirementsConfig) -> Result<(), String> {
	if world.rooms == 0 {
		return Err("no rooms".into());
	}
	let finals = &world.graph().nodes;
	let points: Vec<(u32, RspPoint)> = world.placement.positions.iter().filter(|(id, _)| finals.contains_key(id)).map(|(id, p)| (id.0, *p)).collect();
	for (i, (a, p)) in points.iter().enumerate() {
		for (b, q) in points.iter().skip(i + 1) {
			if length_point(*p - *q) < config.min_distance - TOLERANCE {
				return Err(format!("nodes {a} and {b} are too close"));
			}
		}
	}
	let leaves: Vec<usize> = world.leaves.iter().map(|n| n.0 as usize).collect();
	let mut reached = BTreeSet::from([leaves[0]]);
	let mut stack = vec![leaves[0]];
	while let Some(room) = stack.pop() {
		for c in &world.connections {
			let (a, b) = c.rooms;
			let other = if a == room { b } else if b == room { a } else { continue };
			if reached.insert(other) {
				stack.push(other);
			}
		}
	}
	if reached.len() != leaves.len() {
		return Err("not every leaf is reachable".into());
	}
	let rooms: Vec<(usize, RspPoint)> = leaves.iter().map(|n| (*n, world.position(margen_rsp::RspNodeId(*n as u32)))).collect();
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

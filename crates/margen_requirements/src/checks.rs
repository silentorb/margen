//! Requirements are their own checks: each can be verified on a finished world.

use std::collections::BTreeSet;

use margen_rsp::{length_point, region_area, region_depth, region_is_convex, regions_disjoint};

use crate::model::{angle_difference, requirement_connections, NodeKind, Requirement, RequirementKind, RequirementsConfig, World};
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
/// corridors don't cross each other or pass through other rooms; and the atoms (see
/// [`check_atoms`]).
pub fn check_essential(world: &World, config: &RequirementsConfig) -> Result<(), String> {
	check_layout(world, config)?;
	check_atoms(world, config)
}

fn check_layout(world: &World, config: &RequirementsConfig) -> Result<(), String> {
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

/// Atoms: every atom convex; together they tile the world outline; every room's disc inside its
/// atom; every door edge door-wide and on both its atoms; every connection's passage a chain of
/// doors from one room's atom to the other's; atomized nodes without children.
pub fn check_atoms(world: &World, config: &RequirementsConfig) -> Result<(), String> {
	let scale = world.outline.points.iter().map(|p| length_point(*p)).fold(1.0, f64::max);
	let eps = 1e-7 * scale;
	let mut area = 0.0;
	for (i, atom) in world.atoms.iter().enumerate() {
		if atom.region.is_empty() || !region_is_convex(&atom.region, 1e-9) {
			return Err(format!("atom {i} is empty or not convex"));
		}
		area += region_area(&atom.region);
	}
	let world_area = region_area(&world.outline);
	if (area - world_area).abs() > 1e-6 * world_area {
		return Err(format!("atoms cover {area:.3} of the world's {world_area:.3}"));
	}
	for i in 0..world.atoms.len() {
		for j in i + 1..world.atoms.len() {
			if !regions_disjoint(&world.atoms[i].region, &world.atoms[j].region, eps) {
				return Err(format!("atoms {i} and {j} overlap"));
			}
		}
	}
	for (r, room) in world.rooms.iter().enumerate() {
		let atom = &world.atoms[r];
		if world.nodes[atom.node].kind != NodeKind::Room(r) || region_depth(&atom.region, room.center) < room.radius - eps {
			return Err(format!("room {r}'s disc isn't inside its atom"));
		}
	}
	for (k, door) in world.doors.iter().enumerate() {
		if length_point(door.end - door.start) < config.door_span - eps {
			return Err(format!("door {k} is narrower than a door"));
		}
		for atom in [door.atoms.0, door.atoms.1] {
			let region = &world.atoms[atom].region;
			if region_depth(region, door.start) < -eps || region_depth(region, door.end) < -eps {
				return Err(format!("door {k} isn't on atom {atom}"));
			}
		}
	}
	for (a, b) in &world.connections {
		let Some(passage) = world.passages.iter().find(|p| p.rooms == (*a, *b)) else {
			return Err(format!("connection {a}–{b} has no passage"));
		};
		let mut at = *a;
		for door in &passage.doors {
			let (p, q) = world.doors[*door].atoms;
			at = if p == at { q } else if q == at { p } else { return Err(format!("passage {a}–{b} is broken")) };
		}
		if at != *b {
			return Err(format!("passage {a}–{b} doesn't reach room {b}"));
		}
	}
	for (n, node) in world.nodes.iter().enumerate() {
		if node.atomized && world.nodes.iter().any(|child| child.parent == Some(n)) {
			return Err(format!("atomized node {n} has children"));
		}
	}
	Ok(())
}

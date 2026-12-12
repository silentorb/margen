//! Patterns: how each requirement is met. A pattern commits partial facts, whole or not at all;
//! a conflict with facts already locked returns the reason, and the requirement is dropped.

use std::collections::BTreeSet;

use mythic_dice::Dice;

use crate::facts::{approach_of, directions_between, is_active, required_gap, required_radius, ApproachFact, DirectionFact, Facts, RangeFact};
use crate::model::{angle_difference, pair, requirement_connections, requirement_rooms, Requirement, RequirementKind, RequirementsConfig};

/// Apply requirement `index`'s pattern. Returns the facts with its commitments, or why it conflicts.
/// A child is dropped with its parent.
pub fn apply(index: usize, requirements: &[Requirement], facts: &Facts, config: &RequirementsConfig, dice: &mut Dice) -> Result<Facts, String> {
	let requirement = &requirements[index];
	if let Some(parent) = requirement.parent {
		if !is_active(facts, parent) {
			return Err(format!("its parent [{parent}] was dropped"));
		}
	}
	let mut next = facts.clone();
	for room in requirement_rooms(&requirement.kind) {
		if let Some(count) = next.count {
			if room >= count {
				return Err(format!("room {room} exceeds the required {count} rooms"));
			}
		}
		next.rooms = next.rooms.max(room + 1);
	}
	for edge in requirement_connections(&requirement.kind) {
		next.connections.entry(edge).or_insert(Some(index));
	}
	match &requirement.kind {
		RequirementKind::RoomCount(n) => {
			if *n == 0 {
				return Err("a world has at least one room (essential)".into());
			}
			if let Some(count) = next.count {
				if count != *n {
					return Err(format!("{count} rooms are already required"));
				}
			}
			if *n < next.rooms {
				return Err(format!("{} rooms are already required", next.rooms));
			}
			next.count = Some(*n);
			next.rooms = *n;
		}
		RequirementKind::Connected(..) | RequirementKind::Chain(_) | RequirementKind::Loop(_) => {}
		RequirementKind::Direction { from, to, angle, tolerance } => {
			for (other, other_tolerance, source) in directions_between(&next, *from, *to) {
				if angle_difference(*angle, other).abs() > tolerance + other_tolerance {
					return Err(format!("requirement {source} already sets an incompatible direction"));
				}
			}
			next.directions.push(DirectionFact { rooms: (*from, *to), angle: *angle, tolerance: *tolerance, source: index });
		}
		RequirementKind::SizeRange { room, min, max } => {
			if *max < config.min_radius {
				return Err(format!("below the minimum radius {} m (essential)", config.min_radius));
			}
			if let Some((lo, hi)) = required_radius(&next, *room, config) {
				if lo.max(*min) > hi.min(*max) {
					return Err(format!("room {room} is already sized {lo}–{hi} m"));
				}
			}
			next.sizes.push(RangeFact { rooms: (*room, *room), min: *min, max: *max, source: index });
		}
		RequirementKind::DistanceRange { a, b, min, max } => {
			if *max < 0.0 {
				return Err("rooms may not overlap (essential)".into());
			}
			if let Some((lo, hi)) = required_gap(&next, *a, *b) {
				if lo.max(*min) > hi.min(*max) {
					return Err(format!("the {a}–{b} gap is already {lo}–{hi} m"));
				}
			}
			next.gaps.push(RangeFact { rooms: pair(*a, *b), min: *min, max: *max, source: index });
		}
		RequirementKind::Approach { min_angle, max_angle } => {
			let Some(RequirementKind::Connected(a, b)) = requirement.parent.map(|p| &requirements[p].kind) else {
				return Err("an approach refines a connection".into());
			};
			if let Some(other) = approach_of(&next, *a, *b) {
				return Err(format!("requirement {} already sets the {a}–{b} approach", other.source));
			}
			// The route winds round b on waypoint discs an orbit gap off its edge, so a must clear them.
			let need = config.waypoint_orbit_gap + 2.0 * config.waypoint_radius + config.clearance;
			let (min, max) = (need, need + (config.default_gap.1 - config.default_gap.0));
			if let Some((lo, hi)) = required_gap(&next, *a, *b) {
				if lo.max(min) > hi.min(max) {
					return Err(format!("the {a}–{b} gap is already {lo}–{hi} m, and winding needs {need} m"));
				}
			}
			next.gaps.push(RangeFact { rooms: pair(*a, *b), min, max, source: index });
			let angle = min_angle + (max_angle - min_angle) * dice.get_float(1.0) as f64;
			let side = if dice.get_int(1) == 0 { 1.0 } else { -1.0 };
			next.approaches.push(ApproachFact { connection: pair(*a, *b), to: *b, angle, side, source: index });
		}
	}
	Ok(next)
}

/// Default patterns for what no requirement settled. Sizes, gaps and directions stay open in the
/// facts and are read through their defaults at placement; here, the world gets at least one
/// room, and rooms not yet reachable are joined into a tree by random connections.
pub fn apply_defaults(facts: &Facts, dice: &mut Dice) -> (Facts, usize) {
	let mut next = facts.clone();
	next.rooms = next.rooms.max(1);
	let mut joined: BTreeSet<usize> = component(&next, 0);
	let mut added = 0;
	while joined.len() < next.rooms {
		let outside = (0..next.rooms).find(|r| !joined.contains(r)).unwrap();
		let theirs: Vec<usize> = component(&next, outside).into_iter().collect();
		let ours: Vec<usize> = joined.iter().copied().collect();
		let a = dice.from_slice(&ours);
		let b = dice.from_slice(&theirs);
		next.connections.insert(pair(a, b), None);
		added += 1;
		joined.extend(theirs);
	}
	(next, added)
}

fn component(facts: &Facts, start: usize) -> BTreeSet<usize> {
	let mut seen = BTreeSet::from([start]);
	let mut stack = vec![start];
	while let Some(room) = stack.pop() {
		for (a, b) in facts.connections.keys() {
			let other = if *a == room {
				*b
			} else if *b == room {
				*a
			} else {
				continue;
			};
			if seen.insert(other) {
				stack.push(other);
			}
		}
	}
	seen
}

//! The ladder: a traceable record of design steps. Each step adds one design goal to its parent,
//! so every complex scenario traces back through smaller, verified steps to a single room.

use std::collections::BTreeSet;
use std::f64::consts::PI;

use crate::model::{Requirement, RequirementKind};

pub struct LadderStep {
	pub name: &'static str,
	/// `None` only for the root.
	pub parent: Option<&'static str>,
	/// The one design goal this step adds (`None` only for the root: one room, which essential
	/// requirements already give).
	pub increment: Option<Requirement>,
}

fn step(name: &'static str, parent: &'static str, kind: RequirementKind, priority: f32) -> LadderStep {
	LadderStep { name, parent: Some(parent), increment: Some(Requirement { kind, priority }) }
}

pub fn ladder() -> Vec<LadderStep> {
	use RequirementKind::*;
	vec![
		LadderStep { name: "one-room", parent: None, increment: None },
		step("two-rooms", "one-room", Connected(0, 1), 1.0),
		step("two-rooms-north", "two-rooms", Direction { from: 0, to: 1, angle: PI / 2.0, tolerance: 15f64.to_radians() }, 0.8),
		step("two-rooms-north-sized", "two-rooms-north", SizeRange { room: 1, min: 6.0, max: 8.0 }, 0.7),
		step("two-rooms-north-sized-near", "two-rooms-north-sized", DistanceRange { a: 0, b: 1, min: 0.0, max: 2.0 }, 0.6),
		step("two-rooms-touching", "two-rooms", DistanceRange { a: 0, b: 1, min: 0.0, max: 1.0 }, 0.8),
		step("two-rooms-corridor", "two-rooms", DistanceRange { a: 0, b: 1, min: 8.0, max: 10.0 }, 0.8),
		step("three-room-chain", "two-rooms", Chain(vec![0, 1, 2]), 1.0),
		step("three-room-loop", "three-room-chain", Loop(vec![0, 1, 2]), 1.0),
	]
}

/// A step's requirements: the increments along the path from the root, so a step holds nothing
/// its ancestors don't explain.
pub fn step_requirements(steps: &[LadderStep], name: &str) -> Vec<Requirement> {
	let mut requirements = Vec::new();
	let mut current = steps.iter().find(|s| s.name == name);
	while let Some(step) = current {
		requirements.extend(step.increment.clone());
		current = step.parent.and_then(|parent| steps.iter().find(|s| s.name == parent));
	}
	requirements.reverse();
	requirements
}

/// Depth of a step (the root is 0).
pub fn step_depth(steps: &[LadderStep], name: &str) -> usize {
	let mut depth = 0;
	let mut current = steps.iter().find(|s| s.name == name).and_then(|s| s.parent);
	while let Some(parent) = current {
		depth += 1;
		current = steps.iter().find(|s| s.name == parent).and_then(|s| s.parent);
	}
	depth
}

/// The ladder is one tree: unique names, one root without an increment, every other step with
/// an existing parent and exactly one increment, and no cycles.
pub fn validate_ladder(steps: &[LadderStep]) -> Result<(), String> {
	let names: BTreeSet<_> = steps.iter().map(|s| s.name).collect();
	if names.len() != steps.len() {
		return Err("step names must be unique".into());
	}
	let roots: Vec<_> = steps.iter().filter(|s| s.parent.is_none()).collect();
	if roots.len() != 1 || roots[0].increment.is_some() {
		return Err("exactly one root, without an increment".into());
	}
	for step in steps {
		if let Some(parent) = step.parent {
			if !names.contains(parent) {
				return Err(format!("{}: parent {parent} doesn't exist", step.name));
			}
			if step.increment.is_none() {
				return Err(format!("{}: a step adds one design goal", step.name));
			}
		}
		let mut seen = BTreeSet::from([step.name]);
		let mut current = step.parent;
		while let Some(parent) = current {
			if !seen.insert(parent) {
				return Err(format!("{}: its ancestry loops", step.name));
			}
			current = steps.iter().find(|s| s.name == parent).and_then(|s| s.parent);
		}
	}
	Ok(())
}

/// Conflict scenarios: off the ladder, since they test giving way rather than grow the design.
pub struct ConflictScenario {
	pub name: &'static str,
	pub requirements: Vec<Requirement>,
	/// Indices expected to be dropped.
	pub dropped: Vec<usize>,
}

pub fn conflicts() -> Vec<ConflictScenario> {
	use RequirementKind::*;
	let r = |kind, priority| Requirement { kind, priority };
	vec![
		ConflictScenario { name: "conflict-count-gives-way", requirements: vec![r(RoomCount(2), 0.5), r(Chain(vec![0, 1, 2]), 0.9)], dropped: vec![0] },
		ConflictScenario { name: "conflict-chain-gives-way", requirements: vec![r(RoomCount(2), 0.9), r(Chain(vec![0, 1, 2]), 0.5)], dropped: vec![1] },
		ConflictScenario {
			name: "conflict-opposite-directions",
			requirements: vec![
				r(Connected(0, 1), 1.0),
				r(Direction { from: 0, to: 1, angle: PI / 2.0, tolerance: 10f64.to_radians() }, 0.9),
				r(Direction { from: 0, to: 1, angle: -PI / 2.0, tolerance: 10f64.to_radians() }, 0.4),
			],
			dropped: vec![2],
		},
		ConflictScenario {
			name: "conflict-loop-too-far",
			requirements: vec![
				r(Loop(vec![0, 1, 2]), 1.0),
				r(DistanceRange { a: 0, b: 1, min: 0.0, max: 1.0 }, 0.8),
				r(DistanceRange { a: 1, b: 2, min: 0.0, max: 1.0 }, 0.8),
				r(DistanceRange { a: 0, b: 2, min: 60.0, max: 70.0 }, 0.3),
			],
			dropped: vec![3],
		},
		ConflictScenario { name: "essential-minimum-size", requirements: vec![r(SizeRange { room: 0, min: 0.5, max: 1.0 }, 1.0)], dropped: vec![0] },
		ConflictScenario { name: "essential-at-least-one-room", requirements: vec![r(RoomCount(0), 1.0)], dropped: vec![0] },
	]
}

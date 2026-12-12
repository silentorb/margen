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
	/// The ancestor step whose increment this step's increment refines (a nested requirement).
	pub refines: Option<&'static str>,
}

fn step(name: &'static str, parent: &'static str, kind: RequirementKind, priority: f32) -> LadderStep {
	LadderStep { name, parent: Some(parent), increment: Some(Requirement::new(kind, priority)), refines: None }
}

/// A step whose increment refines an ancestor step's increment.
fn refining(name: &'static str, parent: &'static str, refines: &'static str, kind: RequirementKind, priority: f32) -> LadderStep {
	LadderStep { name, parent: Some(parent), increment: Some(Requirement::new(kind, priority)), refines: Some(refines) }
}

pub fn ladder() -> Vec<LadderStep> {
	use RequirementKind::*;
	vec![
		LadderStep { name: "one-room", parent: None, increment: None, refines: None },
		step("two-rooms", "one-room", Connected(0, 1), 1.0),
		step("two-rooms-north", "two-rooms", Direction { from: 0, to: 1, angle: PI / 2.0, tolerance: 15f64.to_radians() }, 0.8),
		step("two-rooms-north-sized", "two-rooms-north", SizeRange { room: 1, min: 6.0, max: 8.0 }, 0.7),
		step("two-rooms-north-sized-near", "two-rooms-north-sized", DistanceRange { a: 0, b: 1, min: 0.0, max: 2.0 }, 0.6),
		step("two-rooms-touching", "two-rooms", DistanceRange { a: 0, b: 1, min: 0.0, max: 1.0 }, 0.8),
		step("two-rooms-corridor", "two-rooms", DistanceRange { a: 0, b: 1, min: 8.0, max: 10.0 }, 0.8),
		refining("two-rooms-right-angle", "two-rooms", "two-rooms", Approach { min_angle: 80f64.to_radians(), max_angle: 100f64.to_radians() }, 0.9),
		refining("two-rooms-reversed", "two-rooms", "two-rooms", Approach { min_angle: 150f64.to_radians(), max_angle: PI }, 0.9),
		step("three-room-chain", "two-rooms", Chain(vec![0, 1, 2]), 1.0),
		step("three-room-loop", "three-room-chain", Loop(vec![0, 1, 2]), 1.0),
	]
}

/// A step's requirements: the increments along the path from the root, so a step holds nothing
/// its ancestors don't explain. A refining increment's parent is the refined step's increment.
pub fn step_requirements(steps: &[LadderStep], name: &str) -> Vec<Requirement> {
	let mut path = Vec::new();
	let mut current = steps.iter().find(|s| s.name == name);
	while let Some(step) = current {
		path.push(step);
		current = step.parent.and_then(|parent| steps.iter().find(|s| s.name == parent));
	}
	path.reverse();
	let mut requirements: Vec<Requirement> = Vec::new();
	let mut index_of: Vec<(&str, usize)> = Vec::new();
	for step in path {
		if let Some(increment) = &step.increment {
			let mut requirement = increment.clone();
			requirement.parent = step.refines.and_then(|refined| index_of.iter().find(|(n, _)| *n == refined).map(|(_, i)| *i));
			index_of.push((step.name, requirements.len()));
			requirements.push(requirement);
		}
	}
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
		if let Some(refined) = step.refines {
			let mut ancestor = step.parent;
			let mut found = false;
			let mut guard = 0;
			while let Some(name) = ancestor.filter(|_| guard <= steps.len()) {
				let Some(s) = steps.iter().find(|s| s.name == name) else { break };
				if s.name == refined {
					found = s.increment.is_some();
					break;
				}
				ancestor = s.parent;
				guard += 1;
			}
			if !found {
				return Err(format!("{}: it refines {refined}, which isn't an ancestor with an increment", step.name));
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
	let r = Requirement::new;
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
		ConflictScenario {
			name: "conflict-approach-parent-dropped",
			requirements: vec![r(RoomCount(1), 0.9), r(Connected(0, 1), 0.5), Requirement::refining(1, Approach { min_angle: 2.6, max_angle: PI }, 0.5)],
			dropped: vec![1, 2],
		},
		ConflictScenario {
			name: "conflict-approach-too-near",
			requirements: vec![
				r(Connected(0, 1), 1.0),
				r(DistanceRange { a: 0, b: 1, min: 0.0, max: 1.0 }, 0.9),
				Requirement::refining(0, Approach { min_angle: 2.6, max_angle: PI }, 0.8),
			],
			dropped: vec![2],
		},
		ConflictScenario { name: "essential-minimum-size", requirements: vec![r(SizeRange { room: 0, min: 0.5, max: 1.0 }, 1.0)], dropped: vec![0] },
		ConflictScenario { name: "essential-at-least-one-room", requirements: vec![r(RoomCount(0), 1.0)], dropped: vec![0] },
	]
}

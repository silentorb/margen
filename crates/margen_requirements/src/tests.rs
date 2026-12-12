use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::ladder::step_depth;
use crate::model::{describe, GenerationError, Requirement, RequirementKind, RequirementsConfig, World};
use crate::placement::edge_gap;
use crate::svg::{index_svg, ladder_svg};
use crate::{check_essential, conflicts, generate, holds, ladder, step_requirements, validate_ladder};

const SEEDS: std::ops::Range<i32> = 0..24;

fn output_dir() -> PathBuf {
	let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/requirements-ladder");
	std::fs::create_dir_all(&dir).unwrap();
	dir
}

fn run(requirements: &[Requirement], config: &RequirementsConfig) -> Vec<(i32, Result<World, GenerationError>)> {
	SEEDS.map(|seed| (seed, generate(seed, requirements, config))).collect()
}

/// Every world: generated, essential requirements hold, and every kept requirement holds.
fn assert_sound(name: &str, requirements: &[Requirement], worlds: &[(i32, Result<World, GenerationError>)], config: &RequirementsConfig) {
	for (seed, result) in worlds {
		let world = result.as_ref().unwrap_or_else(|e| panic!("{name} seed {seed}: {e:?}"));
		check_essential(world, config).unwrap_or_else(|e| panic!("{name} seed {seed}: essential: {e}"));
		let dropped: BTreeSet<usize> = world.dropped.iter().map(|d| d.requirement).collect();
		for (i, requirement) in requirements.iter().enumerate() {
			if !dropped.contains(&i) {
				assert!(holds(requirement, world), "{name} seed {seed}: [{i}] {} doesn't hold", describe(requirement));
			}
		}
	}
}

/// Open aspects really vary across seeds.
fn assert_variety(name: &str, requirements: &[Requirement], worlds: &[World], config: &RequirementsConfig) {
	let sized = |room| requirements.iter().any(|r| matches!(r.kind, RequirementKind::SizeRange { room: x, .. } if x == room));
	let between = |kind: fn(&RequirementKind) -> Option<(usize, usize)>| requirements.iter().any(|r| kind(&r.kind).is_some_and(|(a, b)| (a, b) == (0, 1) || (a, b) == (1, 0)));
	let spread = |values: Vec<f64>| values.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - values.iter().cloned().fold(f64::INFINITY, f64::min);
	let (radius_lo, radius_hi) = config.default_radius;
	if !sized(0) {
		let s = spread(worlds.iter().map(|w| w.rooms[0].radius).collect());
		assert!(s >= 0.4 * (radius_hi - radius_lo), "{name}: room 0's radius barely varies ({s:.2} m)");
	}
	if worlds[0].rooms.len() < 2 {
		return;
	}
	if !between(|k| if let RequirementKind::Direction { from, to, .. } = k { Some((*from, *to)) } else { None }) {
		let sectors: BTreeSet<i64> = worlds
			.iter()
			.map(|w| {
				let d = w.rooms[1].center - w.rooms[0].center;
				(d.y.atan2(d.x).rem_euclid(std::f64::consts::TAU) / (std::f64::consts::TAU / 8.0)) as i64
			})
			.collect();
		assert!(sectors.len() >= 5, "{name}: the direction from 0 to 1 barely varies ({} of 8 sectors)", sectors.len());
	}
	let connected = worlds.iter().all(|w| w.connections.contains(&(0, 1)));
	if connected && !between(|k| if let RequirementKind::DistanceRange { a, b, .. } = k { Some((*a, *b)) } else { None }) {
		let (gap_lo, gap_hi) = config.default_gap;
		let s = spread(worlds.iter().map(|w| edge_gap(w.rooms[0], w.rooms[1])).collect());
		assert!(s >= 0.4 * (gap_hi - gap_lo), "{name}: the 0–1 gap barely varies ({s:.2} m)");
	}
}

#[test]
fn ladder_is_one_traceable_tree() {
	validate_ladder(&ladder()).unwrap();
	for step in ladder() {
		let own = step_requirements(&ladder(), step.name);
		match step.parent {
			None => assert!(own.is_empty()),
			Some(parent) => {
				let mut expected = step_requirements(&ladder(), parent);
				expected.extend(step.increment.clone());
				assert_eq!(own, expected, "{}: its parent's requirements plus its one increment", step.name);
			}
		}
	}
}

#[test]
fn ladder_steps_hold_and_vary() {
	let config = RequirementsConfig::default();
	let steps = ladder();
	let mut index = Vec::new();
	for step in &steps {
		let requirements = step_requirements(&steps, step.name);
		let worlds = run(&requirements, &config);
		let lines = vec![format!(
			"parent: {} · adds: {}",
			step.parent.unwrap_or("—"),
			step.increment.as_ref().map(describe).unwrap_or_else(|| "one room (essential)".into())
		)];
		std::fs::write(output_dir().join(format!("{}.svg", step.name)), ladder_svg(step.name, &lines, &requirements, &worlds)).unwrap();
		index.push((step_depth(&steps, step.name), step.name.to_string(), lines[0].clone()));
		assert_sound(step.name, &requirements, &worlds, &config);
		let worlds: Vec<World> = worlds.into_iter().map(|(_, w)| w.unwrap()).collect();
		for world in &worlds {
			assert!(world.dropped.is_empty(), "{}: a ladder step drops nothing: {:?}", step.name, world.dropped);
		}
		assert_variety(step.name, &requirements, &worlds, &config);
	}
	let conflict_names: Vec<String> = conflicts().iter().map(|c| c.name.to_string()).collect();
	std::fs::write(output_dir().join("index.svg"), index_svg(&index, &conflict_names)).unwrap();
}

#[test]
fn conflicts_give_way_by_priority() {
	let config = RequirementsConfig::default();
	for scenario in conflicts() {
		let worlds = run(&scenario.requirements, &config);
		std::fs::write(output_dir().join(format!("{}.svg", scenario.name)), ladder_svg(scenario.name, &[format!("expected to drop {:?}", scenario.dropped)], &scenario.requirements, &worlds)).unwrap();
		assert_sound(scenario.name, &scenario.requirements, &worlds, &config);
		for (seed, world) in &worlds {
			let dropped: Vec<usize> = world.as_ref().unwrap().dropped.iter().map(|d| d.requirement).collect();
			assert_eq!(dropped, scenario.dropped, "{} seed {seed}", scenario.name);
		}
	}
}

#[test]
fn malformed_input_is_an_error() {
	let config = RequirementsConfig::default();
	let bad = [
		RequirementKind::Connected(1, 1),
		RequirementKind::Chain(vec![0]),
		RequirementKind::Loop(vec![0, 1]),
		RequirementKind::SizeRange { room: 0, min: 5.0, max: 4.0 },
	];
	for kind in bad {
		let result = generate(0, &[Requirement { kind, priority: 1.0 }], &config);
		assert!(matches!(result, Err(GenerationError::InvalidRequirement { requirement: 0, .. })));
	}
}

#[test]
fn deterministic_per_seed() {
	let config = RequirementsConfig::default();
	let requirements = step_requirements(&ladder(), "three-room-loop");
	assert_eq!(generate(7, &requirements, &config), generate(7, &requirements, &config));
}

#[test]
fn passages_follow_the_gap() {
	let config = RequirementsConfig::default();
	let pathways = |world: &World| world.nodes.iter().filter(|n| matches!(n.kind, crate::model::NodeKind::Pathway(_))).count();
	for seed in SEEDS {
		let touching = generate(seed, &step_requirements(&ladder(), "two-rooms-touching"), &config).unwrap();
		assert_eq!(pathways(&touching), 0, "seed {seed}: a direct door");
		assert_eq!(touching.passages[0].doors.len(), 1);
		let corridor = generate(seed, &step_requirements(&ladder(), "two-rooms-corridor"), &config).unwrap();
		assert_eq!(pathways(&corridor), 1, "seed {seed}: a pathway node");
		assert_eq!(corridor.passages[0].doors.len(), 3, "seed {seed}: two pathway atoms, three doors");
	}
}

#[test]
fn passage_before_lower_priority_placement() {
	let config = RequirementsConfig::default();
	let requirements = [
		Requirement { kind: RequirementKind::Connected(0, 1), priority: 1.0 },
		Requirement { kind: RequirementKind::RoomCount(3), priority: 0.5 },
	];
	for seed in SEEDS {
		let world = generate(seed, &requirements, &config).unwrap();
		let at = |decision| world.log.iter().position(|e| e.decision == decision).unwrap();
		assert!(at(crate::model::Decision::Passage((0, 1))) < at(crate::model::Decision::Place(2)), "seed {seed}: {:#?}", world.log);
	}
}

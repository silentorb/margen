use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::ladder::step_depth;
use crate::model::{describe, GenerationError, Requirement, RequirementKind, RequirementsConfig, World};
use crate::placement::edge_gap;
use crate::svg::{index_svg, ladder_svg};
use crate::checks::arrival_angle;
use crate::resolution::{columns_key, decisions_markdown, key_markdown, solvers_key, Origin, Scope};
use crate::solvers::{decisions_key, solver_table};
use crate::statements::StatementKind;
use crate::unknowns::{describe_unknown, unknowns_key, UnknownKind};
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
				assert!(holds(requirements, i, world), "{name} seed {seed}: [{i}] {} doesn't hold", describe(requirement));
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
	// An approach's open aspects: the arrival angle within its range, and the side it winds on.
	for requirement in requirements {
		let (RequirementKind::Approach { min_angle, max_angle }, Some(parent)) = (&requirement.kind, requirement.parent) else {
			continue;
		};
		let RequirementKind::Connected(a, b) = requirements[parent].kind else { continue };
		let angles: Vec<f64> = worlds.iter().map(|w| arrival_angle(w, a, b).unwrap()).collect();
		let s = spread(angles);
		assert!(s >= 0.4 * (max_angle - min_angle), "{name}: the arrival angle barely varies ({:.1}°)", s.to_degrees());
		let sides: BTreeSet<bool> = worlds.iter().map(|w| winding_side(w, a, b) > 0.0).collect();
		assert_eq!(sides.len(), 2, "{name}: the route always winds the same way");
	}
}

/// Which way connection `a`–`b`'s route winds round `b`: the sign of the turn from the vector
/// `b → a` to `b → its waypoint nearest a`.
fn winding_side(world: &World, a: usize, b: usize) -> f64 {
	let passage = world.passages.iter().find(|p| p.rooms == crate::model::pair(a, b)).unwrap();
	let first = if a == passage.rooms.0 { passage.waypoints.first() } else { passage.waypoints.last() };
	let w = world.waypoints[*first.unwrap()].site.center;
	let (rb, ra) = (world.rooms[b].center, world.rooms[a].center);
	margen_rsp::cross_point(ra - rb, w - rb)
}

/// The seed whose decision log is written beside the drawings.
const LOGGED_SEED: i32 = 0;

/// `<name>.decisions.md`: the requirements, one seed's decisions, and keys to the table.
fn write_logs(name: &str, lines: &[String], requirements: &[Requirement], worlds: &[(i32, Result<World, GenerationError>)]) {
	let mut out = format!("# {name}\n\n");
	for line in lines {
		out += &format!("{line}\n\n");
	}
	out += "Requirements:\n\n";
	for (i, requirement) in requirements.iter().enumerate() {
		out += &format!("- [{i}] {}\n", describe(requirement));
	}
	if requirements.is_empty() {
		out += "- none\n";
	}
	let world = worlds.iter().find(|(seed, _)| *seed == LOGGED_SEED).map(|(_, w)| w);
	if let Some(Ok(world)) = world {
		if !world.dropped.is_empty() {
			out += "\nDropped:\n\n";
			for dropped in &world.dropped {
				out += &format!("- [{}] {}\n", dropped.requirement, dropped.reason);
			}
		}
	}
	out += &format!("\n## Decisions, seed {LOGGED_SEED}\n\n");
	match world {
		Some(Ok(world)) => out += &decisions_markdown(&world.statements, &world.unknowns, &world.log, |u| describe_unknown(&world.nodes, u)),
		Some(Err(error)) => out += &format!("{error:?}\n"),
		None => out += "not generated\n",
	}
	out += "\n## Key\n\n";
	out += &format!("### Columns\n\n{}\n", key_markdown("Column", &columns_key()));
	out += &format!("### Unknowns\n\n{}\n", key_markdown("Unknown", &unknowns_key()));
	out += &format!("### Solvers\n\nIn preference order: each unknown goes to the first solver that applies.\n\n{}\n", key_markdown("Solver", &solvers_key(&solver_table())));
	out += &format!("### Decisions\n\n{}", key_markdown("Decision", &decisions_key()));
	std::fs::write(output_dir().join(format!("{name}.decisions.md")), out).unwrap();
}

#[test]
fn ladder_is_one_traceable_tree() {
	validate_ladder(&ladder()).unwrap();
	for step in ladder() {
		let own = step_requirements(&ladder(), step.name);
		match step.parent {
			None => assert!(own.is_empty()),
			Some(parent) => {
				let expected = step_requirements(&ladder(), parent);
				let (last, rest) = own.split_last().unwrap();
				assert_eq!(rest, &expected[..], "{}: its parent's requirements plus its one increment", step.name);
				let increment = step.increment.as_ref().unwrap();
				assert_eq!((&last.kind, last.priority), (&increment.kind, increment.priority), "{}: its one increment", step.name);
				assert_eq!(last.parent.is_some(), step.refines.is_some(), "{}: a refining step's increment has a parent", step.name);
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
		write_logs(step.name, &lines, &requirements, &worlds);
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
		let lines = [format!("expected to drop {:?}", scenario.dropped)];
		std::fs::write(output_dir().join(format!("{}.svg", scenario.name)), ladder_svg(scenario.name, &lines, &scenario.requirements, &worlds)).unwrap();
		write_logs(scenario.name, &lines, &scenario.requirements, &worlds);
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
		let result = generate(0, &[Requirement::new(kind, 1.0)], &config);
		assert!(matches!(result, Err(GenerationError::InvalidRequirement { requirement: 0, .. })));
	}
}

#[test]
fn malformed_nesting_is_an_error() {
	let config = RequirementsConfig::default();
	let approach = || RequirementKind::Approach { min_angle: 1.0, max_angle: 2.0 };
	let cases: Vec<(Vec<Requirement>, usize)> = vec![
		// A child without a parent.
		(vec![Requirement::new(approach(), 1.0)], 0),
		// A missing parent, and itself as parent.
		(vec![Requirement::refining(3, approach(), 1.0)], 0),
		(vec![Requirement::refining(0, approach(), 1.0)], 0),
		// A parent of a kind it can't refine.
		(vec![Requirement::new(RequirementKind::RoomCount(2), 1.0), Requirement::refining(0, approach(), 1.0)], 1),
		// A kind that refines nothing, given a parent.
		(vec![Requirement::new(RequirementKind::Connected(0, 1), 1.0), Requirement::refining(0, RequirementKind::RoomCount(2), 1.0)], 1),
		// Angles out of range.
		(vec![Requirement::new(RequirementKind::Connected(0, 1), 1.0), Requirement::refining(0, RequirementKind::Approach { min_angle: 2.0, max_angle: 4.0 }, 1.0)], 1),
	];
	for (requirements, index) in cases {
		let result = generate(0, &requirements, &config);
		assert!(matches!(result, Err(GenerationError::InvalidRequirement { requirement, .. }) if requirement == index), "{requirements:?}: {result:?}");
	}
}

#[test]
fn nested_child_is_capped_by_its_parent() {
	let config = RequirementsConfig::default();
	let requirements = [
		Requirement::new(RequirementKind::Connected(0, 1), 0.6),
		Requirement::refining(0, RequirementKind::Approach { min_angle: 1.4, max_angle: 1.7 }, 1.0),
	];
	for seed in SEEDS {
		let world = generate(seed, &requirements, &config).unwrap();
		let entered = |s: usize| world.entered.iter().position(|e| e.statement == s).unwrap();
		let (parent, child) = (entered(0), entered(1));
		assert!(world.entered[child].priority <= world.entered[parent].priority, "seed {seed}: the child outranks its parent");
		assert!(parent < child, "seed {seed}: the child enters after its parent");
		assert!(holds(&requirements, 1, &world), "seed {seed}");
	}
}

#[test]
fn approach_winds_round_the_second_room() {
	let config = RequirementsConfig::default();
	for (step, min_waypoints) in [("two-rooms-right-angle", 1), ("two-rooms-reversed", 2)] {
		for seed in SEEDS {
			let world = generate(seed, &step_requirements(&ladder(), step), &config).unwrap();
			assert!(world.waypoints.len() >= min_waypoints, "{step} seed {seed}: {} waypoints", world.waypoints.len());
			let waypoints = world.nodes.iter().filter(|n| matches!(n.kind, crate::model::NodeKind::Waypoint(..))).count();
			assert_eq!(waypoints, world.waypoints.len(), "{step} seed {seed}: every waypoint is a node");
		}
	}
	// Given as dot products: a right angle at most, so the path never arrives head on.
	let requirements = [Requirement::new(RequirementKind::Connected(0, 1), 1.0), Requirement::refining(0, crate::model::approach_from_dot(-1.0, 0.0), 1.0)];
	for seed in SEEDS {
		let world = generate(seed, &requirements, &config).unwrap();
		assert!(arrival_angle(&world, 0, 1).unwrap() >= std::f64::consts::FRAC_PI_2 - 1e-4, "seed {seed}");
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
	let pathways = |world: &World| world.nodes.iter().filter(|n| matches!(n.kind, crate::model::NodeKind::Pathway(..))).count();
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
fn route_before_lower_priority_disc() {
	let config = RequirementsConfig::default();
	let requirements = [
		Requirement::new(RequirementKind::Connected(0, 1), 1.0),
		Requirement::new(RequirementKind::RoomCount(3), 0.5),
	];
	for seed in SEEDS {
		let world = generate(seed, &requirements, &config).unwrap();
		assert!(at(&world, UnknownKind::Route((0, 1))) < at(&world, UnknownKind::Disc(2)), "seed {seed}: {:#?}", world.log);
	}
}

/// The log position of the decision that resolved an unknown of this kind.
fn at(world: &World, kind: UnknownKind) -> usize {
	world.log.iter().position(|e| world.unknowns[e.unknown].kind == kind).unwrap_or_else(|| panic!("{kind:?} was never resolved"))
}

#[test]
fn routes_are_solved_by_the_solver_their_requirements_select() {
	let config = RequirementsConfig::default();
	for (step, solver) in [("two-rooms", "straight-route"), ("two-rooms-reversed", "winding-route")] {
		for seed in SEEDS {
			let world = generate(seed, &step_requirements(&ladder(), step), &config).unwrap();
			assert_eq!(world.log[at(&world, UnknownKind::Route((0, 1)))].solver, solver, "{step} seed {seed}");
		}
	}
}

#[test]
fn every_decided_statement_traces_to_a_logged_decision() {
	let config = RequirementsConfig::default();
	for step in ladder() {
		let world = generate(3, &step_requirements(&ladder(), step.name), &config).unwrap();
		for (id, statement) in world.statements.iter().enumerate() {
			match statement.origin {
				Origin::Decided(decision) => assert!(world.log[decision].added.contains(&id), "{}: statement {id} isn't among decision {decision}'s additions", step.name),
				Origin::Entered(s) => assert!(world.entered.iter().any(|e| e.statement == s && e.added.contains(&id)), "{}: statement {id} isn't among [{s}]'s additions", step.name),
				Origin::Given(_) => {}
			}
		}
		assert!((0..world.unknowns.len()).all(|u| world.log.iter().any(|e| e.unknown == u)), "{}: every unknown is resolved", step.name);
	}
}

#[test]
fn an_approach_adds_a_localized_gap() {
	let config = RequirementsConfig::default();
	let world = generate(0, &step_requirements(&ladder(), "two-rooms-reversed"), &config).unwrap();
	let gap = world
		.statements
		.iter()
		.find(|s| matches!(s.requirement, StatementKind::Requirement(RequirementKind::DistanceRange { .. })) && s.origin == Origin::Entered(1))
		.expect("the approach's gap");
	assert_eq!(gap.parent, Some(1), "it refines the approach");
	assert_eq!(gap.scope, Scope::Nodes(vec![1, 2]), "localized to rooms 0 and 1");
}

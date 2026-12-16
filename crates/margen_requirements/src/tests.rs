use std::collections::BTreeSet;
use std::path::PathBuf;

use crate::ladder::step_depth;
use crate::model::{describe, GenerationError, Requirement, RequirementKind, RequirementsConfig, World};
use crate::svg::{index_svg, ladder_svg};
use crate::checks::arrival_angle;
use margen_resolution::{columns_key, decisions_markdown, key_markdown, solvers_key, Origin, Scope};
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
		assert_eq!(world.dropped_separations(), 0, "{name} seed {seed}: separations dropped");
		let dropped: BTreeSet<usize> = world.dropped.iter().map(|d| d.requirement).collect();
		for (i, requirement) in requirements.iter().enumerate() {
			if !dropped.contains(&i) {
				assert!(holds(requirements, i, world), "{name} seed {seed}: [{i}] {} doesn't hold", describe(requirement));
			}
		}
	}
}

/// Open aspects really vary across seeds: the direction between rooms 0 and 1 (distances are
/// the shortest the requirements allow, so they don't vary), and an approach's arrival angle
/// and winding side.
fn assert_variety(name: &str, requirements: &[Requirement], worlds: &[World]) {
	let between = |kind: fn(&RequirementKind) -> Option<(usize, usize)>| requirements.iter().any(|r| kind(&r.kind).is_some_and(|(a, b)| (a, b) == (0, 1) || (a, b) == (1, 0)));
	let spread = |values: Vec<f64>| values.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - values.iter().cloned().fold(f64::INFINITY, f64::min);
	if worlds[0].rooms < 2 {
		return;
	}
	if !between(|k| if let RequirementKind::Direction { from, to, .. } = k { Some((*from, *to)) } else { None }) {
		let sectors: BTreeSet<i64> = worlds
			.iter()
			.map(|w| {
				let d = w.room(1) - w.room(0);
				(d.y.atan2(d.x).rem_euclid(std::f64::consts::TAU) / (std::f64::consts::TAU / 8.0)) as i64
			})
			.collect();
		assert!(sectors.len() >= 5, "{name}: the direction from 0 to 1 barely varies ({} of 8 sectors)", sectors.len());
	}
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
	let connection = world.connection(a, b).unwrap();
	let first = if a == connection.rooms.0 { connection.waypoints.first() } else { connection.waypoints.last() };
	let w = world.position(*first.unwrap());
	let (rb, ra) = (world.room(b), world.room(a));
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
		Some(Ok(world)) => out += &decisions_markdown(&world.statements, &world.unknowns, &world.log, |u| describe_unknown(world, u)),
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
		assert_variety(step.name, &requirements, &worlds);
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
		RequirementKind::MinimumDistance { a: 0, b: 0, min: 8.0 },
		RequirementKind::MinimumDistance { a: 0, b: 1, min: -1.0 },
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
			let waypoints = &world.connection(0, 1).unwrap().waypoints;
			assert!(waypoints.len() >= min_waypoints, "{step} seed {seed}: {} waypoints", waypoints.len());
			assert!(waypoints.iter().all(|w| world.graph().nodes.contains_key(w)), "{step} seed {seed}: every waypoint is a node of the graph");
			assert_eq!(world.graph().nodes.len(), world.rooms + waypoints.len(), "{step} seed {seed}: rooms and waypoints are the graph's nodes");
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
fn corridors_follow_the_distance() {
	use margen_rsp_generation::RspClaimOwner;
	let config = RequirementsConfig::default();
	for seed in SEEDS {
		let adjacent = generate(seed, &step_requirements(&ladder(), "two-rooms"), &config).unwrap();
		assert!(adjacent.atoms_of(RspClaimOwner::Route { connection: 0 }).is_empty(), "seed {seed}: a direct door");
		assert_eq!(adjacent.doors.len(), 1);
		let corridor = generate(seed, &step_requirements(&ladder(), "two-rooms-corridor"), &config).unwrap();
		assert_eq!(corridor.atoms_of(RspClaimOwner::Route { connection: 0 }).len(), 2, "seed {seed}: two corridor atoms");
		assert_eq!(corridor.doors.len(), 3, "seed {seed}: three doors");
	}
}

#[test]
fn links_take_the_shortest_distance() {
	let config = RequirementsConfig::default();
	for (step, distance) in [("two-rooms", config.min_distance), ("two-rooms-north", config.min_distance), ("two-rooms-corridor", 14.0), ("three-room-chain", config.min_distance)] {
		for seed in SEEDS {
			let world = generate(seed, &step_requirements(&ladder(), step), &config).unwrap();
			for statement in &world.statements {
				if let StatementKind::Known(crate::statements::Known::Link { from, to, distance: d, .. }) = statement.requirement {
					assert!((d - distance).abs() < 1e-6, "{step} seed {seed}: link {from}–{to} is {d:.2} m, not {distance} m");
				}
			}
		}
	}
}

/// Prototype worlds are margen's model: RSP's stages after ownership run on them unchanged.
/// RSP's realization chain on a world: junctions, articulation and the scene, each validated.
fn realize(world: &World, seed: i32) -> Result<(), String> {
	use margen_rsp_generation::{derive_junctions, validate_junctions};
	use margen_rsp_realization::{articulate, baseline_modules, baseline_pool, realize_scene, validate_articulation, validate_scene, RspArticulationConfig};
	let config = RspArticulationConfig::default();
	let (history, placement, claims) = (&world.history, &world.placement, &world.claims);
	let junctions = derive_junctions(history, claims);
	validate_junctions(history, claims, &junctions).map_err(|e| format!("junctions: {e:?}"))?;
	let articulation = articulate(history, placement, claims, &junctions, &config).map_err(|e| format!("articulation: {e:?}"))?;
	validate_articulation(history, placement, claims, &junctions, &articulation, &config).map_err(|e| format!("articulation: {e:?}"))?;
	let scene = realize_scene(history, placement, &junctions, &articulation, seed, &config, &baseline_pool(), &baseline_modules()).map_err(|e| format!("realization: {e:?}"))?;
	validate_scene(&articulation, &scene, &config).map_err(|e| format!("scene: {e:?}"))
}

#[test]
fn rsp_realization_runs_on_prototype_worlds() {
	let config = RequirementsConfig::default();
	for step in ladder() {
		for seed in SEEDS {
			let name = step.name;
			let world = generate(seed, &step_requirements(&ladder(), name), &config).unwrap();
			realize(&world, seed).unwrap_or_else(|e| panic!("{name} seed {seed}: {e}"));
		}
	}
}

#[test]
fn route_before_lower_priority_links() {
	let config = RequirementsConfig::default();
	let requirements = [
		Requirement::new(RequirementKind::Connected(0, 1), 1.0),
		Requirement::new(RequirementKind::RoomCount(3), 0.5),
	];
	for seed in SEEDS {
		let world = generate(seed, &requirements, &config).unwrap();
		assert!(at(&world, UnknownKind::Route((0, 1))) < at(&world, UnknownKind::Links(2)), "seed {seed}: {:#?}", world.log);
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
fn an_approach_adds_a_localized_minimum_distance() {
	let config = RequirementsConfig::default();
	let world = generate(0, &step_requirements(&ladder(), "two-rooms-reversed"), &config).unwrap();
	let minimum = world
		.statements
		.iter()
		.find(|s| matches!(s.requirement, StatementKind::Requirement(RequirementKind::MinimumDistance { .. })) && s.origin == Origin::Entered(1))
		.expect("the approach's minimum distance");
	assert_eq!(minimum.parent, Some(1), "it refines the approach");
	assert_eq!(minimum.scope, Scope::Nodes(vec![0, 1]), "localized to rooms 0 and 1");
}


/// How far the hierarchy holds beyond the ladder: generated worlds whose essential requirements
/// hold, per probe. Printed, not asserted (see [`crate::ladder::depth_probes`]).
#[test]
fn depth_report() {
	let config = RequirementsConfig::default();
	for (name, requirements) in crate::ladder::depth_probes() {
		let worlds = run(&requirements, &config);
		let sound: Vec<(i32, &World)> = worlds.iter().filter_map(|(seed, w)| w.as_ref().ok().filter(|w| check_essential(w, &config).is_ok()).map(|w| (*seed, w))).collect();
		let kept = sound.iter().filter(|(_, w)| w.dropped_separations() == 0).count();
		let realized: Vec<String> = sound.iter().filter_map(|(seed, w)| realize(w, *seed).err().map(|e| format!("seed {seed}: {e}"))).collect();
		let sound = sound.len();
		println!("{name}: {sound} of {} seeds sound ({kept} keeping every separation), {} of them realized", worlds.len(), sound - realized.len());
		for failure in &realized {
			println!("  {name} {failure}");
		}
		let lines = vec![format!("probe, not asserted: {sound} of {} seeds sound, {kept} keeping every separation", worlds.len())];
		let name = format!("probe-{name}");
		std::fs::write(output_dir().join(format!("{name}.svg")), ladder_svg(&name, &lines, &requirements, &worlds)).unwrap();
		write_logs(&name, &lines, &requirements, &worlds);
	}
}

fn depth_worlds() -> Vec<World> {
	let config = RequirementsConfig::default();
	let steps = ladder();
	["one-room-depth-1", "two-rooms-depth-1"].iter().flat_map(|name| run(&step_requirements(&steps, name), &config)).map(|(_, w)| w.unwrap()).collect()
}

/// Every level is the level above rebuilt from its splits, as RSP's subdivision pass rebuilds
/// it: each split's children replace their parent; inherited edges keep their index and angle
/// and move to the child their exit went to; sibling edges follow, by parent id.
#[test]
fn levels_rebuild_from_their_splits() {
	for world in depth_worlds() {
		assert!(world.levels.len() == 2 && world.history.graphs.len() == 2 && world.history.splits.len() == 1);
		let (above, below, splits) = (&world.levels[0], &world.levels[1], &world.history.splits[0]);
		assert_eq!(splits.keys().collect::<Vec<_>>(), above.nodes.keys().collect::<Vec<_>>());
		let children: BTreeSet<_> = splits.values().flat_map(|s| s.children.iter().copied()).collect();
		assert_eq!(children, below.nodes.keys().copied().collect());
		for (edge, (a, b)) in above.constraints.iter().zip(&below.constraints).enumerate() {
			assert_eq!(b.angle, a.angle);
			assert_eq!(b.subject, splits[&a.subject].exit_children[&edge]);
			assert_eq!(b.reference, splits[&a.reference].exit_children[&edge]);
		}
		let siblings: Vec<_> = splits.values().flat_map(|s| s.sibling_edges.iter().copied()).collect();
		assert_eq!(below.constraints[above.constraints.len()..], siblings[..]);
		// The world's final graph holds the same leaves.
		for leaf in below.nodes.values() {
			assert_eq!(world.graph().nodes.get(&leaf.id), Some(leaf));
		}
	}
}

/// RSP's priority rule: a child carrying one of its parent's connections keeps the parent's
/// priority; the others take the off-route share.
#[test]
fn children_inherit_priority() {
	let config = RequirementsConfig::default();
	let mut off_route = 0;
	for world in depth_worlds() {
		for (parent, split) in &world.history.splits[0] {
			let parent = world.levels[0].nodes[parent];
			let carriers: Vec<_> = split.exit_children.values().copied().collect();
			for (k, child) in split.children.iter().enumerate() {
				let priority = world.levels[1].nodes[child].priority;
				if carriers.contains(child) || (carriers.is_empty() && k == 0) {
					assert_eq!(priority, parent.priority);
				} else {
					assert!((priority - parent.priority * config.subdivision.off_route_priority).abs() < 1e-6);
					off_route += usize::from(parent.priority > 0.0);
				}
			}
		}
	}
	assert!(off_route > 0, "no split took the off-route share");
}

/// Each level's forms are RSP's form pool for that many nodes: the counts the loop weight sets.
#[test]
fn forms_follow_the_pool() {
	use crate::statements::Known;
	use margen_rsp_generation::allocate_split_forms;
	let config = RequirementsConfig::default();
	for world in depth_worlds() {
		for statement in &world.statements {
			let StatementKind::Known(Known::Forms { forms, .. }) = &statement.requirement else { continue };
			let count = |list: &mut dyn Iterator<Item = margen_rsp_generation::RspSplitForm>| {
				let mut v: Vec<_> = list.map(|f| f as usize).collect();
				v.sort();
				v
			};
			let pool = allocate_split_forms(forms.len(), &mut mythic_dice::Dice::new(0), config.loop_weight);
			assert_eq!(count(&mut forms.iter().map(|(_, f)| *f)), count(&mut pool.into_iter()));
		}
	}
}

/// Each decision that freezes an edge adds the separation along it, at its own priority: one
/// per design edge (from the design room's links) and one per side of every split's pattern
/// (RSP's `separations_of_split`, so a Ternary Open split's unconnected pair too).
#[test]
fn splits_add_their_separations() {
	use margen_rsp_generation::{pattern_for, separations_of_split};
	for world in depth_worlds() {
		let separations: Vec<(usize, usize, f64, f32)> = world
			.statements
			.iter()
			.filter_map(|s| match s.requirement {
				StatementKind::Requirement(RequirementKind::Separation { reference, subject, angle }) => {
					assert!(matches!(s.origin, Origin::Decided(_)));
					Some((reference, subject, angle, s.priority))
				}
				_ => None,
			})
			.collect();
		let sides: usize = world.history.splits[0].values().map(|s| pattern_for(s.form).sibling_edges.len()).sum();
		assert_eq!(separations.len(), world.levels[0].constraints.len() + sides);
		for s in world.history.splits.iter().flatten().flat_map(|(_, split)| separations_of_split(split)) {
			let parent = world.levels[1].nodes[&s.subject].parent.unwrap();
			let priority = world.levels[0].nodes[&parent].priority;
			assert!(separations.contains(&(s.reference.0 as usize, s.subject.0 as usize, f64::from(s.angle), priority)));
		}
		for c in &world.levels[0].constraints {
			assert!(separations.iter().any(|(r, s, a, _)| (*r, *s) == (c.reference.0 as usize, c.subject.0 as usize) && (*a as f32 - c.angle).abs() < 1e-5));
		}
	}
}

/// RSP's tolerance by priority: a leaf edge takes its weaker endpoint's priority, and its
/// tolerance widens from 20° at priority 1 to 60° at 0.
#[test]
fn tolerance_follows_priority() {
	let config = RequirementsConfig::default();
	let steps = ladder();
	let degrees = |t: f64| (t.to_degrees() * 10.0).round() / 10.0;
	let tolerances = |name: &str, seed: i32| -> Vec<(f32, f64)> {
		let world = generate(seed, &step_requirements(&steps, name), &config).unwrap();
		let leaves = world.levels.last().unwrap();
		let view = crate::hierarchy::leaf_view(&world.statements, &BTreeSet::new(), &config);
		leaves
			.constraints
			.iter()
			.map(|c| {
				let (a, b) = (c.reference.0 as usize, c.subject.0 as usize);
				let fact = view.directions.iter().find(|f| f.rooms == (a, b)).unwrap();
				(margen_rsp_generation::edge_priority(leaves, c), degrees(fact.tolerance))
			})
			.collect()
	};
	let mut seen = BTreeSet::new();
	for seed in SEEDS {
		for (priority, tolerance) in tolerances("two-rooms-depth-1", seed) {
			let expected = match priority {
				1.0 => 20.0,
				p if (p - 0.6).abs() < 1e-6 => 36.0,
				p => panic!("unexpected edge priority {p}"),
			};
			assert_eq!(tolerance, expected);
			seen.insert(expected as i64);
		}
		assert!(tolerances("one-room-depth-1", seed).iter().all(|(p, t)| *p == 0.0 && *t == 60.0));
	}
	assert_eq!(seen, BTreeSet::from([20, 36]), "both strong and weak edges appear");
}

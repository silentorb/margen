//! Generation: the requirements as a resolution problem, resolved by margen's solver table, and
//! the world assembled from the resulting store.

use std::collections::{BTreeMap, BTreeSet};

use mythic_dice::Dice;

use crate::convert::convert;
use crate::model::{
	is_child_kind, refines, requirement_rooms_in, Atom, Door, Dropped, GenerationError, NodeKind, Passage, Requirement, RequirementKind, RequirementsConfig, Room, Waypoint, World,
};
use crate::resolution::{capped_priority, resolve, Failure, NodeId, Origin, Problem, Rules, Scope, State, Statement, Status, Unknown};
use crate::solvers::{describe_decision, solver_table, Context};
use crate::statements::{nodes, placed_rooms, room_node, sites, Known, StatementKind};
use crate::unknowns::{relevant, UnknownKind};

/// The most decisions one world may take: far above any ladder world, so reaching it means a
/// runaway, reported as a failure.
const MAX_DECISIONS: usize = 100_000;

/// Generate a world from a seed and requirements.
pub fn generate(seed: i32, requirements: &[Requirement], config: &RequirementsConfig) -> Result<World, GenerationError> {
	validate_input(requirements)?;
	let rules = Rules { solvers: solver_table(), relevant, convert, describe: describe_decision, max_decisions: MAX_DECISIONS };
	let mut context = Context { config, dice: Dice::new(seed) };
	match resolve(problem(requirements), &rules, &mut context) {
		Ok(state) => Ok(assemble(state)),
		Err((Failure::SolverFailed { unknown, .. }, state)) if matches!(state.unknowns[unknown].kind, UnknownKind::Disc(_)) => {
			let UnknownKind::Disc(room) = state.unknowns[unknown].kind else { unreachable!() };
			Err(GenerationError::NoPlacement { room })
		}
		Err((failure, _)) => Err(GenerationError::Resolution { reason: format!("{failure:?}") }),
	}
}

/// The problem: every requirement a pending given statement, scoped to its rooms' nodes (or the
/// world), with an admission unknown each, then the topology once all are admitted or dropped. A
/// child's admission waits on its parent's.
fn problem(requirements: &[Requirement]) -> Problem<StatementKind, UnknownKind> {
	let statements: Vec<Statement<StatementKind>> = requirements
		.iter()
		.enumerate()
		.map(|(i, requirement)| {
			let rooms = requirement_rooms_in(requirements, i);
			let scope = if rooms.is_empty() { Scope::World } else { Scope::Nodes(rooms.iter().map(|r| room_node(*r)).collect()) };
			Statement { requirement: StatementKind::Requirement(requirement.kind.clone()), priority: requirement.priority, origin: Origin::Given(i), parent: requirement.parent, scope, status: Status::Pending }
		})
		.collect();
	let mut unknowns: Vec<Unknown<UnknownKind>> = statements
		.iter()
		.enumerate()
		.map(|(i, statement)| Unknown {
			kind: UnknownKind::Admission(i),
			priority: capped_priority(&statements, i),
			scope: statement.scope.clone(),
			prerequisites: statement.parent.map(|p| vec![vec![p]]).unwrap_or_default(),
		})
		.collect();
	unknowns.push(Unknown { kind: UnknownKind::Topology, priority: 0.0, scope: Scope::World, prerequisites: (0..requirements.len()).map(|i| vec![i]).collect() });
	Problem { statements, unknowns }
}

/// The world, read from the store.
fn assemble(state: State<StatementKind, UnknownKind>) -> World {
	let statements = &state.statements;
	let sites = sites(statements);
	let mut nodes = nodes(statements);
	for (id, node) in nodes.iter_mut().enumerate() {
		node.atomized = sites.contains_key(&id);
	}
	let mut rooms: Vec<(usize, Room)> = placed_rooms(statements);
	rooms.sort_by_key(|(r, _)| *r);
	let active = || statements.iter().filter(|s| s.status == Status::Active).map(|s| &s.requirement);
	let mut connections: Vec<(usize, usize)> = active()
		.filter_map(|k| match k {
			StatementKind::Known(Known::Connection(c)) => Some(*c),
			_ => None,
		})
		.collect();
	connections.sort();
	let regions: BTreeMap<NodeId, margen_rsp::RspRegion> = active()
		.filter_map(|k| match k {
			StatementKind::Known(Known::Region { node, region }) => Some((*node, region.clone())),
			_ => None,
		})
		.collect();
	let outline = active()
		.find_map(|k| match k {
			StatementKind::Known(Known::Outline(o)) => Some(o.clone()),
			_ => None,
		})
		.unwrap_or_default();
	let waypoints: Vec<Waypoint> = nodes
		.iter()
		.enumerate()
		.filter_map(|(id, node)| match node.kind {
			NodeKind::Waypoint(connection, _) => Some(Waypoint { connection, node: id, site: sites[&id] }),
			_ => None,
		})
		.collect();
	let waypoint_index: BTreeMap<NodeId, usize> = waypoints.iter().enumerate().map(|(i, w)| (w.node, i)).collect();
	let atom_index: BTreeMap<NodeId, usize> = sites.keys().enumerate().map(|(i, n)| (*n, i)).collect();
	let atoms = sites.iter().map(|(node, site)| Atom { node: *node, site: *site, region: regions.get(node).cloned().unwrap_or_default() }).collect();
	let doors = crate::statements::doors(statements).into_iter().map(|(n, start, end)| Door { atoms: (atom_index[&n.0], atom_index[&n.1]), start, end }).collect();
	let passages = active()
		.filter_map(|k| match k {
			StatementKind::Known(Known::Passage { rooms, waypoints, pathways, doors }) => {
				Some(Passage { rooms: *rooms, waypoints: waypoints.iter().map(|n| waypoint_index[n]).collect(), pathways: pathways.clone(), doors: doors.clone() })
			}
			_ => None,
		})
		.collect();
	let dropped = state
		.drops
		.iter()
		.filter_map(|s| match (statements[*s].origin, &statements[*s].status) {
			(Origin::Given(requirement), Status::Dropped(reason)) => Some(Dropped { requirement, reason: reason.clone() }),
			_ => None,
		})
		.collect();
	World {
		rooms: rooms.into_iter().map(|(_, room)| room).collect(),
		connections,
		waypoints,
		outline,
		nodes,
		atoms,
		doors,
		passages,
		dropped,
		statements: state.statements,
		unknowns: state.unknowns,
		log: state.log,
	}
}

/// Malformed input is an error, not a conflict.
fn validate_input(requirements: &[Requirement]) -> Result<(), GenerationError> {
	use std::f64::consts::PI;
	for (index, requirement) in requirements.iter().enumerate() {
		let invalid = |reason: &str| Err(GenerationError::InvalidRequirement { requirement: index, reason: reason.to_string() });
		if !(0.0..=1.0).contains(&requirement.priority) {
			return invalid("priority must be in [0, 1]");
		}
		match requirement.parent {
			Some(parent) if parent >= requirements.len() || parent == index => return invalid("its parent doesn't exist"),
			Some(parent) if !refines(&requirement.kind, &requirements[parent].kind) => return invalid("it can't refine its parent's kind"),
			None if is_child_kind(&requirement.kind) => return invalid("it refines a parent and has none"),
			_ => {}
		}
		match &requirement.kind {
			RequirementKind::RoomCount(_) => {}
			RequirementKind::Connected(a, b) if a == b => return invalid("a room can't connect to itself"),
			RequirementKind::Connected(..) => {}
			RequirementKind::Chain(rooms) | RequirementKind::Loop(rooms) => {
				let minimum = if matches!(requirement.kind, RequirementKind::Loop(_)) { 3 } else { 2 };
				let unique: BTreeSet<_> = rooms.iter().collect();
				if rooms.len() < minimum || unique.len() != rooms.len() {
					return invalid("needs enough distinct rooms");
				}
			}
			RequirementKind::Direction { from, to, tolerance, .. } => {
				if from == to || !(0.0..PI).contains(tolerance) {
					return invalid("needs two rooms and a tolerance in [0, π)");
				}
			}
			RequirementKind::SizeRange { min, max, .. } => {
				if min > max {
					return invalid("min above max");
				}
			}
			RequirementKind::DistanceRange { a, b, min, max } => {
				if a == b || min > max {
					return invalid("needs two rooms and min ≤ max");
				}
			}
			RequirementKind::Approach { min_angle, max_angle } => {
				if !(0.0 <= *min_angle && min_angle <= max_angle && *max_angle <= PI) {
					return invalid("needs 0 ≤ min ≤ max ≤ π");
				}
			}
		}
	}
	Ok(())
}

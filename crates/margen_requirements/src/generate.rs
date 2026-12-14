//! Generation: the requirements as a resolution problem, resolved by margen's solver table, and
//! the world assembled from the resulting store.

use std::collections::BTreeSet;

use mythic_dice::Dice;

use crate::conflicts::enter;
use crate::convert::convert;
use margen_rsp::{RspNodeId, RspRegion};
use margen_rsp_generation::{atom_walls, RspAtomLayout, RspClaim, RspClaimOwner, RspClaims, RspEdgeSource, RspPassage};

use crate::model::{is_child_kind, refines, requirement_rooms_in, Connection, Door, Dropped, GenerationError, Requirement, RequirementKind, RequirementsConfig, World};
use margen_resolution::{resolve, Failure, Origin, Problem, Rules, Scope, State, Statement, Status, Unknown};
use crate::solvers::{describe_decision, solver_table, Context};
use crate::hierarchy::{carriers, depth, design_nodes, final_nodes};
use crate::statements::{atom_index, atom_sites, corridor_atoms, doors, layout, legs, room_node, waypoint_nodes, AtomRef, Known, StatementKind};
use crate::unknowns::{relevant, UnknownKind};

/// The most decisions one world may take: far above any ladder world, so reaching it means a
/// runaway, reported as a failure.
const MAX_DECISIONS: usize = 100_000;

/// Generate a world from a seed and requirements.
pub fn generate(seed: i32, requirements: &[Requirement], config: &RequirementsConfig) -> Result<World, GenerationError> {
	validate_input(requirements)?;
	let rules = Rules { solvers: solver_table(), relevant, convert, enter, describe: describe_decision, max_decisions: MAX_DECISIONS };
	let mut context = Context { config, dice: Dice::new(seed) };
	match resolve(problem(requirements), &rules, &mut context) {
		Ok(state) => Ok(assemble(state, config)),
		Err((Failure::SolverFailed { unknown, .. }, state)) if matches!(state.unknowns[unknown].kind, UnknownKind::Links(_)) => {
			let UnknownKind::Links(room) = state.unknowns[unknown].kind else { unreachable!() };
			Err(GenerationError::NoPlacement { room })
		}
		Err((failure, _)) => Err(GenerationError::Resolution { reason: format!("{failure:?}") }),
	}
}

/// The problem: every requirement a given statement waiting to enter, scoped to its rooms'
/// nodes (or the world), and the first question, the topology.
fn problem(requirements: &[Requirement]) -> Problem<StatementKind, UnknownKind> {
	let statements: Vec<Statement<StatementKind>> = requirements
		.iter()
		.enumerate()
		.map(|(i, requirement)| {
			let rooms = requirement_rooms_in(requirements, i);
			let scope = if rooms.is_empty() { Scope::World } else { Scope::Nodes(rooms.iter().map(|r| room_node(*r)).collect()) };
			Statement { requirement: StatementKind::Requirement(requirement.kind.clone()), priority: requirement.priority, origin: Origin::Given(i), parent: requirement.parent, scope, status: Status::Waiting }
		})
		.collect();
	let unknowns = vec![Unknown { kind: UnknownKind::Topology, priority: 0.0, scope: Scope::World, prerequisites: Vec::new() }];
	Problem { statements, unknowns }
}

/// The world, read from the store: margen's graph and placement, and the atoms as claims. Every
/// leg is a constraint of the graph with a passage: one door between its nodes' atoms, or the
/// two end doors of its corridor atoms, which are its route.
fn assemble(state: State<StatementKind, UnknownKind>, config: &RequirementsConfig) -> World {
	let statements = &state.statements;
	let (history, placement, levels) = layout(statements, config.min_distance);
	let finals = final_nodes(statements);
	let node_count = finals.len();
	let waypoints = waypoint_nodes(statements);
	let rooms = design_nodes(statements).len();
	let leaves: Vec<RspNodeId> = finals.iter().filter(|n| !waypoints.contains(n)).map(|n| RspNodeId(*n as u32)).collect();
	let carried: std::collections::BTreeMap<(usize, usize), (usize, usize)> = if depth(statements) == 0 {
		Default::default()
	} else {
		carriers(statements).into_iter().map(|(design, (a, b))| (crate::model::pair(a, b), design)).collect()
	};
	let active = || statements.iter().filter(|s| s.status == Status::Active).map(|s| &s.requirement);
	let mut connections: Vec<Connection> = active()
		.filter_map(|k| match k {
			StatementKind::Known(Known::Passage { rooms, waypoints, legs }) => Some(Connection {
				rooms: *rooms,
				carries: if depth(statements) == 0 { Some(*rooms) } else { carried.get(rooms).copied() },
				waypoints: waypoints.iter().map(|n| RspNodeId(*n as u32)).collect(),
				legs: legs.clone(),
			}),
			_ => None,
		})
		.collect();
	connections.sort_by_key(|c| c.rooms);
	let outline = active()
		.find_map(|k| match k {
			StatementKind::Known(Known::Outline(o)) => Some(o.clone()),
			_ => None,
		})
		.unwrap_or_default();
	let sites = atom_sites(statements);
	let mut cells: Vec<(RspRegion, Vec<RspEdgeSource>)> = vec![(RspRegion::default(), Vec::new()); sites.len()];
	for kind in active() {
		if let StatementKind::Known(Known::Region { atom, region, sources }) = kind {
			cells[*atom] = (region.clone(), sources.clone());
		}
	}
	let (edges, _) = atom_walls(&mut cells, &sites);
	let corridors = corridor_atoms(statements);
	let owner = |atom: usize| {
		if atom < node_count {
			RspClaimOwner::Node(RspNodeId(finals[atom] as u32))
		} else if let Some((leg, _)) = corridors.get(atom - node_count) {
			RspClaimOwner::Route { connection: *leg }
		} else {
			RspClaimOwner::Design
		}
	};
	let claims: Vec<RspClaim> = cells.into_iter().enumerate().map(|(atom, (region, sources))| RspClaim { owner: owner(atom), region, sources }).collect();
	let wall = |x: usize, y: usize| edges.iter().position(|e| e.atoms == [x.min(y), x.max(y)]);
	let passages = legs(statements)
		.into_iter()
		.enumerate()
		.map(|(leg, (_, from, to))| {
			let (from, to) = (atom_index(AtomRef::Node(from), &finals), atom_index(AtomRef::Node(to), &finals));
			let route: Vec<usize> = corridors.iter().enumerate().filter(|(_, (l, _))| *l == leg).map(|(k, _)| node_count + k).collect();
			let doors = match (route.first(), route.last()) {
				(Some(first), Some(last)) => vec![wall(from, *first), wall(*last, to)],
				_ => vec![wall(from, to)],
			};
			RspPassage { doors: doors.into_iter().map(|d| d.unwrap_or(usize::MAX)).collect(), route }
		})
		.collect();
	let claims = RspClaims { world: outline, lines: Vec::new(), claims, atoms: Some(RspAtomLayout { sites, edges, passages, door_span: config.door_span }) };
	let doors = doors(statements).into_iter().map(|(atoms, start, end)| Door { atoms: (atom_index(atoms.0, &finals), atom_index(atoms.1, &finals)), start, end }).collect();
	let dropped = state
		.drops
		.iter()
		.filter_map(|s| match (statements[*s].origin, &statements[*s].status) {
			(Origin::Given(requirement), Status::Dropped(reason)) => Some(Dropped { requirement, reason: reason.clone() }),
			_ => None,
		})
		.collect();
	World {
		history,
		placement,
		claims,
		levels,
		rooms,
		leaves,
		connections,
		doors,
		dropped,
		statements: state.statements,
		unknowns: state.unknowns,
		entered: state.entered,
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
			RequirementKind::RoomCount(_) | RequirementKind::Depth(_) => {}
			RequirementKind::Separation { .. } => return invalid("separations are decided by splits, not given"),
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
			RequirementKind::MinimumDistance { a, b, min } => {
				if a == b || !(min.is_finite() && *min >= 0.0) {
					return invalid("needs two rooms and a minimum of at least 0");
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

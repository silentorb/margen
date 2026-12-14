//! Conversion: turns each decision into new statements (knowns, and localized requirements),
//! new unknowns and drops. Kept apart from the solvers, which only decide.

use margen_rsp::{RspNode, RspNodeId};

use crate::atoms::SiteRef;
use crate::model::{pair, requirement_connections, requirement_rooms, RequirementKind, RoomId};
use margen_resolution::{capped_priority, NodeId, Origin, Outcome, Scope, State, Statement, StatementId, Status, Unknown, UnknownId};
use crate::solvers::{Context, Decision};
use crate::statements::{atom_sites, corridor_atoms, legs, nodes, room_node, view, AtomRef, Known, StatementKind};
use crate::unknowns::UnknownKind;

type MargenState = State<StatementKind, UnknownKind>;
type MargenOutcome = Outcome<StatementKind, UnknownKind>;

/// A new decided statement (the resolution system sets its origin and status).
fn statement(kind: StatementKind, priority: f32, parent: Option<StatementId>, scope: Scope) -> Statement<StatementKind> {
	Statement { requirement: kind, priority, origin: Origin::Decided(0), parent, scope, status: Status::Active }
}

fn known(known: Known, priority: f32, scope: Scope) -> Statement<StatementKind> {
	statement(StatementKind::Known(known), priority, None, scope)
}

fn rooms_scope(rooms: &[RoomId]) -> Scope {
	Scope::Nodes(rooms.iter().map(|r| room_node(*r)).collect())
}

pub fn convert(id: UnknownId, decision: &Decision, state: &MargenState, _context: &mut Context) -> MargenOutcome {
	let own_priority = state.unknowns[id].priority;
	match decision {
		Decision::Topology { rooms, defaults } => topology(*rooms, defaults, state),
		Decision::Approach { connection, to, angle, side } => {
			let source = state.statements.iter().position(|s| {
				s.status == Status::Active
					&& matches!(s.requirement, StatementKind::Requirement(RequirementKind::Approach { .. }))
					&& s.parent.is_some_and(|p| matches!(state.statements[p].requirement, StatementKind::Requirement(RequirementKind::Connected(a, b)) if pair(a, b) == *connection))
			});
			let approach = Known::Approach { connection: *connection, to: *to, angle: *angle, side: *side };
			Outcome { statements: vec![statement(StatementKind::Known(approach), own_priority, source, rooms_scope(&[connection.0, connection.1]))], ..Outcome::default() }
		}
		Decision::Links { room, position, links, dropped } => {
			let node = room_node(*room);
			let mut statements = vec![known(Known::Position { node, point: *position }, own_priority, Scope::Nodes(vec![node]))];
			for link in links {
				let link = Known::Link { from: link.from, to: *room, angle: link.angle, distance: link.distance };
				statements.push(known(link, own_priority, Scope::Nodes(vec![node])));
			}
			Outcome { statements, dropped: dropped.clone(), ..Outcome::default() }
		}
		Decision::Route { plan } => route(plan, own_priority, state),
		Decision::Space { outline, points } => space(outline, points, state),
		Decision::Region { atom, region, sources } => {
			let region = Known::Region { atom: *atom, region: region.clone(), sources: sources.clone() };
			Outcome { statements: vec![known(region, own_priority, Scope::World)], ..Outcome::default() }
		}
	}
}

/// A room's priority: the highest of the requirements in force that refer to it (0 if none).
fn room_priority(state: &MargenState, room: RoomId) -> f32 {
	in_force(state).filter(|(_, kind)| requirement_rooms(kind).contains(&room)).map(|(s, _)| capped_priority(&state.statements, s)).fold(0.0, f32::max)
}

/// A connection's priority: the highest of the requirements in force asking for it (0 for a
/// default connection).
fn connection_priority(state: &MargenState, connection: (RoomId, RoomId)) -> f32 {
	in_force(state).filter(|(_, kind)| requirement_connections(kind).contains(&connection)).map(|(s, _)| capped_priority(&state.statements, s)).fold(0.0, f32::max)
}

fn in_force(state: &MargenState) -> impl Iterator<Item = (StatementId, &RequirementKind)> {
	state.statements.iter().enumerate().filter(|(_, s)| s.status == Status::Active).filter_map(|(id, s)| match &s.requirement {
		StatementKind::Requirement(kind) => Some((id, kind)),
		_ => None,
	})
}

/// The room nodes, every connection, and the unknowns that follow: each room's links (the
/// highest-priority room first, others after a placed neighbour), each connection's route (after
/// both rooms' links), and the space (after everything else).
fn topology(rooms: usize, defaults: &[(RoomId, RoomId)], state: &MargenState) -> MargenOutcome {
	let view = view(&state.statements, &Default::default());
	let mut outcome = Outcome::default();
	let priorities: Vec<f32> = (0..rooms).map(|r| room_priority(state, r)).collect();
	for (room, priority) in priorities.iter().enumerate() {
		let node = RspNode { id: RspNodeId(room as u32), level: 0, parent: None, priority: *priority };
		outcome.statements.push(known(Known::Node(node), *priority, Scope::Nodes(vec![room_node(room)])));
	}
	let mut connections: Vec<((RoomId, RoomId), Option<StatementId>)> = view.connections.iter().map(|(c, source)| (*c, *source)).collect();
	connections.extend(defaults.iter().map(|c| (*c, None)));
	connections.sort();
	connections.dedup_by_key(|(c, _)| *c);
	for (connection, source) in &connections {
		let priority = connection_priority(state, *connection);
		outcome.statements.push(statement(StatementKind::Known(Known::Connection(*connection)), priority, *source, rooms_scope(&[connection.0, connection.1])));
	}
	let approach_unknown = |connection: (RoomId, RoomId)| state.unknowns.iter().position(|u| u.kind == UnknownKind::Approach(connection));
	let base = state.unknowns.len();
	let links = |room: RoomId| base + room;
	let first = (0..rooms).max_by(|a, b| priorities[*a].total_cmp(&priorities[*b]).then(b.cmp(a))).unwrap_or(0);
	for room in 0..rooms {
		let incident: Vec<(RoomId, RoomId)> = connections.iter().map(|(c, _)| *c).filter(|(a, b)| *a == room || *b == room).collect();
		let mut prerequisites: Vec<Vec<UnknownId>> = Vec::new();
		if room != first {
			prerequisites.push(incident.iter().map(|(a, b)| links(if *a == room { *b } else { *a })).collect());
		}
		prerequisites.extend(incident.iter().filter_map(|c| approach_unknown(*c)).map(|u| vec![u]));
		outcome.unknowns.push(Unknown { kind: UnknownKind::Links(room), priority: priorities[room], scope: rooms_scope(&[room]), prerequisites });
	}
	for (connection, _) in &connections {
		let mut prerequisites = vec![vec![links(connection.0)], vec![links(connection.1)]];
		prerequisites.extend(approach_unknown(*connection).map(|u| vec![u]));
		outcome.unknowns.push(Unknown { kind: UnknownKind::Route(*connection), priority: connection_priority(state, *connection), scope: rooms_scope(&[connection.0, connection.1]), prerequisites });
	}
	let space_prerequisites = (base..base + rooms + connections.len()).map(|u| vec![u]).collect();
	outcome.unknowns.push(Unknown { kind: UnknownKind::Space, priority: 0.0, scope: Scope::World, prerequisites: space_prerequisites });
	outcome
}

/// A route's waypoint nodes and their positions, its legs, the corridor atoms along them, the
/// locked door edges, and the passage.
fn route(plan: &crate::atoms::PassagePlan, priority: f32, state: &MargenState) -> MargenOutcome {
	let (a, b) = plan.rooms;
	let mut outcome = Outcome::default();
	let first_node = nodes(&state.statements).len();
	let waypoints: Vec<NodeId> = (first_node..first_node + plan.waypoints.len()).collect();
	for (node, point) in waypoints.iter().zip(&plan.waypoints) {
		let rsp = RspNode { id: RspNodeId(*node as u32), level: 0, parent: None, priority };
		outcome.statements.push(known(Known::Node(rsp), priority, Scope::Nodes(vec![*node])));
		outcome.statements.push(known(Known::Position { node: *node, point: *point }, priority, Scope::Nodes(vec![*node])));
	}
	let mut stops = vec![room_node(a)];
	stops.extend(waypoints.iter().copied());
	stops.push(room_node(b));
	let first_leg = legs(&state.statements).len();
	let mut corridor_base = Vec::new();
	let mut next_corridor = corridor_atoms(&state.statements).len();
	for (k, (pair, corridor)) in stops.windows(2).zip(&plan.legs).enumerate() {
		outcome.statements.push(known(Known::Leg { connection: plan.rooms, from: pair[0], to: pair[1] }, priority, Scope::Nodes(vec![pair[0], pair[1]])));
		corridor_base.push(next_corridor);
		for point in corridor {
			outcome.statements.push(known(Known::CorridorAtom { leg: first_leg + k, point: *point }, priority, Scope::Nodes(vec![pair[0], pair[1]])));
			next_corridor += 1;
		}
	}
	let atom_of = |site: SiteRef| match site {
		SiteRef::Room(r) => AtomRef::Node(room_node(r)),
		SiteRef::Waypoint(i) => AtomRef::Node(waypoints[i]),
		SiteRef::Corridor(leg, i) => AtomRef::Corridor(corridor_base[leg] + i),
	};
	for door in &plan.doors {
		let atoms = (atom_of(door.owners.0), atom_of(door.owners.1));
		outcome.statements.push(known(Known::Door { atoms, start: door.start, end: door.end }, priority, rooms_scope(&[a, b])));
	}
	let legs = (first_leg..first_leg + plan.legs.len()).collect();
	outcome.statements.push(known(Known::Passage { rooms: (a, b), waypoints, legs }, priority, rooms_scope(&[a, b])));
	outcome
}

/// The outline, the space atoms, and a region unknown for every atom: nodes, corridor atoms and
/// space atoms.
fn space(outline: &margen_rsp::RspRegion, points: &[margen_rsp::RspPoint], state: &MargenState) -> MargenOutcome {
	let mut outcome = Outcome::default();
	outcome.statements.push(known(Known::Outline(outline.clone()), 0.0, Scope::World));
	for point in points {
		outcome.statements.push(known(Known::SpaceAtom(*point), 0.0, Scope::World));
	}
	let nodes = nodes(&state.statements);
	let atoms = atom_sites(&state.statements).len() + points.len();
	for atom in 0..atoms {
		let (priority, scope) = match nodes.get(atom) {
			Some(node) => (node.priority, Scope::Nodes(vec![atom])),
			None => (0.0, Scope::World),
		};
		outcome.unknowns.push(Unknown { kind: UnknownKind::Region(atom), priority, scope, prerequisites: Vec::new() });
	}
	outcome
}

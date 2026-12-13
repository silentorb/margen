//! Conversion: turns each decision into new statements (knowns, and localized requirements),
//! new unknowns, admissions and drops. Kept apart from the solvers, which only decide.

use crate::atoms::DiscRef;
use crate::model::{pair, requirement_connections, requirement_rooms, Node, NodeKind, RequirementKind, RoomId};
use crate::resolution::{capped_priority, NodeId, Origin, Outcome, Scope, State, Statement, StatementId, Status, Unknown, UnknownId};
use crate::solvers::admission::approach_gap;
use crate::solvers::{Context, Decision};
use crate::statements::{nodes, room_node, sites, view, Known, StatementKind};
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

pub fn convert(id: UnknownId, decision: &Decision, state: &MargenState, context: &mut Context) -> MargenOutcome {
	let own_priority = state.unknowns[id].priority;
	match decision {
		Decision::Admit => admit(id, state, context),
		Decision::Reject(reason) => {
			let UnknownKind::Admission(s) = state.unknowns[id].kind else { unreachable!() };
			Outcome { dropped: vec![(s, reason.clone())], ..Outcome::default() }
		}
		Decision::AlreadyDropped => Outcome::default(),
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
		Decision::Disc { room, disc, dropped } => {
			let node = room_node(*room);
			let site = crate::model::Site { center: disc.center, radius: disc.radius };
			Outcome { statements: vec![known(Known::Site { node, site }, own_priority, Scope::Nodes(vec![node]))], dropped: dropped.clone(), ..Outcome::default() }
		}
		Decision::Route { plan } => route(plan, own_priority, state),
		Decision::Space { outline, points } => space(outline, points, state),
		Decision::Region { node, region } => Outcome { statements: vec![known(Known::Region { node: *node, region: region.clone() }, own_priority, Scope::Nodes(vec![*node]))], ..Outcome::default() },
	}
}

/// An admitted requirement comes into force. An approach also adds the gap its winding needs,
/// as a requirement localized to its two rooms, and posts its own unknown.
fn admit(id: UnknownId, state: &MargenState, context: &Context) -> MargenOutcome {
	let UnknownKind::Admission(s) = state.unknowns[id].kind else { unreachable!() };
	let mut outcome = Outcome { admitted: vec![s], ..Outcome::default() };
	let given = &state.statements[s];
	if let (StatementKind::Requirement(RequirementKind::Approach { .. }), Some(parent)) = (&given.requirement, given.parent) {
		if let StatementKind::Requirement(RequirementKind::Connected(a, b)) = state.statements[parent].requirement {
			let priority = capped_priority(&state.statements, s);
			let (min, max) = approach_gap(context.config);
			let gap = RequirementKind::DistanceRange { a, b, min, max };
			outcome.statements.push(statement(StatementKind::Requirement(gap), priority, Some(s), given.scope.clone()));
			outcome.unknowns.push(Unknown { kind: UnknownKind::Approach(pair(a, b)), priority, scope: rooms_scope(&[a, b]), prerequisites: Vec::new() });
		}
	}
	outcome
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

/// The world and room nodes, every connection, and the unknowns that follow: each room's disc
/// (the highest-priority room first, others after a placed neighbour), each connection's route
/// (after both discs), and the space (after everything else).
fn topology(rooms: usize, defaults: &[(RoomId, RoomId)], state: &MargenState) -> MargenOutcome {
	let view = view(&state.statements, &Default::default());
	let mut outcome = Outcome::default();
	outcome.statements.push(known(Known::Node(Node { kind: NodeKind::World, parent: None, atomized: false, priority: 1.0 }), 1.0, Scope::World));
	let priorities: Vec<f32> = (0..rooms).map(|r| room_priority(state, r)).collect();
	for (room, priority) in priorities.iter().enumerate() {
		outcome.statements.push(known(Known::Node(Node { kind: NodeKind::Room(room), parent: Some(0), atomized: false, priority: *priority }), *priority, Scope::Nodes(vec![room_node(room)])));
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
	let disc = |room: RoomId| base + room;
	let first = (0..rooms).max_by(|a, b| priorities[*a].total_cmp(&priorities[*b]).then(b.cmp(a))).unwrap_or(0);
	for room in 0..rooms {
		let incident: Vec<(RoomId, RoomId)> = connections.iter().map(|(c, _)| *c).filter(|(a, b)| *a == room || *b == room).collect();
		let mut prerequisites: Vec<Vec<UnknownId>> = Vec::new();
		if room != first {
			prerequisites.push(incident.iter().map(|(a, b)| disc(if *a == room { *b } else { *a })).collect());
		}
		prerequisites.extend(incident.iter().filter_map(|c| approach_unknown(*c)).map(|u| vec![u]));
		outcome.unknowns.push(Unknown { kind: UnknownKind::Disc(room), priority: priorities[room], scope: rooms_scope(&[room]), prerequisites });
	}
	for (connection, _) in &connections {
		let mut prerequisites = vec![vec![disc(connection.0)], vec![disc(connection.1)]];
		prerequisites.extend(approach_unknown(*connection).map(|u| vec![u]));
		outcome.unknowns.push(Unknown { kind: UnknownKind::Route(*connection), priority: connection_priority(state, *connection), scope: rooms_scope(&[connection.0, connection.1]), prerequisites });
	}
	let space_prerequisites = (base..base + rooms + connections.len()).map(|u| vec![u]).collect();
	outcome.unknowns.push(Unknown { kind: UnknownKind::Space, priority: 0.0, scope: Scope::World, prerequisites: space_prerequisites });
	outcome
}

/// A route's waypoint nodes, a pathway node per leg with a gap and its corridor atoms, the
/// locked door edges, and the passage.
fn route(plan: &crate::atoms::PassagePlan, priority: f32, state: &MargenState) -> MargenOutcome {
	let (a, b) = plan.rooms;
	let mut outcome = Outcome::default();
	let mut next_node = nodes(&state.statements).len();
	let mut node = |outcome: &mut MargenOutcome, kind: NodeKind, parent: NodeId, site: Option<crate::model::Site>| {
		let id = next_node;
		next_node += 1;
		outcome.statements.push(known(Known::Node(Node { kind, parent: Some(parent), atomized: site.is_some(), priority }), priority, Scope::Nodes(vec![id])));
		if let Some(site) = site {
			outcome.statements.push(known(Known::Site { node: id, site }, priority, Scope::Nodes(vec![id])));
		}
		id
	};
	let waypoints: Vec<NodeId> = plan.waypoints.iter().enumerate().map(|(i, site)| node(&mut outcome, NodeKind::Waypoint((a, b), i), 0, Some(*site))).collect();
	let mut pathways = Vec::new();
	let mut legs: Vec<Vec<NodeId>> = Vec::new();
	for (leg, corridor) in plan.legs.iter().enumerate() {
		let mut chain = Vec::new();
		if !corridor.is_empty() {
			let pathway = node(&mut outcome, NodeKind::Pathway((a, b), leg), 0, None);
			pathways.push(pathway);
			for disc in corridor {
				chain.push(node(&mut outcome, NodeKind::Atom, pathway, Some(*disc)));
			}
		}
		legs.push(chain);
	}
	let node_of = |disc: DiscRef| match disc {
		DiscRef::Room(r) => room_node(r),
		DiscRef::Waypoint(i) => waypoints[i],
		DiscRef::Corridor(leg, i) => legs[leg][i],
	};
	let first_door = crate::statements::doors(&state.statements).len();
	for door in &plan.doors {
		let nodes = (node_of(door.owners.0), node_of(door.owners.1));
		outcome.statements.push(known(Known::Door { nodes, start: door.start, end: door.end }, priority, Scope::Nodes(vec![nodes.0, nodes.1])));
	}
	let doors = (first_door..first_door + plan.doors.len()).collect();
	outcome.statements.push(known(Known::Passage { rooms: (a, b), waypoints, pathways, doors }, priority, rooms_scope(&[a, b])));
	outcome
}

/// The outline, the space node and its atoms, and a region unknown for every atom.
fn space(outline: &margen_rsp::RspRegion, points: &[margen_rsp::RspPoint], state: &MargenState) -> MargenOutcome {
	let mut outcome = Outcome::default();
	outcome.statements.push(known(Known::Outline(outline.clone()), 0.0, Scope::World));
	let existing = nodes(&state.statements);
	let space = existing.len();
	outcome.statements.push(known(Known::Node(Node { kind: NodeKind::Space, parent: Some(0), atomized: false, priority: 0.0 }), 0.0, Scope::Nodes(vec![space])));
	for (k, point) in points.iter().enumerate() {
		let id = space + 1 + k;
		outcome.statements.push(known(Known::Node(Node { kind: NodeKind::Atom, parent: Some(space), atomized: true, priority: 0.0 }), 0.0, Scope::Nodes(vec![id])));
		outcome.statements.push(known(Known::Site { node: id, site: crate::model::Site { center: *point, radius: 0.0 } }, 0.0, Scope::Nodes(vec![id])));
	}
	let mut atoms: Vec<(NodeId, f32)> = sites(&state.statements).keys().map(|n| (*n, existing[*n].priority)).collect();
	atoms.extend((0..points.len()).map(|k| (space + 1 + k, 0.0)));
	for (node, priority) in atoms {
		outcome.unknowns.push(Unknown { kind: UnknownKind::Region(node), priority, scope: Scope::Nodes(vec![node]), prerequisites: Vec::new() });
	}
	outcome
}

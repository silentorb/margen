//! Conversion: turns each decision into new statements (knowns, and localized requirements),
//! new unknowns and drops. Kept apart from the solvers, which only decide.

use margen_rsp::{RspNode, RspNodeId};

use crate::atoms::SiteRef;
use crate::model::{pair, requirement_connections, requirement_rooms, RequirementKind, RoomId};
use margen_resolution::{capped_priority, NodeId, Origin, Outcome, Scope, State, Statement, StatementId, Status, Unknown, UnknownId};
use crate::solvers::{Context, Decision};
use crate::hierarchy::{ancestry, depth, final_nodes, levels, parents};
use crate::statements::{atom_sites, corridor_atoms, legs, nodes, room_node, view, AtomRef, Known, MargenStatement, StatementKind};
use margen_rsp_generation::clamp_off_route_priority;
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
		Decision::Topology { rooms, defaults } => topology(*rooms, defaults, state),
		Decision::Forms { level, forms } => forms_of(*level, forms, own_priority, state),
		Decision::Split { parent, split } => split_of(*parent, split, own_priority, state, context),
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
			// A design room above the leaves freezes its design edges: each link adds the
			// separation along it (RSP's design separation), at the links' priority.
			let design = nodes(&state.statements).iter().any(|n| n.id.0 as usize == *room && n.level > 0);
			let mut statements = vec![known(Known::Position { node, point: *position }, own_priority, Scope::Nodes(vec![node]))];
			for link in links {
				if design {
					let separation = RequirementKind::Separation { reference: link.from, subject: *room, angle: link.angle };
					statements.push(statement(StatementKind::Requirement(separation), own_priority, None, Scope::Nodes(vec![link.from, *room])));
				}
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

/// The design rooms (at the depth's level), every connection, and the unknowns that follow.
/// Without a depth the rooms are the leaves (see [`leaf_unknowns`]). With one, each design room's
/// links (the highest-priority room first, others after a placed neighbour) freeze its
/// connections' directions, and the design level's form pool starts the subdivision.
fn topology(rooms: usize, defaults: &[(RoomId, RoomId)], state: &MargenState) -> MargenOutcome {
	let view = view(&state.statements, &Default::default());
	let depth = view.depth.unwrap_or(0) as i32;
	let mut outcome = Outcome::default();
	let priorities: Vec<f32> = (0..rooms).map(|r| room_priority(state, r)).collect();
	for (room, priority) in priorities.iter().enumerate() {
		let node = RspNode { id: RspNodeId(room as u32), level: depth, parent: None, priority: *priority };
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
	if depth == 0 {
		let statements: Vec<MargenStatement> = state.statements.iter().chain(&outcome.statements).cloned().collect();
		outcome.unknowns = leaf_unknowns(&statements, state, state.unknowns.len());
		return outcome;
	}
	let base = state.unknowns.len();
	let links = |room: RoomId| base + room;
	let first = (0..rooms).max_by(|a, b| priorities[*a].total_cmp(&priorities[*b]).then(b.cmp(a))).unwrap_or(0);
	for (room, priority) in priorities.iter().enumerate() {
		let neighbours: Vec<RoomId> = connections.iter().filter_map(|((a, b), _)| if *a == room { Some(*b) } else if *b == room { Some(*a) } else { None }).collect();
		let prerequisites = if room == first { Vec::new() } else { vec![neighbours.iter().map(|n| links(*n)).collect()] };
		outcome.unknowns.push(Unknown { kind: UnknownKind::Links(room), priority: *priority, scope: rooms_scope(&[room]), prerequisites });
	}
	let top = priorities.iter().copied().fold(0.0, f32::max);
	outcome.unknowns.push(Unknown { kind: UnknownKind::Forms(depth), priority: top, scope: Scope::World, prerequisites: Vec::new() });
	outcome
}

/// A level's forms, and a split unknown for each of its nodes. A design room's split waits for
/// its own and its neighbours' links, which freeze its connections' directions.
fn forms_of(level: i32, forms: &[(NodeId, margen_rsp_generation::RspSplitForm)], priority: f32, state: &MargenState) -> MargenOutcome {
	let statements = &state.statements;
	let mut outcome = Outcome::default();
	outcome.statements.push(known(Known::Forms { level, forms: forms.to_vec() }, priority, Scope::World));
	let all = nodes(statements);
	let parents = parents(statements);
	let design = levels(statements, 0).remove(0).graph;
	let links = |n: NodeId| state.unknowns.iter().position(|u| u.kind == UnknownKind::Links(n));
	for (node, _) in forms {
		let rsp = all.iter().find(|n| n.id.0 as usize == *node).unwrap();
		let mut prerequisites: Vec<Vec<UnknownId>> = Vec::new();
		if rsp.parent.is_none() {
			prerequisites.extend(links(*node).map(|u| vec![u]));
			for c in &design.constraints {
				let (a, b) = (c.reference.0 as usize, c.subject.0 as usize);
				let other = if a == *node { b } else if b == *node { a } else { continue };
				prerequisites.extend(links(other).map(|u| vec![u]));
			}
		}
		outcome.unknowns.push(Unknown { kind: UnknownKind::Split(*node), priority: rsp.priority, scope: Scope::Nodes(ancestry(&parents, *node)), prerequisites });
	}
	outcome
}

/// A split's children (RSP's priority rule: a child carrying one of the parent's connections
/// keeps its priority, the others take the off-route share) and the split. The split that
/// completes its level posts what follows: the next level's forms, or, below the last level,
/// the leaves' unknowns.
fn split_of(parent: NodeId, split: &margen_rsp_generation::RspGraphSplit, priority: f32, state: &MargenState, context: &Context) -> MargenOutcome {
	let statements = &state.statements;
	let all = nodes(statements);
	let node = *all.iter().find(|n| n.id.0 as usize == parent).unwrap();
	let off_route = clamp_off_route_priority(context.config.subdivision.off_route_priority);
	let carriers: Vec<RspNodeId> = split.exit_children.values().copied().collect();
	let mut outcome = Outcome::default();
	for (k, child) in split.children.iter().enumerate() {
		let on_route = carriers.contains(child) || (carriers.is_empty() && k == 0);
		let child_priority = if on_route { node.priority } else { node.priority * off_route };
		let rsp = RspNode { id: *child, level: node.level - 1, parent: Some(node.id), priority: child_priority };
		outcome.statements.push(known(Known::Node(rsp), child_priority, Scope::Nodes(vec![child.0 as usize, parent])));
	}
	outcome.statements.push(known(Known::Split { parent, split: split.clone() }, priority, Scope::Nodes(vec![parent])));
	// The split's separations, one per pair of children along the pattern's sides (RSP's
	// `split_separations`), at the split's priority.
	let history = margen_rsp_generation::RspGraphHistory { splits: vec![std::collections::BTreeMap::from([(node.id, split.clone())])], ..Default::default() };
	for s in margen_rsp_generation::split_separations(&history) {
		let (reference, subject) = (s.reference.0 as usize, s.subject.0 as usize);
		let separation = RequirementKind::Separation { reference, subject, angle: f64::from(s.angle) };
		outcome.statements.push(statement(StatementKind::Requirement(separation), priority, None, Scope::Nodes(vec![reference, subject])));
	}
	let split_done = |n: NodeId| n == parent || statements.iter().any(|s| s.status == Status::Active && matches!(&s.requirement, StatementKind::Known(Known::Split { parent: p, .. }) if *p == n));
	let level: Vec<&RspNode> = all.iter().filter(|n| n.level == node.level).collect();
	if !level.iter().all(|n| split_done(n.id.0 as usize)) {
		return outcome;
	}
	if node.level > 1 {
		let children: Vec<f32> = outcome.statements.iter().filter_map(|s| match &s.requirement {
			StatementKind::Known(Known::Node(n)) => Some(n.priority),
			_ => None,
		}).collect();
		let top = all.iter().filter(|n| n.level == node.level - 1).map(|n| n.priority).chain(children).fold(0.0, f32::max);
		outcome.unknowns.push(Unknown { kind: UnknownKind::Forms(node.level - 1), priority: top, scope: Scope::World, prerequisites: Vec::new() });
	} else {
		let statements: Vec<MargenStatement> = statements.iter().chain(&outcome.statements).cloned().collect();
		outcome.unknowns = leaf_unknowns(&statements, state, state.unknowns.len());
	}
	outcome
}

/// A leaf edge (lower id first) and the design connection it carries, if any.
type LeafEdge = ((NodeId, NodeId), Option<(RoomId, RoomId)>);

/// The leaves' unknowns, once every level is split (`statements` includes the decision being
/// converted; the first new unknown gets id `base`):
/// - each leaf's links: the highest-priority leaf first, every other after a neighbour's links
///   and the approach unknowns of the design connections its edges carry;
/// - each leaf edge's route, after both leaves' links and the approach of the connection it
///   carries, at that connection's priority (an edge carrying none: its leaves' lower priority);
/// - the space, after all of them.
///
/// Without a depth, the leaves are the design rooms and the edges their connections.
fn leaf_unknowns(statements: &[MargenStatement], state: &MargenState, base: UnknownId) -> Vec<Unknown<UnknownKind>> {
	let depth = depth(statements);
	let levels = levels(statements, depth);
	let (design, leaf) = (&levels[0].graph, &levels[depth].graph);
	let parents = parents(statements);
	let leaves: Vec<&RspNode> = leaf.nodes.values().collect();
	let index: std::collections::BTreeMap<NodeId, usize> = leaves.iter().enumerate().map(|(k, n)| (n.id.0 as usize, k)).collect();
	let approach_unknown = |connection: (RoomId, RoomId)| state.unknowns.iter().position(|u| u.kind == UnknownKind::Approach(connection));
	let edges: Vec<LeafEdge> = leaf
		.constraints
		.iter()
		.enumerate()
		.map(|(i, c)| (pair(c.reference.0 as usize, c.subject.0 as usize), design.constraints.get(i).map(|d| pair(d.reference.0 as usize, d.subject.0 as usize))))
		.collect();
	let first = leaves.iter().max_by(|a, b| a.priority.total_cmp(&b.priority).then(b.id.cmp(&a.id))).map(|n| n.id.0 as usize);
	let mut unknowns = Vec::new();
	for node in &leaves {
		let id = node.id.0 as usize;
		let incident: Vec<&LeafEdge> = edges.iter().filter(|((a, b), _)| *a == id || *b == id).collect();
		let mut prerequisites: Vec<Vec<UnknownId>> = Vec::new();
		if Some(id) != first {
			prerequisites.push(incident.iter().map(|((a, b), _)| base + index[if *a == id { b } else { a }]).collect());
		}
		prerequisites.extend(incident.iter().filter_map(|(_, carried)| carried.and_then(approach_unknown)).map(|u| vec![u]));
		unknowns.push(Unknown { kind: UnknownKind::Links(id), priority: node.priority, scope: Scope::Nodes(ancestry(&parents, id)), prerequisites });
	}
	for ((a, b), carried) in &edges {
		let mut prerequisites = vec![vec![base + index[a]], vec![base + index[b]]];
		prerequisites.extend(carried.and_then(approach_unknown).map(|u| vec![u]));
		let priority = match carried {
			Some(c) => connection_priority(state, *c),
			None => leaf.nodes[&RspNodeId(*a as u32)].priority.min(leaf.nodes[&RspNodeId(*b as u32)].priority),
		};
		let mut scope = ancestry(&parents, *a);
		scope.extend(ancestry(&parents, *b));
		unknowns.push(Unknown { kind: UnknownKind::Route((*a, *b)), priority, scope: Scope::Nodes(scope), prerequisites });
	}
	let count = unknowns.len();
	unknowns.push(Unknown { kind: UnknownKind::Space, priority: 0.0, scope: Scope::World, prerequisites: (base..base + count).map(|u| vec![u]).collect() });
	unknowns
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
	let finals = final_nodes(&state.statements);
	let atoms = atom_sites(&state.statements).len() + points.len();
	for atom in 0..atoms {
		let (priority, scope) = match finals.get(atom) {
			Some(node) => (nodes.iter().find(|n| n.id.0 as usize == *node).map_or(0.0, |n| n.priority), Scope::Nodes(vec![*node])),
			None => (0.0, Scope::World),
		};
		outcome.unknowns.push(Unknown { kind: UnknownKind::Region(atom), priority, scope, prerequisites: Vec::new() });
	}
	outcome
}

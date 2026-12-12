//! The decision queue: decisions of every kind wait in one list, each with a priority and
//! prerequisites. The queue resolves the highest-priority decision whose prerequisites are met;
//! a prerequisite inherits the priority of the decisions waiting on it. Resolved decisions are
//! locked; later ones only add facts, and may post new decisions.

use std::collections::{BTreeMap, BTreeSet};

use mythic_dice::Dice;

use crate::atoms::{fill_space, passage_plan, DiscRef};
use crate::facts::{is_active, Facts};
use crate::model::{
	effective_priority, is_child_kind, refines, requirement_connections, requirement_rooms, Atom, Decision, Door, Dropped, GenerationError, LogEntry, Node, NodeId, NodeKind,
	Passage, Requirement, RequirementKind, RequirementsConfig, RoomId, Site, Waypoint, World,
};
use crate::route::route_of;
use crate::patterns::{apply, apply_defaults};
use crate::placement::{place_room, Placed};
use crate::power::{cell, world_outline};

struct Entry {
	decision: Decision,
	priority: f32,
	/// Every group needs at least one of its decisions resolved.
	prerequisites: Vec<Vec<Decision>>,
	sequence: u64,
}

struct State<'a> {
	requirements: &'a [Requirement],
	config: &'a RequirementsConfig,
	dice: Dice,
	facts: Facts,
	pending: Vec<Entry>,
	resolved: BTreeSet<Decision>,
	sequence: u64,
	dropped: Vec<Dropped>,
	log: Vec<LogEntry>,
	placed: Placed,
	nodes: Vec<Node>,
	/// Atom sites by their endpoint node.
	sites: Vec<(NodeId, Site)>,
	/// Locked door edges between endpoint nodes.
	doors: Vec<(NodeId, NodeId, margen_rsp::RspPoint, margen_rsp::RspPoint)>,
	passages: Vec<Passage>,
	waypoints: Vec<Waypoint>,
	outline: margen_rsp::RspRegion,
	/// Atom order (rooms first, by id) and regions, once the fill has run.
	atom_nodes: Vec<NodeId>,
	regions: BTreeMap<usize, margen_rsp::RspRegion>,
}

fn post(state: &mut State, decision: Decision, priority: f32, prerequisites: Vec<Vec<Decision>>) {
	state.pending.push(Entry { decision, priority, prerequisites, sequence: state.sequence });
	state.sequence += 1;
}

fn is_ready(entry: &Entry, resolved: &BTreeSet<Decision>) -> bool {
	entry.prerequisites.iter().all(|group| group.iter().any(|d| resolved.contains(d)))
}

/// Effective priorities: each waiting decision lends its priority to the unresolved decisions
/// it waits on, transitively.
fn effective_priorities(pending: &[Entry], resolved: &BTreeSet<Decision>) -> BTreeMap<Decision, f32> {
	let mut effective: BTreeMap<Decision, f32> = pending.iter().map(|e| (e.decision, e.priority)).collect();
	for _ in 0..=pending.len() {
		let mut changed = false;
		for entry in pending {
			let lend = effective[&entry.decision];
			for group in entry.prerequisites.iter().filter(|g| !g.iter().any(|d| resolved.contains(d))) {
				for decision in group {
					if let Some(p) = effective.get_mut(decision) {
						if *p < lend {
							*p = lend;
							changed = true;
						}
					}
				}
			}
		}
		if !changed {
			break;
		}
	}
	effective
}

/// Generate a world from a seed and requirements.
pub fn generate(seed: i32, requirements: &[Requirement], config: &RequirementsConfig) -> Result<World, GenerationError> {
	validate_input(requirements)?;
	let mut state = State {
		requirements,
		config,
		dice: Dice::new(seed),
		facts: Facts::default(),
		pending: Vec::new(),
		resolved: BTreeSet::new(),
		sequence: 0,
		dropped: Vec::new(),
		log: Vec::new(),
		placed: Vec::new(),
		nodes: vec![Node { kind: NodeKind::World, parent: None, atomized: false, priority: 1.0 }],
		sites: Vec::new(),
		doors: Vec::new(),
		passages: Vec::new(),
		waypoints: Vec::new(),
		outline: Default::default(),
		atom_nodes: Vec::new(),
		regions: BTreeMap::new(),
	};
	// A child waits on its parent and is capped by its priority.
	for (index, requirement) in requirements.iter().enumerate() {
		let prerequisites = requirement.parent.map(|p| vec![vec![Decision::Requirement(p)]]).unwrap_or_default();
		post(&mut state, Decision::Requirement(index), effective_priority(requirements, index), prerequisites);
	}
	let all_requirements = (0..requirements.len()).map(|i| vec![Decision::Requirement(i)]).collect();
	post(&mut state, Decision::Defaults, 0.0, all_requirements);
	while !state.pending.is_empty() {
		let effective = effective_priorities(&state.pending, &state.resolved);
		let next = state
			.pending
			.iter()
			.enumerate()
			.filter(|(_, e)| is_ready(e, &state.resolved))
			.max_by(|(_, a), (_, b)| effective[&a.decision].total_cmp(&effective[&b.decision]).then(b.sequence.cmp(&a.sequence)))
			.map(|(i, _)| i)
			.expect("a pending decision is always ready");
		let entry = state.pending.remove(next);
		let priority = effective[&entry.decision];
		let outcome = resolve(&mut state, entry.decision)?;
		state.resolved.insert(entry.decision);
		state.log.push(LogEntry { decision: entry.decision, priority, outcome });
	}
	state.placed.sort_by_key(|(id, _)| *id);
	let atom_index: BTreeMap<NodeId, usize> = state.atom_nodes.iter().enumerate().map(|(i, n)| (*n, i)).collect();
	let site_of: BTreeMap<NodeId, Site> = state.sites.iter().copied().collect();
	Ok(World {
		rooms: state.placed.into_iter().map(|(_, room)| room).collect(),
		connections: state.facts.connections.keys().copied().collect(),
		waypoints: state.waypoints,
		outline: state.outline,
		atoms: state.atom_nodes.iter().enumerate().map(|(i, n)| Atom { node: *n, site: site_of[n], region: state.regions.remove(&i).unwrap_or_default() }).collect(),
		doors: state.doors.iter().map(|(a, b, start, end)| Door { atoms: (atom_index[a], atom_index[b]), start: *start, end: *end }).collect(),
		nodes: state.nodes,
		passages: state.passages,
		dropped: state.dropped,
		log: state.log,
	})
}

fn resolve(state: &mut State, decision: Decision) -> Result<String, GenerationError> {
	let (requirements, config) = (state.requirements, state.config);
	match decision {
		Decision::Requirement(index) => Ok(match apply(index, requirements, &state.facts, config, &mut state.dice) {
			Ok(next) => {
				state.facts = next;
				"committed".to_string()
			}
			Err(reason) => {
				state.facts.dropped.insert(index);
				state.dropped.push(Dropped { requirement: index, reason: reason.clone() });
				format!("dropped: {reason}")
			}
		}),
		Decision::Defaults => {
			let (next, added) = apply_defaults(&state.facts, &mut state.dice);
			state.facts = next;
			let rooms = state.facts.rooms;
			for room in 0..rooms {
				let priority = room_priority(room, &state.facts, requirements);
				state.nodes.push(Node { kind: NodeKind::Room(room), parent: Some(0), atomized: false, priority });
			}
			let first = (0..rooms).max_by(|a, b| room_priority(*a, &state.facts, requirements).total_cmp(&room_priority(*b, &state.facts, requirements)).then(b.cmp(a))).unwrap();
			for room in 0..rooms {
				let prerequisites = if room == first { Vec::new() } else { vec![neighbours(&state.facts, room).into_iter().map(Decision::Place).collect()] };
				post(state, Decision::Place(room), room_priority(room, &state.facts, requirements), prerequisites);
			}
			let connections: Vec<(RoomId, RoomId)> = state.facts.connections.keys().copied().collect();
			for (a, b) in &connections {
				post(state, Decision::Passage((*a, *b)), connection_priority((*a, *b), &state.facts, requirements), vec![vec![Decision::Place(*a)], vec![Decision::Place(*b)]]);
			}
			let fill_prerequisites = (0..rooms).map(|r| vec![Decision::Place(r)]).chain(connections.iter().map(|c| vec![Decision::Passage(*c)])).collect();
			post(state, Decision::Fill, 0.0, fill_prerequisites);
			Ok(format!("{rooms} rooms, {added} default connections"))
		}
		Decision::Place(room) => {
			let (placed_room, newly_dropped) = place_room(room, &state.placed, &mut state.facts, requirements, config, &mut state.dice)?;
			let node = room_node(room);
			state.nodes[node].atomized = true;
			state.sites.push((node, Site { center: placed_room.center, radius: placed_room.radius }));
			let mut outcome = format!("radius {:.1} at ({:.1}, {:.1})", placed_room.radius, placed_room.center.x, placed_room.center.y);
			if !newly_dropped.is_empty() {
				outcome += &format!(", dropped {:?}", newly_dropped.iter().map(|d| d.requirement).collect::<Vec<_>>());
			}
			state.dropped.extend(newly_dropped);
			state.placed.push((room, placed_room));
			Ok(outcome)
		}
		Decision::Passage((a, b)) => {
			let room = |id: RoomId| state.placed.iter().find(|(r, _)| *r == id).unwrap().1;
			let route = route_of(a, room(a), b, room(b), &state.facts, config);
			let plan = passage_plan(&route, room(a), room(b), config);
			let priority = connection_priority((a, b), &state.facts, requirements);
			let mut waypoint_nodes = Vec::new();
			let mut waypoints = Vec::new();
			for (i, site) in plan.waypoints.iter().enumerate() {
				state.nodes.push(Node { kind: NodeKind::Waypoint((a, b), i), parent: Some(0), atomized: true, priority });
				let node = state.nodes.len() - 1;
				state.sites.push((node, *site));
				state.waypoints.push(Waypoint { connection: (a, b), node, site: *site });
				waypoint_nodes.push(node);
				waypoints.push(state.waypoints.len() - 1);
			}
			let mut pathways = Vec::new();
			let mut legs: Vec<Vec<NodeId>> = Vec::new();
			for (leg, corridor) in plan.legs.iter().enumerate() {
				let mut chain = Vec::new();
				if !corridor.is_empty() {
					state.nodes.push(Node { kind: NodeKind::Pathway((a, b), leg), parent: Some(0), atomized: false, priority });
					let pathway = state.nodes.len() - 1;
					pathways.push(pathway);
					for disc in corridor {
						state.nodes.push(Node { kind: NodeKind::Atom, parent: Some(pathway), atomized: true, priority });
						let node = state.nodes.len() - 1;
						state.sites.push((node, *disc));
						chain.push(node);
					}
				}
				legs.push(chain);
			}
			let node_of = |disc: DiscRef| match disc {
				DiscRef::Room(r) => room_node(r),
				DiscRef::Waypoint(i) => waypoint_nodes[i],
				DiscRef::Corridor(leg, i) => legs[leg][i],
			};
			let mut doors = Vec::new();
			for door in &plan.doors {
				state.doors.push((node_of(door.owners.0), node_of(door.owners.1), door.start, door.end));
				doors.push(state.doors.len() - 1);
			}
			let atoms: usize = legs.iter().map(Vec::len).sum();
			state.passages.push(Passage { rooms: (a, b), waypoints, pathways, doors });
			Ok(format!("{} waypoints, {} pathway atoms, {} door edges locked", plan.waypoints.len(), atoms, plan.doors.len()))
		}
		Decision::Fill => {
			let discs: Vec<Site> = state.sites.iter().map(|(_, s)| *s).collect();
			state.outline = world_outline(&discs, config.world_margin);
			let site_of: BTreeMap<NodeId, Site> = state.sites.iter().copied().collect();
			let doors: Vec<(Site, _, _)> = state.doors.iter().map(|(a, _, start, end)| (site_of[a], *start, *end)).collect();
			let points = fill_space(&state.outline, &discs, &doors, config, &mut state.dice);
			state.nodes.push(Node { kind: NodeKind::Space, parent: Some(0), atomized: false, priority: 0.0 });
			let space = state.nodes.len() - 1;
			for point in &points {
				state.nodes.push(Node { kind: NodeKind::Atom, parent: Some(space), atomized: true, priority: 0.0 });
				state.sites.push((state.nodes.len() - 1, Site { center: *point, radius: 0.0 }));
			}
			// Atom order: rooms by id, then every other atom by node.
			let mut order: Vec<NodeId> = state.sites.iter().map(|(n, _)| *n).collect();
			order.sort();
			state.atom_nodes = order;
			for i in 0..state.atom_nodes.len() {
				let priority = state.nodes[state.atom_nodes[i]].priority;
				post(state, Decision::CompleteAtom(i), priority, Vec::new());
			}
			Ok(format!("outline of {} corners, {} space atoms", state.outline.points.len(), points.len()))
		}
		Decision::CompleteAtom(i) => {
			let site_of: BTreeMap<NodeId, Site> = state.sites.iter().copied().collect();
			let sites: Vec<Site> = state.atom_nodes.iter().map(|n| site_of[n]).collect();
			let region = cell(&state.outline, &sites, i);
			let corners = region.points.len();
			state.regions.insert(i, region);
			Ok(format!("{corners} edges"))
		}
	}
}

/// Room `r`'s node (node 0 is the world).
fn room_node(room: RoomId) -> NodeId {
	room + 1
}

fn neighbours(facts: &Facts, room: RoomId) -> Vec<RoomId> {
	facts.connections.keys().filter_map(|(a, b)| if *a == room { Some(*b) } else if *b == room { Some(*a) } else { None }).collect()
}

/// A room's priority: the highest of the active requirements that refer to it (0 if none).
fn room_priority(room: RoomId, facts: &Facts, requirements: &[Requirement]) -> f32 {
	requirements
		.iter()
		.enumerate()
		.filter(|(index, requirement)| is_active(facts, *index) && requirement_rooms(&requirement.kind).contains(&room))
		.map(|(index, _)| effective_priority(requirements, index))
		.fold(0.0, f32::max)
}

/// A connection's priority: the highest of the active requirements asking for it (0 for a
/// default connection).
fn connection_priority(connection: (RoomId, RoomId), facts: &Facts, requirements: &[Requirement]) -> f32 {
	requirements
		.iter()
		.enumerate()
		.filter(|(index, requirement)| is_active(facts, *index) && requirement_connections(&requirement.kind).contains(&connection))
		.map(|(index, _)| effective_priority(requirements, index))
		.fold(0.0, f32::max)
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

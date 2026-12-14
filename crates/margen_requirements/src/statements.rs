//! Margen's statements: requirements, given or decided, and knowns. A known is just a decided
//! statement; the narrowest is an exact value. All live in one resolution store.
//!
//! [`View`] reads the store's active statements into the shapes the links solver and the
//! conflict rules check against (minimum distances, directions, connections, approaches).
//! [`layout`] reads the decided nodes, legs and positions into margen's graph and placement.

use std::collections::{BTreeMap, BTreeSet};

use margen_rsp::{RspConstraint, RspGraph, RspNode, RspNodeId, RspPoint, RspRegion};
use margen_rsp_generation::{RspEdgeSource, RspGraphHistory, RspPlacement};

use crate::model::{pair, requirement_connections, requirement_rooms, RequirementKind, RequirementsConfig, RoomId};
use margen_resolution::{descends_from_any, NodeId, Statement, StatementId, Status};

/// What a statement says.
#[derive(Clone, Debug, PartialEq)]
pub enum StatementKind {
	/// A requirement: given as input, or decided (such as the distance an approach needs).
	Requirement(RequirementKind),
	Known(Known),
}

/// One end of a locked door edge: a node's atom, or a corridor atom (by its index among the
/// corridor atom statements).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum AtomRef {
	Node(NodeId),
	Corridor(usize),
}

/// Decided facts about the world.
#[derive(Clone, Debug, PartialEq)]
pub enum Known {
	/// A node exists: a room (the topology's), or a waypoint (a route's). Room `r` is node `r`.
	Node(RspNode),
	/// Two rooms are connected (lower id first).
	Connection((RoomId, RoomId)),
	/// A connection's path arrives at `to` at `angle` from the vector between the rooms, winding
	/// round `to` on `side` (+1 counter-clockwise, −1 clockwise, seen from `to`).
	Approach { connection: (RoomId, RoomId), to: RoomId, angle: f64, side: f64 },
	/// A room's link to a placed neighbour: `to` lies at `angle` from `from`, `distance` away.
	Link { from: RoomId, to: RoomId, angle: f64, distance: f64 },
	/// A node's position.
	Position { node: NodeId, point: RspPoint },
	/// A leg of a connection's route, from node to node: a constraint of the graph. Legs are
	/// numbered in the order of these statements.
	Leg { connection: (RoomId, RoomId), from: NodeId, to: NodeId },
	/// A corridor atom along a leg, numbered in the order of these statements.
	CorridorAtom { leg: usize, point: RspPoint },
	/// A locked door edge between two atoms.
	Door { atoms: (AtomRef, AtomRef), start: RspPoint, end: RspPoint },
	/// A connection's route: its waypoint nodes and legs, from the first room to the second.
	Passage { rooms: (RoomId, RoomId), waypoints: Vec<NodeId>, legs: Vec<usize> },
	Outline(RspRegion),
	/// A space atom's site.
	SpaceAtom(RspPoint),
	/// An atom's region (atoms are numbered nodes first, then corridor atoms, then space
	/// atoms), with the source of each edge: the world edge, or the neighbouring atom.
	Region { atom: usize, region: RspRegion, sources: Vec<RspEdgeSource> },
}

pub type MargenStatement = Statement<StatementKind>;

/// Room `r`'s node.
pub fn room_node(room: RoomId) -> NodeId {
	room
}

/// A minimum distance from a requirement statement.
#[derive(Clone, Debug, PartialEq)]
pub struct MinimumFact {
	pub rooms: (RoomId, RoomId),
	pub min: f64,
	pub source: StatementId,
}

/// A direction constraint: `rooms.1` lies at `angle` from `rooms.0`, within `tolerance`.
#[derive(Clone, Debug, PartialEq)]
pub struct DirectionFact {
	pub rooms: (RoomId, RoomId),
	pub angle: f64,
	pub tolerance: f64,
	pub source: StatementId,
}

/// A connection's approach.
#[derive(Clone, Debug, PartialEq)]
pub struct ApproachFact {
	pub connection: (RoomId, RoomId),
	pub to: RoomId,
	pub angle: f64,
	pub side: f64,
	pub source: StatementId,
}

/// The active statements, read into the shapes checks need.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
	/// Set by a room-count requirement.
	pub count: Option<usize>,
	/// Rooms referred to or known to exist.
	pub rooms: usize,
	/// Connections and the requirement statement that asked for each (`None`: a default).
	pub connections: BTreeMap<(RoomId, RoomId), Option<StatementId>>,
	/// Configured minimum distances (lower id first).
	pub minimums: Vec<MinimumFact>,
	pub directions: Vec<DirectionFact>,
	pub approaches: Vec<ApproachFact>,
	/// Statements set aside by the solver reading the view (it drops them if it decides to).
	pub excluded: BTreeSet<StatementId>,
}

/// Read the active statements, leaving out `excluded` and their descendants.
pub fn view(statements: &[MargenStatement], excluded: &BTreeSet<StatementId>) -> View {
	let mut view = View { excluded: excluded.clone(), ..View::default() };
	let waypoints = waypoint_nodes(statements);
	for (id, statement) in statements.iter().enumerate() {
		if statement.status != Status::Active || descends_from_any(statements, id, excluded) {
			continue;
		}
		match &statement.requirement {
			StatementKind::Requirement(kind) => {
				for room in requirement_rooms(kind) {
					view.rooms = view.rooms.max(room + 1);
				}
				for edge in requirement_connections(kind) {
					view.connections.entry(edge).or_insert(Some(id));
				}
				match kind {
					RequirementKind::RoomCount(n) => {
						view.count = Some(*n);
						view.rooms = view.rooms.max(*n);
					}
					RequirementKind::Direction { from, to, angle, tolerance } => {
						view.directions.push(DirectionFact { rooms: (*from, *to), angle: *angle, tolerance: *tolerance, source: id });
					}
					RequirementKind::MinimumDistance { a, b, min } => view.minimums.push(MinimumFact { rooms: pair(*a, *b), min: *min, source: id }),
					_ => {}
				}
			}
			StatementKind::Known(Known::Connection(edge)) => {
				view.connections.entry(*edge).or_insert(statement.parent);
			}
			StatementKind::Known(Known::Approach { connection, to, angle, side }) => {
				view.approaches.push(ApproachFact { connection: *connection, to: *to, angle: *angle, side: *side, source: id });
			}
			StatementKind::Known(Known::Node(node)) if !waypoints.contains(&(node.id.0 as usize)) => {
				view.rooms = view.rooms.max(node.id.0 as usize + 1);
			}
			_ => {}
		}
	}
	view
}

pub fn is_connected(view: &View, a: RoomId, b: RoomId) -> bool {
	view.connections.contains_key(&pair(a, b))
}

/// The configured minimum distance between two rooms, if any requirement sets one.
pub fn required_minimum(view: &View, a: RoomId, b: RoomId) -> Option<f64> {
	let key = pair(a, b);
	view.minimums.iter().filter(|f| f.rooms == key).map(|f| f.min).reduce(f64::max)
}

/// The distance two rooms must keep at least: the essential minimum, or more if a requirement
/// asks for it.
pub fn minimum_distance(view: &View, a: RoomId, b: RoomId, config: &RequirementsConfig) -> f64 {
	required_minimum(view, a, b).map_or(config.min_distance, |min| min.max(config.min_distance))
}

/// Direction constraints between two rooms, expressed from `from` to `to`.
pub fn directions_between(view: &View, from: RoomId, to: RoomId) -> Vec<(f64, f64, StatementId)> {
	use std::f64::consts::PI;
	view.directions
		.iter()
		.filter_map(|f| {
			if f.rooms == (from, to) {
				Some((f.angle, f.tolerance, f.source))
			} else if f.rooms == (to, from) {
				Some((f.angle + PI, f.tolerance, f.source))
			} else {
				None
			}
		})
		.collect()
}

/// The approach of a connection, if any.
pub fn approach_of(view: &View, a: RoomId, b: RoomId) -> Option<&ApproachFact> {
	let key = pair(a, b);
	view.approaches.iter().find(|f| f.connection == key)
}

fn active(statements: &[MargenStatement]) -> impl Iterator<Item = &Known> {
	statements.iter().filter(|s| s.status == Status::Active).filter_map(|s| match &s.requirement {
		StatementKind::Known(known) => Some(known),
		_ => None,
	})
}

/// Every node, in id order.
pub fn nodes(statements: &[MargenStatement]) -> Vec<RspNode> {
	let mut nodes: Vec<RspNode> = active(statements)
		.filter_map(|k| match k {
			Known::Node(node) => Some(*node),
			_ => None,
		})
		.collect();
	nodes.sort_by_key(|n| n.id);
	nodes
}

/// Nodes some route winds through: waypoints are regular nodes, known as waypoints by their
/// passage.
pub fn waypoint_nodes(statements: &[MargenStatement]) -> BTreeSet<NodeId> {
	active(statements)
		.filter_map(|k| match k {
			Known::Passage { waypoints, .. } => Some(waypoints.iter().copied()),
			_ => None,
		})
		.flatten()
		.collect()
}

/// Every positioned node.
pub fn positions(statements: &[MargenStatement]) -> BTreeMap<NodeId, RspPoint> {
	active(statements)
		.filter_map(|k| match k {
			Known::Position { node, point } => Some((*node, *point)),
			_ => None,
		})
		.collect()
}

/// Placed rooms, in the order their links were decided.
pub fn placed_rooms(statements: &[MargenStatement]) -> Vec<(RoomId, RspPoint)> {
	let waypoints = waypoint_nodes(statements);
	active(statements)
		.filter_map(|k| match k {
			Known::Position { node, point } if !waypoints.contains(node) => Some((*node, *point)),
			_ => None,
		})
		.collect()
}

/// Every leg: its connection and its two nodes, in order.
pub fn legs(statements: &[MargenStatement]) -> Vec<((RoomId, RoomId), NodeId, NodeId)> {
	active(statements)
		.filter_map(|k| match k {
			Known::Leg { connection, from, to } => Some((*connection, *from, *to)),
			_ => None,
		})
		.collect()
}

/// Every corridor atom: its leg and site, in order.
pub fn corridor_atoms(statements: &[MargenStatement]) -> Vec<(usize, RspPoint)> {
	active(statements)
		.filter_map(|k| match k {
			Known::CorridorAtom { leg, point } => Some((*leg, *point)),
			_ => None,
		})
		.collect()
}

/// Every space atom's site, in order.
pub fn space_atoms(statements: &[MargenStatement]) -> Vec<RspPoint> {
	active(statements)
		.filter_map(|k| match k {
			Known::SpaceAtom(point) => Some(*point),
			_ => None,
		})
		.collect()
}

/// Every locked door edge, in order.
pub fn doors(statements: &[MargenStatement]) -> Vec<((AtomRef, AtomRef), RspPoint, RspPoint)> {
	active(statements)
		.filter_map(|k| match k {
			Known::Door { atoms, start, end } => Some((*atoms, *start, *end)),
			_ => None,
		})
		.collect()
}

/// The atom index of a door's end: nodes first, then corridor atoms.
pub fn atom_index(atom: AtomRef, node_count: usize) -> usize {
	match atom {
		AtomRef::Node(n) => n,
		AtomRef::Corridor(k) => node_count + k,
	}
}

/// Every atom's site so far, by atom index: nodes, then corridor atoms, then space atoms.
pub fn atom_sites(statements: &[MargenStatement]) -> Vec<RspPoint> {
	let mut sites: Vec<RspPoint> = positions(statements).into_values().collect();
	sites.extend(corridor_atoms(statements).into_iter().map(|(_, p)| p));
	sites.extend(space_atoms(statements));
	sites
}

/// The decided nodes and legs as margen's graph (one level, every leg a constraint whose angle
/// is its direction) and their placement. `gap` is the placement's gap: the minimum distance.
pub fn layout(statements: &[MargenStatement], gap: f64) -> (RspGraphHistory, RspPlacement) {
	let positions: BTreeMap<RspNodeId, RspPoint> = positions(statements).into_iter().map(|(n, p)| (RspNodeId(n as u32), p)).collect();
	let mut graph = RspGraph::default();
	for node in nodes(statements) {
		graph.nodes.insert(node.id, node);
	}
	for (_, from, to) in legs(statements) {
		let (reference, subject) = (RspNodeId(from as u32), RspNodeId(to as u32));
		let delta = positions[&subject] - positions[&reference];
		graph.constraints.push(RspConstraint { subject, angle: delta.y.atan2(delta.x) as f32, reference });
	}
	let placement = RspPlacement { positions, spacings: BTreeMap::new(), design_spacing: 0.0, gap };
	(RspGraphHistory::from_design(graph), placement)
}

/// Short human-readable form, for logs.
pub fn describe_statement(kind: &StatementKind) -> String {
	match kind {
		StatementKind::Requirement(kind) => crate::model::describe_kind(kind),
		StatementKind::Known(known) => match known {
			Known::Node(node) => format!("node {}", node.id.0),
			Known::Connection((a, b)) => format!("{a}–{b} connected"),
			Known::Approach { connection, to, angle, side } => {
				format!("{}–{} arrives at {to} at {:.0}°, winding {}", connection.0, connection.1, angle.to_degrees(), if *side > 0.0 { "ccw" } else { "cw" })
			}
			Known::Link { from, to, angle, distance } => format!("{to} {distance:.1} m at {:.0}° from {from}", angle.to_degrees()),
			Known::Position { node, point } => format!("node {node} at ({:.1}, {:.1})", point.x, point.y),
			Known::Leg { connection, from, to } => format!("leg {from}–{to} of {}–{}", connection.0, connection.1),
			Known::CorridorAtom { leg, point } => format!("corridor atom of leg {leg} at ({:.1}, {:.1})", point.x, point.y),
			Known::Door { atoms, .. } => format!("door {:?}–{:?}", atoms.0, atoms.1),
			Known::Passage { rooms, waypoints, legs } => format!("passage {}–{}: {} waypoints, {} legs", rooms.0, rooms.1, waypoints.len(), legs.len()),
			Known::Outline(region) => format!("outline of {} corners", region.points.len()),
			Known::SpaceAtom(point) => format!("space atom at ({:.1}, {:.1})", point.x, point.y),
			Known::Region { atom, region, .. } => format!("atom {atom} region of {} edges", region.points.len()),
		},
	}
}

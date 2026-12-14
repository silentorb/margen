//! Margen's statements: requirements, given or decided, and knowns. A known is just a decided
//! statement; the narrowest is an exact value. All live in one resolution store.
//!
//! [`View`] reads the store's active statements into the shapes placement and the conflict rules check
//! against (ranges per room or pair, directions, connections, approaches).

use std::collections::{BTreeMap, BTreeSet};

use margen_rsp::{RspPoint, RspRegion};

use crate::model::{pair, requirement_connections, requirement_rooms, Node, RequirementKind, RequirementsConfig, RoomId, Site};
use margen_resolution::{descends_from_any, NodeId, Statement, StatementId, Status};

/// What a statement says.
#[derive(Clone, Debug, PartialEq)]
pub enum StatementKind {
	/// A requirement: given as input, or decided (such as the gap an approach needs).
	Requirement(RequirementKind),
	Known(Known),
}

/// Decided facts about the world.
#[derive(Clone, Debug, PartialEq)]
pub enum Known {
	/// A node exists. Node ids are the order of these statements: the world is node 0 and room
	/// `r` is node `r + 1`.
	Node(Node),
	/// Two rooms are connected (lower id first).
	Connection((RoomId, RoomId)),
	/// A connection's path arrives at `to` at `angle` from the vector between the rooms, winding
	/// round `to` on `side` (+1 counter-clockwise, −1 clockwise, seen from `to`).
	Approach { connection: (RoomId, RoomId), to: RoomId, angle: f64, side: f64 },
	/// A node's atom site: a room's disc, a waypoint, a corridor disc or a space point.
	Site { node: NodeId, site: Site },
	/// A locked door edge between two atoms' nodes.
	Door { nodes: (NodeId, NodeId), start: RspPoint, end: RspPoint },
	/// A connection's passage: its waypoint and pathway nodes, and its doors (indices among the
	/// door statements), from the first room to the second.
	Passage { rooms: (RoomId, RoomId), waypoints: Vec<NodeId>, pathways: Vec<NodeId>, doors: Vec<usize> },
	Outline(RspRegion),
	/// An atom's region.
	Region { node: NodeId, region: RspRegion },
}

pub type MargenStatement = Statement<StatementKind>;

/// Room `r`'s node (node 0 is the world).
pub fn room_node(room: RoomId) -> NodeId {
	room + 1
}

/// A range constraint from a requirement statement.
#[derive(Clone, Debug, PartialEq)]
pub struct RangeFact {
	pub rooms: (RoomId, RoomId),
	pub min: f64,
	pub max: f64,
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
	/// Radius ranges (`rooms.0 == rooms.1`).
	pub sizes: Vec<RangeFact>,
	/// Gap ranges between two rooms' edges (lower id first).
	pub gaps: Vec<RangeFact>,
	pub directions: Vec<DirectionFact>,
	pub approaches: Vec<ApproachFact>,
	/// Statements set aside by the solver reading the view (it drops them if it decides to).
	pub excluded: BTreeSet<StatementId>,
}

/// Read the active statements, leaving out `excluded` and their descendants.
pub fn view(statements: &[MargenStatement], excluded: &BTreeSet<StatementId>) -> View {
	let mut view = View { excluded: excluded.clone(), ..View::default() };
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
					RequirementKind::SizeRange { room, min, max } => view.sizes.push(RangeFact { rooms: (*room, *room), min: *min, max: *max, source: id }),
					RequirementKind::DistanceRange { a, b, min, max } => view.gaps.push(RangeFact { rooms: pair(*a, *b), min: *min, max: *max, source: id }),
					_ => {}
				}
			}
			StatementKind::Known(Known::Connection(edge)) => {
				view.connections.entry(*edge).or_insert(statement.parent);
			}
			StatementKind::Known(Known::Approach { connection, to, angle, side }) => {
				view.approaches.push(ApproachFact { connection: *connection, to: *to, angle: *angle, side: *side, source: id });
			}
			StatementKind::Known(Known::Node(node)) => {
				if let crate::model::NodeKind::Room(room) = node.kind {
					view.rooms = view.rooms.max(room + 1);
				}
			}
			_ => {}
		}
	}
	view
}

pub fn is_connected(view: &View, a: RoomId, b: RoomId) -> bool {
	view.connections.contains_key(&pair(a, b))
}

/// Requirement-set radius range, without the default (`None`: no requirement sizes it).
pub fn required_radius(view: &View, room: RoomId, config: &RequirementsConfig) -> Option<(f64, f64)> {
	let mut range = None;
	for fact in view.sizes.iter().filter(|f| f.rooms.0 == room) {
		let (lo, hi) = range.unwrap_or((config.min_radius, f64::INFINITY));
		range = Some((lo.max(fact.min), hi.min(fact.max)));
	}
	range
}

/// The room's radius range: requirements, or the default when none sizes it.
pub fn radius_range(view: &View, room: RoomId, config: &RequirementsConfig) -> (f64, f64) {
	required_radius(view, room, config).unwrap_or((config.default_radius.0.max(config.min_radius), config.default_radius.1.max(config.min_radius)))
}

/// Requirement-set gap range between two rooms, without defaults.
pub fn required_gap(view: &View, a: RoomId, b: RoomId) -> Option<(f64, f64)> {
	let key = pair(a, b);
	let mut range: Option<(f64, f64)> = None;
	for fact in view.gaps.iter().filter(|f| f.rooms == key) {
		let (lo, hi) = range.unwrap_or((0.0, f64::INFINITY));
		range = Some((lo.max(fact.min), hi.min(fact.max)));
	}
	range
}

/// The gap range two rooms' edges must keep: requirements, else the default for a connection,
/// else (unconnected) at least the clearance. Essential floors always apply: connected rooms
/// may touch (a door), others keep the clearance.
pub fn gap_range(view: &View, a: RoomId, b: RoomId, config: &RequirementsConfig) -> (f64, f64) {
	let connected = is_connected(view, a, b);
	let floor = if connected { 0.0 } else { config.clearance };
	let (lo, hi) = match required_gap(view, a, b) {
		Some(range) => range,
		None if connected => config.default_gap,
		None => (floor, f64::INFINITY),
	};
	(lo.max(floor), hi)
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

/// Every active node, in node-id order.
pub fn nodes(statements: &[MargenStatement]) -> Vec<Node> {
	statements
		.iter()
		.filter_map(|s| match &s.requirement {
			StatementKind::Known(Known::Node(node)) => Some(*node),
			_ => None,
		})
		.collect()
}

/// Every atom site by node.
pub fn sites(statements: &[MargenStatement]) -> BTreeMap<NodeId, Site> {
	statements
		.iter()
		.filter(|s| s.status == Status::Active)
		.filter_map(|s| match &s.requirement {
			StatementKind::Known(Known::Site { node, site }) => Some((*node, *site)),
			_ => None,
		})
		.collect()
}

/// Rooms with a disc, in the order their discs were decided.
pub fn placed_rooms(statements: &[MargenStatement]) -> Vec<(RoomId, crate::model::Room)> {
	let nodes = nodes(statements);
	statements
		.iter()
		.filter(|s| s.status == Status::Active)
		.filter_map(|s| match &s.requirement {
			StatementKind::Known(Known::Site { node, site }) => match nodes.get(*node).map(|n| n.kind) {
				Some(crate::model::NodeKind::Room(room)) => Some((room, crate::model::Room { center: site.center, radius: site.radius })),
				_ => None,
			},
			_ => None,
		})
		.collect()
}

/// Every door edge, in order.
pub fn doors(statements: &[MargenStatement]) -> Vec<((NodeId, NodeId), RspPoint, RspPoint)> {
	statements
		.iter()
		.filter_map(|s| match &s.requirement {
			StatementKind::Known(Known::Door { nodes, start, end }) => Some((*nodes, *start, *end)),
			_ => None,
		})
		.collect()
}

/// Short human-readable form, for logs.
pub fn describe_statement(kind: &StatementKind) -> String {
	match kind {
		StatementKind::Requirement(kind) => crate::model::describe_kind(kind),
		StatementKind::Known(known) => match known {
			Known::Node(node) => format!("node {:?}", node.kind),
			Known::Connection((a, b)) => format!("{a}–{b} connected"),
			Known::Approach { connection, to, angle, side } => {
				format!("{}–{} arrives at {to} at {:.0}°, winding {}", connection.0, connection.1, angle.to_degrees(), if *side > 0.0 { "ccw" } else { "cw" })
			}
			Known::Site { node, site } => format!("node {node} site ({:.1}, {:.1}) r {:.1}", site.center.x, site.center.y, site.radius),
			Known::Door { nodes, .. } => format!("door {}–{}", nodes.0, nodes.1),
			Known::Passage { rooms, waypoints, pathways, doors } => {
				format!("passage {}–{}: {} waypoints, {} pathways, {} doors", rooms.0, rooms.1, waypoints.len(), pathways.len(), doors.len())
			}
			Known::Outline(region) => format!("outline of {} corners", region.points.len()),
			Known::Region { node, region } => format!("node {node} region of {} edges", region.points.len()),
		},
	}
}

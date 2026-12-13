//! Margen's unknowns: what resolution decides, and which statements matter to each.

use crate::model::{Node, NodeKind, RoomId};
use crate::resolution::{NodeId, Statement, Unknown};
use crate::statements::{Known, StatementKind};
use crate::model::RequirementKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnknownKind {
	/// The rooms and the connections that join them.
	Topology,
	/// A connection's arrival angle and winding side.
	Approach((RoomId, RoomId)),
	/// A room's disc: radius and centre.
	Disc(RoomId),
	/// A connection's route: waypoints, legs and door edges.
	Route((RoomId, RoomId)),
	/// The world outline and the space between the other nodes.
	Space,
	/// An atom's region.
	Region(NodeId),
}

/// Whether a statement's kind matters to an unknown (scope and status are checked by the
/// resolution system).
pub fn relevant(unknown: &Unknown<UnknownKind>, statement: &Statement<StatementKind>) -> bool {
	use RequirementKind::*;
	match (unknown.kind, &statement.requirement) {
		(UnknownKind::Topology, StatementKind::Requirement(_)) => true,
		(UnknownKind::Approach(_), StatementKind::Requirement(Approach { .. })) => true,
		(UnknownKind::Disc(_), StatementKind::Requirement(SizeRange { .. } | Direction { .. } | DistanceRange { .. } | Approach { .. })) => true,
		(UnknownKind::Disc(_) | UnknownKind::Route(_), StatementKind::Known(Known::Connection(_) | Known::Approach { .. })) => true,
		(UnknownKind::Space, StatementKind::Known(Known::Site { .. } | Known::Door { .. })) => true,
		_ => false,
	}
}

/// An unknown in words. Atoms are named by what they belong to, from the world's nodes.
pub fn describe_unknown(nodes: &[Node], kind: &UnknownKind) -> String {
	match kind {
		UnknownKind::Topology => "topology".into(),
		UnknownKind::Approach((a, b)) => format!("approach {a}–{b}"),
		UnknownKind::Disc(r) => format!("disc of room {r}"),
		UnknownKind::Route((a, b)) => format!("route {a}–{b}"),
		UnknownKind::Space => "space".into(),
		UnknownKind::Region(n) => format!("region of {}", atom_name(nodes, *n)),
	}
}

fn atom_name(nodes: &[Node], node: NodeId) -> String {
	let parent = |n: &Node| n.parent.and_then(|p| nodes.get(p)).map(|p| p.kind);
	match nodes.get(node) {
		Some(Node { kind: NodeKind::Room(r), .. }) => format!("room {r}"),
		Some(Node { kind: NodeKind::Waypoint((a, b), k), .. }) => format!("waypoint {a}–{b} #{k}"),
		Some(n @ Node { kind: NodeKind::Atom, .. }) => match parent(n) {
			Some(NodeKind::Pathway((a, b), leg)) => format!("corridor atom {a}–{b} leg {leg}"),
			Some(NodeKind::Space) => "space atom".into(),
			_ => format!("atom {node}"),
		},
		_ => format!("node {node}"),
	}
}

/// Every question the unknown column asks, with what it decides and when it is asked.
pub fn unknowns_key() -> Vec<(String, String)> {
	[
		("topology", "How many rooms are there, and which connections join them so every room is reachable? Asked first: every requirement is in force (or dropped by a conflict) by then."),
		("approach *a*–*b*", "At what angle does the a–b path arrive at room b, and which way does it wind round b? Asked for a connection with an approach requirement."),
		("disc of room *r*", "How large is room r, and where is it? The highest-priority room is asked first; every other room waits for a neighbour's disc and its connections' approaches."),
		("route *a*–*b*", "Which way does the a–b connection run: through which waypoints, corridor atoms and door edges? Waits for both rooms' discs and the connection's approach."),
		("space", "Where is the world's edge, and what fills the space between rooms and passages? Waits for every disc and route."),
		("region of *atom*", "What shape is this atom's cell in the tiling? Asked by the space decision for every atom: a room, a waypoint, a corridor atom of a connection's leg, or a space atom."),
	]
	.into_iter()
	.map(|(a, b)| (a.to_string(), b.to_string()))
	.collect()
}

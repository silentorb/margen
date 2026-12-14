//! Margen's unknowns: what resolution decides, and which statements matter to each.

use crate::model::{RequirementKind, RoomId, World};
use crate::statements::{Known, StatementKind};
use margen_resolution::{Statement, Unknown};
use margen_rsp_generation::RspClaimOwner;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnknownKind {
	/// The rooms and the connections that join them.
	Topology,
	/// A connection's arrival angle and winding side.
	Approach((RoomId, RoomId)),
	/// The split form of every node of a level (RSP's level, remaining splits).
	Forms(i32),
	/// A node's split: its pattern's rotation, children, exits and sibling edges.
	Split(usize),
	/// A node's links to its placed neighbours: the orientation and distance of each, which
	/// place it. For a design room with a depth, they freeze its connections' directions; for a
	/// leaf, they give its position.
	Links(RoomId),
	/// A connection's route: waypoint nodes, legs, corridor atoms and door edges.
	Route((RoomId, RoomId)),
	/// The world outline and the space between the nodes and corridors.
	Space,
	/// An atom's region (by atom index: nodes, then corridor atoms, then space atoms).
	Region(usize),
}

/// Whether a statement's kind matters to an unknown (scope and status are checked by the
/// resolution system).
pub fn relevant(unknown: &Unknown<UnknownKind>, statement: &Statement<StatementKind>) -> bool {
	use RequirementKind::*;
	match (unknown.kind, &statement.requirement) {
		(UnknownKind::Topology, StatementKind::Requirement(_)) => true,
		(UnknownKind::Approach(_), StatementKind::Requirement(Approach { .. })) => true,
		(UnknownKind::Links(_), StatementKind::Requirement(Direction { .. } | MinimumDistance { .. } | Approach { .. } | Separation { .. })) => true,
		(UnknownKind::Links(_) | UnknownKind::Route(_), StatementKind::Known(Known::Connection(_) | Known::Approach { .. })) => true,
		(UnknownKind::Space, StatementKind::Known(Known::Position { .. } | Known::CorridorAtom { .. } | Known::Door { .. })) => true,
		_ => false,
	}
}

/// An unknown in words. Atoms are named by their owner in the finished world.
pub fn describe_unknown(world: &World, kind: &UnknownKind) -> String {
	match kind {
		UnknownKind::Topology => "topology".into(),
		UnknownKind::Approach((a, b)) => format!("approach {a}–{b}"),
		UnknownKind::Forms(level) => format!("forms of level {level}"),
		UnknownKind::Split(n) => format!("split of node {n}"),
		UnknownKind::Links(r) if world.history.graphs.len() > 1 && *r < world.rooms => format!("links of design room {r}"),
		UnknownKind::Links(r) if world.history.graphs.len() > 1 => format!("links of leaf {r} (room {})", world.design_room(margen_rsp::RspNodeId(*r as u32))),
		UnknownKind::Links(r) => format!("links of room {r}"),
		UnknownKind::Route((a, b)) => format!("route {a}–{b}"),
		UnknownKind::Space => "space".into(),
		UnknownKind::Region(atom) => format!("region of {}", atom_name(world, *atom)),
	}
}

fn atom_name(world: &World, atom: usize) -> String {
	match world.claims.claims.get(atom).map(|c| c.owner) {
		Some(RspClaimOwner::Node(id)) => match world.connections.iter().find(|c| c.waypoints.contains(&id)) {
			Some(c) => format!("waypoint node {} of {}–{}", id.0, c.rooms.0, c.rooms.1),
			None if world.history.graphs.len() > 1 => format!("leaf {} (room {})", id.0, world.design_room(id)),
			None => format!("room {}", id.0),
		},
		Some(RspClaimOwner::Route { connection: leg }) => {
			let graph = world.graph();
			let c = graph.constraints[leg];
			format!("corridor atom of leg {}–{}", c.reference.0, c.subject.0)
		}
		Some(RspClaimOwner::Design) => "space atom".into(),
		_ => format!("atom {atom}"),
	}
}

/// Every question the unknown column asks, with what it decides and when it is asked.
pub fn unknowns_key() -> Vec<(String, String)> {
	[
		("topology", "How many rooms are there, and which connections join them so every room is reachable? Asked first: every requirement is in force (or dropped by a conflict) by then."),
		("approach *a*–*b*", "At what angle does the a–b path arrive at room b, and which way does it wind round b? Asked for a connection with an approach requirement."),
		("links of room *r*", "In which direction and how far is room r from each placed neighbour? That places it. The highest-priority room is asked first (and sits at the origin); every other room waits for a neighbour's links and its connections' approaches."),
		("links of design room *r*", "With a depth: in which direction is design room r from each placed neighbour? That freezes its connections' directions for every level below; the distances are provisional. Asked as for rooms."),
		("forms of level *L*", "Which pattern does each node of level L split into: binary, ternary open or ternary closed? Asked when the level above is complete (the design level first)."),
		("split of node *n*", "How is node n's pattern turned, which child takes each of its connections, which side a ternary open split leaves out, and which way its sibling edges run? Waits for its level's forms and, at the design level, for its own and its neighbours' links."),
		("links of leaf *n* (room *r*)", "In which direction and how far is leaf n from each placed neighbour, keeping every edge near its frozen direction? That places it. Asked once every level is split: the highest-priority leaf first, every other after a neighbour."),
		("route *a*–*b*", "Which way does the a–b connection run: through which waypoint nodes, and with which legs, corridor atoms and door edges? Waits for both rooms' links and the connection's approach."),
		("space", "Where is the world's edge, and what fills the space between nodes and corridors? Waits for every room's links and every route."),
		("region of *atom*", "What shape is this atom's cell in the tiling? Asked by the space decision for every atom: a room, a waypoint node, a corridor atom of a leg, or a space atom."),
	]
	.into_iter()
	.map(|(a, b)| (a.to_string(), b.to_string()))
	.collect()
}

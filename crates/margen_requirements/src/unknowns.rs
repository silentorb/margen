//! Margen's unknowns: what resolution decides, and which statements matter to each.

use crate::model::RoomId;
use crate::resolution::{NodeId, Statement, StatementId, Unknown};
use crate::statements::{Known, StatementKind};
use crate::model::RequirementKind;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum UnknownKind {
	/// Whether a given requirement comes into force or is dropped.
	Admission(StatementId),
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
		(UnknownKind::Admission(_) | UnknownKind::Topology, StatementKind::Requirement(_)) => true,
		(UnknownKind::Approach(_), StatementKind::Requirement(Approach { .. })) => true,
		(UnknownKind::Disc(_), StatementKind::Requirement(SizeRange { .. } | Direction { .. } | DistanceRange { .. } | Approach { .. })) => true,
		(UnknownKind::Disc(_) | UnknownKind::Route(_), StatementKind::Known(Known::Connection(_) | Known::Approach { .. })) => true,
		(UnknownKind::Space, StatementKind::Known(Known::Site { .. } | Known::Door { .. })) => true,
		_ => false,
	}
}

pub fn describe_unknown(kind: &UnknownKind) -> String {
	match kind {
		UnknownKind::Admission(s) => format!("admission of {s}"),
		UnknownKind::Topology => "topology".into(),
		UnknownKind::Approach((a, b)) => format!("approach {a}–{b}"),
		UnknownKind::Disc(r) => format!("disc of room {r}"),
		UnknownKind::Route((a, b)) => format!("route {a}–{b}"),
		UnknownKind::Space => "space".into(),
		UnknownKind::Region(n) => format!("region of node {n}"),
	}
}

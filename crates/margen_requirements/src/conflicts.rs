//! Requirements entering: each comes into force unless it conflicts with what is already in
//! force. Requirements enter highest priority first, so in a conflict the lower-priority side is
//! dropped. Essential requirements are never dropped: a requirement that conflicts with one is.
//! Dropping is the exception; every requirement is meant to be fulfilled.

use std::collections::BTreeSet;

use crate::model::{angle_difference, pair, requirement_rooms, RequirementKind};
use margen_resolution::{capped_priority, Conflict, Outcome, Scope, State, Statement, StatementId, Status, Unknown};
use crate::solvers::Context;
use crate::route::approach_distance;
use crate::statements::{directions_between, room_node, view, StatementKind, View};
use crate::unknowns::UnknownKind;

type MargenState = State<StatementKind, UnknownKind>;
type MargenOutcome = Outcome<StatementKind, UnknownKind>;

/// Requirement `s` enters: in force (an approach also adds the minimum distance its winding
/// needs, as a requirement localized to its rooms, and posts its approach question), or dropped
/// by a conflict.
pub fn enter(s: StatementId, state: &MargenState, context: &mut Context) -> Result<MargenOutcome, Conflict> {
	let StatementKind::Requirement(kind) = &state.statements[s].requirement else {
		return Ok(Outcome::default());
	};
	let in_force = view(&state.statements, &BTreeSet::new());
	let conflict = match kind {
		RequirementKind::RoomCount(n) => conflict_count(*n, &in_force),
		RequirementKind::Connected(..) | RequirementKind::Chain(_) | RequirementKind::Loop(_) => rooms_beyond_count(kind, &in_force),
		RequirementKind::Direction { .. } => conflict_direction(kind, &in_force),
		RequirementKind::MinimumDistance { .. } => rooms_beyond_count(kind, &in_force),
		RequirementKind::Approach { .. } => return enter_approach(s, state, context),
	};
	match conflict {
		Some(conflict) => Err(conflict),
		None => Ok(Outcome::default()),
	}
}

/// Rooms a requirement refers to must fit a required room count.
fn rooms_beyond_count(kind: &RequirementKind, view: &View) -> Option<Conflict> {
	let count = view.count?;
	requirement_rooms(kind).into_iter().find(|r| *r >= count).map(|room| format!("room {room} exceeds the required {count} rooms"))
}

fn conflict_count(n: usize, view: &View) -> Option<Conflict> {
	if n == 0 {
		Some("a world has at least one room (essential)".into())
	} else if let Some(count) = view.count.filter(|count| *count != n) {
		Some(format!("{count} rooms are already required"))
	} else if n < view.rooms {
		Some(format!("{} rooms are already required", view.rooms))
	} else {
		None
	}
}

fn conflict_direction(kind: &RequirementKind, view: &View) -> Option<Conflict> {
	let RequirementKind::Direction { from, to, angle, tolerance } = kind else { unreachable!() };
	rooms_beyond_count(kind, view).or_else(|| {
		directions_between(view, *from, *to)
			.into_iter()
			.find(|(other, other_tolerance, _)| angle_difference(*angle, *other).abs() > tolerance + other_tolerance)
			.map(|(_, _, source)| format!("requirement [{source}] already sets an incompatible direction"))
	})
}

/// An approach conflicts with another approach on its connection. In force, it adds the minimum
/// distance its winding needs and posts its approach question.
fn enter_approach(s: StatementId, state: &MargenState, context: &Context) -> Result<MargenOutcome, Conflict> {
	let statements = &state.statements;
	let Some(StatementKind::Requirement(RequirementKind::Connected(a, b))) = statements[s].parent.map(|p| &statements[p].requirement) else {
		return Err("an approach refines a connection".into());
	};
	let (a, b) = (*a, *b);
	let other = statements.iter().enumerate().find(|(other, statement)| {
		*other != s
			&& statement.status == Status::Active
			&& matches!(statement.requirement, StatementKind::Requirement(RequirementKind::Approach { .. }))
			&& statement.parent.is_some_and(|p| matches!(statements[p].requirement, StatementKind::Requirement(RequirementKind::Connected(x, y)) if pair(x, y) == pair(a, b)))
	});
	if let Some((other, _)) = other {
		return Err(format!("requirement [{other}] already sets the {a}–{b} approach"));
	}
	let priority = capped_priority(statements, s);
	let gap = Statement {
		requirement: StatementKind::Requirement(RequirementKind::MinimumDistance { a, b, min: approach_distance(context.config) }),
		priority,
		origin: margen_resolution::Origin::Entered(s),
		parent: Some(s),
		scope: statements[s].scope.clone(),
		status: Status::Active,
	};
	let scope = Scope::Nodes(vec![room_node(a), room_node(b)]);
	Ok(Outcome { statements: vec![gap], unknowns: vec![Unknown { kind: UnknownKind::Approach(pair(a, b)), priority, scope, prerequisites: Vec::new() }], ..Outcome::default() })
}

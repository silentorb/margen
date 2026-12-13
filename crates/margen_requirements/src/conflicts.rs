//! Requirements entering: each comes into force unless it conflicts with what is already in
//! force. Requirements enter highest priority first, so in a conflict the lower-priority side is
//! dropped. Essential requirements are never dropped: a requirement that conflicts with one is.
//! Dropping is the exception; every requirement is meant to be fulfilled.

use std::collections::BTreeSet;

use crate::model::{angle_difference, pair, requirement_rooms, RequirementKind, RequirementsConfig};
use crate::resolution::{capped_priority, Conflict, Outcome, Scope, State, Statement, StatementId, Status, Unknown};
use crate::solvers::Context;
use crate::statements::{directions_between, room_node, required_gap, required_radius, view, StatementKind, View};
use crate::unknowns::UnknownKind;

type MargenState = State<StatementKind, UnknownKind>;
type MargenOutcome = Outcome<StatementKind, UnknownKind>;

/// Requirement `s` enters: in force (an approach also adds the gap its winding needs, as a
/// requirement localized to its rooms, and posts its approach question), or dropped by a
/// conflict.
pub fn enter(s: StatementId, state: &MargenState, context: &mut Context) -> Result<MargenOutcome, Conflict> {
	let StatementKind::Requirement(kind) = &state.statements[s].requirement else {
		return Ok(Outcome::default());
	};
	let in_force = view(&state.statements, &BTreeSet::new());
	let conflict = match kind {
		RequirementKind::RoomCount(n) => conflict_count(*n, &in_force),
		RequirementKind::Connected(..) | RequirementKind::Chain(_) | RequirementKind::Loop(_) => rooms_beyond_count(kind, &in_force),
		RequirementKind::Direction { .. } => conflict_direction(kind, &in_force),
		RequirementKind::SizeRange { .. } => conflict_size(kind, &in_force, context.config),
		RequirementKind::DistanceRange { .. } => conflict_distance(kind, &in_force),
		RequirementKind::Approach { .. } => return enter_approach(s, state, &in_force, context.config),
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

fn conflict_size(kind: &RequirementKind, view: &View, config: &RequirementsConfig) -> Option<Conflict> {
	let RequirementKind::SizeRange { room, min, max } = kind else { unreachable!() };
	rooms_beyond_count(kind, view).or_else(|| {
		if *max < config.min_radius {
			return Some(format!("below the minimum radius {} m (essential)", config.min_radius));
		}
		match required_radius(view, *room, config) {
			Some((lo, hi)) if lo.max(*min) > hi.min(*max) => Some(format!("room {room} is already sized {lo}–{hi} m")),
			_ => None,
		}
	})
}

fn conflict_distance(kind: &RequirementKind, view: &View) -> Option<Conflict> {
	let RequirementKind::DistanceRange { a, b, min, max } = kind else { unreachable!() };
	rooms_beyond_count(kind, view).or_else(|| {
		if *max < 0.0 {
			return Some("rooms may not overlap (essential)".into());
		}
		match required_gap(view, *a, *b) {
			Some((lo, hi)) if lo.max(*min) > hi.min(*max) => Some(format!("the {a}–{b} gap is already {lo}–{hi} m")),
			_ => None,
		}
	})
}

/// The gap an approach needs between its rooms: the winding's waypoint discs and their orbit,
/// plus the clearance.
pub fn approach_gap(config: &crate::model::RequirementsConfig) -> (f64, f64) {
	let need = config.waypoint_orbit_gap + 2.0 * config.waypoint_radius + config.clearance;
	(need, need + (config.default_gap.1 - config.default_gap.0))
}

/// An approach conflicts with another approach on its connection, or with a gap that can't fit
/// the winding. In force, it adds that gap and posts its approach question.
fn enter_approach(s: StatementId, state: &MargenState, view: &View, config: &RequirementsConfig) -> Result<MargenOutcome, Conflict> {
	let statements = &state.statements;
	let Some(StatementKind::Requirement(RequirementKind::Connected(a, b))) = statements[s].parent.map(|p| &statements[p].requirement) else {
		return Err("an approach refines a connection".into());
	};
	let (a, b) = (*a, *b);
	let (min, max) = approach_gap(config);
	let other = statements.iter().enumerate().find(|(other, statement)| {
		*other != s
			&& statement.status == Status::Active
			&& matches!(statement.requirement, StatementKind::Requirement(RequirementKind::Approach { .. }))
			&& statement.parent.is_some_and(|p| matches!(statements[p].requirement, StatementKind::Requirement(RequirementKind::Connected(x, y)) if pair(x, y) == pair(a, b)))
	});
	if let Some((other, _)) = other {
		return Err(format!("requirement [{other}] already sets the {a}–{b} approach"));
	}
	if let Some((lo, hi)) = required_gap(view, a, b).filter(|(lo, hi)| lo.max(min) > hi.min(max)) {
		return Err(format!("the {a}–{b} gap is already {lo}–{hi} m, and winding needs {min} m"));
	}
	let priority = capped_priority(statements, s);
	let gap = Statement {
		requirement: StatementKind::Requirement(RequirementKind::DistanceRange { a, b, min, max }),
		priority,
		origin: crate::resolution::Origin::Entered(s),
		parent: Some(s),
		scope: statements[s].scope.clone(),
		status: Status::Active,
	};
	let scope = Scope::Nodes(vec![room_node(a), room_node(b)]);
	Ok(Outcome { statements: vec![gap], unknowns: vec![Unknown { kind: UnknownKind::Approach(pair(a, b)), priority, scope, prerequisites: Vec::new() }], ..Outcome::default() })
}

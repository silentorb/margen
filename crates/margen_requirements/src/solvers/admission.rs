//! Admission: whether a given requirement comes into force, one solver per requirement family.
//! Higher priorities are admitted first, so the lower-priority side of a conflict gives way.
//! Essential requirements are never dropped: a requirement that contradicts one is.

use std::collections::BTreeSet;

use super::{admission_of, Context, Decision, MargenTask};
use crate::model::{angle_difference, requirement_rooms, RequirementKind};
use crate::resolution::Status;
use crate::statements::{directions_between, required_gap, required_radius, view, StatementKind, View};

fn kind<'a>(task: &'a MargenTask) -> Option<&'a RequirementKind> {
	let s = admission_of(task)?;
	if task.state.statements[s].status != Status::Pending {
		return None;
	}
	match &task.state.statements[s].requirement {
		StatementKind::Requirement(kind) => Some(kind),
		_ => None,
	}
}

pub fn applies_dropped(task: &MargenTask) -> bool {
	admission_of(task).is_some_and(|s| matches!(task.state.statements[s].status, Status::Dropped(_)))
}

pub fn applies_count(task: &MargenTask) -> bool {
	matches!(kind(task), Some(RequirementKind::RoomCount(_)))
}

pub fn applies_connection(task: &MargenTask) -> bool {
	matches!(kind(task), Some(RequirementKind::Connected(..) | RequirementKind::Chain(_) | RequirementKind::Loop(_)))
}

pub fn applies_direction(task: &MargenTask) -> bool {
	matches!(kind(task), Some(RequirementKind::Direction { .. }))
}

pub fn applies_size(task: &MargenTask) -> bool {
	matches!(kind(task), Some(RequirementKind::SizeRange { .. }))
}

pub fn applies_distance(task: &MargenTask) -> bool {
	matches!(kind(task), Some(RequirementKind::DistanceRange { .. }))
}

pub fn applies_approach(task: &MargenTask) -> bool {
	matches!(kind(task), Some(RequirementKind::Approach { .. }))
}

/// The requirements in force.
fn in_force(task: &MargenTask) -> View {
	view(&task.state.statements, &BTreeSet::new())
}

/// Rooms a requirement refers to must fit a required room count.
fn rooms_fit(kind: &RequirementKind, view: &View) -> Result<(), String> {
	if let Some(count) = view.count {
		if let Some(room) = requirement_rooms(kind).into_iter().find(|r| *r >= count) {
			return Err(format!("room {room} exceeds the required {count} rooms"));
		}
	}
	Ok(())
}

fn decide(result: Result<(), String>) -> Result<Decision, String> {
	Ok(match result {
		Ok(()) => Decision::Admit,
		Err(reason) => Decision::Reject(reason),
	})
}

pub fn solve_count(task: &MargenTask, _: &mut Context) -> Result<Decision, String> {
	let Some(RequirementKind::RoomCount(n)) = kind(task) else { unreachable!() };
	let view = in_force(task);
	decide(if *n == 0 {
		Err("a world has at least one room (essential)".into())
	} else if view.count.is_some_and(|count| count != *n) {
		Err(format!("{} rooms are already required", view.count.unwrap()))
	} else if *n < view.rooms {
		Err(format!("{} rooms are already required", view.rooms))
	} else {
		Ok(())
	})
}

pub fn solve_connection(task: &MargenTask, _: &mut Context) -> Result<Decision, String> {
	decide(rooms_fit(kind(task).unwrap(), &in_force(task)))
}

pub fn solve_direction(task: &MargenTask, _: &mut Context) -> Result<Decision, String> {
	let kind = kind(task).unwrap();
	let RequirementKind::Direction { from, to, angle, tolerance } = kind else { unreachable!() };
	let view = in_force(task);
	decide(rooms_fit(kind, &view).and_then(|()| {
		match directions_between(&view, *from, *to).into_iter().find(|(other, other_tolerance, _)| angle_difference(*angle, *other).abs() > tolerance + other_tolerance) {
			Some((_, _, source)) => Err(format!("requirement {source} already sets an incompatible direction")),
			None => Ok(()),
		}
	}))
}

pub fn solve_size(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let kind = kind(task).unwrap();
	let RequirementKind::SizeRange { room, min, max } = kind else { unreachable!() };
	let view = in_force(task);
	decide(rooms_fit(kind, &view).and_then(|()| {
		if *max < context.config.min_radius {
			return Err(format!("below the minimum radius {} m (essential)", context.config.min_radius));
		}
		match required_radius(&view, *room, context.config) {
			Some((lo, hi)) if lo.max(*min) > hi.min(*max) => Err(format!("room {room} is already sized {lo}–{hi} m")),
			_ => Ok(()),
		}
	}))
}

pub fn solve_distance(task: &MargenTask, _: &mut Context) -> Result<Decision, String> {
	let kind = kind(task).unwrap();
	let RequirementKind::DistanceRange { a, b, min, max } = kind else { unreachable!() };
	let view = in_force(task);
	decide(rooms_fit(kind, &view).and_then(|()| {
		if *max < 0.0 {
			return Err("rooms may not overlap (essential)".into());
		}
		match required_gap(&view, *a, *b) {
			Some((lo, hi)) if lo.max(*min) > hi.min(*max) => Err(format!("the {a}–{b} gap is already {lo}–{hi} m")),
			_ => Ok(()),
		}
	}))
}

/// The gap an approach needs between its rooms: the winding's waypoint discs and their orbit,
/// plus the clearance.
pub fn approach_gap(config: &crate::model::RequirementsConfig) -> (f64, f64) {
	let need = config.waypoint_orbit_gap + 2.0 * config.waypoint_radius + config.clearance;
	(need, need + (config.default_gap.1 - config.default_gap.0))
}

pub fn solve_approach(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let s = admission_of(task).unwrap();
	let statements = &task.state.statements;
	let Some(StatementKind::Requirement(RequirementKind::Connected(a, b))) = statements[s].parent.map(|p| &statements[p].requirement) else {
		return decide(Err("an approach refines a connection".into()));
	};
	let view = in_force(task);
	let (min, max) = approach_gap(context.config);
	let other = statements.iter().enumerate().find(|(other, statement)| {
		*other != s
			&& statement.status == Status::Active
			&& matches!(statement.requirement, StatementKind::Requirement(RequirementKind::Approach { .. }))
			&& statement.parent.is_some_and(|p| statements[p].requirement == StatementKind::Requirement(RequirementKind::Connected(*a, *b)) || statements[p].requirement == StatementKind::Requirement(RequirementKind::Connected(*b, *a)))
	});
	decide(if let Some((other, _)) = other {
		Err(format!("requirement {other} already sets the {a}–{b} approach"))
	} else {
		match required_gap(&view, *a, *b) {
			Some((lo, hi)) if lo.max(min) > hi.min(max) => Err(format!("the {a}–{b} gap is already {lo}–{hi} m, and winding needs {min} m")),
			_ => Ok(()),
		}
	})
}

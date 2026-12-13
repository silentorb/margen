//! Placement: a room's disc (radius and centre) from the requirements in force.
//!
//! Provisional (inventoried in `docs/fallbacks.md`): candidates come from a fixed set of
//! directions and gaps rather than from the exact feasible region, and a placement with no
//! candidate drops the lowest-priority given requirement constraining it and recomputes.
//! Candidates must also leave every passage realizable (`realization_fits`: doors fit), which
//! reads the shared route geometry, not the route solvers.

use std::collections::BTreeSet;
use std::f64::consts::PI;

use margen_rsp::{length_point, RspPoint};
use mythic_dice::Dice;

use super::{Context, Decision, MargenTask};
use crate::model::{RequirementKind, RequirementsConfig, Room, RoomId};
use crate::placement::{is_valid, Placed};
use crate::resolution::{capped_priority, Origin, StatementId};
use crate::statements::{directions_between, gap_range, is_connected, placed_rooms, radius_range, view, StatementKind, View};
use crate::unknowns::UnknownKind;

const EPSILON: f64 = 1e-6;

pub fn applies(task: &MargenTask) -> bool {
	matches!(task.unknown.kind, UnknownKind::Disc(_))
}

pub fn solve(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let UnknownKind::Disc(room) = task.unknown.kind else { unreachable!() };
	let placed: Placed = placed_rooms(&task.state.statements);
	let config = context.config;
	let mut excluded = BTreeSet::new();
	let mut dropped = Vec::new();
	loop {
		let view = view(&task.state.statements, &excluded);
		let (lo, hi) = radius_range(&view, room, config);
		let radius = uniform(&mut context.dice, lo, hi);
		let candidates = candidates(room, radius, &placed, &view, config, &mut context.dice);
		let valid: Vec<RspPoint> = candidates.into_iter().filter(|p| is_valid(room, Room { center: *p, radius }, &placed, &view, config)).collect();
		if !valid.is_empty() {
			let center = context.dice.from_slice(&valid);
			return Ok(Decision::Disc { room, disc: Room { center, radius }, dropped });
		}
		let Some(weakest) = weakest_constraint(task, room, &placed, &excluded) else {
			return Err(format!("no placement for room {room}"));
		};
		excluded.insert(weakest);
		dropped.push((weakest, format!("no placement for room {room}")));
	}
}

fn uniform(dice: &mut Dice, lo: f64, hi: f64) -> f64 {
	if hi <= lo {
		lo
	} else {
		lo + (hi - lo) * dice.get_float(1.0) as f64
	}
}

/// Positions to test: around the first placed neighbour, or (with two placed neighbours) at
/// the intersections of the circles their gap ranges allow.
fn candidates(room: RoomId, radius: f64, placed: &Placed, view: &View, config: &RequirementsConfig, dice: &mut Dice) -> Vec<RspPoint> {
	if placed.is_empty() {
		return vec![RspPoint::new(0.0, 0.0)];
	}
	let neighbours: Vec<&(RoomId, Room)> = placed.iter().filter(|(other, _)| is_connected(view, room, *other)).collect();
	let Some((anchor_id, anchor)) = neighbours.first().copied() else {
		return Vec::new();
	};
	let anchor_gaps = gap_values(gap_range(view, room, *anchor_id, config), config);
	if let Some((second_id, second)) = neighbours.get(1).copied() {
		let second_gaps = gap_values(gap_range(view, room, *second_id, config), config);
		let mut points = Vec::new();
		for g1 in &anchor_gaps {
			for g2 in &second_gaps {
				points.extend(circle_intersections(anchor.center, anchor.radius + radius + g1, second.center, second.radius + radius + g2));
			}
		}
		return points;
	}
	let mut points = Vec::new();
	for angle in direction_values(*anchor_id, room, view, config, dice) {
		let unit = RspPoint::new(angle.cos(), angle.sin());
		for gap in &anchor_gaps {
			points.push(anchor.center + unit * (anchor.radius + radius + gap));
		}
	}
	points
}

fn gap_values((lo, hi): (f64, f64), config: &RequirementsConfig) -> Vec<f64> {
	let count = config.gap_candidates.max(1);
	if hi <= lo || count == 1 {
		return vec![lo];
	}
	(0..count).map(|i| lo + (hi - lo) * i as f64 / (count - 1) as f64).collect()
}

/// Directions from `from` to `room`: spread over the first direction constraint's sector, or
/// over a full turn from a random phase.
fn direction_values(from: RoomId, room: RoomId, view: &View, config: &RequirementsConfig, dice: &mut Dice) -> Vec<f64> {
	let step = 2.0 * PI / config.direction_candidates.max(1) as f64;
	match directions_between(view, from, room).first() {
		Some((angle, tolerance, _)) => {
			let count = ((2.0 * tolerance / step).ceil() as usize).max(2) + 1;
			(0..count).map(|i| angle - tolerance + 2.0 * tolerance * i as f64 / (count - 1) as f64).collect()
		}
		None => {
			let phase = dice.get_float(1.0) as f64 * step;
			(0..config.direction_candidates.max(1)).map(|i| phase + step * i as f64).collect()
		}
	}
}

fn circle_intersections(c1: RspPoint, r1: f64, c2: RspPoint, r2: f64) -> Vec<RspPoint> {
	let delta = c2 - c1;
	let d = length_point(delta);
	if d < EPSILON || d > r1 + r2 || d < (r1 - r2).abs() {
		return Vec::new();
	}
	let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
	let h = (r1 * r1 - a * a).max(0.0).sqrt();
	let unit = delta * (1.0 / d);
	let normal = RspPoint::new(-unit.y, unit.x);
	let base = c1 + unit * a;
	vec![base + normal * h, base - normal * h]
}

/// The lowest-priority given requirement constraining this placement, among the room's relevant
/// requirements: its sizes, and directions, distances and approaches between it and placed rooms.
/// Ties drop the later requirement. Priorities are capped by parents.
fn weakest_constraint(task: &MargenTask, room: RoomId, placed: &Placed, excluded: &BTreeSet<StatementId>) -> Option<StatementId> {
	let statements = &task.state.statements;
	let placed_ids: Vec<RoomId> = placed.iter().map(|(id, _)| *id).collect();
	let involves = |a: RoomId, b: RoomId| (a == room && placed_ids.contains(&b)) || (b == room && placed_ids.contains(&a));
	task.relevant
		.iter()
		.copied()
		.filter(|s| matches!(statements[*s].origin, Origin::Given(_)) && !excluded.contains(s))
		.filter(|s| match &statements[*s].requirement {
			StatementKind::Requirement(RequirementKind::SizeRange { room: sized, .. }) => *sized == room,
			StatementKind::Requirement(RequirementKind::Direction { from, to, .. }) => involves(*from, *to),
			StatementKind::Requirement(RequirementKind::DistanceRange { a, b, .. }) => involves(*a, *b),
			StatementKind::Requirement(RequirementKind::Approach { .. }) => match statements[*s].parent.map(|p| &statements[p].requirement) {
				Some(StatementKind::Requirement(RequirementKind::Connected(a, b))) => involves(*a, *b),
				_ => false,
			},
			_ => false,
		})
		.min_by(|a, b| capped_priority(statements, *a).total_cmp(&capped_priority(statements, *b)).then(b.cmp(a)))
}

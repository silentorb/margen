//! Forces: a room's links to its placed neighbours, by RSP's forces rule. Each link takes the
//! shortest distance every requirement in force allows: the minimum distance, or a configured
//! minimum, or more when a route or a door needs it. The orientation comes from a direction
//! requirement where one applies, otherwise from the seed among the directions that reach that
//! shortest distance. The links place the room.
//!
//! Provisional (inventoried in `docs/fallbacks.md`): candidates come from a fixed set of
//! directions and distance steps rather than from the exact feasible region, and a room with no
//! candidate drops the lowest-priority given requirement constraining it and tries again.
//! Candidates must also leave every passage realizable (`realization_fits`: doors fit), which
//! reads the shared route geometry, not the route solvers.

use std::collections::BTreeSet;
use std::f64::consts::PI;

use margen_rsp::{length_point, RspPoint};
use mythic_dice::Dice;

use super::{Context, Decision, MargenTask};
use crate::hierarchy::{ancestry, carriers, depth, leaf_view, parents};
use crate::model::{pair, RequirementKind, RequirementsConfig, RoomId};
use crate::placement::{is_valid, Placed};
use crate::statements::{directions_between, is_connected, minimum_distance, nodes, placed, view, StatementKind, View};
use crate::unknowns::UnknownKind;
use margen_resolution::{capped_priority, Origin, StatementId};

const EPSILON: f64 = 1e-6;

/// A decided link: `to` lies at `angle` from `from`, `distance` away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Link {
	pub from: RoomId,
	pub angle: f64,
	pub distance: f64,
}

pub fn applies(task: &MargenTask) -> bool {
	matches!(task.unknown.kind, UnknownKind::Links(_))
}

/// A node's links, at its level: a design room with a depth decides only directions (and a
/// provisional position), among the design rooms; a leaf (or a room without a depth) its
/// position among the leaves, keeping routes, doors and every frozen direction.
pub fn solve(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let UnknownKind::Links(room) = task.unknown.kind else { unreachable!() };
	let statements = &task.state.statements;
	let level = nodes(statements).iter().find(|n| n.id.0 as usize == room).map_or(0, |n| n.level);
	let leaf = level == 0;
	let placed: Placed = placed(statements, level);
	let config = context.config;
	let mut excluded = BTreeSet::new();
	let mut dropped = Vec::new();
	loop {
		let view = if leaf { leaf_view(statements, &excluded, config) } else { view(statements, &excluded) };
		if let Some(point) = shortest(room, &placed, &view, leaf, config, &mut context.dice) {
			let links = placed
				.iter()
				.filter(|(other, _)| is_connected(&view, room, *other))
				.map(|(other, p)| {
					let delta = point - *p;
					Link { from: *other, angle: delta.y.atan2(delta.x), distance: length_point(delta) }
				})
				.collect();
			return Ok(Decision::Links { room, position: point, links, dropped });
		}
		let Some(weakest) = weakest_constraint(task, room, &placed, &excluded, leaf) else {
			return Err(format!("no links for room {room}"));
		};
		excluded.insert(weakest);
		dropped.push((weakest, format!("no links for room {room}")));
	}
}

/// The room's position at the shortest links that keep every requirement: the origin for the
/// first room; around one placed neighbour, the smallest distance any direction allows; between
/// two, the smallest sum of the two distances.
fn shortest(room: RoomId, placed: &Placed, view: &View, realized: bool, config: &RequirementsConfig, dice: &mut Dice) -> Option<RspPoint> {
	if placed.is_empty() {
		return Some(RspPoint::new(0.0, 0.0));
	}
	let neighbours: Vec<(RoomId, RspPoint)> = placed.iter().copied().filter(|(other, _)| is_connected(view, room, *other)).collect();
	let (anchor_id, anchor) = *neighbours.first()?;
	let step = config.distance_step;
	let valid = |p: RspPoint| is_valid(room, p, placed, view, realized, config);
	let lo = minimum_distance(view, room, anchor_id, config);
	if let Some((second_id, second)) = neighbours.get(1).copied() {
		let lo2 = minimum_distance(view, room, second_id, config);
		for total in 0..config.distance_steps * 2 {
			let mut found = Vec::new();
			for i in 0..=total {
				let (d1, d2) = (lo + step * i as f64, lo2 + step * (total - i) as f64);
				found.extend(circle_intersections(anchor, d1, second, d2).into_iter().filter(|p| valid(*p)));
			}
			if !found.is_empty() {
				return Some(dice.from_slice(&found));
			}
		}
		return None;
	}
	let directions = direction_values(anchor_id, room, view, config, dice);
	for k in 0..config.distance_steps {
		let distance = lo + step * k as f64;
		let found: Vec<RspPoint> = directions.iter().map(|angle| anchor + RspPoint::new(angle.cos(), angle.sin()) * distance).filter(|p| valid(*p)).collect();
		if !found.is_empty() {
			return Some(dice.from_slice(&found));
		}
	}
	None
}

/// Directions from `from` to `room`: spread over the first direction requirement's sector, or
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

/// The lowest-priority given requirement constraining these links, among the room's relevant
/// requirements: directions, minimum distances and approaches between it and placed rooms; or,
/// for a leaf, a separation (decided) between its subtree and a placed leaf's.
/// Ties drop the later requirement. Priorities are capped by parents.
fn weakest_constraint(task: &MargenTask, room: RoomId, placed: &Placed, excluded: &BTreeSet<StatementId>, leaf: bool) -> Option<StatementId> {
	let statements = &task.state.statements;
	let placed_ids: Vec<RoomId> = placed.iter().map(|(id, _)| *id).collect();
	// At the leaves of a hierarchy, a requirement between design rooms constrains their carrier.
	let carriers = if leaf && depth(statements) > 0 { Some(carriers(statements)) } else { None };
	let involves = |a: RoomId, b: RoomId| {
		let (a, b) = match &carriers {
			Some(carriers) => match carriers.get(&pair(a, b)) {
				Some(leaves) => *leaves,
				None => return false,
			},
			None => (a, b),
		};
		(a == room && placed_ids.contains(&b)) || (b == room && placed_ids.contains(&a))
	};
	task.relevant
		.iter()
		.copied()
		.filter(|s| (matches!(statements[*s].origin, Origin::Given(_)) || matches!(statements[*s].requirement, StatementKind::Requirement(RequirementKind::Separation { .. }))) && !excluded.contains(s))
		.filter(|s| match &statements[*s].requirement {
			StatementKind::Requirement(RequirementKind::Separation { reference, subject, .. }) => {
				let parents = parents(statements);
				let under = |n: usize, root: usize| ancestry(&parents, n).contains(&root);
				let across = |a: usize, b: usize| under(room, a) && placed_ids.iter().any(|p| under(*p, b));
				leaf && (across(*reference, *subject) || across(*subject, *reference))
			}
			StatementKind::Requirement(RequirementKind::Direction { from, to, .. }) => involves(*from, *to),
			StatementKind::Requirement(RequirementKind::MinimumDistance { a, b, .. }) => involves(*a, *b),
			StatementKind::Requirement(RequirementKind::Approach { .. }) => match statements[*s].parent.map(|p| &statements[p].requirement) {
				Some(StatementKind::Requirement(RequirementKind::Connected(a, b))) => involves(*a, *b),
				_ => false,
			},
			_ => false,
		})
		.min_by(|a, b| capped_priority(statements, *a).total_cmp(&capped_priority(statements, *b)).then(b.cmp(a)))
}

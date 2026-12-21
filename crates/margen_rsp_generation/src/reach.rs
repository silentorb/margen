//! Reach (`docs/rsp.md`, Reach): how far a node extends in each direction, as a minimum.
//!
//! Every node keeps half a gap all round, as layout always has. Beyond that it has **arms**: a
//! direction and a length in gaps. An arm either leads along one of the node's connections, which
//! then leaves the node in its intended direction as far as the arm's end, or is **free**: a
//! direction with no connection. A node's arms and connections keep at least
//! [`crate::MIN_CONNECTION_ANGLE`] apart, so it has at most six directions.
//!
//! A room's **outline** runs through its arm ends in order of direction, passing through the room's
//! own point where a connection without an arm leaves it, and where two neighbouring arms are half
//! a turn or more apart. The room's reach is that outline widened by half a gap.
//!
//! A region's arms pass to its children when it splits ([`pass_arms`]): each to the child facing
//! it, at full length, so a region always reaches at least as far as its arms.
//!
//! A room's arm along a connection is at least [`LONG_ARM`]: the connection's path starts at its
//! end, and atoms need a leg's length between that and the room's point. Reach is a minimum, so a
//! shorter one asked for is met.

use margen_rsp::RspPoint;
use std::f64::consts::{PI, TAU};

use crate::arcs::{angle_between, norm, ANGLE_EPS};
use crate::design::MIN_CONNECTION_ANGLE;

/// The shortest arm whose end a path may leave from, in gaps: the shortest leg.
pub const LONG_ARM: f64 = 1.0;

/// One arm of a node's reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspArm {
	/// Its direction from the node (radians, 0 = +x, counter-clockwise).
	pub angle: f64,
	/// How far it reaches beyond the node's point, in gaps. Always positive.
	pub length: f64,
	/// The connection it leads along, if any. While laying out it is layout's edge number; in
	/// [`crate::RspPlacement::reaches`] it is the index in the final graph's constraints.
	pub toward: Option<usize>,
}

impl RspArm {
	/// Where the arm ends, for a node at `at` with gap `gap`.
	pub fn end(&self, at: RspPoint, gap: f64) -> RspPoint {
		at + RspPoint::new(self.angle.cos(), self.angle.sin()) * (self.length * gap)
	}
}

/// How much further than half a gap a node with `arms` reaches in direction `normal` (a unit
/// vector): 0 without arms.
pub fn reach_beyond(arms: &[RspArm], normal: RspPoint, gap: f64) -> f64 {
	arms.iter().map(|arm| arm.length * gap * (arm.angle.cos() * normal.x + arm.angle.sin() * normal.y)).fold(0.0, f64::max)
}

/// A vertex of an outline: the node's own point, or the end of one of its arms (by index).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum RspOutlineVertex {
	Point,
	Arm(usize),
}

/// The outline of a node with `arms`, and connections without arms leaving in directions `bare`:
/// its vertices in order of direction (counter-clockwise), with the node's point where a bare
/// connection leaves and between two neighbouring arms half a turn or more apart. Empty without
/// arms.
pub fn outline(arms: &[RspArm], bare: &[f64]) -> Vec<RspOutlineVertex> {
	if arms.is_empty() {
		return Vec::new();
	}
	let mut spokes: Vec<(f64, RspOutlineVertex)> = arms.iter().enumerate().map(|(k, arm)| (norm(arm.angle), RspOutlineVertex::Arm(k))).collect();
	spokes.extend(bare.iter().map(|angle| (norm(*angle), RspOutlineVertex::Point)));
	spokes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
	let mut out: Vec<RspOutlineVertex> = Vec::new();
	for (k, (angle, vertex)) in spokes.iter().enumerate() {
		if out.last() != Some(vertex) {
			out.push(*vertex);
		}
		let (next, _) = spokes[(k + 1) % spokes.len()];
		let apart = if spokes.len() == 1 { TAU } else { norm(next - angle) };
		if apart >= PI - ANGLE_EPS && out.last() != Some(&RspOutlineVertex::Point) {
			out.push(RspOutlineVertex::Point);
		}
	}
	if out.len() > 1 && out.first() == out.last() {
		out.pop();
	}
	out
}

/// The outline's edges between two arm ends, each once: the edges through the node's point are
/// its arms.
pub fn outline_edges(arms: &[RspArm], bare: &[f64]) -> Vec<[RspOutlineVertex; 2]> {
	let vertices = outline(arms, bare);
	let mut out: Vec<[RspOutlineVertex; 2]> = Vec::new();
	for k in 0..vertices.len() {
		let (a, b) = (vertices[k], vertices[(k + 1) % vertices.len()]);
		let through_point = a == RspOutlineVertex::Point || b == RspOutlineVertex::Point;
		if a != b && !through_point && !out.iter().any(|e| *e == [a, b] || *e == [b, a]) {
			out.push([a, b]);
		}
	}
	out
}

/// A direction a node already has: a connection (by edge) or a free arm (by index).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Taken {
	Connection(usize),
	Free(usize),
}

/// `arm` added to a node with connections `connections` (edge, leaving direction) and arms `arms`.
/// An arm along a connection joins that connection's arm. A free arm keeps its direction where
/// that leaves [`MIN_CONNECTION_ANGLE`] to everything else; otherwise it joins the nearest
/// connection or free arm. Joining keeps the longer length.
pub(crate) fn add_arm(arms: &mut Vec<RspArm>, connections: &[(usize, f64)], arm: RspArm) {
	let join = |arms: &mut Vec<RspArm>, toward: Option<usize>, angle: f64, length: f64| match arms.iter_mut().find(|a| a.toward.is_some() && a.toward == toward) {
		Some(existing) => existing.length = existing.length.max(length),
		None => arms.push(RspArm { angle, length, toward }),
	};
	if let Some(edge) = arm.toward {
		if let Some((_, angle)) = connections.iter().find(|(e, _)| *e == edge) {
			join(arms, Some(edge), *angle, arm.length);
			return;
		}
	}
	let mut nearest: Option<(f64, Taken)> = None;
	let mut consider = |angle: f64, taken: Taken| {
		let apart = angle_between(angle, arm.angle);
		if nearest.is_none_or(|(best, _)| apart < best - ANGLE_EPS) {
			nearest = Some((apart, taken));
		}
	};
	for (edge, angle) in connections {
		consider(*angle, Taken::Connection(*edge));
	}
	for (k, a) in arms.iter().enumerate().filter(|(_, a)| a.toward.is_none()) {
		consider(a.angle, Taken::Free(k));
	}
	match nearest {
		Some((apart, taken)) if apart < MIN_CONNECTION_ANGLE - ANGLE_EPS => match taken {
			Taken::Connection(edge) => {
				let angle = connections.iter().find(|(e, _)| *e == edge).map(|(_, a)| *a).unwrap_or(arm.angle);
				join(arms, Some(edge), angle, arm.length);
			}
			Taken::Free(k) => arms[k].length = arms[k].length.max(arm.length),
		},
		_ => arms.push(RspArm { toward: None, ..arm }),
	}
}

/// The arms of a split's children from their parent's `arms`: each passes, at full length, to the
/// child facing it ([`add_arm`]): an arm along a connection to the child carrying it
/// (`carrier`), a free arm to the child whose pattern direction is nearest its own. `children`
/// gives each child's direction from the parent's anchor and its connections (edge, leaving
/// direction).
pub(crate) fn pass_arms(arms: &[RspArm], children: &[(f64, Vec<(usize, f64)>)], carrier: impl Fn(usize) -> Option<usize>) -> Vec<Vec<RspArm>> {
	let mut out = vec![Vec::new(); children.len()];
	for arm in arms {
		let child = arm.toward.and_then(&carrier).unwrap_or_else(|| {
			(0..children.len())
				.max_by(|a, b| (children[*a].0 - arm.angle).cos().total_cmp(&(children[*b].0 - arm.angle).cos()).then(b.cmp(a)))
				.expect("a split has children")
		});
		add_arm(&mut out[child], &children[child].1, *arm);
	}
	out
}

/// Free arms of `length` for a room, in the widest gaps between its directions (its connections'
/// and its arms'), sharing each gap out evenly: as many as keep [`MIN_CONNECTION_ANGLE`] to every
/// other direction, up to `wanted`. A room with no direction yet gets its first at `start`.
pub(crate) fn spread_arms(directions: &[f64], wanted: usize, length: f64, start: f64) -> Vec<RspArm> {
	let mut given: Vec<f64> = directions.iter().map(|d| norm(*d)).collect();
	let mut out = Vec::new();
	let mut wanted = wanted;
	if given.is_empty() {
		if wanted == 0 {
			return out;
		}
		given.push(norm(start));
		out.push(RspArm { angle: norm(start), length, toward: None });
		wanted -= 1;
	}
	given.sort_by(f64::total_cmp);
	let gaps: Vec<(f64, f64)> = (0..given.len())
		.map(|i| {
			let next = given.get(i + 1).copied().unwrap_or(given[0] + TAU);
			(given[i], next - given[i])
		})
		.collect();
	// One at a time, into the gap whose pieces are widest among those that still keep the angle
	// with one more.
	let mut inside = vec![0usize; gaps.len()];
	for _ in 0..wanted {
		let share = |g: usize| gaps[g].1 / (inside[g] + 1) as f64;
		let keeps = |g: &usize| gaps[*g].1 / (inside[*g] + 2) as f64 >= MIN_CONNECTION_ANGLE - ANGLE_EPS;
		match (0..gaps.len()).filter(keeps).max_by(|a, b| share(*a).total_cmp(&share(*b)).then(b.cmp(a))) {
			Some(g) => inside[g] += 1,
			None => break,
		}
	}
	for (g, (start, width)) in gaps.iter().enumerate() {
		for k in 1..=inside[g] {
			out.push(RspArm { angle: norm(start + width * k as f64 / (inside[g] + 1) as f64), length, toward: None });
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	fn free(angle: f64, length: f64) -> RspArm {
		RspArm { angle, length, toward: None }
	}

	#[test]
	fn outlines_pass_through_the_point_across_wide_gaps_and_bare_connections() {
		assert!(outline(&[], &[1.0]).is_empty());
		assert_eq!(outline(&[free(0.0, 1.0)], &[]), vec![RspOutlineVertex::Arm(0), RspOutlineVertex::Point]);
		// Two opposite arms: a hall through the point, with no edge but the arms.
		assert!(outline_edges(&[free(0.0, 1.0), free(PI, 1.0)], &[]).is_empty());
		// Three arms a third of a turn apart: a triangle, not through the point.
		let three = [free(0.0, 1.0), free(TAU / 3.0, 1.0), free(2.0 * TAU / 3.0, 1.0)];
		assert!(!outline(&three, &[]).contains(&RspOutlineVertex::Point));
		assert_eq!(outline_edges(&three, &[]).len(), 3);
		// A connection without an arm between two of them: the outline passes through the point there.
		assert_eq!(outline_edges(&three, &[TAU / 6.0]).len(), 2);
	}

	#[test]
	fn reach_beyond_is_the_furthest_arm_along_a_direction() {
		let arms = [free(0.0, 2.0), free(PI / 2.0, 1.0)];
		assert_eq!(reach_beyond(&arms, RspPoint::new(-1.0, 0.0), 1.0), 0.0);
		assert!((reach_beyond(&arms, RspPoint::new(1.0, 0.0), 1.0) - 2.0).abs() < 1e-12);
		assert!((reach_beyond(&arms, RspPoint::new(0.0, 1.0), 10.0) - 10.0).abs() < 1e-9);
	}

	#[test]
	fn arms_keep_sixty_degrees_or_join() {
		let connections = [(7, 0.0)];
		let mut arms = Vec::new();
		add_arm(&mut arms, &connections, free(0.5, 2.0));
		assert_eq!(arms, vec![RspArm { angle: 0.0, length: 2.0, toward: Some(7) }]);
		add_arm(&mut arms, &connections, free(PI, 1.0));
		add_arm(&mut arms, &connections, free(PI + 0.2, 3.0));
		assert_eq!(arms.len(), 2);
		assert_eq!(arms[1], free(PI, 3.0));
	}

	#[test]
	fn spread_arms_keep_sixty_degrees() {
		// A dead end: four more directions, 72° apart.
		let arms = spread_arms(&[0.0], 4, 0.3, 0.0);
		assert_eq!(arms.len(), 4);
		// Two connections 90° apart: one more when one is wanted, and at most three in the 270° gap.
		assert_eq!(spread_arms(&[0.0, PI / 2.0], 1, 0.3, 0.0).len(), 1);
		assert_eq!(spread_arms(&[0.0, PI / 2.0], 5, 0.3, 0.0).len(), 3);
		// Six connections 60° apart leave room for none.
		let six: Vec<f64> = (0..6).map(|k| f64::from(k) * PI / 3.0).collect();
		assert!(spread_arms(&six, 3, 0.3, 0.0).is_empty());
		for count in 0..8 {
			let arms = spread_arms(&[0.0, 2.0], count, 0.3, 0.0);
			let mut all: Vec<f64> = arms.iter().map(|a| a.angle).chain([0.0, 2.0]).collect();
			all.sort_by(f64::total_cmp);
			for k in 0..all.len() {
				let next = if k + 1 < all.len() { all[k + 1] } else { all[0] + TAU };
				assert!(next - all[k] >= MIN_CONNECTION_ANGLE - 1e-9);
			}
		}
		assert_eq!(spread_arms(&[], 2, 0.3, 1.0).len(), 2);
	}
}

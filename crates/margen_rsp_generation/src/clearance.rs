//! Clear paths: the smallest spacing at which every connection of a region, and every way out of
//! it, has room for its doors (`docs/rsp.md`, Clear paths).
//!
//! A region's children move apart as its spacing grows, so everything here is a point moving in a
//! straight line. A **blocker** is one requirement that a spacing breaks: a node too close to a
//! path, two nodes too close together, two paths crossing, or two paths leaving a node at too
//! small an angle. Each has a shortfall, which can only shrink as fast as its points move. So a
//! blocker's smallest clear spacing is found by stepping up by what the shortfall needs at least.

use margen_rsp::{cross_point, dot_point, length_point, RspNodeId, RspPoint};

use crate::distances::distance_to_segment;
use crate::graph_subdivision::wrap_angle;
use crate::passages::{RspDoorFit, PATH_CLEARANCE};

/// A node of the region, at `base + velocity · spacing`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Moving {
	pub base: RspPoint,
	pub velocity: RspPoint,
	/// Which child it moves with.
	pub side: usize,
	/// What to call it when it decides a spacing: itself, its room for an arm's end, or the end of
	/// its edge for an added node.
	pub leaf: RspNodeId,
	/// The room it is part of: its own point or one of its arms' ends. A way that starts at a room
	/// keeps clear of everything but that room.
	pub room: Option<RspNodeId>,
}

impl Moving {
	fn at(&self, spacing: f64) -> RspPoint {
		self.base + self.velocity * spacing
	}
}

/// A straight way: a leg between two nodes, or an exit leaving a node for good.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Way {
	Leg(usize, usize),
	Exit(usize, RspPoint),
}

impl Way {
	fn joins(&self, node: usize) -> bool {
		match *self {
			Way::Leg(a, b) => a == node || b == node,
			Way::Exit(a, _) => a == node,
		}
	}

	fn start(&self) -> usize {
		match *self {
			Way::Leg(a, _) | Way::Exit(a, _) => a,
		}
	}
}

/// What a spacing must clear. Whatever moves with one child alone was cleared inside it.
pub(crate) struct Scene {
	pub nodes: Vec<Moving>,
	/// The first of the added nodes of this split, which follow every other node.
	pub added: usize,
	/// Legs inside the children.
	pub inner: Vec<Way>,
	/// Legs between them.
	pub crossing: Vec<Way>,
	/// Exits of the region itself.
	pub exits: Vec<Way>,
}

#[derive(Clone, Copy, Debug)]
enum Blocker {
	Close(usize, usize),
	Near(usize, Way),
	Cross(Way, Way),
	Narrow(Way, Way, usize),
}

impl Blocker {
	fn leaves(&self, nodes: &[Moving]) -> [RspNodeId; 2] {
		let (a, b) = match self {
			Blocker::Close(a, b) => (*a, *b),
			Blocker::Near(node, way) => (*node, way.start()),
			Blocker::Cross(a, b) => (a.start(), b.start()),
			Blocker::Narrow(a, b, _) => {
				let far = |way: &Way, node| match *way {
					Way::Leg(p, q) if q == node => p,
					Way::Leg(_, q) => q,
					Way::Exit(p, _) => p,
				};
				(far(a, b.start()), far(b, a.start()))
			}
		};
		[nodes[a].leaf, nodes[b].leaf]
	}
}

/// Spacings past this many gaps count as never clear.
const FARTHEST: f64 = 1e5;

fn distance_to_way(nodes: &[Moving], p: RspPoint, way: Way, spacing: f64) -> f64 {
	match way {
		Way::Leg(a, b) => distance_to_segment(p, nodes[a].at(spacing), nodes[b].at(spacing)),
		Way::Exit(a, direction) => {
			let from = p - nodes[a].at(spacing);
			let along = dot_point(from, direction);
			if along <= 0.0 { length_point(from) } else { cross_point(direction, from).abs() }
		}
	}
}

/// Whether two ways that share no node cross.
fn cross(nodes: &[Moving], a: Way, b: Way, spacing: f64) -> bool {
	let of = |way: Way| {
		let from = nodes[way.start()].at(spacing);
		match way {
			Way::Leg(_, end) => (from, nodes[end].at(spacing) - from, 1.0),
			Way::Exit(_, direction) => (from, direction, f64::INFINITY),
		}
	};
	let ((p, d, end_a), (q, e, end_b)) = (of(a), of(b));
	let det = cross_point(d, e);
	if det == 0.0 {
		return false;
	}
	let (t, u) = (cross_point(q - p, e) / det, cross_point(q - p, d) / det);
	t >= 0.0 && t <= end_a && u >= 0.0 && u <= end_b
}

impl Scene {
	/// How far the spacing must grow at least before `blocker` can be clear; 0 when it is.
	fn shortfall(&self, blocker: Blocker, spacing: f64, gap: f64, fit: &RspDoorFit) -> f64 {
		let nodes = &self.nodes;
		// No two points approach or part faster than twice the spacing's growth.
		let missing = |distance: f64, wanted: f64| ((wanted - distance) / 2.0).max(0.0);
		let step = match blocker {
			Blocker::Close(a, b) => missing(length_point(nodes[a].at(spacing) - nodes[b].at(spacing)), gap),
			Blocker::Near(node, way) => missing(distance_to_way(nodes, nodes[node].at(spacing), way, spacing), PATH_CLEARANCE * gap),
			Blocker::Cross(a, b) if !cross(nodes, a, b, spacing) => 0.0,
			Blocker::Cross(a, b) => {
				// To part, an end of one must first pass through the other.
				let ends = |way: Way, other: Way| {
					let mut near = distance_to_way(nodes, nodes[way.start()].at(spacing), other, spacing);
					if let Way::Leg(_, end) = way {
						near = near.min(distance_to_way(nodes, nodes[end].at(spacing), other, spacing));
					}
					near
				};
				(ends(a, b).min(ends(b, a)) / 2.0).max(1e-6 * gap)
			}
			Blocker::Narrow(a, b, node) => {
				let at = nodes[node].at(spacing);
				let away = |way: Way| match way {
					Way::Leg(p, q) => nodes[if p == node { q } else { p }].at(spacing) - at,
					Way::Exit(_, direction) => direction * f64::INFINITY,
				};
				let (u, v) = (away(a), away(b));
				let angle_of = |w: RspPoint, way: Way| match way {
					Way::Exit(_, d) => d.y.atan2(d.x),
					Way::Leg(..) => w.y.atan2(w.x),
				};
				let missing = fit.angle - wrap_angle(angle_of(u, a) - angle_of(v, b)).abs();
				let shortest = [(u, a), (v, b)]
					.into_iter()
					.filter(|(_, way)| matches!(way, Way::Leg(..)))
					.map(|(w, _)| length_point(w))
					.fold(f64::INFINITY, f64::min);
				if missing <= 1e-9 { 0.0 } else { missing * shortest / 8.0 }
			}
		};
		if step <= 1e-9 * gap { 0.0 } else { step }
	}

	/// Every requirement that could block this region's ways.
	fn requirements(&self) -> Vec<Blocker> {
		let nodes = 0..self.nodes.len();
		let mut out = Vec::new();
		for a in self.added..self.nodes.len() {
			out.extend((self.added..a).map(|b| Blocker::Close(a, b)));
		}
		let new: Vec<Way> = self.crossing.iter().chain(&self.exits).copied().collect();
		for way in &new {
			let own_side = |node: usize| matches!(way, Way::Exit(a, _) if node < self.added && self.nodes[*a].side == self.nodes[node].side);
			let own_room = |node: usize| {
				let room = self.nodes[node].room;
				let ends = match *way {
					Way::Leg(a, b) => [a, b],
					Way::Exit(a, _) => [a, a],
				};
				room.is_some() && ends.iter().any(|e| self.nodes[*e].room == room)
			};
			out.extend(nodes.clone().filter(|node| !way.joins(*node) && !own_side(*node) && !own_room(*node)).map(|node| Blocker::Near(node, *way)));
		}
		for (i, a) in new.iter().enumerate() {
			for b in new[i + 1..].iter().chain(&self.inner) {
				let shared = match *b {
					Way::Leg(p, q) => [p, q].into_iter().find(|n| a.joins(*n)),
					Way::Exit(p, _) => a.joins(p).then_some(p),
				};
				match (shared, a, b) {
					// Exits of one node keep their intended angle.
					(Some(_), Way::Exit(..), Way::Exit(..)) => {}
					(Some(node), ..) => out.push(Blocker::Narrow(*a, *b, node)),
					(None, ..) => out.push(Blocker::Cross(*a, *b)),
				}
			}
		}
		out
	}

	/// The smallest spacing from `from` up where nothing blocks, and what set it if that is more
	/// than `from`. `None` when there is none below `limit`.
	pub(crate) fn clear_spacing(&self, from: f64, limit: f64, gap: f64, fit: &RspDoorFit) -> Option<(f64, Option<[RspNodeId; 2]>)> {
		let limit = limit.min(FARTHEST * gap);
		let requirements = self.requirements();
		let (mut spacing, mut set_by) = (from, None);
		loop {
			let before = spacing;
			for blocker in &requirements {
				let clear = self.clears_at(*blocker, spacing, limit, gap, fit)?;
				if clear > spacing {
					(spacing, set_by) = (clear, Some(blocker.leaves(&self.nodes)));
				}
			}
			if spacing == before {
				return Some((spacing, set_by));
			}
		}
	}

	/// The smallest spacing from `from` up where `blocker` is clear.
	fn clears_at(&self, blocker: Blocker, from: f64, limit: f64, gap: f64, fit: &RspDoorFit) -> Option<f64> {
		let mut blocked = from;
		let mut step = self.shortfall(blocker, from, gap, fit);
		if step == 0.0 {
			return Some(from);
		}
		// Far from clear, or nearly level with it, go up a thousandth at a time instead, then back
		// to where it became clear.
		let mut clear = loop {
			let next = blocked + step.max(1e-3 * blocked);
			if next > limit {
				return None;
			}
			step = self.shortfall(blocker, next, gap, fit);
			if step == 0.0 {
				break next;
			}
			blocked = next;
		};
		while clear - blocked > 1e-12 * clear {
			let middle = (blocked + clear) / 2.0;
			if middle <= blocked || middle >= clear {
				break;
			}
			if self.shortfall(blocker, middle, gap, fit) == 0.0 {
				clear = middle;
			} else {
				blocked = middle;
			}
		}
		Some(clear)
	}
}

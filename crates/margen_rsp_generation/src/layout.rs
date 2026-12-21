//! Generating a placed world (`docs/rsp-flow.md`): layout ([`resolve_layout`]) arranges a design,
//! subdivides it and places it.

use margen_rsp::{RspGraph, RspNode, RspNodeId};
use mythic_dice::Dice;
use std::collections::{BTreeMap, BTreeSet};

use crate::design::RspDesign;
use crate::distances::{RspDistanceConfig, RspPlacement};
use crate::graph_subdivision::{RspGraphHistory, RspGraphSubdivisionConfig};
use crate::layout_decisions::{resolve_layout, RspLayoutDecisions};
use crate::separations::RspSeparation;

/// A subdivided and placed world.
#[derive(Clone, Debug, PartialEq)]
pub struct RspLayout {
	/// Every level. Only the final graph holds layout's added nodes, which no split made.
	pub history: RspGraphHistory,
	pub separations: Vec<RspSeparation>,
	pub placement: RspPlacement,
	/// The design's requirements that gave way, by index, each with the conflict that dropped it.
	pub dropped: Vec<(usize, String)>,
}

/// An input layout cannot resolve. A design's requirements never stop it: one that can't be
/// fulfilled gives way ([`RspLayout::dropped`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RspLayoutError {
	/// `gap` is not a positive finite number, a tolerance is outside its range, or a requirement's
	/// priority is outside `[0, 1]`.
	InvalidConfig,
	/// The resolution system stopped before every unknown was decided.
	Unresolved,
}

/// Arrange `design`, subdivide it until every node is at level 0, and place it ([`resolve_layout`]).
pub fn generate_layout(
	design: RspDesign,
	dice: &mut Dice,
	loop_weight: f32,
	subdivision: &RspGraphSubdivisionConfig,
	distance: &RspDistanceConfig,
) -> Result<RspLayout, RspLayoutError> {
	let RspLayoutDecisions { history, separations, placement, dropped, .. } = resolve_layout(&design, dice, loop_weight, subdivision, distance)?;
	Ok(RspLayout { history, separations, placement, dropped })
}

/// Whether every node of `graph` can be reached from every other.
fn is_connected(graph: &RspGraph) -> bool {
	let Some(first) = graph.nodes.keys().next() else {
		return true;
	};
	let mut seen = BTreeSet::from([*first]);
	let mut stack = vec![*first];
	while let Some(n) = stack.pop() {
		for c in &graph.constraints {
			for (a, b) in [(c.reference, c.subject), (c.subject, c.reference)] {
				if a == n && seen.insert(b) {
					stack.push(b);
				}
			}
		}
	}
	seen.len() == graph.nodes.len()
}

/// A history whose priorities or splits are inconsistent (see [`validate_priorities`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RspPriorityError {
	/// A priority outside `[0, 1]` (or NaN).
	OutOfRange(RspNodeId),
	/// A child with a higher priority than its parent.
	AboveParent(RspNodeId),
	/// One id used for two different nodes.
	ReusedId(RspNodeId),
	/// A split without one child per direction of its pattern.
	WrongChildCount(RspNodeId),
	/// The final graph is not connected.
	Disconnected,
}

/// Independent check of priorities and splits: every priority lies in `[0, 1]` and never
/// exceeds the parent's; no id names two nodes; each split has one child per direction of its
/// pattern; the final graph, with any added nodes, is connected.
pub fn validate_priorities(history: &RspGraphHistory) -> Result<(), RspPriorityError> {
	let mut nodes: BTreeMap<RspNodeId, RspNode> = BTreeMap::new();
	for graph in &history.graphs {
		for node in graph.nodes.values() {
			if !(0.0..=1.0).contains(&node.priority) {
				return Err(RspPriorityError::OutOfRange(node.id));
			}
			if let Some(seen) = nodes.insert(node.id, *node) {
				if seen != *node {
					return Err(RspPriorityError::ReusedId(node.id));
				}
			}
		}
	}
	for node in nodes.values() {
		if let Some(parent) = node.parent.and_then(|p| nodes.get(&p)) {
			if node.priority > parent.priority {
				return Err(RspPriorityError::AboveParent(node.id));
			}
		}
	}
	let mut children: BTreeSet<RspNodeId> = BTreeSet::new();
	for (parent, split) in history.splits.iter().flatten() {
		if split.children.len() != split.form.child_count() {
			return Err(RspPriorityError::WrongChildCount(*parent));
		}
		for child in &split.children {
			if !children.insert(*child) {
				return Err(RspPriorityError::ReusedId(*child));
			}
		}
	}
	if let Some(last) = history.graphs.last() {
		if !is_connected(last) {
			return Err(RspPriorityError::Disconnected);
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::distances::{distance_to_segment, validate_placement};
	use crate::design::start_end_design;
	use crate::DEFAULT_LOOP_WEIGHT;
	use margen_rsp::{cross_point, RspPoint};

	fn layout(design: RspDesign, seed: i32, off_route: f32) -> RspLayout {
		layout_with(design, seed, off_route, &RspDistanceConfig::default())
	}

	fn layout_with(design: RspDesign, seed: i32, off_route: f32, distance: &RspDistanceConfig) -> RspLayout {
		let subdivision = RspGraphSubdivisionConfig {
			off_route_priority: off_route,
			..RspGraphSubdivisionConfig::default()
		};
		generate_layout(design, &mut Dice::new(seed), DEFAULT_LOOP_WEIGHT, &subdivision, distance)
			.expect("layout")
	}

	fn extent(layout: &RspLayout) -> f64 {
		layout.placement.positions.values().fold(0.0f64, |m, p| m.max(p.x.abs()).max(p.y.abs()))
	}

	#[test]
	fn layouts_are_valid() {
		let config = RspDistanceConfig::default();
		for seed in 0..20 {
			for depth in 0..=4 {
				for design in crate::test_designs(depth) {
					let out = layout(design, seed, 0.6);
					assert_eq!(validate_priorities(&out.history), Ok(()), "seed {seed} depth {depth}");
					assert_eq!(
						validate_placement(&out.history, &out.separations, &out.placement, &config),
						Ok(()),
						"seed {seed} depth {depth}"
					);
				}
			}
		}
	}

	/// Letting weak edges bend further changes no node and no intended direction, and lets the
	/// layout shrink. Every edge straight: which edges turn depends on it too.
	#[test]
	fn weak_priorities_shrink_the_layout() {
		let straight = RspDistanceConfig { turns: false, ..RspDistanceConfig::default() };
		let mut smaller = 0usize;
		for seed in 0..10 {
			let unbending = RspDistanceConfig { weak_angle_tolerance: straight.angle_tolerance, ..straight };
			let strict = layout_with(start_end_design(3), seed, 0.6, &unbending);
			let weak = layout_with(start_end_design(3), seed, 0.6, &straight);
			let (a, b) = (strict.history.graphs.last().unwrap(), weak.history.graphs.last().unwrap());
			assert!(a.nodes.keys().eq(b.nodes.keys()));
			assert_eq!(a.constraints, b.constraints);
			assert!(b.nodes.values().any(|n| n.priority < 1.0));
			assert!(extent(&weak) <= extent(&strict) * (1.0 + 1e-9));
			if extent(&weak) < extent(&strict) {
				smaller += 1;
			}
			// The start-to-end connection stays on priority-1 nodes.
			let edge = b.constraints[0];
			assert_eq!(edge.angle, 0.0);
			assert_eq!(b.nodes[&edge.reference].priority, 1.0);
			assert_eq!(b.nodes[&edge.subject].priority, 1.0);
		}
		assert!(smaller >= 8, "{smaller}");
	}

	/// Edges stay clear of each other and of other nodes across the whole layout, not only at the
	/// split where each is decided: nothing guarantees that yet, so this measures it.
	#[test]
	fn whole_layouts_stay_clear() {
		for (off_route, seeds) in [(0.6, 50), (1.0, 20)] {
			for seed in 0..seeds {
				for depth in 1..=5 {
					for design in crate::test_designs(depth) {
						let out = layout(design, seed, off_route);
						let last = out.history.graphs.last().unwrap();
						let at = |id: RspNodeId| out.placement.positions[&id];
						let side = |a: RspPoint, b: RspPoint, p: RspPoint| cross_point(b - a, p - a);
						// Rounding grows with the world, as in `validate_clear_paths`.
						let extent = last.nodes.keys().map(|id| at(*id).x.abs().max(at(*id).y.abs())).fold(1.0f64, f64::max);
						for (i, c) in last.constraints.iter().enumerate() {
							let (a, b) = (at(c.reference), at(c.subject));
							for id in last.nodes.keys().filter(|id| ![c.reference, c.subject].contains(id)) {
								let distance = distance_to_segment(at(*id), a, b);
								assert!(distance >= 0.5 - 1e-8 * extent, "off-route {off_route} seed {seed} depth {depth} edge {i} node {}: {distance}", id.0);
							}
							for d in &last.constraints[i + 1..] {
								let (p, q) = (at(d.reference), at(d.subject));
								let crossing = side(a, b, p) * side(a, b, q) < 0.0 && side(p, q, a) * side(p, q, b) < 0.0;
								let joined = [c.reference, c.subject].iter().any(|id| [d.reference, d.subject].contains(id));
								assert!(joined || !crossing, "off-route {off_route} seed {seed} depth {depth} edges {c:?} {d:?}");
							}
						}
					}
				}
			}
		}
	}

	#[test]
	fn layout_is_deterministic() {
		assert_eq!(layout(start_end_design(4), 3, 0.6), layout(start_end_design(4), 3, 0.6));
	}

	/// Times graph subdivision and layout by depth, with a fingerprint of their exact output, to
	/// compare one build with another: `cargo test --release -p margen_rsp_generation
	/// report_layout_time -- --ignored --nocapture`.
	#[test]
	#[ignore = "a timing report"]
	fn report_layout_time() {
		use std::hash::{DefaultHasher, Hash, Hasher};
		for (turns, off_route) in [(true, 0.6), (true, 1.0), (false, 0.6), (false, 1.0)] {
			let distance = RspDistanceConfig { turns, ..RspDistanceConfig::default() };
			for depth in 1..=5 {
				let mut fingerprint = DefaultHasher::new();
				let mut elapsed = std::time::Duration::ZERO;
				let mut slowest = std::time::Duration::ZERO;
				let seeds = 10;
				for seed in 0..seeds {
					for design in crate::test_designs(depth) {
						let start = std::time::Instant::now();
						let out = layout_with(design, seed, off_route, &distance);
						let took = start.elapsed();
						elapsed += took;
						slowest = slowest.max(took);
						format!("{:?} {:?} {:?}", out.history.graphs, out.separations, out.placement).hash(&mut fingerprint);
					}
				}
				eprintln!(
					"turns {turns}, off-route {off_route}, depth {depth}: mean {:.2} ms, slowest {:.2} ms, fingerprint {:016x}",
					elapsed.as_secs_f64() * 1000.0 / f64::from(2 * seeds),
					slowest.as_secs_f64() * 1000.0,
					fingerprint.finish()
				);
			}
		}
	}

	#[test]
	fn validator_catches_bad_histories() {
		let good = layout(start_end_design(2), 1, 0.6);
		assert_eq!(validate_priorities(&good.history), Ok(()));

		let mut above = good.history.clone();
		let last = above.graphs.last_mut().unwrap();
		let weak = *last.nodes.values().find(|n| n.priority < 1.0).expect("a weak node");
		last.nodes.get_mut(&weak.id).unwrap().priority = 1.0;
		let parent = weak.parent.unwrap();
		for g in &mut above.graphs {
			if let Some(p) = g.nodes.get_mut(&parent) {
				p.priority = 0.5;
			}
		}
		assert!(validate_priorities(&above).is_err());

		let mut missing = good.history.clone();
		let (parent, split) = missing.splits.last_mut().unwrap().iter_mut().next().unwrap();
		let parent = *parent;
		split.children.pop();
		assert_eq!(validate_priorities(&missing), Err(RspPriorityError::WrongChildCount(parent)));

		let mut cut = good.history.clone();
		cut.graphs.last_mut().unwrap().constraints.clear();
		assert_eq!(validate_priorities(&cut), Err(RspPriorityError::Disconnected));
	}
}

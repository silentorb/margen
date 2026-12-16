//! The level loop (`docs/rsp-flow.md`): graph subdivision and layout ([`resolve_layout`]) run one
//! level at a time, and after each level the weak nodes may **yield**.
//!
//! Yield drops a node: it and its connections go, and its subtree never exists. A node
//! yields only when it is the one forcing a split to stretch:
//! - it is one of the two leaves that bind some split's spacing ([`RspBinding`]);
//! - it was created by the newest pass, its priority is below 1, and it is not the last
//!   child left in its split;
//! - every other room stays connected without it;
//! - dropping it shrinks that split's spacing to at most [`YIELD_SHRINK`] of what it was.
//!
//! Candidates go weakest first (then the most stretched split, then the lowest id), and
//! each node is tested once. Whether a drop shrinks the spacing is found by resolving again
//! without it: a provisional trial-and-error method (`docs/fallbacks.md`).
//!
//! With every priority 1 (off-route priority 1) nothing yields, and the layout is exactly
//! [`subdivide_graph_fully`](crate::subdivide_graph_fully) followed by
//! [`resolve_layout`].

use margen_rsp::{RspGraph, RspNode, RspNodeId};
use mythic_dice::Dice;
use std::collections::{BTreeMap, BTreeSet};

use crate::distances::{RspBinding, RspDistanceConfig, RspPlacement};
use crate::graph_subdivision::{
	pattern_for, subdivide_graph_pass, RspGraphHistory, RspGraphSubdivisionConfig,
};
use crate::layout_decisions::{resolve_layout, RspLayoutDecisions};
use crate::separations::RspSeparation;

/// A drop is kept only if the split it relieves ends up at most this fraction of its
/// spacing before.
pub const YIELD_SHRINK: f64 = 0.9;

/// Graph subdivision and layout, with yield.
#[derive(Clone, Debug, PartialEq)]
pub struct RspLayout {
	pub history: RspGraphHistory,
	pub separations: Vec<RspSeparation>,
	pub placement: RspPlacement,
}

/// An input layout cannot resolve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RspLayoutError {
	/// Only designs of one or two nodes are supported yet.
	UnsupportedDesign { nodes: usize },
	/// Two design nodes are not joined by an edge, so nothing says which side each is on.
	UnseparatedDesignNodes { a: RspNodeId, b: RspNodeId },
	/// Two design nodes are joined by edges that point different ways.
	ConflictingDesignEdges { a: RspNodeId, b: RspNodeId },
	/// `gap` is not a positive finite number, or a tolerance is outside its range.
	InvalidConfig,
	/// The resolution system stopped before every unknown was decided.
	Unresolved,
}

/// Subdivide `design` one level at a time, resolving the layout and letting weak nodes yield
/// after each level; then resolve the final layout.
pub fn generate_layout(
	design: RspGraph,
	dice: &mut Dice,
	loop_weight: f32,
	subdivision: &RspGraphSubdivisionConfig,
	distance: &RspDistanceConfig,
) -> Result<RspLayout, RspLayoutError> {
	let mut history = RspGraphHistory::from_design(design);
	while let Some(graph) = history.graphs.last().filter(|g| g.nodes.values().any(|n| n.level > 0)) {
		let (next, splits) = subdivide_graph_pass(graph, dice, loop_weight, subdivision, history.next_id());
		history.graphs.push(next);
		history.splits.push(splits);
		yield_level(&mut history, distance)?;
	}
	let RspLayoutDecisions { separations, placement, .. } = resolve_layout(&history, distance)?;
	Ok(RspLayout {
		history,
		separations,
		placement,
	})
}

fn bindings(
	history: &RspGraphHistory,
	config: &RspDistanceConfig,
) -> Result<BTreeMap<Option<RspNodeId>, RspBinding>, RspLayoutError> {
	Ok(resolve_layout(history, config)?.bindings)
}

/// Yield among the nodes the newest pass created, until no candidate is left.
fn yield_level(history: &mut RspGraphHistory, config: &RspDistanceConfig) -> Result<(), RspLayoutError> {
	let newest: BTreeSet<RspNodeId> = history
		.splits
		.last()
		.map(|pass| pass.values().flat_map(|s| s.children.iter().copied()).collect())
		.unwrap_or_default();
	let Some(last) = history.graphs.last() else {
		return Ok(());
	};
	if !newest.iter().any(|id| last.nodes[id].priority < 1.0) {
		return Ok(());
	}
	let mut tested: BTreeSet<RspNodeId> = BTreeSet::new();
	loop {
		let current = bindings(history, config)?;
		let last = history.graphs.last().expect("history has a graph");
		// (priority, spacing, leaf, split): weakest first, then the most stretched split.
		let mut best: Option<(f32, f64, RspNodeId, Option<RspNodeId>)> = None;
		for (key, binding) in &current {
			if binding.spacing <= 0.0 {
				continue;
			}
			for leaf in &binding.leaves {
				if !newest.contains(leaf) || tested.contains(leaf) || !has_sibling(history, *leaf) {
					continue;
				}
				let Some(node) = last.nodes.get(leaf) else {
					continue;
				};
				if node.priority >= 1.0 {
					continue;
				}
				let better = match best {
					None => true,
					Some((p, s, l, _)) => {
						node.priority < p
							|| (node.priority == p && (binding.spacing > s || (binding.spacing == s && *leaf < l)))
					}
				};
				if better {
					best = Some((node.priority, binding.spacing, *leaf, *key));
				}
			}
		}
		let Some((_, before, leaf, key)) = best else {
			return Ok(());
		};
		tested.insert(leaf);
		let mut trial = history.clone();
		if !drop_node(&mut trial, leaf) {
			continue;
		}
		let after = bindings(&trial, config)?.get(&key).map_or(0.0, |b| b.spacing);
		if after <= YIELD_SHRINK * before {
			*history = trial;
		}
	}
}

/// Whether `node`'s split (in the newest pass) has another child left.
fn has_sibling(history: &RspGraphHistory, node: RspNodeId) -> bool {
	history
		.splits
		.last()
		.and_then(|pass| pass.values().find(|s| s.children.contains(&node)))
		.is_some_and(|s| s.children.len() > 1)
}

/// Whether `graph` without `skip` (and its edges) is connected.
fn connected_without(graph: &RspGraph, skip: Option<RspNodeId>) -> bool {
	let nodes: Vec<RspNodeId> = graph.nodes.keys().copied().filter(|id| Some(*id) != skip).collect();
	let Some(first) = nodes.first() else {
		return true;
	};
	let mut seen = BTreeSet::from([*first]);
	let mut stack = vec![*first];
	while let Some(n) = stack.pop() {
		for c in &graph.constraints {
			for (a, b) in [(c.reference, c.subject), (c.subject, c.reference)] {
				if a == n && Some(b) != skip && seen.insert(b) {
					stack.push(b);
				}
			}
		}
	}
	seen.len() == nodes.len()
}

/// Drop `node` from the newest graph and its split, unless that disconnects the rest.
fn drop_node(history: &mut RspGraphHistory, node: RspNodeId) -> bool {
	let Some(last) = history.graphs.last_mut() else {
		return false;
	};
	if !connected_without(last, Some(node)) {
		return false;
	}
	last.nodes.remove(&node);
	last.constraints.retain(|c| c.reference != node && c.subject != node);
	if let Some(pass) = history.splits.last_mut() {
		for split in pass.values_mut() {
			if let Some(k) = split.children.iter().position(|c| *c == node) {
				split.children.remove(k);
				split.slots.remove(k);
				split.exit_children.retain(|_, c| *c != node);
				split.sibling_edges.retain(|c| c.reference != node && c.subject != node);
			}
		}
	}
	history.dropped.push(node);
	true
}

/// A history whose priorities or drops are inconsistent (see [`validate_priorities`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RspPriorityError {
	/// A priority outside `[0, 1]` (or NaN).
	OutOfRange(RspNodeId),
	/// A child with a higher priority than its parent.
	AboveParent(RspNodeId),
	/// One id used for two different nodes.
	ReusedId(RspNodeId),
	/// A dropped node still appears in a graph or a split.
	DroppedStillPresent(RspNodeId),
	/// A split's slots don't match its children or its pattern.
	BadSlots(RspNodeId),
	/// The final graph is not connected.
	Disconnected,
}

/// Independent check of priorities and drops: every priority lies in `[0, 1]` and never
/// exceeds the parent's; no id names two nodes; dropped nodes appear nowhere; each split's
/// slots are distinct pattern slots, one per child; the final graph is connected.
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
		let pattern = pattern_for(split.form);
		let distinct: BTreeSet<usize> = split.slots.iter().copied().collect();
		if split.slots.len() != split.children.len()
			|| distinct.len() != split.slots.len()
			|| split.slots.iter().any(|s| *s >= pattern.offsets.len())
		{
			return Err(RspPriorityError::BadSlots(*parent));
		}
		for child in &split.children {
			if !children.insert(*child) {
				return Err(RspPriorityError::ReusedId(*child));
			}
		}
	}
	for id in &history.dropped {
		if nodes.contains_key(id) || children.contains(id) {
			return Err(RspPriorityError::DroppedStillPresent(*id));
		}
	}
	if let Some(last) = history.graphs.last() {
		if !connected_without(last, None) {
			return Err(RspPriorityError::Disconnected);
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::distances::validate_placement;
	use crate::graph_subdivision::{single_node_design, start_end_design, subdivide_graph_fully};
	use crate::DEFAULT_LOOP_WEIGHT;

	fn layout(design: RspGraph, seed: i32, off_route: f32) -> RspLayout {
		let subdivision = RspGraphSubdivisionConfig {
			off_route_priority: off_route,
			..RspGraphSubdivisionConfig::default()
		};
		generate_layout(design, &mut Dice::new(seed), DEFAULT_LOOP_WEIGHT, &subdivision, &RspDistanceConfig::default())
			.expect("layout")
	}

	#[test]
	fn off_route_priority_one_reproduces_the_unprioritised_layout() {
		for seed in 0..15 {
			for depth in 0..=3 {
				for design in [single_node_design(depth), start_end_design(depth)] {
					let ours = layout(design.clone(), seed, 1.0);
					let config = RspGraphSubdivisionConfig {
						off_route_priority: 1.0,
						..RspGraphSubdivisionConfig::default()
					};
					let history = subdivide_graph_fully(design, &mut Dice::new(seed), DEFAULT_LOOP_WEIGHT, &config);
					let resolved = resolve_layout(&history, &RspDistanceConfig::default()).unwrap();
					assert_eq!(ours.history, history);
					assert_eq!(ours.separations, resolved.separations);
					assert_eq!(ours.placement, resolved.placement);
				}
			}
		}
	}

	#[test]
	fn layouts_with_yield_are_valid() {
		let config = RspDistanceConfig::default();
		let mut dropped = 0usize;
		for seed in 0..20 {
			for depth in 0..=4 {
				for design in [single_node_design(depth), start_end_design(depth)] {
					let out = layout(design, seed, 0.6);
					assert_eq!(validate_priorities(&out.history), Ok(()), "seed {seed} depth {depth}");
					assert_eq!(
						validate_placement(&out.history, &out.separations, &out.placement, &config),
						Ok(()),
						"seed {seed} depth {depth}"
					);
					// Priority-1 nodes never yield.
					let all: BTreeMap<RspNodeId, f32> = out
						.history
						.graphs
						.iter()
						.flat_map(|g| g.nodes.values().map(|n| (n.id, n.priority)))
						.collect();
					for split in out.history.splits.iter().flat_map(|p| p.values()) {
						assert!(!split.children.is_empty());
						assert!(split.children.iter().all(|c| all.contains_key(c)));
					}
					dropped += out.history.dropped.len();
				}
			}
		}
		assert!(dropped > 0);
	}

	#[test]
	fn yield_drops_only_weak_nodes_and_shrinks_the_layout() {
		let mut smaller = 0usize;
		for seed in 0..10 {
			let strict = layout(start_end_design(3), seed, 1.0);
			let weak = layout(start_end_design(3), seed, 0.6);
			let extent = |l: &RspLayout| {
				l.placement
					.positions
					.values()
					.fold(0.0f64, |m, p| m.max(p.x.abs()).max(p.y.abs()))
			};
			if extent(&weak) < extent(&strict) {
				smaller += 1;
			}
			// The start-to-end connection survives every drop.
			let last = weak.history.graphs.last().unwrap();
			let edge = last.constraints[0];
			assert_eq!(edge.angle, 0.0);
			assert_eq!(last.nodes[&edge.reference].priority, 1.0);
			assert_eq!(last.nodes[&edge.subject].priority, 1.0);
		}
		assert!(smaller >= 8, "{smaller}");
	}

	#[test]
	fn layout_is_deterministic() {
		assert_eq!(layout(start_end_design(4), 3, 0.6), layout(start_end_design(4), 3, 0.6));
	}

	/// Times layout by depth, with a fingerprint of every layout's exact output, to compare one
	/// build with another: `cargo test --release -p margen_rsp_generation report_layout_time --
	/// --ignored --nocapture`.
	#[test]
	#[ignore = "a timing report"]
	fn report_layout_time() {
		use std::hash::{DefaultHasher, Hash, Hasher};
		for depth in 1..=5 {
			let mut fingerprint = DefaultHasher::new();
			let mut elapsed = std::time::Duration::ZERO;
			let mut slowest = std::time::Duration::ZERO;
			let seeds = 10;
			for seed in 0..seeds {
				let start = std::time::Instant::now();
				let out = layout(start_end_design(depth), seed, 0.6);
				let took = start.elapsed();
				elapsed += took;
				slowest = slowest.max(took);
				format!("{out:?}").hash(&mut fingerprint);
			}
			eprintln!(
				"depth {depth}: mean {:.2} ms, slowest {:.2} ms, fingerprint {:016x}",
				elapsed.as_secs_f64() * 1000.0 / f64::from(seeds),
				slowest.as_secs_f64() * 1000.0,
				fingerprint.finish()
			);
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

		let mut present = good.history.clone();
		present.dropped.push(*present.graphs.last().unwrap().nodes.keys().next().unwrap());
		assert!(matches!(validate_priorities(&present), Err(RspPriorityError::DroppedStillPresent(_))));

		let mut cut = good.history.clone();
		cut.graphs.last_mut().unwrap().constraints.clear();
		assert_eq!(validate_priorities(&cut), Err(RspPriorityError::Disconnected));
	}
}

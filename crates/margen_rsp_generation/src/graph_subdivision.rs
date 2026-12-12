//! Design input and graph subdivision (`docs/rsp-flow.md`).
//!
//! Zooms a design graph in, one level per pass, without any geometry. Every edge's
//! angle is its **intended** direction: frozen when the edge is created and inherited
//! unchanged. Each parent is replaced by a pattern of children, oriented from the
//! directions of the parent's inherited edges ("exits"); each exit goes to the child on
//! its side.
//!
//! Runs beside the current subdivision (`subdivide_rsp_pass`), which it does not change.
//!
//! **Priority** (`RspNode::priority`) comes only from design: design nodes have 1, and each
//! pattern gives its children a priority capped by the parent's. The first rule: a child
//! that carries one of the parent's connections keeps the parent's priority (chains of
//! these are the red routes), the others get `off_route_priority` × the parent's.

use margen_rsp::{RspAngle, RspConstraint, RspGraph, RspNode, RspNodeId};
use mythic_dice::Dice;
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

use crate::{allocate_split_forms, clamp_loop_weight, RspSplitForm};

/// Parameters for [`subdivide_graph_pass`] / [`subdivide_graph_fully`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspGraphSubdivisionConfig {
	/// Largest random turn (radians) applied to a pattern after it is oriented. The turn
	/// is further limited so that it never changes which child an exit goes to.
	pub orientation_jitter: f64,
	/// Priority of a child that carries none of its parent's connections, as a fraction of
	/// the parent's (in `(0, 1]`). 1 gives every node priority 1: no bending, no drops.
	pub off_route_priority: f32,
}

/// Default [`RspGraphSubdivisionConfig::off_route_priority`].
pub const DEFAULT_OFF_ROUTE_PRIORITY: f32 = 0.6;

impl Default for RspGraphSubdivisionConfig {
	fn default() -> Self {
		Self {
			orientation_jitter: 15.0_f64.to_radians(),
			off_route_priority: DEFAULT_OFF_ROUTE_PRIORITY,
		}
	}
}

/// Child arrangement of a form, in the pattern's own frame.
#[derive(Clone, Debug, PartialEq)]
pub struct RspPattern {
	/// Direction of each child from the parent (radians, pattern frame). Offsets are
	/// evenly spaced, so child directions repeat with period `2π / offsets.len()`.
	pub offsets: Vec<f64>,
	/// Sibling edges `(i, j)`: child `j` (subject) relative to child `i` (reference).
	/// Ternary Open lists all three sides; [`open_drop`] removes one per split.
	pub sibling_edges: Vec<(usize, usize)>,
}

/// Design input: one node at `level` and no edges (the current flow's seed, as a graph).
pub fn single_node_design(level: i32) -> RspGraph {
	let id = RspNodeId(0);
	RspGraph {
		nodes: BTreeMap::from([(id, RspNode {
			id,
			level: level.max(0),
			parent: None,
			priority: 1.0,
		})]),
		constraints: Vec::new(),
	}
}

/// Design input: the start (node 0) and the end (node 1) of a level, both at `level`, with the
/// end lying east of the start.
pub fn start_end_design(level: i32) -> RspGraph {
	let level = level.max(0);
	let node = |id: u32| {
		(RspNodeId(id), RspNode {
			id: RspNodeId(id),
			level,
			parent: None,
			priority: 1.0,
		})
	};
	RspGraph {
		nodes: BTreeMap::from([node(0), node(1)]),
		constraints: vec![RspConstraint {
			subject: RspNodeId(1),
			angle: 0.0,
			reference: RspNodeId(0),
		}],
	}
}

/// Pattern of a form: Binary children face each other along one axis; Ternary children sit
/// 120° apart (all three sides listed).
pub fn pattern_for(form: RspSplitForm) -> RspPattern {
	match form {
		RspSplitForm::Binary => RspPattern {
			offsets: vec![0.0, PI],
			sibling_edges: vec![(0, 1)],
		},
		RspSplitForm::TernaryOpen | RspSplitForm::TernaryClosed => RspPattern {
			offsets: (0..3).map(|k| PI / 2.0 + (k as f64) * TAU / 3.0).collect(),
			sibling_edges: vec![(0, 1), (1, 2), (2, 0)],
		},
	}
}

/// An inherited edge seen from one endpoint.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspExit {
	/// Index of the edge in the graph's constraints.
	pub edge: usize,
	/// Intended direction from the node toward its neighbour (radians).
	pub direction: f64,
}

/// Every edge of `node`, with the direction toward the neighbour: the edge's angle when
/// `node` is the reference, the opposite angle when it is the subject.
pub fn inherited_exits(graph: &RspGraph, node: RspNodeId) -> Vec<RspExit> {
	graph
		.constraints
		.iter()
		.enumerate()
		.filter_map(|(edge, c)| {
			let angle = f64::from(c.angle);
			if c.reference == node {
				Some(RspExit { edge, direction: angle })
			} else if c.subject == node {
				Some(RspExit { edge, direction: angle + PI })
			} else {
				None
			}
		})
		.collect()
}

/// `angle` wrapped into `[-π, π)`.
pub fn wrap_angle(angle: f64) -> f64 {
	(angle + PI).rem_euclid(TAU) - PI
}

/// Rotation of `pattern` before jitter, and how far it may turn without changing which
/// child any exit goes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspOrientation {
	pub rotation: f64,
	/// Largest turn (either way) that keeps every exit closest to the same child.
	pub slack: f64,
}

/// Orient `pattern` so its child directions cover the exit `directions` as tightly as
/// possible.
///
/// Child directions repeat with period `P = 2π / n`, so directions are compared mod `P`.
/// The smallest arc (mod `P`) holding all of them is the complement of the largest gap
/// between them; the first child's direction goes to that arc's centre. Every exit then
/// lies within half the arc of some child direction, and `slack = P/2 − arc/2`.
/// With no exits the rotation is 0 and the slack is `P/2`.
pub fn orient_pattern(pattern: &RspPattern, directions: &[f64]) -> RspOrientation {
	let period = TAU / pattern.offsets.len() as f64;
	if directions.is_empty() {
		return RspOrientation {
			rotation: 0.0,
			slack: period / 2.0,
		};
	}
	let mut reduced: Vec<f64> = directions.iter().map(|d| d.rem_euclid(period)).collect();
	reduced.sort_by(f64::total_cmp);
	// Largest gap: from reduced[i] forward to the next one (the last wraps by one period).
	let n = reduced.len();
	let (mut best_gap, mut best_index) = (f64::NEG_INFINITY, 0usize);
	for i in 0..n {
		let next = if i + 1 < n { reduced[i + 1] } else { reduced[0] + period };
		let gap = next - reduced[i];
		if gap > best_gap {
			best_gap = gap;
			best_index = i;
		}
	}
	let arc = period - best_gap;
	let arc_start = if best_index + 1 < n { reduced[best_index + 1] } else { reduced[0] };
	let centre = arc_start + arc / 2.0;
	RspOrientation {
		rotation: centre - pattern.offsets[0],
		slack: (period - arc) / 2.0,
	}
}

/// Bounded random turn: uniform in `±min(max_jitter, slack / 2)`. Using half the slack
/// keeps a margin, so the turn never changes which child an exit goes to.
/// Always consumes one roll.
pub fn jitter_rotation(orientation: RspOrientation, max_jitter: f64, dice: &mut Dice) -> f64 {
	let limit = max_jitter.max(0.0).min(orientation.slack / 2.0);
	let unit = f64::from(dice.get_float_range(-1.0, 1.0));
	orientation.rotation + unit * limit
}

/// Child index for each exit: the child whose direction (`rotation + offset`) is
/// angularly closest; ties go to the lowest index.
pub fn assign_exits(pattern: &RspPattern, rotation: f64, exits: &[RspExit]) -> Vec<usize> {
	exits
		.iter()
		.map(|exit| {
			let mut best = (f64::INFINITY, 0usize);
			for (child, offset) in pattern.offsets.iter().enumerate() {
				let distance = wrap_angle(exit.direction - (rotation + offset)).abs();
				if distance < best.0 {
					best = (distance, child);
				}
			}
			best.1
		})
		.collect()
}

/// Ternary Open: the side to leave out. The hub is the child holding the most exits; the
/// dropped side joins the other two, so routes through the parent pass the hub. Dice pick
/// among tied hubs (one roll only when there is a tie).
pub fn open_drop(assignment: &[usize], dice: &mut Dice) -> (usize, usize) {
	let mut counts = [0usize; 3];
	for child in assignment {
		counts[*child] += 1;
	}
	let most = *counts.iter().max().expect("three children");
	let tied: Vec<usize> = (0..3).filter(|c| counts[*c] == most).collect();
	let hub = if tied.len() == 1 { tied[0] } else { dice.from_slice(&tied) };
	((hub + 1) % 3, (hub + 2) % 3)
}

/// Intended direction of child `j` relative to child `i` in a pattern turned by `rotation`.
pub fn sibling_angle(pattern: &RspPattern, rotation: f64, i: usize, j: usize) -> f64 {
	let unit = |angle: f64| (angle.cos(), angle.sin());
	let (xi, yi) = unit(rotation + pattern.offsets[i]);
	let (xj, yj) = unit(rotation + pattern.offsets[j]);
	(yj - yi).atan2(xj - xi)
}

/// Children and new sibling edges of one split, plus where each exit went.
#[derive(Clone, Debug, PartialEq)]
pub struct RspGraphSplit {
	pub form: RspSplitForm,
	/// Pattern rotation after jitter (radians): child `k` faces `rotation + offsets[slots[k]]`.
	pub rotation: f64,
	/// The children that exist. Yield may drop some of the pattern's children, so read each
	/// child's pattern slot from `slots`, never from its index here.
	pub children: Vec<RspNodeId>,
	/// Pattern slot (index into the pattern's offsets) of each child, parallel to `children`.
	pub slots: Vec<usize>,
	/// Child id for each inherited edge index of the parent.
	pub exit_children: BTreeMap<usize, RspNodeId>,
	pub sibling_edges: Vec<RspConstraint>,
}

/// Split one parent: orient its pattern, add bounded jitter, assign exits, drop a
/// Ternary Open side, and give sibling edges their pattern directions.
pub fn split_graph_node(
	graph: &RspGraph,
	parent: RspNodeId,
	form: RspSplitForm,
	next_id: &mut u32,
	dice: &mut Dice,
	config: &RspGraphSubdivisionConfig,
) -> RspGraphSplit {
	let pattern = pattern_for(form);
	let exits = inherited_exits(graph, parent);
	let directions: Vec<f64> = exits.iter().map(|e| e.direction).collect();
	let rotation = jitter_rotation(
		orient_pattern(&pattern, &directions),
		config.orientation_jitter,
		dice,
	);
	let assignment = assign_exits(&pattern, rotation, &exits);

	let children: Vec<RspNodeId> = pattern
		.offsets
		.iter()
		.map(|_| {
			let id = RspNodeId(*next_id);
			*next_id = next_id.saturating_add(1);
			id
		})
		.collect();

	let mut sides = pattern.sibling_edges.clone();
	if form == RspSplitForm::TernaryOpen {
		let dropped = open_drop(&assignment, dice);
		sides.retain(|&(i, j)| (i, j) != dropped && (j, i) != dropped);
	}
	let sibling_edges = sides
		.into_iter()
		.map(|(i, j)| RspConstraint {
			subject: children[j],
			angle: sibling_angle(&pattern, rotation, i, j) as RspAngle,
			reference: children[i],
		})
		.collect();

	let exit_children = exits
		.iter()
		.zip(&assignment)
		.map(|(exit, child)| (exit.edge, children[*child]))
		.collect();

	RspGraphSplit {
		form,
		rotation,
		slots: (0..children.len()).collect(),
		children,
		exit_children,
		sibling_edges,
	}
}

impl RspGraphSplit {
	/// Each child with its direction from the parent's anchor (radians).
	pub fn child_directions(&self) -> impl Iterator<Item = (RspNodeId, f64)> + '_ {
		let pattern = pattern_for(self.form);
		self.children
			.iter()
			.zip(&self.slots)
			.map(move |(child, slot)| (*child, self.rotation + pattern.offsets[*slot]))
	}

	/// The child in pattern slot `slot`, if it exists.
	pub fn child_in_slot(&self, slot: usize) -> Option<RspNodeId> {
		self.slots.iter().position(|s| *s == slot).map(|k| self.children[k])
	}
}

/// Graph subdivision output: one graph per pass (the design first) and the splits of each pass.
/// `splits[k]` (by parent) turns `graphs[k]` into `graphs[k + 1]`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspGraphHistory {
	pub graphs: Vec<RspGraph>,
	pub splits: Vec<BTreeMap<RspNodeId, RspGraphSplit>>,
	/// Nodes yield dropped, in the order they went. A dropped node appears in no graph and no
	/// split; its id is never reused.
	pub dropped: Vec<RspNodeId>,
}

impl RspGraphHistory {
	/// A history of just the design.
	pub fn from_design(design: RspGraph) -> Self {
		Self {
			graphs: vec![design],
			splits: Vec::new(),
			dropped: Vec::new(),
		}
	}

	/// One more than the largest id ever used (in any graph, or dropped).
	pub fn next_id(&self) -> u32 {
		self.graphs
			.iter()
			.flat_map(|g| g.nodes.keys())
			.chain(&self.dropped)
			.map(|id| id.0.saturating_add(1))
			.max()
			.unwrap_or(0)
	}
}

/// One pass: every node with `level > 0` is replaced by its pattern's children at
/// `level - 1`. Returns the new graph and the splits by parent (empty when nothing splits).
/// New ids start at `first_id`, which must exceed every id used so far
/// ([`RspGraphHistory::next_id`]).
///
/// Forms come from per-level pools ([`allocate_split_forms`]), as in the current flow. Each
/// parent reads only `graph`, so splits do not depend on each other. Every inherited edge
/// keeps its index and its exact angle; its endpoints become the children its exits were
/// assigned to. Sibling edges are appended after the inherited ones.
pub fn subdivide_graph_pass(
	graph: &RspGraph,
	dice: &mut Dice,
	loop_weight: f32,
	config: &RspGraphSubdivisionConfig,
	first_id: u32,
) -> (RspGraph, BTreeMap<RspNodeId, RspGraphSplit>) {
	let loop_weight = clamp_loop_weight(loop_weight);
	let mut parents_by_level: BTreeMap<i32, Vec<RspNodeId>> = BTreeMap::new();
	for node in graph.nodes.values() {
		if node.level > 0 {
			parents_by_level.entry(node.level).or_default().push(node.id);
		}
	}
	if parents_by_level.is_empty() {
		return (graph.clone(), BTreeMap::new());
	}

	let mut next_id = first_id;
	let off_route = clamp_off_route_priority(config.off_route_priority);

	let mut splits: BTreeMap<RspNodeId, RspGraphSplit> = BTreeMap::new();
	for parents in parents_by_level.values() {
		let forms = allocate_split_forms(parents.len(), dice, loop_weight);
		for (parent, form) in parents.iter().zip(forms) {
			let split = split_graph_node(graph, *parent, form, &mut next_id, dice, config);
			splits.insert(*parent, split);
		}
	}

	let mut nodes: BTreeMap<RspNodeId, RspNode> = BTreeMap::new();
	for node in graph.nodes.values() {
		match splits.get(&node.id) {
			Some(split) => {
				let carriers: Vec<RspNodeId> = split.exit_children.values().copied().collect();
				for (k, child) in split.children.iter().enumerate() {
					let on_route = carriers.contains(child) || (carriers.is_empty() && k == 0);
					nodes.insert(*child, RspNode {
						id: *child,
						level: node.level - 1,
						parent: Some(node.id),
						priority: if on_route { node.priority } else { node.priority * off_route },
					});
				}
			}
			None => {
				nodes.insert(node.id, *node);
			}
		}
	}

	let endpoint = |node: RspNodeId, edge: usize| match splits.get(&node) {
		Some(split) => split.exit_children[&edge],
		None => node,
	};
	let mut constraints: Vec<RspConstraint> = graph
		.constraints
		.iter()
		.enumerate()
		.map(|(edge, c)| RspConstraint {
			subject: endpoint(c.subject, edge),
			angle: c.angle,
			reference: endpoint(c.reference, edge),
		})
		.collect();
	for split in splits.values() {
		constraints.extend(split.sibling_edges.iter().copied());
	}

	(RspGraph { nodes, constraints }, splits)
}

/// `off_route_priority` limited to `(0, 1]`; anything else (including NaN) is the default.
pub fn clamp_off_route_priority(value: f32) -> f32 {
	if value > 0.0 && value <= 1.0 {
		value
	} else {
		DEFAULT_OFF_ROUTE_PRIORITY
	}
}

/// Repeat [`subdivide_graph_pass`] until every node has `level == 0`. The first graph is
/// `design`; each later one is the result of one pass. Nothing is dropped (generation with
/// yield is [`crate::generate_layout`]).
pub fn subdivide_graph_fully(
	design: RspGraph,
	dice: &mut Dice,
	loop_weight: f32,
	config: &RspGraphSubdivisionConfig,
) -> RspGraphHistory {
	let mut history = RspGraphHistory::from_design(design);
	while let Some(graph) = history.graphs.last().filter(|g| g.nodes.values().any(|n| n.level > 0)) {
		let (next, splits) = subdivide_graph_pass(graph, dice, loop_weight, config, history.next_id());
		history.graphs.push(next);
		history.splits.push(splits);
	}
	history
}

/// Largest change of an inherited edge's angle from one graph to the next, over all
/// consecutive pairs (radians, in `[0, π]`). Edge `i` of graph `k` is inherited by edge `i`
/// of graph `k + 1` (both subdivision passes keep inherited edges at their index).
/// 0 when there is nothing to compare.
pub fn inherited_direction_drift<'a>(graphs: impl IntoIterator<Item = &'a RspGraph>) -> f64 {
	let graphs: Vec<&RspGraph> = graphs.into_iter().collect();
	let mut drift = 0.0f64;
	for pair in graphs.windows(2) {
		for (before, after) in pair[0].constraints.iter().zip(&pair[1].constraints) {
			let change = wrap_angle(f64::from(after.angle) - f64::from(before.angle)).abs();
			drift = drift.max(change);
		}
	}
	drift
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::DEFAULT_LOOP_WEIGHT;
	use std::collections::BTreeSet;

	const EPS: f64 = 1e-9;

	fn config() -> RspGraphSubdivisionConfig {
		RspGraphSubdivisionConfig::default()
	}

	fn exit(edge: usize, direction: f64) -> RspExit {
		RspExit { edge, direction }
	}

	fn connected(graph: &RspGraph) -> bool {
		let Some(first) = graph.nodes.keys().next() else {
			return true;
		};
		let mut seen = BTreeSet::from([*first]);
		let mut stack = vec![*first];
		while let Some(node) = stack.pop() {
			for c in &graph.constraints {
				for (a, b) in [(c.subject, c.reference), (c.reference, c.subject)] {
					if a == node && seen.insert(b) {
						stack.push(b);
					}
				}
			}
		}
		seen.len() == graph.nodes.len()
	}

	/// Every node id ever created, mapped to its parent.
	fn parents(graphs: &[RspGraph]) -> BTreeMap<RspNodeId, Option<RspNodeId>> {
		graphs
			.iter()
			.flat_map(|g| g.nodes.values().map(|n| (n.id, n.parent)))
			.collect()
	}

	fn root_of(parents: &BTreeMap<RspNodeId, Option<RspNodeId>>, mut id: RspNodeId) -> RspNodeId {
		while let Some(Some(parent)) = parents.get(&id) {
			id = *parent;
		}
		id
	}

	#[test]
	fn start_end_design_has_one_eastward_edge() {
		let design = start_end_design(3);
		assert_eq!(design.nodes.len(), 2);
		assert!(design.nodes.values().all(|n| n.level == 3 && n.parent.is_none()));
		assert_eq!(design.constraints, vec![RspConstraint {
			subject: RspNodeId(1),
			angle: 0.0,
			reference: RspNodeId(0),
		}]);
		assert_eq!(inherited_exits(&design, RspNodeId(0)), vec![exit(0, 0.0)]);
		assert_eq!(inherited_exits(&design, RspNodeId(1)), vec![exit(0, PI)]);
	}

	#[test]
	fn single_exit_aligns_a_child() {
		for form in [RspSplitForm::Binary, RspSplitForm::TernaryClosed] {
			let pattern = pattern_for(form);
			for direction in [0.0, 1.0, -2.5, 3.0] {
				let o = orient_pattern(&pattern, &[direction]);
				let child = assign_exits(&pattern, o.rotation, &[exit(0, direction)])[0];
				let error = wrap_angle(direction - (o.rotation + pattern.offsets[child]));
				assert!(error.abs() < EPS, "{form:?} {direction}: {error}");
				let period = TAU / pattern.offsets.len() as f64;
				assert!((o.slack - period / 2.0).abs() < EPS);
			}
		}
	}

	#[test]
	fn perpendicular_exits_go_to_different_binary_children() {
		let pattern = pattern_for(RspSplitForm::Binary);
		let exits = [exit(0, 0.0), exit(1, PI / 2.0)];
		let o = orient_pattern(&pattern, &[0.0, PI / 2.0]);
		let assignment = assign_exits(&pattern, o.rotation, &exits);
		assert_ne!(assignment[0], assignment[1]);
	}

	#[test]
	fn opposite_exits_share_the_binary_axis() {
		// East and west fall on one axis: each binary child faces one of them.
		let pattern = pattern_for(RspSplitForm::Binary);
		let exits = [exit(0, 0.0), exit(1, PI)];
		let o = orient_pattern(&pattern, &[0.0, PI]);
		let assignment = assign_exits(&pattern, o.rotation, &exits);
		assert_ne!(assignment[0], assignment[1]);
		assert!((o.slack - PI / 2.0).abs() < EPS);
	}

	#[test]
	fn jitter_never_changes_assignment() {
		let config = RspGraphSubdivisionConfig {
			orientation_jitter: PI,
			..RspGraphSubdivisionConfig::default()
		};
		for form in [RspSplitForm::Binary, RspSplitForm::TernaryClosed] {
			let pattern = pattern_for(form);
			for seed in 0..200 {
				let mut dice = Dice::new(seed);
				let count = 1 + (seed as usize % 4);
				let exits: Vec<RspExit> = (0..count)
					.map(|edge| exit(edge, f64::from(dice.get_float_range(-3.0, 3.0))))
					.collect();
				let directions: Vec<f64> = exits.iter().map(|e| e.direction).collect();
				let o = orient_pattern(&pattern, &directions);
				let base = assign_exits(&pattern, o.rotation, &exits);
				let turned = jitter_rotation(o, config.orientation_jitter, &mut dice);
				assert!((turned - o.rotation).abs() <= o.slack / 2.0 + EPS);
				assert_eq!(assign_exits(&pattern, turned, &exits), base, "{form:?} seed {seed}");
			}
		}
	}

	#[test]
	fn open_drop_keeps_the_hub_connected() {
		let mut dice = Dice::new(1);
		// Child 2 holds two exits: it is the hub, so the side (0, 1) goes.
		assert_eq!(open_drop(&[2, 0, 2], &mut dice), (0, 1));
		// No exits: any child may be the hub, and the dropped side never touches it.
		for seed in 0..20 {
			let mut dice = Dice::new(seed);
			let (a, b) = open_drop(&[], &mut dice);
			assert_ne!(a, b);
			assert!(a < 3 && b < 3);
		}
	}

	#[test]
	fn sibling_angles_follow_the_pattern() {
		let pattern = pattern_for(RspSplitForm::Binary);
		assert!(wrap_angle(sibling_angle(&pattern, 0.3, 0, 1) - (0.3 + PI)).abs() < EPS);
		let ternary = pattern_for(RspSplitForm::TernaryClosed);
		// Child 1 (210°) relative to child 0 (90°): down and to the left.
		let angle = sibling_angle(&ternary, 0.0, 0, 1);
		assert!(wrap_angle(angle - (-2.0 * PI / 3.0)).abs() < EPS, "{angle}");
	}

	#[test]
	fn full_subdivision_reaches_level_zero_with_frozen_directions() {
		for seed in 0..40 {
			for levels in 0..=3 {
				for loop_weight in [0.0, 0.5, DEFAULT_LOOP_WEIGHT, 1.0] {
					for design in [single_node_design(levels), start_end_design(levels)] {
						let mut dice = Dice::new(seed);
						let graphs =
							subdivide_graph_fully(design.clone(), &mut dice, loop_weight, &config()).graphs;
						assert_eq!(graphs.len(), levels as usize + 1);
						let last = graphs.last().unwrap();
						assert!(last.nodes.values().all(|n| n.level == 0));
						assert_eq!(inherited_direction_drift(&graphs), 0.0);
						for graph in &graphs {
							assert!(connected(graph), "seed {seed} levels {levels}");
						}
						// Every leaf descends from a design node.
						let parents = parents(&graphs);
						for id in last.nodes.keys() {
							assert!(design.nodes.contains_key(&root_of(&parents, *id)));
						}
					}
				}
			}
		}
	}

	#[test]
	fn pass_counts_match_forms() {
		for seed in 0..40 {
			let mut dice = Dice::new(seed);
			let before = start_end_design(2);
			let (after, _) = subdivide_graph_pass(&before, &mut dice, DEFAULT_LOOP_WEIGHT, &config(), 2);
			let mut expected_nodes = 0;
			let mut expected_siblings = 0;
			for parent in before.nodes.keys() {
				let children: Vec<&RspNode> =
					after.nodes.values().filter(|n| n.parent == Some(*parent)).collect();
				expected_nodes += children.len();
				let siblings = after.constraints[before.constraints.len()..]
					.iter()
					.filter(|c| children.iter().any(|n| n.id == c.subject))
					.count();
				// Binary: 1 sibling edge; Ternary Open: 2; Ternary Closed: 3.
				assert!(matches!((children.len(), siblings), (2, 1) | (3, 2) | (3, 3)));
				expected_siblings += siblings;
			}
			assert_eq!(after.nodes.len(), expected_nodes);
			assert_eq!(after.constraints.len(), before.constraints.len() + expected_siblings);
		}
	}

	#[test]
	fn start_end_edge_still_joins_start_and_end() {
		for seed in 0..40 {
			let mut dice = Dice::new(seed);
			let graphs =
				subdivide_graph_fully(start_end_design(3), &mut dice, DEFAULT_LOOP_WEIGHT, &config())
					.graphs;
			let parents = parents(&graphs);
			let edge = graphs.last().unwrap().constraints[0];
			assert_eq!(edge.angle, 0.0);
			assert_eq!(root_of(&parents, edge.reference), RspNodeId(0));
			assert_eq!(root_of(&parents, edge.subject), RspNodeId(1));
		}
	}

	#[test]
	fn subdivision_is_deterministic() {
		let run = |seed: i32, jitter: f64| {
			let mut dice = Dice::new(seed);
			let config = RspGraphSubdivisionConfig {
				orientation_jitter: jitter,
				..RspGraphSubdivisionConfig::default()
			};
			subdivide_graph_fully(start_end_design(3), &mut dice, DEFAULT_LOOP_WEIGHT, &config)
		};
		assert_eq!(run(7, 0.3), run(7, 0.3));
		// Without jitter, a split depends only on its form and exits, not on the dice.
		let still = RspGraphSubdivisionConfig {
			orientation_jitter: 0.0,
			..RspGraphSubdivisionConfig::default()
		};
		let design = start_end_design(1);
		let split = |seed: i32, form: RspSplitForm| {
			let mut next_id = 2;
			split_graph_node(&design, RspNodeId(0), form, &mut next_id, &mut Dice::new(seed), &still)
		};
		for form in [RspSplitForm::Binary, RspSplitForm::TernaryClosed] {
			assert_eq!(split(1, form), split(99, form));
		}
	}

	#[test]
	fn drift_of_a_handmade_history() {
		let before = start_end_design(1);
		let mut after = before.clone();
		after.constraints[0].angle = 0.5;
		after.constraints.push(RspConstraint {
			subject: RspNodeId(0),
			angle: 2.0,
			reference: RspNodeId(1),
		});
		assert!((inherited_direction_drift([&before, &after]) - 0.5).abs() < 1e-6);
		assert_eq!(inherited_direction_drift([&before]), 0.0);
	}

	#[test]
	fn priorities_follow_the_routes_and_never_exceed_the_parent() {
		for seed in 0..40 {
			for off_route in [0.6f32, 0.3, 1.0] {
				for design in [single_node_design(3), start_end_design(3)] {
					let config = RspGraphSubdivisionConfig {
						off_route_priority: off_route,
						..config()
					};
					let history = subdivide_graph_fully(design, &mut Dice::new(seed), DEFAULT_LOOP_WEIGHT, &config);
					let all: BTreeMap<RspNodeId, RspNode> =
						history.graphs.iter().flat_map(|g| g.nodes.iter().map(|(k, v)| (*k, *v))).collect();
					for (k, pass) in history.splits.iter().enumerate() {
						for (parent, split) in pass {
							let p = all[parent].priority;
							let carriers: BTreeSet<RspNodeId> = split.exit_children.values().copied().collect();
							for (i, child) in split.children.iter().enumerate() {
								let c = all[child].priority;
								assert!(c <= p, "seed {seed} pass {k}");
								let on_route = carriers.contains(child) || (carriers.is_empty() && i == 0);
								let expected = if on_route { p } else { p * off_route };
								assert_eq!(c, expected);
							}
						}
					}
					if off_route == 1.0 {
						assert!(all.values().all(|n| n.priority == 1.0));
					}
					// The design's connection is carried at full priority down to the leaves.
					let last = history.graphs.last().unwrap();
					if let Some(edge) = last.constraints.first().filter(|_| !history.graphs[0].constraints.is_empty()) {
						assert_eq!(last.nodes[&edge.reference].priority, 1.0);
						assert_eq!(last.nodes[&edge.subject].priority, 1.0);
					}
				}
			}
		}
	}

	#[test]
	fn slots_match_the_pattern() {
		for seed in 0..20 {
			let history = subdivide_graph_fully(start_end_design(3), &mut Dice::new(seed), DEFAULT_LOOP_WEIGHT, &config());
			for split in history.splits.iter().flat_map(|p| p.values()) {
				let pattern = pattern_for(split.form);
				assert_eq!(split.slots, (0..pattern.offsets.len()).collect::<Vec<_>>());
				for (k, (child, direction)) in split.child_directions().enumerate() {
					assert_eq!(child, split.children[k]);
					assert_eq!(direction, split.rotation + pattern.offsets[k]);
					assert_eq!(split.child_in_slot(k), Some(child));
				}
			}
			assert_eq!(history.next_id(), history.graphs.last().unwrap().nodes.keys().last().unwrap().0 + 1);
		}
	}
}

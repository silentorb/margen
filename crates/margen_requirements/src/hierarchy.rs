//! The hierarchy, read from the store: RSP's graph subdivision, decided one split at a time.
//!
//! The rooms requirements name are the **design nodes** (graph 0), every one at level `depth`.
//! Each split is a decision ([`Known::Split`], RSP's `RspGraphSplit`), and each level's graph is
//! rebuilt from the one above it exactly as RSP's `subdivide_graph_pass` does: inherited edges
//! keep their index and angle and move to the child their exit went to, and sibling edges follow,
//! by parent id. Design edges are the design connections, their angles the directions the design
//! rooms' links froze.
//!
//! The **leaves** (level 0) are what the world is made of. Every design connection is carried
//! down to exactly one leaf edge (its **carrier**), so requirements between design rooms apply to
//! that edge. [`leaf_view`] reads the requirements in force at the leaves: every leaf edge's
//! frozen direction, and the design requirements moved to their carriers.

use std::collections::{BTreeMap, BTreeSet};

use margen_resolution::{NodeId, StatementId, Status};
use margen_rsp::{RspConstraint, RspGraph, RspNode, RspNodeId, RspPoint};
use margen_rsp_generation::RspGraphSplit;

use crate::model::{pair, RequirementsConfig, RoomId};
use crate::statements::{nodes, positions, view, waypoint_nodes, ApproachFact, DirectionFact, Known, MargenStatement, MinimumFact, StatementKind, View};

/// One level's graph, with the statement that froze each edge's direction (the design
/// connection for an inherited edge, the split for a sibling edge).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Level {
	pub graph: RspGraph,
	pub sources: Vec<StatementId>,
}

fn active(statements: &[MargenStatement]) -> impl Iterator<Item = (StatementId, &Known)> {
	statements.iter().enumerate().filter(|(_, s)| s.status == Status::Active).filter_map(|(id, s)| match &s.requirement {
		StatementKind::Known(known) => Some((id, known)),
		_ => None,
	})
}

/// The design rooms' level: how many times each is subdivided (0 without a depth).
pub fn depth(statements: &[MargenStatement]) -> usize {
	design_nodes(statements).iter().map(|n| n.level.max(0) as usize).max().unwrap_or(0)
}

/// The design nodes: the rooms requirements name, in id order.
pub fn design_nodes(statements: &[MargenStatement]) -> Vec<RspNode> {
	let waypoints = waypoint_nodes(statements);
	nodes(statements).into_iter().filter(|n| n.parent.is_none() && !waypoints.contains(&(n.id.0 as usize))).collect()
}

/// Every split by parent, with the statement that decided it.
pub fn splits(statements: &[MargenStatement]) -> BTreeMap<NodeId, (StatementId, RspGraphSplit)> {
	active(statements)
		.filter_map(|(id, k)| match k {
			Known::Split { parent, split } => Some((*parent, (id, split.clone()))),
			_ => None,
		})
		.collect()
}

/// The nodes that aren't split: the leaves, and the waypoints routes add.
pub fn final_nodes(statements: &[MargenStatement]) -> Vec<NodeId> {
	let split = splits(statements);
	nodes(statements).into_iter().map(|n| n.id.0 as usize).filter(|n| !split.contains_key(n)).collect()
}

/// The positions of the final nodes, in id order.
pub fn final_positions(statements: &[MargenStatement]) -> BTreeMap<NodeId, RspPoint> {
	let positions = positions(statements);
	final_nodes(statements).into_iter().filter_map(|n| positions.get(&n).map(|p| (n, *p))).collect()
}

/// The design graph: the design nodes and connections. An edge's angle is the direction from
/// its first room to its second, once both are placed (0 before that).
fn design_level(statements: &[MargenStatement]) -> Level {
	let positions = positions(statements);
	let mut level = Level::default();
	for node in design_nodes(statements) {
		level.graph.nodes.insert(node.id, node);
	}
	for (id, known) in active(statements) {
		if let Known::Connection((a, b)) = known {
			let angle = match (positions.get(a), positions.get(b)) {
				(Some(p), Some(q)) => (q.y - p.y).atan2(q.x - p.x),
				_ => 0.0,
			};
			level.graph.constraints.push(RspConstraint { subject: RspNodeId(*b as u32), angle: angle as f32, reference: RspNodeId(*a as u32) });
			level.sources.push(id);
		}
	}
	level
}

/// The graphs of levels 0 (the design) to `last`, rebuilt from the splits decided so far. Stops
/// early at a level whose nodes aren't all split yet.
pub fn levels(statements: &[MargenStatement], last: usize) -> Vec<Level> {
	let all = nodes(statements);
	let splits = splits(statements);
	let mut levels = vec![design_level(statements)];
	while levels.len() <= last {
		let above = levels.last().unwrap();
		if above.graph.nodes.is_empty() || !above.graph.nodes.keys().all(|id| splits.contains_key(&(id.0 as usize))) {
			break;
		}
		let mut level = Level::default();
		for node in &all {
			if node.parent.is_some_and(|p| above.graph.nodes.contains_key(&p)) {
				level.graph.nodes.insert(node.id, *node);
			}
		}
		let endpoint = |node: RspNodeId, edge: usize| splits[&(node.0 as usize)].1.exit_children[&edge];
		for (edge, (c, source)) in above.graph.constraints.iter().zip(&above.sources).enumerate() {
			level.graph.constraints.push(RspConstraint { subject: endpoint(c.subject, edge), angle: c.angle, reference: endpoint(c.reference, edge) });
			level.sources.push(*source);
		}
		for parent in above.graph.nodes.keys() {
			let (source, split) = &splits[&(parent.0 as usize)];
			level.graph.constraints.extend(split.sibling_edges.iter().copied());
			level.sources.extend(split.sibling_edges.iter().map(|_| *source));
		}
		levels.push(level);
	}
	levels
}

/// Every node's parent.
pub fn parents(statements: &[MargenStatement]) -> BTreeMap<NodeId, NodeId> {
	nodes(statements).into_iter().filter_map(|n| n.parent.map(|p| (n.id.0 as usize, p.0 as usize))).collect()
}

/// The design room a node descends from (itself for a design room).
pub fn design_ancestor(parents: &BTreeMap<NodeId, NodeId>, node: NodeId) -> NodeId {
	let mut at = node;
	while let Some(p) = parents.get(&at) {
		at = *p;
	}
	at
}

/// A node and its ancestors, up to its design room.
pub fn ancestry(parents: &BTreeMap<NodeId, NodeId>, node: NodeId) -> Vec<NodeId> {
	let mut chain = vec![node];
	while let Some(p) = parents.get(chain.last().unwrap()) {
		chain.push(*p);
	}
	chain
}

/// Each design connection (lower room first) and the leaf edge carrying it, as (the leaf under
/// the connection's first room, the leaf under its second). Empty until every level is split.
pub fn carriers(statements: &[MargenStatement]) -> BTreeMap<(RoomId, RoomId), (NodeId, NodeId)> {
	let depth = depth(statements);
	let levels = levels(statements, depth);
	let Some(leaf) = levels.get(depth) else {
		return BTreeMap::new();
	};
	let design = &levels[0].graph;
	design
		.constraints
		.iter()
		.zip(&leaf.graph.constraints)
		.map(|(d, l)| ((d.reference.0 as usize, d.subject.0 as usize), (l.reference.0 as usize, l.subject.0 as usize)))
		.collect()
}

/// The requirements in force at the leaves, leaving out `excluded`: the leaf edges as
/// connections, each with its frozen direction within its tolerance by priority, and the design
/// requirements on connected rooms moved to their carriers. Without a depth, the design rooms are
/// the leaves and this is the design view.
pub fn leaf_view(statements: &[MargenStatement], excluded: &BTreeSet<StatementId>, config: &RequirementsConfig) -> View {
	let design = view(statements, excluded);
	let depth = depth(statements);
	if depth == 0 {
		return design;
	}
	let levels = levels(statements, depth);
	let Some(leaf) = levels.get(depth) else {
		return design;
	};
	let carriers = carriers(statements);
	let parents = parents(statements);
	let mut out = View { count: design.count, rooms: design.rooms, depth: design.depth, separations: design.separations.clone(), parents: parents.clone(), excluded: design.excluded.clone(), ..View::default() };
	for (index, (c, source)) in leaf.graph.constraints.iter().zip(&leaf.sources).enumerate() {
		let (a, b) = (c.reference.0 as usize, c.subject.0 as usize);
		let carried = levels[0].graph.constraints.get(index).map(|d| pair(d.reference.0 as usize, d.subject.0 as usize));
		let asked = carried.and_then(|d| design.connections.get(&d).copied().flatten());
		out.connections.insert(pair(a, b), asked);
		out.directions.push(DirectionFact { rooms: (a, b), angle: f64::from(c.angle), tolerance: config.leaf_edge_tolerance(&leaf.graph, c), source: *source });
	}
	// A design pair's carrier, oriented from the leaf under `from` to the leaf under `to`.
	let carrier = |from: RoomId, to: RoomId| -> Option<(NodeId, NodeId)> {
		let (x, y) = *carriers.get(&pair(from, to))?;
		Some(if design_ancestor(&parents, x) == from { (x, y) } else { (y, x) })
	};
	for f in &design.directions {
		if let Some(rooms) = carrier(f.rooms.0, f.rooms.1) {
			out.directions.push(DirectionFact { rooms, ..f.clone() });
		}
	}
	for f in &design.minimums {
		if let Some((x, y)) = carrier(f.rooms.0, f.rooms.1) {
			out.minimums.push(MinimumFact { rooms: pair(x, y), ..f.clone() });
		}
	}
	for f in &design.approaches {
		let from = if f.to == f.connection.0 { f.connection.1 } else { f.connection.0 };
		if let Some((x, y)) = carrier(from, f.to) {
			out.approaches.push(ApproachFact { connection: pair(x, y), to: y, ..f.clone() });
		}
	}
	out
}

//! Separation constraints (`docs/rsp-flow.md`).
//!
//! Secondary constraints that keep nodes apart, derived entirely from graph subdivision
//! (graph subdivision). Each split records one separation per pair of its children, along the
//! pattern line between them, and it applies to their whole subtrees: a relative BSP
//! tree. Any two nodes are separated by the record made where their ancestry parted.

use margen_rsp::{RspAngle, RspNodeId};
use std::collections::BTreeMap;
use std::f64::consts::PI;

use crate::graph_subdivision::{pattern_for, sibling_angle, wrap_angle, RspGraphHistory};

/// Everything under `subject` (the node and its descendants) lies on the `angle` side of a
/// line, and everything under `reference` on the other side. The minimum gap is left to
/// distance resolution.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspSeparation {
	pub reference: RspNodeId,
	pub subject: RspNodeId,
	pub angle: RspAngle,
}

/// A design input that cannot be separated.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RspSeparationError {
	/// Two design nodes are not joined by an edge, so nothing says which side each is on.
	UnseparatedDesignNodes { a: RspNodeId, b: RspNodeId },
	/// Two design nodes are joined by edges that point different ways.
	ConflictingDesignEdges { a: RspNodeId, b: RspNodeId },
}

/// Angle difference below which two design edges count as the same direction.
const SAME_DIRECTION_EPS: f64 = 1e-6;

/// One separation per pair of design nodes, taken from the edge that joins them.
pub fn design_separations(
	history: &RspGraphHistory,
) -> Result<Vec<RspSeparation>, RspSeparationError> {
	let Some(design) = history.graphs.first() else {
		return Ok(Vec::new());
	};
	let ids: Vec<RspNodeId> = design.nodes.keys().copied().collect();
	let mut separations = Vec::new();
	for (k, a) in ids.iter().enumerate() {
		for b in &ids[k + 1..] {
			let joining: Vec<_> = design
				.constraints
				.iter()
				.filter(|c| (c.reference, c.subject) == (*a, *b) || (c.reference, c.subject) == (*b, *a))
				.collect();
			let Some(first) = joining.first() else {
				return Err(RspSeparationError::UnseparatedDesignNodes { a: *a, b: *b });
			};
			// Direction of b relative to a, for each joining edge.
			let toward_b = |c: &&margen_rsp::RspConstraint| {
				let angle = f64::from(c.angle);
				if c.reference == *a { angle } else { angle + PI }
			};
			let direction = toward_b(first);
			if joining
				.iter()
				.any(|c| wrap_angle(toward_b(c) - direction).abs() > SAME_DIRECTION_EPS)
			{
				return Err(RspSeparationError::ConflictingDesignEdges { a: *a, b: *b });
			}
			separations.push(RspSeparation {
				reference: first.reference,
				subject: first.subject,
				angle: first.angle,
			});
		}
	}
	Ok(separations)
}

/// One separation per pair of children of every split. The pairs are the pattern's sides
/// (all of them, including the side a Ternary Open split leaves unconnected), in the same
/// orientation as its sibling edges, so a separation and its edge share the exact angle.
pub fn split_separations(history: &RspGraphHistory) -> Vec<RspSeparation> {
	let mut separations = Vec::new();
	for pass in &history.splits {
		for split in pass.values() {
			let pattern = pattern_for(split.form);
			for &(i, j) in &pattern.sibling_edges {
				// A side whose child yield dropped has nothing left to separate.
				let (Some(reference), Some(subject)) = (split.child_in_slot(i), split.child_in_slot(j)) else {
					continue;
				};
				separations.push(RspSeparation {
					reference,
					subject,
					angle: sibling_angle(&pattern, split.rotation, i, j) as RspAngle,
				});
			}
		}
	}
	separations
}

/// Separations: design separations followed by split separations.
pub fn derive_separations(
	history: &RspGraphHistory,
) -> Result<Vec<RspSeparation>, RspSeparationError> {
	let mut separations = design_separations(history)?;
	separations.extend(split_separations(history));
	Ok(separations)
}

/// Lookup structure for [`separating_direction`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspSeparationIndex {
	/// Parent of every node ever created (`None` for design nodes).
	pub parents: BTreeMap<RspNodeId, Option<RspNodeId>>,
	/// Separation angle by `(reference, subject)`.
	pub by_pair: BTreeMap<(RspNodeId, RspNodeId), RspAngle>,
}

pub fn index_separations(
	history: &RspGraphHistory,
	separations: &[RspSeparation],
) -> RspSeparationIndex {
	RspSeparationIndex {
		parents: node_parents(history),
		by_pair: separations
			.iter()
			.map(|s| ((s.reference, s.subject), s.angle))
			.collect(),
	}
}

/// `id` followed by its ancestors, up to its design node.
fn ancestry(parents: &BTreeMap<RspNodeId, Option<RspNodeId>>, id: RspNodeId) -> Vec<RspNodeId> {
	let mut chain = vec![id];
	while let Some(Some(parent)) = parents.get(chain.last().expect("non-empty")) {
		chain.push(*parent);
	}
	chain
}

/// Where the ancestry of `a` and `b` parted: the ancestors (or the nodes themselves) that
/// are children of their lowest common ancestor, or their design nodes. `None` when
/// `a == b` or one is an ancestor of the other.
pub(crate) fn parting_sides(
	parents: &BTreeMap<RspNodeId, Option<RspNodeId>>,
	a: RspNodeId,
	b: RspNodeId,
) -> Option<(RspNodeId, RspNodeId)> {
	let chain_a = ancestry(parents, a);
	let chain_b = ancestry(parents, b);
	// Strip the shared tail (common ancestors); the last remaining entries parted there.
	let shared = chain_a
		.iter()
		.rev()
		.zip(chain_b.iter().rev())
		.take_while(|(x, y)| x == y)
		.count();
	let side_a = *chain_a.get(chain_a.len().checked_sub(shared + 1)?)?;
	let side_b = *chain_b.get(chain_b.len().checked_sub(shared + 1)?)?;
	Some((side_a, side_b))
}

/// Parent of every node in `history` (`None` for design nodes).
pub(crate) fn node_parents(history: &RspGraphHistory) -> BTreeMap<RspNodeId, Option<RspNodeId>> {
	history
		.graphs
		.iter()
		.flat_map(|g| g.nodes.values().map(|n| (n.id, n.parent)))
		.collect()
}

pub fn separating_direction(index: &RspSeparationIndex, a: RspNodeId, b: RspNodeId) -> Option<f64> {
	let (side_a, side_b) = parting_sides(&index.parents, a, b)?;
	if let Some(angle) = index.by_pair.get(&(side_a, side_b)) {
		return Some(f64::from(*angle));
	}
	index
		.by_pair
		.get(&(side_b, side_a))
		.map(|angle| f64::from(*angle) + PI)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::graph_subdivision::{
		single_node_design, start_end_design, subdivide_graph_fully, RspGraphSubdivisionConfig,
	};
	use crate::DEFAULT_LOOP_WEIGHT;
	use margen_rsp::{RspConstraint, RspGraph};
	use mythic_dice::Dice;

	fn histories() -> Vec<RspGraphHistory> {
		let mut out = Vec::new();
		for seed in 0..25 {
			for levels in 0..=3 {
				for loop_weight in [0.0, 0.5, DEFAULT_LOOP_WEIGHT, 1.0] {
					for design in [single_node_design(levels), start_end_design(levels)] {
						let mut dice = Dice::new(seed);
						out.push(subdivide_graph_fully(
							design,
							&mut dice,
							loop_weight,
							&RspGraphSubdivisionConfig::default(),
						));
					}
				}
			}
		}
		out
	}

	fn pairs(n: usize) -> usize {
		n * n.saturating_sub(1) / 2
	}

	#[test]
	fn one_separation_per_child_pair_and_design_pair() {
		for history in histories() {
			let separations = derive_separations(&history).expect("designs are separable");
			let expected = pairs(history.graphs[0].nodes.len())
				+ history
					.splits
					.iter()
					.flat_map(|pass| pass.values())
					.map(|split| pairs(split.children.len()))
					.sum::<usize>();
			assert_eq!(separations.len(), expected);
		}
	}

	#[test]
	fn every_pair_of_final_nodes_is_separated_symmetrically() {
		for history in histories() {
			let separations = derive_separations(&history).unwrap();
			let index = index_separations(&history, &separations);
			let ids: Vec<RspNodeId> = history.graphs.last().unwrap().nodes.keys().copied().collect();
			for (k, a) in ids.iter().enumerate() {
				assert_eq!(separating_direction(&index, *a, *a), None);
				for b in &ids[k + 1..] {
					let ab = separating_direction(&index, *a, *b).expect("separated");
					let ba = separating_direction(&index, *b, *a).expect("separated");
					assert!(wrap_angle(ab - (ba + PI)).abs() < 1e-9);
				}
			}
		}
	}

	#[test]
	fn every_edge_matches_its_separation_exactly() {
		for history in histories() {
			let separations = derive_separations(&history).unwrap();
			let index = index_separations(&history, &separations);
			for graph in &history.graphs {
				for edge in &graph.constraints {
					assert_eq!(
						separating_direction(&index, edge.reference, edge.subject),
						Some(f64::from(edge.angle))
					);
				}
			}
		}
	}

	#[test]
	fn open_drop_pairs_are_separated_and_binary_matches_its_edge() {
		for history in histories() {
			let separations = derive_separations(&history).unwrap();
			let index = index_separations(&history, &separations);
			for (pass, splits) in history.splits.iter().enumerate() {
				let graph = &history.graphs[pass + 1];
				for split in splits.values() {
					for (k, a) in split.children.iter().enumerate() {
						for b in &split.children[k + 1..] {
							assert!(separating_direction(&index, *a, *b).is_some());
						}
					}
					if split.children.len() == 2 {
						let edge = graph
							.constraints
							.iter()
							.find(|c| c.reference == split.children[0] && c.subject == split.children[1])
							.expect("binary sibling edge");
						assert_eq!(
							separating_direction(&index, split.children[0], split.children[1]),
							Some(f64::from(edge.angle))
						);
					}
				}
			}
		}
	}

	#[test]
	fn pattern_positions_satisfy_their_separations() {
		for history in histories() {
			let separations = split_separations(&history);
			for split in history.splits.iter().flat_map(|pass| pass.values()) {
				let pattern = pattern_for(split.form);
				let position = |id: RspNodeId| {
					let k = split.children.iter().position(|c| *c == id).unwrap();
					let angle = split.rotation + pattern.offsets[k];
					(angle.cos(), angle.sin())
				};
				for s in separations.iter().filter(|s| split.children.contains(&s.subject)) {
					let (rx, ry) = position(s.reference);
					let (sx, sy) = position(s.subject);
					let angle = f64::from(s.angle);
					let along = (sx - rx) * angle.cos() + (sy - ry) * angle.sin();
					assert!(along > 0.5, "{along}");
				}
			}
		}
	}

	#[test]
	fn design_inputs_must_be_separable() {
		let empty = |graph: RspGraph| RspGraphHistory {
			dropped: Vec::new(),
			graphs: vec![graph],
			splits: Vec::new(),
		};
		assert_eq!(derive_separations(&empty(single_node_design(2))), Ok(Vec::new()));

		let mut unjoined = start_end_design(1);
		unjoined.constraints.clear();
		assert_eq!(
			derive_separations(&empty(unjoined)),
			Err(RspSeparationError::UnseparatedDesignNodes {
				a: RspNodeId(0),
				b: RspNodeId(1),
			})
		);

		let mut conflicting = start_end_design(1);
		conflicting.constraints.push(RspConstraint {
			subject: RspNodeId(1),
			angle: 2.0,
			reference: RspNodeId(0),
		});
		assert_eq!(
			derive_separations(&empty(conflicting)),
			Err(RspSeparationError::ConflictingDesignEdges {
				a: RspNodeId(0),
				b: RspNodeId(1),
			})
		);

		// The same direction stated from the other end is not a conflict.
		let mut restated = start_end_design(1);
		restated.constraints.push(RspConstraint {
			subject: RspNodeId(0),
			angle: PI as RspAngle,
			reference: RspNodeId(1),
		});
		assert_eq!(derive_separations(&empty(restated)).map(|s| s.len()), Ok(1));
	}
}

//! Compaction: how layout finds distances (`docs/rsp-flow.md`).
//!
//! The forces rule: connected nodes sit as close as they can be, and stretch only as far
//! as the constraints require. Solved by **hierarchical compaction**: bottom-up, each split
//! places its children's subtrees at the pattern's directions, spaced by the smallest
//! distance that satisfies the split's separations (with a gap) and keeps every edge that
//! crosses the split within its angle tolerance. Each bound is closed-form; there is no
//! search. Positions are in relative units.
//!
//! Layout decides the spacings through the resolution system (`layout_decisions.rs`); this module
//! holds the bounds themselves ([`compact`]), the positions that follow, and their validator.
//!
//! **Orientation priority:** an edge's tolerance depends on its priority, the lower of its
//! two endpoints' priorities: `angle_tolerance` at priority 1, widening linearly to
//! `weak_angle_tolerance` at priority 0. Red routes keep strict directions; weak edges bend.

use margen_rsp::{cross_point, dot_point, length_point, RspNodeId, RspPoint};
use std::collections::BTreeMap;

use crate::graph_subdivision::{wrap_angle, RspGraphHistory};
use crate::separations::{node_parents, parting_sides, RspSeparation};

/// Distance parameters of [`crate::resolve_layout`] (relative units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspDistanceConfig {
	/// Minimum distance between the two sides of every separation.
	pub gap: f64,
	/// Largest deviation (radians) of a priority-1 edge from its intended direction; must
	/// lie in `(0, π/2)`.
	pub angle_tolerance: f64,
	/// Largest deviation (radians) of a priority-0 edge; must lie in `[angle_tolerance, π/2)`.
	pub weak_angle_tolerance: f64,
}

/// Default [`RspDistanceConfig::weak_angle_tolerance`] (60°).
pub const DEFAULT_WEAK_ANGLE_TOLERANCE: f64 = std::f64::consts::FRAC_PI_3;

impl Default for RspDistanceConfig {
	fn default() -> Self {
		Self {
			gap: 1.0,
			angle_tolerance: 20.0_f64.to_radians(),
			weak_angle_tolerance: DEFAULT_WEAK_ANGLE_TOLERANCE,
		}
	}
}

impl RspDistanceConfig {
	/// Tolerance of an edge of `priority`: `angle_tolerance` at 1, `weak_angle_tolerance` at 0.
	pub fn edge_tolerance(&self, priority: f32) -> f64 {
		let weakness = 1.0 - f64::from(priority.clamp(0.0, 1.0));
		self.angle_tolerance + weakness * (self.weak_angle_tolerance - self.angle_tolerance)
	}

	/// This config with no bending: every edge keeps `angle_tolerance`, whatever its
	/// priority. Line-cut claims need it, since they only join rooms whose edges keep close
	/// to their directions; priority still decides what yields.
	pub fn without_bending(self) -> Self {
		Self {
			weak_angle_tolerance: self.angle_tolerance,
			..self
		}
	}

	pub(crate) fn is_valid(&self) -> bool {
		let positive = |v: f64| v.is_finite() && v > 0.0;
		let half_pi = std::f64::consts::FRAC_PI_2;
		positive(self.gap)
			&& positive(self.angle_tolerance)
			&& self.angle_tolerance < half_pi
			&& self.weak_angle_tolerance.is_finite()
			&& self.weak_angle_tolerance >= self.angle_tolerance
			&& self.weak_angle_tolerance < half_pi
	}
}

/// Priority of an edge: the lower of its endpoints' (1 when an endpoint is unknown).
pub fn edge_priority(graph: &margen_rsp::RspGraph, c: &margen_rsp::RspConstraint) -> f32 {
	let of = |id: RspNodeId| graph.nodes.get(&id).map_or(1.0, |n| n.priority);
	of(c.reference).min(of(c.subject))
}

/// Layout's positions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspPlacement {
	/// Every node in the history. Leaves sit at their point; a split node is the anchor
	/// (pattern centre) its children are placed around.
	pub positions: BTreeMap<RspNodeId, RspPoint>,
	/// Spacing chosen for each split, by parent: child `k` sits at `spacing · unit(rotation +
	/// offset_k)` from the parent's anchor.
	pub spacings: BTreeMap<RspNodeId, f64>,
	/// Spacing between the two design nodes (0 for a single design node).
	pub design_spacing: f64,
	/// The gap the placement keeps between the two sides of every separation: layout's
	/// (relative, usually 1), or metres after absolute scale ([`crate::apply_absolute_scale`]).
	pub gap: f64,
}

/// A placement that breaks a constraint (see [`validate_placement`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RspPlacementError {
	MissingPosition(RspNodeId),
	SeparationViolated { reference: RspNodeId, subject: RspNodeId },
	EdgeOutOfTolerance { edge: usize },
}

/// A final-graph edge, seen at the split (or design level) where its endpoints part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspCrossingEdge {
	/// Index in the final graph's constraints.
	pub edge: usize,
	/// Split where the endpoints part (`None`: between the design nodes).
	pub parent: Option<RspNodeId>,
	/// The children of `parent` (or design nodes) the reference and the subject lie under.
	pub reference_side: RspNodeId,
	pub subject_side: RspNodeId,
}

pub(crate) fn unit(angle: f64) -> RspPoint {
	RspPoint::new(angle.cos(), angle.sin())
}

/// Every final-graph edge with the split where its endpoints part.
pub fn crossing_edges(history: &RspGraphHistory) -> Vec<RspCrossingEdge> {
	let Some(last) = history.graphs.last() else {
		return Vec::new();
	};
	let parents = node_parents(history);
	last.constraints
		.iter()
		.enumerate()
		.filter_map(|(edge, c)| {
			let (reference_side, subject_side) = parting_sides(&parents, c.reference, c.subject)?;
			Some(RspCrossingEdge {
				edge,
				parent: parents.get(&reference_side).copied().flatten(),
				reference_side,
				subject_side,
			})
		})
		.collect()
}

/// A subtree's leaves with their positions relative to the subtree's anchor.
pub(crate) type Subtree = Vec<(RspNodeId, RspPoint)>;

/// One child of a split (or a design node) as [`compact`] sees it.
pub(crate) struct Member<'a> {
	pub id: RspNodeId,
	/// Direction of the child from the anchor (unit; zero for the design reference).
	pub direction: RspPoint,
	pub subtree: &'a Subtree,
}

/// The kind of requirement a spacing is as small as.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RspBound {
	/// A separation keeping its gap.
	Separation,
	/// An edge keeping within its direction's tolerance.
	Direction,
}

/// What set a split's spacing: the spacing, the kind of bound, and the two leaves of the binding
/// bound (the farthest-reaching leaves of a separation, or the endpoints of a crossing edge).
/// `leaves` is empty (and `bound` is `None`) when nothing pushes the members apart.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspBinding {
	pub spacing: f64,
	pub bound: Option<RspBound>,
	pub leaves: Vec<RspNodeId>,
}

impl RspBinding {
	fn take(&mut self, value: f64, bound: RspBound, leaves: [RspNodeId; 2]) {
		if value > self.spacing {
			self.spacing = value;
			self.bound = Some(bound);
			self.leaves = leaves.to_vec();
		}
	}
}

/// A crossing edge as [`compact`] sees it: the sides it joins, its endpoints, the endpoint
/// offset within the sides, its intended angle and the tangent of its tolerance.
pub(crate) type CrossingInput = (RspNodeId, RspNodeId, RspNodeId, RspNodeId, RspPoint, f64, f64);

/// Smallest spacing `s` at which members placed at `s · direction` satisfy every
/// separation between them (with `gap`) and keep every crossing edge within its tolerance.
pub(crate) fn compact(
	members: &[Member],
	separations: &BTreeMap<(RspNodeId, RspNodeId), f64>,
	crossings: &[CrossingInput],
	gap: f64,
) -> Result<RspBinding, String> {
	let mut binding = RspBinding::default();
	// Separations: s · n·(u_j − u_i) ≥ gap + max_{p∈i} n·p + max_{q∈j} −n·q.
	for (i, a) in members.iter().enumerate() {
		for b in &members[i + 1..] {
			let (reference, subject, angle) = match separations.get(&(a.id, b.id)) {
				Some(angle) => (a, b, *angle),
				None => match separations.get(&(b.id, a.id)) {
					Some(angle) => (b, a, *angle),
					None => {
						return Err(format!("no separation between {} and {}", a.id.0, b.id.0));
					}
				},
			};
			let normal = unit(angle);
			let reach = |subtree: &Subtree, sign: f64| {
				subtree
					.iter()
					.map(|(id, p)| (sign * dot_point(normal, *p), *id))
					.fold((f64::NEG_INFINITY, RspNodeId(0)), |best, x| if x.0 > best.0 { x } else { best })
			};
			let denominator = dot_point(normal, subject.direction - reference.direction);
			let (r, r_leaf) = reach(reference.subtree, 1.0);
			let (t, t_leaf) = reach(subject.subtree, -1.0);
			binding.take((gap + r + t) / denominator, RspBound::Separation, [r_leaf, t_leaf]);
		}
	}
	// Crossing edges: d = s·D + w within the tolerance of θ, as two linear bounds on s.
	let direction_of = |id: RspNodeId| {
		members
			.iter()
			.find(|m| m.id == id)
			.map(|m| m.direction)
			.expect("crossing edge side is a member")
	};
	for &(reference_side, subject_side, reference, subject, offset, angle, tan) in crossings {
		let along = unit(angle);
		let d = direction_of(subject_side) - direction_of(reference_side);
		let (a_par, a_perp) = (dot_point(d, along), cross_point(along, d));
		let (b_par, b_perp) = (dot_point(offset, along), cross_point(along, offset));
		binding.take((b_perp - tan * b_par) / (tan * a_par - a_perp), RspBound::Direction, [reference, subject]);
		binding.take((-b_perp - tan * b_par) / (tan * a_par + a_perp), RspBound::Direction, [reference, subject]);
	}
	Ok(binding)
}

/// Position of `leaf` within `subtree`.
pub(crate) fn relative(subtree: &Subtree, leaf: RspNodeId) -> RspPoint {
	subtree
		.iter()
		.find(|(id, _)| *id == leaf)
		.map(|(_, p)| *p)
		.expect("edge endpoint lies in its side's subtree")
}

/// The two design nodes' directions from the design anchor: the reference at the anchor, the
/// subject along their separation.
pub(crate) fn design_pair_directions(s: &RspSeparation) -> Vec<(RspNodeId, RspPoint)> {
	vec![(s.reference, RspPoint::default()), (s.subject, unit(f64::from(s.angle)))]
}

/// Every design node's direction from the design anchor; a single one sits at it.
pub(crate) fn design_directions(history: &RspGraphHistory, separation: Option<&RspSeparation>) -> Vec<(RspNodeId, RspPoint)> {
	match separation {
		Some(s) => design_pair_directions(s),
		None => history.graphs.first().map_or_else(Vec::new, |g| g.nodes.keys().map(|id| (*id, RspPoint::default())).collect()),
	}
}

/// Positions of every node from the spacings: design nodes first, then each split's
/// children at `spacing · unit(direction)` from their parent's anchor.
pub fn place_from_spacings(
	history: &RspGraphHistory,
	design: &[(RspNodeId, RspPoint)],
	design_spacing: f64,
	spacings: &BTreeMap<RspNodeId, f64>,
) -> BTreeMap<RspNodeId, RspPoint> {
	let mut positions: BTreeMap<RspNodeId, RspPoint> = design
		.iter()
		.map(|(id, direction)| (*id, *direction * design_spacing))
		.collect();
	for pass in &history.splits {
		for (parent, split) in pass {
			let anchor = positions[parent];
			let spacing = spacings.get(parent).copied().unwrap_or(0.0);
			for (child, direction) in split.child_directions() {
				positions.insert(child, anchor + unit(direction) * spacing);
			}
		}
	}
	positions
}

/// Independent check of a placement: every separation holds on the final nodes with
/// `gap`, and every final edge lies within its own tolerance
/// ([`RspDistanceConfig::edge_tolerance`]) of its intended direction.
pub fn validate_placement(
	history: &RspGraphHistory,
	separations: &[RspSeparation],
	placement: &RspPlacement,
	config: &RspDistanceConfig,
) -> Result<(), RspPlacementError> {
	let Some(last) = history.graphs.last() else {
		return Ok(());
	};
	let mut leaves: Vec<(RspNodeId, RspPoint)> = Vec::new();
	for id in last.nodes.keys() {
		let p = placement
			.positions
			.get(id)
			.ok_or(RspPlacementError::MissingPosition(*id))?;
		leaves.push((*id, *p));
	}
	let extent = leaves
		.iter()
		.map(|(_, p)| p.x.abs().max(p.y.abs()))
		.fold(1.0f64, f64::max);
	let eps = 1e-9 * extent;

	let parents = node_parents(history);
	let under = |leaf: RspNodeId, ancestor: RspNodeId| {
		let mut walk = Some(leaf);
		while let Some(id) = walk {
			if id == ancestor {
				return true;
			}
			walk = parents.get(&id).copied().flatten();
		}
		false
	};
	for s in separations {
		let normal = unit(f64::from(s.angle));
		for (_, p) in leaves.iter().filter(|(id, _)| under(*id, s.reference)) {
			for (_, q) in leaves.iter().filter(|(id, _)| under(*id, s.subject)) {
				if dot_point(normal, *q - *p) < config.gap - eps {
					return Err(RspPlacementError::SeparationViolated {
						reference: s.reference,
						subject: s.subject,
					});
				}
			}
		}
	}
	for (edge, c) in last.constraints.iter().enumerate() {
		let d = placement.positions[&c.subject] - placement.positions[&c.reference];
		if length_point(d) <= eps {
			return Err(RspPlacementError::EdgeOutOfTolerance { edge });
		}
		let deviation = wrap_angle(d.y.atan2(d.x) - f64::from(c.angle)).abs();
		if deviation > config.edge_tolerance(edge_priority(last, c)) + 1e-9 {
			return Err(RspPlacementError::EdgeOutOfTolerance { edge });
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::graph_subdivision::{
		single_node_design, start_end_design, subdivide_graph_fully, RspGraphSubdivisionConfig,
	};
	use crate::layout::RspLayoutError;
	use crate::layout_decisions::{layout_decisions_markdown, resolve_layout, RspLayoutStatement, RspLayoutUnknown};
	use crate::separations::{derive_separations, design_separation};
	use crate::DEFAULT_LOOP_WEIGHT;
	use margen_resolution::{Origin, Status};
	use margen_rsp::{RspGraph, RspNode};
	use mythic_dice::Dice;

	fn history(design: RspGraph, seed: i32, loop_weight: f32) -> RspGraphHistory {
		let mut dice = Dice::new(seed);
		subdivide_graph_fully(design, &mut dice, loop_weight, &RspGraphSubdivisionConfig::default())
	}

	fn cases() -> Vec<RspGraphHistory> {
		let mut out = Vec::new();
		for seed in 0..15 {
			for levels in 0..=3 {
				for loop_weight in [0.0, 0.5, DEFAULT_LOOP_WEIGHT, 1.0] {
					out.push(history(single_node_design(levels), seed, loop_weight));
					out.push(history(start_end_design(levels), seed, loop_weight));
				}
			}
		}
		out
	}

	fn tolerances() -> [f64; 3] {
		[5.0_f64.to_radians(), 20.0_f64.to_radians(), 45.0_f64.to_radians()]
	}

	fn config(angle_tolerance: f64) -> RspDistanceConfig {
		RspDistanceConfig {
			gap: 1.0,
			angle_tolerance,
			..RspDistanceConfig::default()
		}
	}

	fn place(history: &RspGraphHistory, config: &RspDistanceConfig) -> RspPlacement {
		resolve_layout(history, config).unwrap().placement
	}

	/// Compaction as a plain bottom-up loop over separations derived beforehand, as it was before
	/// it ran on the resolution system: the reference the decisions must match exactly.
	fn resolve_by_loop(
		history: &RspGraphHistory,
		separations: &[RspSeparation],
		config: &RspDistanceConfig,
	) -> Result<(RspPlacement, BTreeMap<Option<RspNodeId>, RspBinding>), String> {
		let by_pair: BTreeMap<(RspNodeId, RspNodeId), f64> = separations
			.iter()
			.map(|s| ((s.reference, s.subject), f64::from(s.angle)))
			.collect();
		let design = design_directions(history, design_separation(&history.graphs[0]).unwrap().as_ref());
		let last = history.graphs.last().expect("history has a graph");

		// Crossing edges grouped by the split (or design level) where they part, with the
		// edge's endpoints, intended angle and the tangent of its tolerance.
		type Crossing = (RspCrossingEdge, RspNodeId, RspNodeId, f64, f64);
		let mut crossings: BTreeMap<Option<RspNodeId>, Vec<Crossing>> = BTreeMap::new();
		for crossing in crossing_edges(history) {
			let c = last.constraints[crossing.edge];
			let tan = config.edge_tolerance(edge_priority(last, &c)).tan();
			crossings
				.entry(crossing.parent)
				.or_default()
				.push((crossing, c.reference, c.subject, f64::from(c.angle), tan));
		}
		let crossing_inputs = |parent: Option<RspNodeId>, subtrees: &BTreeMap<RspNodeId, Subtree>| {
			crossings
				.get(&parent)
				.map(|list| {
					list.iter()
						.map(|(crossing, reference, subject, angle, tan)| {
							let r = relative(&subtrees[&crossing.reference_side], *reference);
							let t = relative(&subtrees[&crossing.subject_side], *subject);
							(crossing.reference_side, crossing.subject_side, *reference, *subject, t - r, *angle, *tan)
						})
						.collect::<Vec<_>>()
				})
				.unwrap_or_default()
		};

		// Bottom-up: leaves first, then splits from the deepest pass up.
		let mut subtrees: BTreeMap<RspNodeId, Subtree> = last
			.nodes
			.keys()
			.map(|id| (*id, vec![(*id, RspPoint::default())]))
			.collect();
		let mut spacings: BTreeMap<RspNodeId, f64> = BTreeMap::new();
		let mut bindings: BTreeMap<Option<RspNodeId>, RspBinding> = BTreeMap::new();
		for pass in history.splits.iter().rev() {
			for (parent, split) in pass {
				let directions: Vec<RspPoint> = split.child_directions().map(|(_, d)| unit(d)).collect();
				let binding = {
					let members: Vec<Member> = split
						.children
						.iter()
						.zip(&directions)
						.map(|(id, direction)| Member {
							id: *id,
							direction: *direction,
							subtree: &subtrees[id],
						})
						.collect();
					compact(&members, &by_pair, &crossing_inputs(Some(*parent), &subtrees), config.gap)?
				};
				let spacing = binding.spacing;
				let mut merged: Subtree = Vec::new();
				for (child, direction) in split.children.iter().zip(&directions) {
					let shift = *direction * spacing;
					merged.extend(subtrees[child].iter().map(|(leaf, p)| (*leaf, *p + shift)));
				}
				subtrees.insert(*parent, merged);
				spacings.insert(*parent, spacing);
				bindings.insert(Some(*parent), binding);
			}
		}

		let design_spacing = if design.len() == 2 {
			let members: Vec<Member> = design
				.iter()
				.map(|(id, direction)| Member {
					id: *id,
					direction: *direction,
					subtree: &subtrees[id],
				})
				.collect();
			let binding = compact(&members, &by_pair, &crossing_inputs(None, &subtrees), config.gap)?;
			let spacing = binding.spacing;
			bindings.insert(None, binding);
			spacing
		} else {
			0.0
		};

		let placement = RspPlacement {
			positions: place_from_spacings(history, &design, design_spacing, &spacings),
			spacings,
			design_spacing,
			gap: config.gap,
		};
		Ok((placement, bindings))
	}

	fn yielded_cases() -> Vec<RspGraphHistory> {
		let mut out = Vec::new();
		for seed in 0..10 {
			for levels in 1..=4 {
				for design in [single_node_design(levels), start_end_design(levels)] {
					let layout = crate::generate_layout(
						design,
						&mut Dice::new(seed),
						DEFAULT_LOOP_WEIGHT,
						&RspGraphSubdivisionConfig::default(),
						&RspDistanceConfig::default(),
					);
					out.push(layout.unwrap().history);
				}
			}
		}
		assert!(out.iter().any(|h| !h.dropped.is_empty()));
		out
	}

	#[test]
	fn decisions_match_the_loop() {
		for history in cases().into_iter().chain(yielded_cases()) {
			let separations = derive_separations(&history).unwrap();
			for tolerance in tolerances() {
				let config = config(tolerance);
				let layout = resolve_layout(&history, &config).unwrap();
				// In the same order too: line-cut claims index into it.
				assert_eq!(layout.separations, separations);
				assert_eq!(Ok((layout.placement, layout.bindings)), resolve_by_loop(&history, &separations, &config));
			}
		}
	}

	#[test]
	fn every_spacing_is_one_decision_after_its_children() {
		for history in cases().into_iter().chain(yielded_cases()) {
			let state = resolve_layout(&history, &RspDistanceConfig::default()).unwrap().state;
			let order: Vec<Option<RspNodeId>> = state
				.log
				.iter()
				.map(|entry| {
					let RspLayoutUnknown::Spacing(split) = state.unknowns[entry.unknown].kind;
					split
				})
				.collect();
			let splits: BTreeMap<RspNodeId, _> = history.splits.iter().flatten().map(|(id, s)| (*id, s)).collect();
			let design = usize::from(history.graphs[0].nodes.len() == 2);
			assert_eq!(order.len(), splits.len() + design);
			assert!(state.drops.is_empty());
			let at = |split: Option<RspNodeId>| order.iter().position(|s| *s == split).expect("decided");
			for (parent, split) in &splits {
				for child in split.children.iter().filter(|c| splits.contains_key(c)) {
					assert!(at(Some(*child)) < at(Some(*parent)));
				}
			}
			if design == 1 {
				assert_eq!(order.last(), Some(&None));
			}
		}
	}

	#[test]
	fn separations_refine_the_split_they_come_from() {
		for history in yielded_cases() {
			let state = resolve_layout(&history, &RspDistanceConfig::default()).unwrap().state;
			let nodes: BTreeMap<RspNodeId, RspNode> = history.graphs.iter().flat_map(|g| g.nodes.values().map(|n| (n.id, *n))).collect();
			let mut found = 0;
			for statement in &state.statements {
				let RspLayoutStatement::Separation(s) = &statement.requirement else {
					continue;
				};
				found += 1;
				let source = statement.parent.expect("refines a split or the design");
				assert_eq!(statement.origin, Origin::Entered(source));
				assert_eq!(statement.status, Status::Active);
				assert_eq!(statement.priority, state.statements[source].priority);
				match &state.statements[source].requirement {
					RspLayoutStatement::Split { parent, children, .. } => {
						assert!([s.reference, s.subject].iter().all(|side| children.iter().any(|(child, _)| child == side)));
						assert_eq!(statement.priority, nodes[parent].priority);
					}
					RspLayoutStatement::Design(design) => {
						assert_eq!(s, design);
						assert_eq!(statement.priority, 1.0);
					}
					other => panic!("{other:?}"),
				}
			}
			assert_eq!(found, derive_separations(&history).unwrap().len());
		}
	}

	/// Writes `target/rsp-layout/start-end-depth-2.decisions.md`.
	#[test]
	fn writes_a_decision_log() {
		let layout = crate::generate_layout(
			start_end_design(2),
			&mut Dice::new(0),
			DEFAULT_LOOP_WEIGHT,
			&RspGraphSubdivisionConfig::default(),
			&RspDistanceConfig::default(),
		)
		.unwrap();
		let decisions = resolve_layout(&layout.history, &RspDistanceConfig::default()).unwrap();
		let log = layout_decisions_markdown(&decisions.state);
		assert!(log.contains("spacing of the design") && log.contains("split 0: ") && log.contains("refines"));
		let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/rsp-layout");
		std::fs::create_dir_all(dir).unwrap();
		std::fs::write(format!("{dir}/start-end-depth-2.decisions.md"), log).unwrap();
	}

	#[test]
	fn placements_satisfy_every_constraint() {
		for history in cases() {
			let separations = derive_separations(&history).unwrap();
			for tolerance in tolerances() {
				let placement = place(&history, &config(tolerance));
				assert_eq!(
					validate_placement(&history, &separations, &placement, &config(tolerance)),
					Ok(())
				);
			}
		}
	}

	#[test]
	fn every_spacing_is_minimal() {
		for history in cases().into_iter().step_by(3) {
			let separations = derive_separations(&history).unwrap();
			let design = design_directions(&history, design_separation(&history.graphs[0]).unwrap().as_ref());
			for tolerance in tolerances() {
				let config = config(tolerance);
				let placement = place(&history, &config);
				for (parent, spacing) in &placement.spacings {
					let mut shrunk = placement.spacings.clone();
					shrunk.insert(*parent, spacing * 0.99);
					let squeezed = RspPlacement {
						positions: place_from_spacings(&history, &design, placement.design_spacing, &shrunk),
						..placement.clone()
					};
					assert!(validate_placement(&history, &separations, &squeezed, &config).is_err());
				}
				if design.len() == 2 {
					let squeezed = RspPlacement {
						positions: place_from_spacings(
							&history,
							&design,
							placement.design_spacing * 0.99,
							&placement.spacings,
						),
						..placement.clone()
					};
					assert!(validate_placement(&history, &separations, &squeezed, &config).is_err());
				}
			}
		}
	}

	#[test]
	fn small_cases() {
		let config = RspDistanceConfig::default();
		let resolve = |history: &RspGraphHistory| place(history, &config);

		let single = resolve(&history(single_node_design(0), 1, DEFAULT_LOOP_WEIGHT));
		assert_eq!(single.positions, BTreeMap::from([(RspNodeId(0), RspPoint::default())]));

		let pair = resolve(&history(start_end_design(0), 1, DEFAULT_LOOP_WEIGHT));
		assert_eq!(pair.positions[&RspNodeId(0)], RspPoint::default());
		let end = pair.positions[&RspNodeId(1)];
		assert!((end.x - 1.0).abs() < 1e-12 && end.y.abs() < 1e-12, "{end:?}");

		// loop_weight 0 with one parent allocates a binary split.
		let binary = history(single_node_design(1), 3, 0.0);
		assert_eq!(binary.splits[0][&RspNodeId(0)].children.len(), 2);
		let placed = resolve(&binary);
		let children = &binary.splits[0][&RspNodeId(0)].children;
		let distance = length_point(placed.positions[&children[1]] - placed.positions[&children[0]]);
		assert!((distance - 1.0).abs() < 1e-12, "{distance}");
	}

	#[test]
	fn children_sit_exactly_along_their_pattern_directions() {
		for history in cases().into_iter().step_by(5) {
			let placement =
				place(&history, &RspDistanceConfig::default());
			for (parent, split) in history.splits.iter().flatten() {
				for (child, direction) in split.child_directions() {
					let d = placement.positions[&child] - placement.positions[parent];
					let deviation = wrap_angle(d.y.atan2(d.x) - direction).abs();
					assert!(deviation < 1e-9, "{deviation}");
				}
			}
		}
	}

	#[test]
	fn resolution_is_deterministic() {
		let history = history(start_end_design(3), 9, DEFAULT_LOOP_WEIGHT);
		let config = RspDistanceConfig::default();
		assert_eq!(resolve_layout(&history, &config), resolve_layout(&history, &config));
	}

	#[test]
	fn unsupported_inputs_are_errors() {
		let mut design = start_end_design(0);
		design.nodes.insert(RspNodeId(2), RspNode {
			id: RspNodeId(2),
			level: 0,
			parent: None,
			priority: 1.0,
		});
		let history = RspGraphHistory::from_design(design);
		assert_eq!(
			resolve_layout(&history, &RspDistanceConfig::default()),
			Err(RspLayoutError::UnsupportedDesign { nodes: 3 })
		);
		let mut unjoined = start_end_design(0);
		unjoined.constraints.clear();
		let (a, b) = (RspNodeId(0), RspNodeId(1));
		assert_eq!(
			resolve_layout(&RspGraphHistory::from_design(unjoined), &RspDistanceConfig::default()),
			Err(RspLayoutError::UnseparatedDesignNodes { a, b })
		);
		let ok = history_with_two();
		for bad in [
			RspDistanceConfig { gap: 0.0, ..Default::default() },
			RspDistanceConfig { angle_tolerance: 0.0, ..Default::default() },
			RspDistanceConfig { weak_angle_tolerance: 0.1, ..Default::default() },
			RspDistanceConfig { weak_angle_tolerance: 1.6, ..Default::default() },
		] {
			assert_eq!(resolve_layout(&ok, &bad), Err(RspLayoutError::InvalidConfig));
		}
	}

	fn history_with_two() -> RspGraphHistory {
		history(start_end_design(1), 2, DEFAULT_LOOP_WEIGHT)
	}

	#[test]
	fn report_compactness() {
		let mut total = 0.0;
		let mut count = 0usize;
		for history in cases() {
			let placement =
				place(&history, &RspDistanceConfig::default());
			for c in &history.graphs.last().unwrap().constraints {
				total += length_point(placement.positions[&c.subject] - placement.positions[&c.reference]);
				count += 1;
			}
		}
		eprintln!("hierarchical compaction: mean edge length {:.2} gaps", total / count as f64);
	}

	#[test]
	fn weak_edges_bend_further_and_strong_ones_do_not() {
		let config = RspDistanceConfig::default();
		assert_eq!(config.edge_tolerance(1.0), config.angle_tolerance);
		assert!((config.edge_tolerance(0.0) - config.weak_angle_tolerance).abs() < 1e-12);
		assert!((config.edge_tolerance(0.5) - 40.0_f64.to_radians()).abs() < 1e-12);
		// With priorities below 1, some edges bend past the strict tolerance and none past their own.
		let mut bent = false;
		for history in cases() {
			let separations = derive_separations(&history).unwrap();
			let placement = place(&history, &config);
			assert_eq!(validate_placement(&history, &separations, &placement, &config), Ok(()));
			let last = history.graphs.last().unwrap();
			for c in &last.constraints {
				let d = placement.positions[&c.subject] - placement.positions[&c.reference];
				let deviation = wrap_angle(d.y.atan2(d.x) - f64::from(c.angle)).abs();
				if edge_priority(last, c) == 1.0 {
					assert!(deviation <= config.angle_tolerance + 1e-9);
				} else if deviation > config.angle_tolerance + 1e-6 {
					bent = true;
				}
			}
		}
		assert!(bent);
	}
}

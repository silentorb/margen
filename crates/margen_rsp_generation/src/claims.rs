//! Claims, line-cut ownership (`docs/rsp-flow.md`; design in `docs/rsp-realization.md`).
//!
//! Who owns which space. The world is one convex region around the layout, and every node of
//! every level owns a convex claim inside it: the design claims cover the world, and each
//! split's children (plus, for a ternary split whose lines leave one, a central gap claim)
//! cover their parent's claim exactly. Claims are ownership and topology, not final shape.
//!
//! Everything is derived from graph subdivision through distance resolution, in relative units; there are no decisions and no
//! randomness. Small steps:
//! 1. [`world_outline`]: hull of the leaves, each widened by a margin.
//! 2. [`separation_lines`]: every separation becomes a line midway across the gap that distance
//!    resolution keeps between its two subtrees.
//! 3. [`derive_claims`]: top-down, each claim is its parent's cut by its lines; ternary gaps
//!    become claims of their split.

use margen_rsp::{
	clip_half_plane_tagged, convex_hull, cross_point, dot_point, length_point, region_area,
	region_contains, region_is_convex, regions_disjoint, unit_point, RspNodeId, RspPoint, RspRegion,
};
use std::collections::BTreeMap;
use std::f64::consts::PI;

use crate::atoms::RspAtomLayout;
use crate::distances::RspPlacement;
use crate::graph_subdivision::{pattern_for, RspGraphHistory};
use crate::separations::{node_parents, RspSeparation};

/// What owns a claim.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RspClaimOwner {
	/// A node of any level.
	Node(RspNodeId),
	/// Space a split leaves to none of its children: the central region a ternary split's
	/// three lines leave, or (atoms) space the split's spacing stretched open.
	Gap { split: RspNodeId },
	/// Atoms: a route realizing a final-graph connection (by its index) whose rooms don't
	/// share a wall wide enough for a door.
	Route { connection: usize },
	/// Atoms: space between the design nodes, owned by the design itself.
	Design,
}

/// The line a claim edge lies on: which cut made it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RspEdgeSource {
	/// A separation line, by index into [`RspClaims::lines`].
	Separation(usize),
	/// An edge of the world outline, by index (edge `i` runs from world point `i` to `i + 1`).
	World(usize),
	/// A wall between two atoms, by index into the atom layout's edges.
	Atom(usize),
}

/// A convex owned region.
#[derive(Clone, Debug, PartialEq)]
pub struct RspClaim {
	pub owner: RspClaimOwner,
	pub region: RspRegion,
	/// The line each edge lies on, parallel to `region.points` (edge `i` runs from point `i`
	/// to point `i + 1`).
	pub sources: Vec<RspEdgeSource>,
}

/// A separation placed as a concrete line: the `reference` subtree lies where
/// `unit(angle) · x ≤ offset`, the `subject` subtree where it is `≥ offset`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspSeparationLine {
	pub reference: RspNodeId,
	pub subject: RspNodeId,
	/// The separation's angle: the line's normal, pointing toward the subject.
	pub angle: f64,
	pub offset: f64,
}

/// Ownership output.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspClaims {
	/// The convex world every claim lies in.
	pub world: RspRegion,
	/// One line per separation, in the order the separations were given.
	pub lines: Vec<RspSeparationLine>,
	/// Line-cut claims: node claims by node id, then gap claims by split id. Atoms: one claim
	/// per atom, by atom index.
	pub claims: Vec<RspClaim>,
	/// Present when the claims are atoms ([`crate::derive_atoms`]).
	pub atoms: Option<RspAtomLayout>,
}

impl RspClaims {
	/// The claims are atoms: several claims may share an owner, and every level's owners
	/// are mapped up the hierarchy ([`crate::level_tiling`]).
	pub fn is_atoms(&self) -> bool {
		self.atoms.is_some()
	}

	/// Claim of `owner`, if any (line-cut claims; with atoms, the first of its atoms).
	pub fn claim(&self, owner: RspClaimOwner) -> Option<&RspClaim> {
		self.claims.iter().find(|c| c.owner == owner)
	}
}

/// Claims that break an invariant (see [`validate_claims`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RspClaimsError {
	/// The world or a claim is empty or not convex counter-clockwise.
	NotConvex(Option<RspClaimOwner>),
	/// A node has no claim.
	MissingClaim(RspNodeId),
	/// A leaf under `node` lies outside `node`'s claim or within `gap / 2` of its edge.
	LeafNotInside { node: RspNodeId, leaf: RspNodeId },
	/// A claim reaches outside its parent's claim (or the world).
	OutsideParent(RspClaimOwner),
	/// Two claims of one split (or of the design) overlap.
	Overlap(RspClaimOwner, RspClaimOwner),
	/// A claim's edge sources don't match its edges, or an edge is off its source line.
	BadSource(RspClaimOwner),
	/// The claims under a parent (`None`: the world) do not cover it.
	NotCovered(Option<RspNodeId>),
}

/// Smallest area a gap claim must have to be kept, as a share of `gap²`. Lines that miss by
/// at least [`CONCURRENT_EPS`] leave far more; concurrent lines leave only rounding noise.
const GAP_AREA_EPS: f64 = 1e-12;

/// Three sibling lines that miss a common point by less than this share of `gap` are made
/// concurrent. Otherwise the gap between them is a sliver so small that its corners can't be
/// told apart: either the gap is kept with sides of at least about this size, or the three
/// claims meet at one point.
const CONCURRENT_EPS: f64 = 1e-4;

/// Make every nearly concurrent triple of sibling lines (a ternary split, or a three-node
/// design) exactly concurrent, by moving the third line through the first two's crossing.
fn snap_concurrent(history: &RspGraphHistory, lines: &mut [RspSeparationLine], gap: f64) {
	let index_of = |lines: &[RspSeparationLine], a: RspNodeId, b: RspNodeId| {
		lines
			.iter()
			.position(|l| (l.reference, l.subject) == (a, b) || (l.reference, l.subject) == (b, a))
	};
	let design: Option<Vec<RspNodeId>> = history.graphs.first().map(|g| g.nodes.keys().copied().collect());
	let triples = design
		.into_iter()
		.chain(history.splits.iter().flat_map(|pass| pass.values().map(|s| s.children.clone())))
		.filter(|members| members.len() == 3);
	for m in triples {
		let (Some(i), Some(j), Some(k)) = (
			index_of(lines, m[0], m[1]),
			index_of(lines, m[1], m[2]),
			index_of(lines, m[2], m[0]),
		) else {
			continue;
		};
		let (a, b) = (unit_point(lines[i].angle), unit_point(lines[j].angle));
		let det = a.x * b.y - a.y * b.x;
		if det.abs() < 1e-9 {
			continue;
		}
		let (oa, ob) = (lines[i].offset, lines[j].offset);
		let crossing = RspPoint::new((oa * b.y - ob * a.y) / det, (a.x * ob - b.x * oa) / det);
		let offset = dot_point(unit_point(lines[k].angle), crossing);
		if (offset - lines[k].offset).abs() < CONCURRENT_EPS * gap {
			lines[k].offset = offset;
		}
	}
}

/// Step 1: the hull of every leaf, each widened to a regular octagon whose inscribed circle
/// has radius `margin`, so every leaf lies at least `margin` inside the world. One node, two
/// nodes or collinear nodes still give a proper region.
pub fn world_outline(history: &RspGraphHistory, placement: &RspPlacement, margin: f64) -> RspRegion {
	let Some(last) = history.graphs.last() else {
		return RspRegion::default();
	};
	let radius = margin / (PI / 8.0).cos();
	let corners: Vec<RspPoint> = last
		.nodes
		.keys()
		.filter_map(|id| placement.positions.get(id))
		.flat_map(|p| (0..8).map(move |k| *p + unit_point(PI / 8.0 + f64::from(k) * PI / 4.0) * radius))
		.collect();
	convex_hull(&corners)
}

/// Final-graph leaves under every node (the node itself for a leaf), with their positions.
fn subtree_leaves(
	history: &RspGraphHistory,
	placement: &RspPlacement,
) -> BTreeMap<RspNodeId, Vec<(RspNodeId, RspPoint)>> {
	let parents = node_parents(history);
	let mut leaves: BTreeMap<RspNodeId, Vec<(RspNodeId, RspPoint)>> = BTreeMap::new();
	let Some(last) = history.graphs.last() else {
		return leaves;
	};
	for leaf in last.nodes.keys() {
		let Some(position) = placement.positions.get(leaf) else {
			continue;
		};
		let mut node = Some(*leaf);
		while let Some(id) = node {
			leaves.entry(id).or_default().push((*leaf, *position));
			node = parents.get(&id).copied().flatten();
		}
	}
	leaves
}

/// Step 2: each separation as a line midway between its two subtrees. Distance resolution keeps at least
/// `gap` between them, so every leaf ends up at least `gap / 2` from each line it is
/// separated by.
pub fn separation_lines(
	history: &RspGraphHistory,
	separations: &[RspSeparation],
	placement: &RspPlacement,
) -> Vec<RspSeparationLine> {
	let leaves = subtree_leaves(history, placement);
	let empty = Vec::new();
	separations
		.iter()
		.map(|s| {
			let angle = f64::from(s.angle);
			let normal = unit_point(angle);
			let reach = |id: RspNodeId, sign: f64| {
				leaves
					.get(&id)
					.unwrap_or(&empty)
					.iter()
					.map(|(_, p)| sign * dot_point(normal, *p))
					.fold(f64::NEG_INFINITY, f64::max)
			};
			let reference_far = reach(s.reference, 1.0);
			let subject_near = -reach(s.subject, -1.0);
			RspSeparationLine {
				reference: s.reference,
				subject: s.subject,
				angle,
				offset: (reference_far + subject_near) * 0.5,
			}
		})
		.collect()
}

/// A region with the source of each edge.
type Tagged = (RspRegion, Vec<RspEdgeSource>);

/// The part of `region` on `node`'s side of line `index` (unchanged when `node` is on
/// neither); the cut's edge is tagged with the line.
fn clip_to_side(region: &Tagged, index: usize, line: &RspSeparationLine, node: RspNodeId) -> Tagged {
	let normal = unit_point(line.angle);
	let cut = RspEdgeSource::Separation(index);
	if node == line.reference {
		clip_half_plane_tagged(&region.0, &region.1, normal, line.offset, cut)
	} else if node == line.subject {
		clip_half_plane_tagged(&region.0, &region.1, normal * -1.0, -line.offset, cut)
	} else {
		region.clone()
	}
}

/// The claims of `members` (siblings) in `parent`: each is the parent cut down to its own side
/// of every line between it and a sibling. For three members, also the gap their lines may
/// leave: where every member loses to the next around a cycle.
fn split_claims(
	parent: &Tagged,
	members: &[RspNodeId],
	lines: &BTreeMap<(RspNodeId, RspNodeId), (usize, RspSeparationLine)>,
	gap: f64,
) -> (Vec<(RspNodeId, Tagged)>, Option<Tagged>) {
	let line_between = |a: RspNodeId, b: RspNodeId| lines.get(&(a, b)).or_else(|| lines.get(&(b, a)));
	let claims = members
		.iter()
		.map(|m| {
			let region = members
				.iter()
				.filter(|other| *other != m)
				.filter_map(|other| line_between(*m, *other))
				.fold(parent.clone(), |region, (index, line)| clip_to_side(&region, *index, line, *m));
			(*m, region)
		})
		.collect();
	let gap_region = match members {
		[a, b, c] => [[*a, *b, *c], [*a, *c, *b]]
			.iter()
			.filter_map(|cycle| {
				// Each member is on the losing side of its line with the next one: the region
				// where member k lies on member k+1's side.
				let mut region = parent.clone();
				for k in 0..3 {
					let (loser, winner) = (cycle[k], cycle[(k + 1) % 3]);
					let (index, line) = line_between(loser, winner)?;
					region = clip_to_side(&region, *index, line, winner);
				}
				(region_area(&region.0) > GAP_AREA_EPS * gap * gap).then_some(region)
			})
			.next(),
		_ => None,
	};
	(claims, gap_region)
}

/// Ownership: the world, its lines and the claims of every node of every level, plus the gap
/// claims of ternary splits. `gap` is the placement's; the world margin is `gap / 2`.
pub fn derive_claims(history: &RspGraphHistory, separations: &[RspSeparation], placement: &RspPlacement) -> RspClaims {
	let gap = placement.gap;
	let world = world_outline(history, placement, gap * 0.5);
	let mut lines = separation_lines(history, separations, placement);
	snap_concurrent(history, &mut lines, gap);
	let by_pair: BTreeMap<(RspNodeId, RspNodeId), (usize, RspSeparationLine)> = lines
		.iter()
		.enumerate()
		.map(|(index, l)| ((l.reference, l.subject), (index, *l)))
		.collect();
	let world_tagged: Tagged = (world.clone(), (0..world.points.len()).map(RspEdgeSource::World).collect());

	let mut node_claims: BTreeMap<RspNodeId, Tagged> = BTreeMap::new();
	let mut gap_claims: BTreeMap<RspNodeId, Tagged> = BTreeMap::new();
	if let Some(design) = history.graphs.first() {
		let members: Vec<RspNodeId> = design.nodes.keys().copied().collect();
		let (claims, _) = split_claims(&world_tagged, &members, &by_pair, gap);
		node_claims.extend(claims);
	}
	for pass in &history.splits {
		for (parent, split) in pass {
			let parent_region = node_claims.get(parent).cloned().unwrap_or_default();
			let (claims, gap_region) = split_claims(&parent_region, &split.children, &by_pair, gap);
			node_claims.extend(claims);
			if let Some(region) = gap_region {
				gap_claims.insert(*parent, region);
			}
		}
	}

	let claims = node_claims
		.into_iter()
		.map(|(id, (region, sources))| RspClaim {
			owner: RspClaimOwner::Node(id),
			region,
			sources,
		})
		.chain(gap_claims.into_iter().map(|(split, (region, sources))| RspClaim {
			owner: RspClaimOwner::Gap { split },
			region,
			sources,
		}))
		.collect();
	RspClaims {
		world,
		lines,
		claims,
		atoms: None,
	}
}

/// Distance from `p` to the line an edge source names.
pub fn source_distance(claims: &RspClaims, source: RspEdgeSource, p: RspPoint) -> f64 {
	match source {
		RspEdgeSource::Separation(index) => claims
			.lines
			.get(index)
			.map_or(f64::INFINITY, |line| (dot_point(unit_point(line.angle), p) - line.offset).abs()),
		RspEdgeSource::World(index) => {
			let n = claims.world.points.len();
			if index >= n {
				return f64::INFINITY;
			}
			let a = claims.world.points[index];
			let edge = claims.world.points[(index + 1) % n] - a;
			cross_point(edge, p - a).abs() / length_point(edge)
		}
		RspEdgeSource::Atom(index) => claims
			.atoms
			.as_ref()
			.and_then(|layout| layout.edges.get(index))
			.map_or(f64::INFINITY, |edge| cross_point(edge.direction, p - edge.origin).abs()),
	}
}

/// Every edge of `claim` has a source, and lies on that source's line.
fn sources_match(claims: &RspClaims, claim: &RspClaim, tolerance: f64) -> bool {
	let n = claim.region.points.len();
	claim.sources.len() == n
		&& (0..n).all(|i| {
			let source = claim.sources[i];
			source_distance(claims, source, claim.region.points[i]) <= tolerance
				&& source_distance(claims, source, claim.region.points[(i + 1) % n]) <= tolerance
		})
}

/// Independent check of claims, without using the separation lines (except to check each
/// edge's source):
/// - the world and every claim are convex and counter-clockwise;
/// - every claim edge lies on its source line;
/// - every node has a claim, and every leaf under it lies at least `gap / 2` inside it
///   (less the snap of nearly concurrent lines, a ten-thousandth of `gap`);
/// - the claims of each split (its children and its gap) lie inside the parent's claim,
///   overlap nowhere, and their areas add up to the parent's; likewise the design claims
///   in the world.
pub fn validate_claims(
	history: &RspGraphHistory,
	placement: &RspPlacement,
	claims: &RspClaims,
) -> Result<(), RspClaimsError> {
	let gap = placement.gap;
	const EPS: f64 = 1e-9;
	let scale = claims
		.world
		.points
		.iter()
		.map(|p| p.x.abs().max(p.y.abs()))
		.fold(gap, f64::max);
	let tolerance = EPS * scale;
	if !region_is_convex(&claims.world, EPS) {
		return Err(RspClaimsError::NotConvex(None));
	}
	for claim in &claims.claims {
		if !region_is_convex(&claim.region, EPS) {
			return Err(RspClaimsError::NotConvex(Some(claim.owner)));
		}
		if !sources_match(claims, claim, tolerance) {
			return Err(RspClaimsError::BadSource(claim.owner));
		}
	}
	let node_claim = |id: RspNodeId| {
		claims
			.claim(RspClaimOwner::Node(id))
			.map(|c| &c.region)
			.ok_or(RspClaimsError::MissingClaim(id))
	};
	for (node, leaves) in subtree_leaves(history, placement) {
		let region = node_claim(node)?;
		for (leaf, position) in leaves {
			// Snapping concurrent lines may move a line toward a leaf by `CONCURRENT_EPS`.
			if !region_contains(region, position, gap * 0.5 - tolerance - CONCURRENT_EPS * gap) {
				return Err(RspClaimsError::LeafNotInside { node, leaf });
			}
		}
	}

	let check_cover = |parent: Option<RspNodeId>,
	                   parent_region: &RspRegion,
	                   members: Vec<(RspClaimOwner, &RspRegion)>|
	 -> Result<(), RspClaimsError> {
		for (owner, region) in &members {
			if region
				.points
				.iter()
				.any(|p| !region_contains(parent_region, *p, -tolerance))
			{
				return Err(RspClaimsError::OutsideParent(*owner));
			}
		}
		for (i, (a, ra)) in members.iter().enumerate() {
			for (b, rb) in &members[i + 1..] {
				if !regions_disjoint(ra, rb, tolerance) {
					return Err(RspClaimsError::Overlap(*a, *b));
				}
			}
		}
		let covered: f64 = members.iter().map(|(_, r)| region_area(r)).sum();
		let total = region_area(parent_region);
		if (covered - total).abs() > EPS * total.max(gap * gap) {
			return Err(RspClaimsError::NotCovered(parent));
		}
		Ok(())
	};

	if let Some(design) = history.graphs.first() {
		let members = design
			.nodes
			.keys()
			.map(|id| Ok((RspClaimOwner::Node(*id), node_claim(*id)?)))
			.collect::<Result<Vec<_>, RspClaimsError>>()?;
		check_cover(None, &claims.world, members)?;
	}
	for pass in &history.splits {
		for (parent, split) in pass {
			let mut members = split
				.children
				.iter()
				.map(|id| Ok((RspClaimOwner::Node(*id), node_claim(*id)?)))
				.collect::<Result<Vec<_>, RspClaimsError>>()?;
			let gap_owner = RspClaimOwner::Gap { split: *parent };
			if let Some(gap_claim) = claims.claim(gap_owner) {
				members.push((gap_owner, &gap_claim.region));
			}
			check_cover(Some(*parent), node_claim(*parent)?, members)?;
		}
	}
	// Gap claims only exist for ternary splits.
	for claim in &claims.claims {
		if let RspClaimOwner::Gap { split } = claim.owner {
			let ternary = history
				.splits
				.iter()
				.find_map(|pass| pass.get(&split))
				.is_some_and(|s| pattern_for(s.form).offsets.len() == 3);
			if !ternary {
				return Err(RspClaimsError::OutsideParent(claim.owner));
			}
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		derive_separations, resolve_distances, single_node_design, start_end_design,
		subdivide_graph_fully, RspDistanceConfig, RspGraphSubdivisionConfig, DEFAULT_LOOP_WEIGHT,
	};
	use mythic_dice::Dice;

	struct Run {
		history: RspGraphHistory,
		placement: RspPlacement,
		claims: RspClaims,
		gap: f64,
	}

	fn run(design: margen_rsp::RspGraph, seed: i32) -> Run {
		let mut dice = Dice::new(seed);
		let history = subdivide_graph_fully(
			design,
			&mut dice,
			DEFAULT_LOOP_WEIGHT,
			&RspGraphSubdivisionConfig::default(),
		);
		let separations = derive_separations(&history).expect("separations");
		let config = RspDistanceConfig::default();
		let placement = resolve_distances(&history, &separations, &config).expect("placement");
		let claims = derive_claims(&history, &separations, &placement);
		Run {
			history,
			placement,
			claims,
			gap: config.gap,
		}
	}

	#[test]
	fn single_node_owns_the_whole_world() {
		let r = run(single_node_design(0), 1);
		assert_eq!(r.claims.claims.len(), 1);
		assert_eq!(r.claims.claims[0].region, r.claims.world);
		// The octagon around one point, with inscribed radius gap / 2.
		assert_eq!(r.claims.world.points.len(), 8);
		assert!(region_contains(&r.claims.world, RspPoint::default(), 0.5 - 1e-12));
		assert!(!region_contains(&r.claims.world, RspPoint::default(), 0.5 + 1e-9));
		validate_claims(&r.history, &r.placement, &r.claims).unwrap();
	}

	#[test]
	fn start_and_end_split_the_world_at_the_design_line() {
		let r = run(start_end_design(0), 1);
		assert_eq!(r.claims.lines.len(), 1);
		let line = r.claims.lines[0];
		// The end lies east of the start, one gap apart: the line sits half way.
		assert!((line.angle).abs() < 1e-6);
		assert!((line.offset - 0.5).abs() < 1e-6);
		assert_eq!(r.claims.claims.len(), 2);
		validate_claims(&r.history, &r.placement, &r.claims).unwrap();
	}

	#[test]
	fn lines_sit_midway_between_their_subtrees() {
		let r = run(start_end_design(3), 4);
		let leaves = subtree_leaves(&r.history, &r.placement);
		for line in &r.claims.lines {
			let normal = unit_point(line.angle);
			let near = |id: RspNodeId, sign: f64| {
				leaves[&id]
					.iter()
					.map(|(_, p)| sign * (dot_point(normal, *p) - line.offset))
					.fold(f64::INFINITY, f64::min)
			};
			let (reference, subject) = (near(line.reference, -1.0), near(line.subject, 1.0));
			// Midway, up to the snap that makes nearly concurrent lines concurrent.
			let slack = 2.0 * CONCURRENT_EPS * r.gap + 1e-9;
			assert!((reference - subject).abs() < slack, "{line:?}");
			assert!(reference >= r.gap * 0.5 - slack, "{line:?}");
		}
	}

	#[test]
	fn ternary_lines_that_miss_leave_a_gap_claim_and_concurrent_lines_do_not() {
		let world = RspRegion {
			points: vec![
				RspPoint::new(-10.0, -10.0),
				RspPoint::new(10.0, -10.0),
				RspPoint::new(10.0, 10.0),
				RspPoint::new(-10.0, 10.0),
			],
		};
		let (a, b, c) = (RspNodeId(1), RspNodeId(2), RspNodeId(3));
		// Children at 90°, 210° and 330°; each line's normal points from reference to subject.
		let directions = [(a, 90.0_f64), (b, 210.0), (c, 330.0)];
		let lines_with = |offset: f64| {
			let mut lines = BTreeMap::new();
			for (index, (i, j)) in [(0usize, 1usize), (1, 2), (2, 0)].into_iter().enumerate() {
				let (ri, di) = directions[i];
				let (rj, dj) = directions[j];
				let d = unit_point(dj.to_radians()) - unit_point(di.to_radians());
				let angle = d.y.atan2(d.x);
				lines.insert(
					(ri, rj),
					(
						index,
						RspSeparationLine {
							reference: ri,
							subject: rj,
							angle,
							offset,
						},
					),
				);
			}
			lines
		};
		let parent_area = region_area(&world);
		let parent: Tagged = (world.clone(), (0..4).map(RspEdgeSource::World).collect());
		for (offset, expect_gap) in [(0.0, false), (0.3, true), (-0.3, true)] {
			let (claims, gap) = split_claims(&parent, &[a, b, c], &lines_with(offset), 1.0);
			assert_eq!(gap.is_some(), expect_gap, "offset {offset}");
			if let Some((region, sources)) = &gap {
				// The gap is bounded by the three lines only.
				assert_eq!(region.points.len(), 3);
				assert!(sources.iter().all(|s| matches!(s, RspEdgeSource::Separation(_))));
			}
			let covered: f64 = claims.iter().map(|(_, (r, _))| region_area(r)).sum::<f64>()
				+ gap.as_ref().map_or(0.0, |(r, _)| region_area(r));
			assert!((covered - parent_area).abs() < 1e-9, "offset {offset}");
		}
	}

	#[test]
	fn claims_are_valid_across_seeds_designs_and_depths() {
		let mut gaps = 0usize;
		let mut ternaries = 0usize;
		let mut gap_areas: Vec<f64> = Vec::new();
		for depth in 0..=5 {
			for seed in 0..50 {
				for design in [single_node_design(depth), start_end_design(depth)] {
					let r = run(design.clone(), seed);
					validate_claims(&r.history, &r.placement, &r.claims)
						.unwrap_or_else(|e| panic!("depth {depth} seed {seed}: {e:?}"));
					assert_eq!(r.claims, run(design, seed).claims, "deterministic");
					ternaries += r
						.history
						.splits
						.iter()
						.flat_map(|pass| pass.values())
						.filter(|s| s.children.len() == 3)
						.count();
					for claim in &r.claims.claims {
						if matches!(claim.owner, RspClaimOwner::Gap { .. }) {
							gaps += 1;
							gap_areas.push(region_area(&claim.region) / (r.gap * r.gap));
						}
					}
				}
			}
		}
		gap_areas.sort_by(f64::total_cmp);
		let pick = |q: f64| gap_areas.get(((gap_areas.len() as f64 - 1.0) * q) as usize).copied().unwrap_or(0.0);
		println!(
			"gap claims: {gaps} of {ternaries} ternary splits; area / gap²: min {:.4} median {:.4} p90 {:.4} max {:.4}",
			pick(0.0),
			pick(0.5),
			pick(0.9),
			pick(1.0)
		);
	}
}

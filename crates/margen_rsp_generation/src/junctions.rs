//! Junction topology (after ownership, `docs/rsp-flow.md`; design in `docs/rsp-realization.md`).
//!
//! Where owners meet. At every level, that level's claims plus the gaps made so far tile the
//! world. Each straight piece of boundary between two of them, or between one and the
//! outside of the world, is a **junction**. Junctions end at **meeting points**. Claims,
//! junctions and meeting points form a cell complex of the world (faces, edges, vertices).
//!
//! - Junctions are found from edge provenance, not geometric matching: claim edges are
//!   grouped by the line that cut them and overlapped along it. Only meeting points weld
//!   endpoints within a small tolerance.
//! - On the final level, a junction between two graph-connected nodes records the edge it
//!   realizes: that is where an opening goes.
//! - A junction on a line that already existed one level up lies inside a coarser junction on
//!   that line, its **parent**: a coarse interface split into the pieces its children share.
//!
//! Derived entirely from the stages before it; no decisions and no randomness.

use margen_rsp::{dot_point, length_point, region_depth, unit_point, RspNodeId, RspPoint};
use std::collections::{BTreeMap, BTreeSet};

use crate::claims::{source_distance, RspClaim, RspClaimOwner, RspClaims, RspEdgeSource};
use crate::graph_subdivision::RspGraphHistory;
use crate::separations::node_parents;

/// One side of a junction.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RspJunctionOwner {
	Claim(RspClaimOwner),
	/// Beyond the world's outline.
	Outside,
}

/// A straight piece of boundary where two owners meet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspJunction {
	/// Level whose tiling this junction belongs to (0 = design).
	pub level: usize,
	/// The owner on the `+` side of the junction's direction (interior on its left), then the
	/// owner on the other side.
	pub owners: [RspJunctionOwner; 2],
	/// The line it lies on.
	pub source: RspEdgeSource,
	/// Meeting points at its two ends, as indices into [`RspJunctions::points`].
	pub ends: [usize; 2],
	/// Final level only: the graph edge (index in the final graph's constraints) between the
	/// two owners, which this junction realizes.
	pub connection: Option<usize>,
	/// The junction one level up, on the same line, that contains this one.
	pub parent: Option<usize>,
}

/// Where junctions end.
#[derive(Clone, Debug, PartialEq)]
pub struct RspMeetingPoint {
	pub level: usize,
	pub position: RspPoint,
	/// Every owner whose junction ends here, ascending. Three or more is a corner; two is a
	/// bend of the world outline.
	pub owners: Vec<RspJunctionOwner>,
}

/// Junction topology of every level, design first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspJunctions {
	pub junctions: Vec<RspJunction>,
	pub points: Vec<RspMeetingPoint>,
}

/// Junctions that break an invariant (see [`validate_junctions`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RspJunctionsError {
	/// A junction joins an owner to itself, or its ends are off an owner's boundary.
	BadJunction(usize),
	/// An owner's junctions don't cover its boundary exactly once.
	NotCovered { level: usize, owner: RspJunctionOwner },
	/// `points − junctions + claims ≠ 1` at a level: not a subdivided disc.
	Euler { level: usize, value: i64 },
	/// A final-graph edge has no junction, or more than one.
	Unconnected(usize),
	/// A junction's parent is missing, unexpected, or doesn't contain it.
	BadParent(usize),
}

/// Relative tolerance for welding and comparisons, scaled by the world's size.
const EPS: f64 = 1e-9;

fn scale_of(claims: &RspClaims) -> f64 {
	claims
		.world
		.points
		.iter()
		.map(|p| p.x.abs().max(p.y.abs()))
		.fold(1.0, f64::max)
}

/// Level `k`'s tiling: the claims of the nodes in graph `k`, then the gaps of splits made
/// before level `k` (a split in pass `j` turns graph `j` into graph `j + 1`). Each claim comes
/// with its owner at that level: its own for line-cut claims; for atoms, the owner mapped up
/// the hierarchy ([`level_owner`]).
pub fn level_tiling<'a>(history: &RspGraphHistory, claims: &'a RspClaims, level: usize) -> Vec<(RspClaimOwner, &'a RspClaim)> {
	let Some(graph) = history.graphs.get(level) else {
		return Vec::new();
	};
	if claims.is_atoms() {
		let owners = LevelOwners::new(history);
		return claims.claims.iter().map(|c| (owners.at(c.owner, level), c)).collect();
	}
	let earlier_splits: BTreeSet<RspNodeId> = history
		.splits
		.iter()
		.take(level)
		.flat_map(|pass| pass.keys().copied())
		.collect();
	claims
		.claims
		.iter()
		.filter(|c| match c.owner {
			RspClaimOwner::Node(id) => graph.nodes.contains_key(&id),
			RspClaimOwner::Gap { split } => earlier_splits.contains(&split),
			RspClaimOwner::Route { .. } | RspClaimOwner::Design => false,
		})
		.map(|c| (c.owner, c))
		.collect()
}

/// Maps an atom's owner to any level of the hierarchy.
pub struct LevelOwners<'a> {
	history: &'a RspGraphHistory,
	parents: BTreeMap<RspNodeId, Option<RspNodeId>>,
	/// First level each node appears in (the pass that splits it, when it is split).
	levels: BTreeMap<RspNodeId, usize>,
}

impl<'a> LevelOwners<'a> {
	pub fn new(history: &'a RspGraphHistory) -> Self {
		let mut levels = BTreeMap::new();
		for (level, graph) in history.graphs.iter().enumerate() {
			for id in graph.nodes.keys() {
				levels.entry(*id).or_insert(level);
			}
		}
		Self {
			history,
			parents: node_parents(history),
			levels,
		}
	}

	/// `id`'s ancestor (or itself) in graph `level`.
	pub fn ancestor(&self, id: RspNodeId, level: usize) -> Option<RspNodeId> {
		let graph = self.history.graphs.get(level)?;
		let mut node = Some(id);
		while let Some(n) = node {
			if graph.nodes.contains_key(&n) {
				return Some(n);
			}
			node = self.parents.get(&n).copied().flatten();
		}
		None
	}

	/// Lowest common ancestor of two nodes; `None` across design nodes.
	pub fn lca(&self, a: RspNodeId, b: RspNodeId) -> Option<RspNodeId> {
		let mut chain = BTreeSet::new();
		let mut node = Some(a);
		while let Some(n) = node {
			chain.insert(n);
			node = self.parents.get(&n).copied().flatten();
		}
		let mut node = Some(b);
		while let Some(n) = node {
			if chain.contains(&n) {
				return Some(n);
			}
			node = self.parents.get(&n).copied().flatten();
		}
		None
	}

	/// The node an atom owner sits under: a room itself, a gap's split, a route's lowest
	/// common ancestor; `None` for the design.
	pub fn node_of(&self, owner: RspClaimOwner) -> Option<RspNodeId> {
		match owner {
			RspClaimOwner::Node(id) => Some(id),
			RspClaimOwner::Gap { split } => Some(split),
			RspClaimOwner::Route { connection } => {
				let c = self.history.graphs.last()?.constraints.get(connection)?;
				self.lca(c.reference, c.subject)
			}
			RspClaimOwner::Design => None,
		}
	}

	/// An atom owner seen at `level`: a room becomes its ancestor there; a gap or route stays
	/// itself once its node has split (after that node's level), and is part of its node's
	/// ancestor before; the design's space stays the design's. A room layout added behaves like a
	/// gap: no node below the split its edge crosses holds it, so it stays itself there.
	pub fn at(&self, owner: RspClaimOwner, level: usize) -> RspClaimOwner {
		match owner {
			RspClaimOwner::Design => owner,
			RspClaimOwner::Node(id) => self.ancestor(id, level).map_or(owner, RspClaimOwner::Node),
			RspClaimOwner::Gap { .. } | RspClaimOwner::Route { .. } => match self.node_of(owner) {
				None => owner,
				Some(node) => match self.levels.get(&node) {
					Some(&split_level) if split_level < level => owner,
					_ => self.ancestor(node, level).map_or(owner, RspClaimOwner::Node),
				},
			},
		}
	}
}

/// A junction owner one level up: the hierarchy's mapping for atoms; for line-cut claims, a
/// node's ancestor there, while gaps and the outside stay.
fn coarser(owners: &LevelOwners, claims: &RspClaims, owner: RspJunctionOwner, level: usize) -> RspJunctionOwner {
	match owner {
		RspJunctionOwner::Claim(o) if claims.is_atoms() => RspJunctionOwner::Claim(owners.at(o, level)),
		RspJunctionOwner::Claim(RspClaimOwner::Node(id)) => {
			owners.ancestor(id, level).map_or(owner, |n| RspJunctionOwner::Claim(RspClaimOwner::Node(n)))
		}
		other => other,
	}
}

/// A source line as an origin and a unit direction; points on it are `origin + direction·t`.
fn source_frame(claims: &RspClaims, source: RspEdgeSource) -> (RspPoint, RspPoint) {
	match source {
		RspEdgeSource::Separation(index) => {
			let line = claims.lines[index];
			let normal = unit_point(line.angle);
			(normal * line.offset, RspPoint::new(-normal.y, normal.x))
		}
		RspEdgeSource::World(index) => {
			let n = claims.world.points.len();
			let a = claims.world.points[index];
			let edge = claims.world.points[(index + 1) % n] - a;
			(a, edge * (1.0 / length_point(edge)))
		}
		RspEdgeSource::Atom(index) => {
			let edge = claims.atoms.as_ref().expect("atom sources come with an atom layout").edges[index];
			(edge.origin, edge.direction)
		}
	}
}

/// One owner's stretch of a line: `[lo, hi]` along the line's direction.
#[derive(Clone, Copy)]
struct Stretch {
	owner: RspJunctionOwner,
	lo: f64,
	hi: f64,
}

/// Junction pieces of one level, before meeting points: (owners, source, lo, hi).
type Piece = ([RspJunctionOwner; 2], RspEdgeSource, f64, f64);

/// Overlap the stretches facing `+` (interior on the left of the line's direction) with
/// those facing `−`; every overlap longer than `eps` is a junction piece.
fn overlap(source: RspEdgeSource, mut plus: Vec<Stretch>, mut minus: Vec<Stretch>, eps: f64, out: &mut Vec<Piece>) {
	plus.sort_by(|a, b| a.lo.total_cmp(&b.lo));
	minus.sort_by(|a, b| a.lo.total_cmp(&b.lo));
	let (mut i, mut j) = (0, 0);
	while i < plus.len() && j < minus.len() {
		let (a, b) = (plus[i], minus[j]);
		let (lo, hi) = (a.lo.max(b.lo), a.hi.min(b.hi));
		// Atoms of one owner meet inside it: no junction.
		if hi - lo > eps && a.owner != b.owner {
			out.push(([a.owner, b.owner], source, lo, hi));
		}
		if a.hi < b.hi {
			i += 1;
		} else {
			j += 1;
		}
	}
}

/// The junction pieces of one tiling.
fn level_pieces(claims: &RspClaims, tiling: &[(RspClaimOwner, &RspClaim)], eps: f64) -> Vec<Piece> {
	let mut by_source: BTreeMap<RspEdgeSource, (Vec<Stretch>, Vec<Stretch>)> = BTreeMap::new();
	for (owner, claim) in tiling {
		let n = claim.region.points.len();
		for i in 0..n {
			let source = claim.sources[i];
			let (origin, direction) = source_frame(claims, source);
			let t = |p: RspPoint| dot_point(direction, p - origin);
			let (ta, tb) = (t(claim.region.points[i]), t(claim.region.points[(i + 1) % n]));
			let owner = RspJunctionOwner::Claim(*owner);
			let entry = by_source.entry(source).or_default();
			if tb >= ta {
				entry.0.push(Stretch { owner, lo: ta, hi: tb });
			} else {
				entry.1.push(Stretch { owner, lo: tb, hi: ta });
			}
		}
	}
	// The outside faces every world edge from the other side.
	let n = claims.world.points.len();
	for index in 0..n {
		let length = length_point(claims.world.points[(index + 1) % n] - claims.world.points[index]);
		by_source.entry(RspEdgeSource::World(index)).or_default().1.push(Stretch {
			owner: RspJunctionOwner::Outside,
			lo: 0.0,
			hi: length,
		});
	}
	let mut pieces = Vec::new();
	for (source, (plus, minus)) in by_source {
		overlap(source, plus, minus, eps, &mut pieces);
	}
	pieces
}

/// Weld piece endpoints into meeting points (deterministic: sorted, first within `eps` wins)
/// and append the level's junctions and points.
fn add_level(claims: &RspClaims, level: usize, pieces: Vec<Piece>, eps: f64, out: &mut RspJunctions) {
	let mut ends: Vec<(RspPoint, usize, usize)> = Vec::with_capacity(pieces.len() * 2);
	for (k, (_, source, lo, hi)) in pieces.iter().enumerate() {
		let (origin, direction) = source_frame(claims, *source);
		ends.push((origin + direction * *lo, k, 0));
		ends.push((origin + direction * *hi, k, 1));
	}
	ends.sort_by(|a, b| a.0.x.total_cmp(&b.0.x).then(a.0.y.total_cmp(&b.0.y)));
	let first_point = out.points.len();
	let mut slots = vec![[0usize; 2]; pieces.len()];
	let mut owners: Vec<BTreeSet<RspJunctionOwner>> = Vec::new();
	for (position, k, slot) in ends {
		// Sorted by x: only the most recent points can lie within `eps` in x.
		let found = out.points[first_point..]
			.iter()
			.enumerate()
			.rev()
			.take_while(|(_, p)| p.position.x >= position.x - eps)
			.find(|(_, p)| length_point(p.position - position) <= eps)
			.map(|(i, _)| i);
		let index = match found {
			Some(i) => i,
			None => {
				out.points.push(RspMeetingPoint {
					level,
					position,
					owners: Vec::new(),
				});
				owners.push(BTreeSet::new());
				out.points.len() - 1 - first_point
			}
		};
		slots[k][slot] = first_point + index;
		owners[index].extend(pieces[k].0);
	}
	for (point, set) in out.points[first_point..].iter_mut().zip(owners) {
		point.owners = set.into_iter().collect();
	}
	for (k, (owners, source, _, _)) in pieces.into_iter().enumerate() {
		out.junctions.push(RspJunction {
			level,
			owners,
			source,
			ends: slots[k],
			connection: None,
			parent: None,
		});
	}
}

/// Interval of a junction along its source line.
fn junction_span(claims: &RspClaims, junctions: &RspJunctions, j: &RspJunction) -> (f64, f64) {
	let (origin, direction) = source_frame(claims, j.source);
	let t = |p: usize| dot_point(direction, junctions.points[p].position - origin);
	let (a, b) = (t(j.ends[0]), t(j.ends[1]));
	(a.min(b), a.max(b))
}

/// Junction topology of every level: junctions, meeting points, the graph edge each final
/// connection realizes, and parents one level up.
pub fn derive_junctions(history: &RspGraphHistory, claims: &RspClaims) -> RspJunctions {
	let eps = EPS * scale_of(claims);
	let mut out = RspJunctions::default();
	for level in 0..history.graphs.len() {
		let tiling = level_tiling(history, claims, level);
		let pieces = level_pieces(claims, &tiling, eps);
		add_level(claims, level, pieces, eps, &mut out);
	}

	// Connections: the final-level junction between each edge's two nodes; for atoms, the
	// junctions on each passage's doors.
	if let Some(last) = history.graphs.last() {
		let final_level = history.graphs.len() - 1;
		if let Some(layout) = &claims.atoms {
			let mut by_source: BTreeMap<RspEdgeSource, usize> = BTreeMap::new();
			for (index, j) in out.junctions.iter().enumerate().filter(|(_, j)| j.level == final_level) {
				by_source.insert(j.source, index);
			}
			for (edge, passage) in layout.passages.iter().enumerate() {
				for door in &passage.doors {
					if let Some(index) = by_source.get(&RspEdgeSource::Atom(*door)) {
						out.junctions[*index].connection = Some(edge);
					}
				}
			}
		} else {
			let mut by_pair: BTreeMap<(RspJunctionOwner, RspJunctionOwner), usize> = BTreeMap::new();
			for (index, j) in out.junctions.iter().enumerate().filter(|(_, j)| j.level == final_level) {
				let [a, b] = j.owners;
				by_pair.insert((a.min(b), a.max(b)), index);
			}
			for (edge, c) in last.constraints.iter().enumerate() {
				let a = RspJunctionOwner::Claim(RspClaimOwner::Node(c.reference));
				let b = RspJunctionOwner::Claim(RspClaimOwner::Node(c.subject));
				if let Some(index) = by_pair.get(&(a.min(b), a.max(b))) {
					out.junctions[*index].connection = Some(edge);
				}
			}
		}
	}

	// Parents: the junction one level up on the same line that contains this one.
	let eps_span = eps * 4.0;
	let mut by_level_source: BTreeMap<(usize, RspEdgeSource), Vec<(f64, f64, usize)>> = BTreeMap::new();
	for (index, j) in out.junctions.iter().enumerate() {
		let (lo, hi) = junction_span(claims, &out, j);
		by_level_source.entry((j.level, j.source)).or_default().push((lo, hi, index));
	}
	for index in 0..out.junctions.len() {
		let j = out.junctions[index];
		if j.level == 0 {
			continue;
		}
		let (lo, hi) = junction_span(claims, &out, &j);
		out.junctions[index].parent = by_level_source
			.get(&(j.level - 1, j.source))
			.and_then(|candidates| {
				candidates
					.iter()
					.find(|(plo, phi, _)| *plo <= lo + eps_span && hi <= *phi + eps_span)
			})
			.map(|(_, _, parent)| *parent);
	}
	out
}

/// Independent check of junction topology:
/// - each junction joins two different owners, and its ends lie on both owners' boundaries;
/// - at every level, each owner's junctions cover its boundary exactly (by length), and the
///   outside's cover the world outline;
/// - Euler's formula: `points − junctions + claims = 1` at every level;
/// - every final-graph edge is realized by exactly one junction, between its two nodes;
/// - a junction has a parent exactly when its line existed one level up, and the parent
///   joins the coarser owners of its two owners.
pub fn validate_junctions(
	history: &RspGraphHistory,
	claims: &RspClaims,
	junctions: &RspJunctions,
) -> Result<(), RspJunctionsError> {
	let scale = scale_of(claims);
	let tolerance = EPS * scale * 16.0;
	let length = |j: &RspJunction| {
		length_point(junctions.points[j.ends[1]].position - junctions.points[j.ends[0]].position)
	};
	let region_of = |owner: RspJunctionOwner| match owner {
		RspJunctionOwner::Claim(o) => claims.claim(o).map(|c| &c.region),
		RspJunctionOwner::Outside => Some(&claims.world),
	};
	let owners_map = LevelOwners::new(history);

	for (index, j) in junctions.junctions.iter().enumerate() {
		if j.owners[0] == j.owners[1] {
			return Err(RspJunctionsError::BadJunction(index));
		}
		if claims.is_atoms() {
			// Atoms of one owner are many regions: the ends lie on the junction's own wall.
			if j.ends.iter().any(|e| source_distance(claims, j.source, junctions.points[*e].position) > tolerance) {
				return Err(RspJunctionsError::BadJunction(index));
			}
			continue;
		}
		for owner in j.owners {
			let Some(region) = region_of(owner) else {
				return Err(RspJunctionsError::BadJunction(index));
			};
			for end in j.ends {
				if region_depth(region, junctions.points[end].position).abs() > tolerance {
					return Err(RspJunctionsError::BadJunction(index));
				}
			}
		}
	}

	let perimeter = |points: &[RspPoint]| {
		let n = points.len();
		(0..n).map(|i| length_point(points[(i + 1) % n] - points[i])).sum::<f64>()
	};
	for level in 0..history.graphs.len() {
		let tiling = level_tiling(history, claims, level);
		let level_junctions: Vec<&RspJunction> =
			junctions.junctions.iter().filter(|j| j.level == level).collect();
		let mut covered: BTreeMap<RspJunctionOwner, f64> = BTreeMap::new();
		for j in &level_junctions {
			for owner in j.owners {
				*covered.entry(owner).or_default() += length(j);
			}
		}
		let mut expected: BTreeMap<RspJunctionOwner, f64> = BTreeMap::new();
		*expected.entry(RspJunctionOwner::Outside).or_default() += perimeter(&claims.world.points);
		if let Some(layout) = &claims.atoms {
			// Each owner's boundary: its atoms' edges facing another owner or the outside.
			for (atom, (owner, claim)) in tiling.iter().enumerate() {
				let m = claim.region.points.len();
				for (e, source) in claim.sources.iter().enumerate() {
					let facing_out = match source {
						RspEdgeSource::Atom(w) => {
							let [p, q] = layout.edges[*w].atoms;
							let other = if p == atom { q } else { p };
							tiling[other].0 != *owner
						}
						_ => true,
					};
					if facing_out {
						*expected.entry(RspJunctionOwner::Claim(*owner)).or_default() +=
							length_point(claim.region.points[(e + 1) % m] - claim.region.points[e]);
					}
				}
			}
		} else {
			for (owner, claim) in &tiling {
				*expected.entry(RspJunctionOwner::Claim(*owner)).or_default() += perimeter(&claim.region.points);
			}
		}
		for (owner, total) in expected {
			let got = covered.remove(&owner).unwrap_or(0.0);
			if (got - total).abs() > tolerance * 64.0 {
				return Err(RspJunctionsError::NotCovered { level, owner });
			}
		}
		if let Some((owner, _)) = covered.into_iter().next() {
			return Err(RspJunctionsError::NotCovered { level, owner });
		}
		// Euler's formula needs every face to be a disc: line-cut claims only. Atoms are
		// checked as a tiling by `validate_atoms` (walls match on both sides, areas add up).
		if !claims.is_atoms() {
			let points = junctions.points.iter().filter(|p| p.level == level).count() as i64;
			let value = points - level_junctions.len() as i64 + tiling.len() as i64;
			if value != 1 {
				return Err(RspJunctionsError::Euler { level, value });
			}
		}
	}

	if let Some(last) = history.graphs.last() {
		let final_level = history.graphs.len() - 1;
		for (edge, c) in last.constraints.iter().enumerate() {
			let realizing: Vec<&RspJunction> =
				junctions.junctions.iter().filter(|j| j.connection == Some(edge)).collect();
			let node = |id| RspJunctionOwner::Claim(RspClaimOwner::Node(id));
			let set = |a, b| [a, b].into_iter().collect::<BTreeSet<RspJunctionOwner>>();
			let owners = |j: &RspJunction| j.owners.iter().copied().collect::<BTreeSet<_>>();
			let ok = match &claims.atoms {
				Some(layout) => {
					let Some(passage) = layout.passages.get(edge) else {
						return Err(RspJunctionsError::Unconnected(edge));
					};
					let route = RspJunctionOwner::Claim(RspClaimOwner::Route { connection: edge });
					let wanted: Vec<BTreeSet<RspJunctionOwner>> = if passage.route.is_empty() {
						vec![set(node(c.reference), node(c.subject))]
					} else {
						vec![set(node(c.reference), route), set(route, node(c.subject))]
					};
					realizing.len() == passage.doors.len()
						&& passage.doors.iter().zip(&wanted).all(|(door, want)| {
							realizing.iter().any(|j| {
								j.level == final_level && j.source == RspEdgeSource::Atom(*door) && owners(j) == *want
							})
						})
				}
				None => {
					realizing.len() == 1
						&& realizing[0].level == final_level
						&& owners(realizing[0]) == set(node(c.reference), node(c.subject))
				}
			};
			if !ok {
				return Err(RspJunctionsError::Unconnected(edge));
			}
		}
	}

	// Parents. A line exists from the first level its reference node appears in; an atom wall
	// is a junction one level up when its two atoms had different owners there.
	let mut first_level: BTreeMap<RspNodeId, usize> = BTreeMap::new();
	for (level, graph) in history.graphs.iter().enumerate() {
		for id in graph.nodes.keys() {
			first_level.entry(*id).or_insert(level);
		}
	}
	let existed_above = |source: RspEdgeSource, level: usize| match source {
		RspEdgeSource::Separation(index) => {
			claims.lines.get(index).and_then(|l| first_level.get(&l.reference).copied()).unwrap_or(0) < level
		}
		RspEdgeSource::World(_) => true,
		RspEdgeSource::Atom(w) => claims.atoms.as_ref().is_some_and(|layout| {
			let [p, q] = layout.edges[w].atoms;
			owners_map.at(claims.claims[p].owner, level - 1) != owners_map.at(claims.claims[q].owner, level - 1)
		}),
	};
	for (index, j) in junctions.junctions.iter().enumerate() {
		let expect_parent = j.level > 0 && existed_above(j.source, j.level);
		match (expect_parent, j.parent) {
			(false, None) => {}
			(true, Some(p)) => {
				let parent = &junctions.junctions[p];
				let wanted: BTreeSet<RspJunctionOwner> =
					j.owners.iter().map(|o| coarser(&owners_map, claims, *o, j.level - 1)).collect();
				let got: BTreeSet<RspJunctionOwner> = parent.owners.iter().copied().collect();
				if parent.level + 1 != j.level || parent.source != j.source || wanted != got {
					return Err(RspJunctionsError::BadParent(index));
				}
			}
			_ => return Err(RspJunctionsError::BadParent(index)),
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		derive_claims, generate_layout, single_node_design, start_end_design, RspDistanceConfig,
		RspGraphSubdivisionConfig, DEFAULT_LOOP_WEIGHT,
	};
	use mythic_dice::Dice;

	struct Run {
		history: RspGraphHistory,
		claims: RspClaims,
		junctions: RspJunctions,
	}

	fn run_with(design: margen_rsp::RspGraph, seed: i32, loop_weight: f32) -> Run {
		let mut dice = Dice::new(seed);
		let config = RspDistanceConfig::default().without_bending();
		let layout = generate_layout(design, &mut dice, loop_weight, &RspGraphSubdivisionConfig::default(), &config)
			.expect("layout");
		let (history, separations, placement) = (layout.history, layout.separations, layout.placement);
		let claims = derive_claims(&history, &separations, &placement);
		let junctions = derive_junctions(&history, &claims);
		Run {
			history,
			claims,
			junctions,
		}
	}

	fn run(design: margen_rsp::RspGraph, seed: i32) -> Run {
		run_with(design, seed, DEFAULT_LOOP_WEIGHT)
	}

	#[test]
	fn single_node_meets_only_the_outside() {
		let r = run(single_node_design(0), 3);
		validate_junctions(&r.history, &r.claims, &r.junctions).unwrap();
		assert_eq!(r.junctions.junctions.len(), 8, "one per octagon side");
		assert!(r.junctions.junctions.iter().all(|j| j.owners.contains(&RspJunctionOwner::Outside)));
		assert_eq!(r.junctions.points.len(), 8);
		assert!(r.junctions.points.iter().all(|p| p.owners.len() == 2), "bends only");
	}

	#[test]
	fn start_and_end_meet_on_the_design_line_through_their_connection() {
		let r = run(start_end_design(0), 3);
		validate_junctions(&r.history, &r.claims, &r.junctions).unwrap();
		let inner: Vec<&RspJunction> = r
			.junctions
			.junctions
			.iter()
			.filter(|j| !j.owners.contains(&RspJunctionOwner::Outside))
			.collect();
		assert_eq!(inner.len(), 1);
		assert_eq!(inner[0].source, RspEdgeSource::Separation(0));
		assert_eq!(inner[0].connection, Some(0));
		// Its two ends are corners: both claims and the outside meet there.
		for end in inner[0].ends {
			assert_eq!(r.junctions.points[end].owners.len(), 3);
		}
	}

	#[test]
	fn gaps_meet_the_three_children_of_their_split() {
		// The level right after a gap's split, where its three sides are all new lines.
		fn find_gap(r: &Run) -> Option<(usize, &RspClaim)> {
			r.claims.claims.iter().find_map(|c| match c.owner {
				RspClaimOwner::Gap { split } => {
					let pass = r.history.splits.iter().position(|pass| pass.contains_key(&split))?;
					Some((pass + 1, c))
				}
				_ => None,
			})
		}
		let r = (0..50)
			.map(|seed| run(single_node_design(2), seed))
			.find(|r| find_gap(r).is_some())
			.expect("some split leaves a gap");
		validate_junctions(&r.history, &r.claims, &r.junctions).unwrap();
		let (level, gap) = find_gap(&r).unwrap();
		let owner = RspJunctionOwner::Claim(gap.owner);
		let around: Vec<&RspJunction> =
			r.junctions.junctions.iter().filter(|j| j.level == level && j.owners.contains(&owner)).collect();
		assert_eq!(around.len(), 3);
		assert!(around.iter().all(|j| j.parent.is_none()), "the split's own lines are new");
		// Each corner of the gap is a meeting point of the gap and two children (and maybe a
		// neighbour, when it sits on the parent's edge).
		for j in around {
			for end in j.ends {
				assert!(r.junctions.points[end].owners.len() >= 3);
			}
		}
	}

	#[test]
	fn finer_junctions_on_old_lines_have_parents() {
		let r = run(start_end_design(2), 8);
		validate_junctions(&r.history, &r.claims, &r.junctions).unwrap();
		let on_design_line: Vec<&RspJunction> = r
			.junctions
			.junctions
			.iter()
			.filter(|j| j.level == 2 && j.source == RspEdgeSource::Separation(0))
			.collect();
		assert!(!on_design_line.is_empty());
		for j in on_design_line {
			let parent = &r.junctions.junctions[j.parent.expect("parent")];
			assert_eq!(parent.level, 1);
			assert_eq!(parent.source, j.source);
		}
	}

	#[test]
	fn junctions_are_valid_across_seeds_designs_and_depths() {
		let (mut total, mut tiny, mut shortest, mut shortest_connection) = (0usize, 0usize, f64::INFINITY, f64::INFINITY);
		for depth in 0..=5 {
			for seed in 0..50 {
				for design in [single_node_design(depth), start_end_design(depth)] {
					let r = run(design.clone(), seed);
					validate_junctions(&r.history, &r.claims, &r.junctions)
						.unwrap_or_else(|e| panic!("depth {depth} seed {seed}: {e:?}"));
					assert_eq!(r.junctions, run(design, seed).junctions, "deterministic");
					let final_level = r.history.graphs.len() - 1;
					for j in r.junctions.junctions.iter().filter(|j| j.level == final_level) {
						let len = length_point(
							r.junctions.points[j.ends[1]].position - r.junctions.points[j.ends[0]].position,
						);
						total += 1;
						shortest = shortest.min(len);
						if len < 0.05 {
							tiny += 1;
						}
						if j.connection.is_some() {
							shortest_connection = shortest_connection.min(len);
						}
					}
				}
			}
		}
		println!(
			"final-level junctions: {total}; under 0.05 gap: {tiny} ({:.1}%); shortest: {shortest:.2e} gap; shortest connection: {shortest_connection:.3} gap",
			100.0 * tiny as f64 / total as f64
		);
	}
}

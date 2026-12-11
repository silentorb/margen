//! Junction cases, polymorphic articulations, pools and the top-down choice
//! (`docs/rsp-realization.md`, Articulations; Resolution order and ownership).

use margen_rsp::{RspNodeId, RspPoint, RspRegion};
use margen_rsp_generation::{
	LevelOwners,
	RspClaims, RspEdgeSource, RspGraphHistory, RspJunctionOwner, RspJunctions,
};
use std::collections::{BTreeMap, BTreeSet};

use crate::capability::RspAccept;
use crate::mesh::RspMeshPart;
use crate::model::{RspArticulationConfig, RspChoice, RspForm, RspFormKind};
use crate::roles::{RspRole, RspSideDeclaration, BASELINE};

/// What meets at a segment junction.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RspJunctionCase {
	/// Two spaces joined by a graph edge.
	SpaceSpaceConnected,
	SpaceSpace,
	SpaceMass,
	SpaceOutside,
	/// Needs heights; nothing presents open yet.
	SpaceOpen,
	/// Nothing to realize: mass–mass, mass–outside, and (until heights) open without space.
	Empty,
}

/// The case for two roles. Only space–space can be connected.
pub fn junction_case(a: RspRole, b: RspRole, connected: bool) -> RspJunctionCase {
	use RspRole::*;
	match (a.min(b), a.max(b)) {
		(Space, Space) if connected => RspJunctionCase::SpaceSpaceConnected,
		(Space, Space) => RspJunctionCase::SpaceSpace,
		(Space, Mass) => RspJunctionCase::SpaceMass,
		(Space, Open) => RspJunctionCase::SpaceOpen,
		(Space, Outside) => RspJunctionCase::SpaceOutside,
		_ => RspJunctionCase::Empty,
	}
}

/// A segment junction's wall band, from the sides' capabilities.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspBand {
	pub thickness: f64,
	/// The sides accept no common thickness: the band is realized as a cover form.
	pub covered: bool,
}

/// What a segment articulation knows: its own junction and the contract values decided
/// above it, never a neighbour's geometry.
#[derive(Clone, Copy, Debug)]
pub struct RspSegmentContext {
	pub case: RspJunctionCase,
	pub from: RspPoint,
	pub to: RspPoint,
	pub band: RspBand,
	/// How far the band reaches into each side: the junction's first owner (on the left of
	/// `from → to`), then the second. A side that builds nothing (mass, outside) gets 0.
	pub reach: [f64; 2],
	/// Where the corners end the wall, measured from `from` and from `to`.
	pub ends: [f64; 2],
	/// Connected junctions: the preferred opening centre, as a distance from `from`.
	pub opening_at: Option<f64>,
	pub sizes: RspArticulationConfig,
}

/// A form an articulation emits; the caller records its owner.
pub type RspFormPiece = (RspFormKind, RspRegion, (f64, f64));

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspSegmentResult {
	pub forms: Vec<RspFormPiece>,
	/// Connected junctions: the opening's centre (distance from `from`) and width.
	pub opening: Option<(f64, f64)>,
}

/// A wall arriving at a corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspCornerWall {
	/// Its end point at this corner.
	pub anchor: RspPoint,
	/// Unit direction from the anchor along the wall, away from the corner.
	pub direction: RspPoint,
	/// Where the wall's body starts: the distance from its anchor.
	pub end: f64,
}

/// What a corner articulation knows: its meeting points, the walls ending at it, and the
/// **rim** left to it: the convex pieces of the rooms' rims (between claim and floor) that no
/// wall body takes. Realizing the rim closes the room-side shell.
#[derive(Clone, Debug)]
pub struct RspCornerContext {
	pub points: Vec<RspPoint>,
	pub walls: Vec<RspCornerWall>,
	pub rim: Vec<RspRegion>,
	pub sizes: RspArticulationConfig,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspCornerResult {
	pub forms: Vec<RspFormPiece>,
}

/// A resolver for segment junctions of one case. Functions in a pool, not a framework.
#[derive(Clone, Copy, Debug)]
pub struct RspSegmentArticulation {
	pub name: &'static str,
	/// Resolve the band thickness from every side's capability and the preferred thickness.
	pub band: fn(&[RspAccept], f64) -> RspBand,
	pub build: fn(&RspSegmentContext) -> Result<RspSegmentResult, String>,
	/// Mesh one of the forms it built.
	pub mesh: fn(&RspForm) -> Vec<RspMeshPart>,
}

/// A resolver for corners.
#[derive(Clone, Copy, Debug)]
pub struct RspCornerArticulation {
	pub name: &'static str,
	pub build: fn(&RspCornerContext) -> Result<RspCornerResult, String>,
	/// Mesh one of the forms it built.
	pub mesh: fn(&RspForm) -> Vec<RspMeshPart>,
}

/// Configured articulations: per case, the baseline first, then alternatives.
#[derive(Clone, Debug, Default)]
pub struct RspArticulationPool {
	pub segment: BTreeMap<RspJunctionCase, Vec<RspSegmentArticulation>>,
	pub corner: Vec<RspCornerArticulation>,
}

impl RspArticulationPool {
	pub fn segment(&self, case: RspJunctionCase, name: &str) -> Option<&RspSegmentArticulation> {
		self.segment.get(&case)?.iter().find(|a| a.name == name)
	}

	pub fn corner(&self, name: &str) -> Option<&RspCornerArticulation> {
		self.corner.iter().find(|a| a.name == name)
	}
}

/// Consensus: the first entry of `names` (the pool's order, baseline first) that every side
/// supports, preferring `inherited` when it is a candidate. The baseline is always one.
pub fn choose<'a>(
	names: impl Iterator<Item = &'static str>,
	sides: &[&RspSideDeclaration],
	inherited: Option<&'static str>,
) -> &'static str {
	let candidates: Vec<&'static str> = names.filter(|n| sides.iter().all(|s| s.supports(n))).collect();
	match inherited {
		Some(name) if candidates.contains(&name) => name,
		_ => candidates.first().copied().unwrap_or(BASELINE),
	}
}

/// Parent of every node of every level (`None` for design nodes).
pub fn node_parents(history: &RspGraphHistory) -> BTreeMap<RspNodeId, Option<RspNodeId>> {
	history
		.graphs
		.iter()
		.flat_map(|g| g.nodes.values().map(|n| (n.id, n.parent)))
		.collect()
}

/// First level each node appears in.
pub fn node_levels(history: &RspGraphHistory) -> BTreeMap<RspNodeId, usize> {
	let mut levels = BTreeMap::new();
	for (level, graph) in history.graphs.iter().enumerate() {
		for id in graph.nodes.keys() {
			levels.entry(*id).or_insert(level);
		}
	}
	levels
}

/// The split that drew a source line (`None`: the root), and the level it appeared on.
pub fn line_owner(
	claims: &RspClaims,
	owners: &LevelOwners,
	parents: &BTreeMap<RspNodeId, Option<RspNodeId>>,
	levels: &BTreeMap<RspNodeId, usize>,
	source: RspEdgeSource,
) -> (Option<RspNodeId>, usize) {
	match source {
		RspEdgeSource::Separation(index) => claims.lines.get(index).map_or((None, 0), |line| {
			(
				parents.get(&line.reference).copied().flatten(),
				levels.get(&line.reference).copied().unwrap_or(0),
			)
		}),
		RspEdgeSource::World(_) => (None, 0),
		// An atom wall: drawn by the split under which its two sides part.
		RspEdgeSource::Atom(index) => {
			let Some(edge) = claims.atoms.as_ref().and_then(|layout| layout.edges.get(index)) else {
				return (None, 0);
			};
			let [a, b] = edge.atoms.map(|x| owners.node_of(claims.claims[x].owner));
			let split = match (a, b) {
				(Some(a), Some(b)) => owners.lca(a, b),
				_ => None,
			};
			(split, split.and_then(|s| levels.get(&s)).map_or(0, |l| l + 1))
		}
	}
}

/// Top-down choice for every junction of every level: its case from the sides' roles (and
/// whether that level's graph joins them), its owner from provenance, and its articulation by
/// consensus, inheriting the parent junction's choice while it remains a candidate.
pub fn choose_articulations(
	history: &RspGraphHistory,
	claims: &RspClaims,
	junctions: &RspJunctions,
	declarations: &BTreeMap<RspJunctionOwner, RspSideDeclaration>,
	pool: &RspArticulationPool,
) -> Vec<RspChoice> {
	let parents = node_parents(history);
	let levels = node_levels(history);
	let owners = LevelOwners::new(history);
	let final_level = history.graphs.len().saturating_sub(1);
	let connected_pairs: Vec<BTreeSet<(RspJunctionOwner, RspJunctionOwner)>> = history
		.graphs
		.iter()
		.map(|g| {
			g.constraints
				.iter()
				.map(|c| {
					let a = RspJunctionOwner::Claim(margen_rsp_generation::RspClaimOwner::Node(c.reference));
					let b = RspJunctionOwner::Claim(margen_rsp_generation::RspClaimOwner::Node(c.subject));
					(a.min(b), a.max(b))
				})
				.collect()
		})
		.collect();
	let fallback = RspSideDeclaration {
		role: RspRole::Mass,
		thickness: RspAccept::Any,
		supports: Vec::new(),
	};
	// Junctions are ordered by level, so a parent is always chosen before its children.
	let mut choices: Vec<RspChoice> = Vec::with_capacity(junctions.junctions.len());
	for j in &junctions.junctions {
		let sides = j.owners.map(|o| declarations.get(&o).unwrap_or(&fallback));
		let [a, b] = j.owners;
		// Atoms: on the final level, only a passage's doors are connected (two rooms may share
		// several walls).
		let connected = if claims.is_atoms() && j.level == final_level {
			j.connection.is_some()
		} else {
			connected_pairs.get(j.level).is_some_and(|pairs| pairs.contains(&(a.min(b), a.max(b))))
		};
		let case = junction_case(sides[0].role, sides[1].role, connected);
		let (owner, _) = line_owner(claims, &owners, &parents, &levels, j.source);
		let inherited = j.parent.and_then(|p| choices.get(p)).map(|c| c.articulation);
		let names = pool.segment.get(&case).into_iter().flatten().map(|a| a.name);
		let articulation = choose(names, &sides, inherited);
		choices.push(RspChoice {
			case,
			owner,
			articulation,
		});
	}
	choices
}

#[cfg(test)]
mod tests {
	use super::*;

	fn side(role: RspRole, supports: &[&'static str]) -> RspSideDeclaration {
		RspSideDeclaration {
			role,
			thickness: RspAccept::Any,
			supports: supports.to_vec(),
		}
	}

	#[test]
	fn cases_come_from_roles() {
		use RspRole::*;
		assert_eq!(junction_case(Space, Space, true), RspJunctionCase::SpaceSpaceConnected);
		assert_eq!(junction_case(Space, Space, false), RspJunctionCase::SpaceSpace);
		assert_eq!(junction_case(Mass, Space, false), RspJunctionCase::SpaceMass);
		assert_eq!(junction_case(Outside, Space, false), RspJunctionCase::SpaceOutside);
		assert_eq!(junction_case(Space, Open, false), RspJunctionCase::SpaceOpen);
		assert_eq!(junction_case(Mass, Mass, false), RspJunctionCase::Empty);
		assert_eq!(junction_case(Mass, Outside, false), RspJunctionCase::Empty);
		assert_eq!(junction_case(Open, Mass, false), RspJunctionCase::Empty);
	}

	#[test]
	fn consensus_and_inheritance() {
		let names = || ["baseline", "arch", "frame"].into_iter();
		let both_arch = [side(RspRole::Space, &["arch"]), side(RspRole::Space, &["arch", "frame"])];
		let refs: Vec<&RspSideDeclaration> = both_arch.iter().collect();
		// Pool order decides; arch is a candidate, frame is not (one side lacks it).
		assert_eq!(choose(names(), &refs, None), "baseline");
		assert_eq!(choose(names(), &refs, Some("arch")), "arch");
		assert_eq!(choose(names(), &refs, Some("frame")), "baseline", "not a candidate");
		let none = [side(RspRole::Space, &[]), side(RspRole::Space, &["arch"])];
		let refs: Vec<&RspSideDeclaration> = none.iter().collect();
		assert_eq!(choose(names(), &refs, Some("arch")), "baseline");
		assert_eq!(choose(std::iter::empty(), &refs, None), "baseline");
	}
}

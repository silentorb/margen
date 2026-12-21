//! The model of ownership (`docs/rsp-flow.md`; design in `docs/rsp-realization.md`): who owns which
//! space. The world is one convex region around the layout, divided into convex claims, each with an
//! owner. [`crate::derive_atoms`] makes them. Claims are ownership and topology, not final shape.

use margen_rsp::{convex_hull, cross_point, length_point, unit_point, RspNodeId, RspPoint, RspRegion};
use std::f64::consts::PI;

use crate::atoms::RspAtomLayout;
use crate::distances::RspPlacement;
use crate::graph_subdivision::RspGraphHistory;

/// What owns a claim.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RspClaimOwner {
	/// A node of any level.
	Node(RspNodeId),
	/// Space a split leaves to none of its children: what its spacing stretched open.
	Gap { split: RspNodeId },
	/// A route realizing a final-graph connection (by its index) whose rooms don't
	/// share a wall wide enough for a door.
	Route { connection: usize },
	/// Space between the design nodes, owned by the design itself.
	Design,
}

/// The line a claim edge lies on.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RspEdgeSource {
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

/// Ownership output.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspClaims {
	/// The convex world every claim lies in.
	pub world: RspRegion,
	/// One claim per atom, by atom index. Several claims may share an owner, and every level's
	/// owners are mapped up the hierarchy ([`crate::level_tiling`]).
	pub claims: Vec<RspClaim>,
	/// The atoms' sites, walls and passages.
	pub atoms: RspAtomLayout,
}

/// The world: the hull of every leaf, each widened to a regular octagon whose inscribed circle
/// has a radius of half the gap, so every leaf lies at least half a gap inside the world. One
/// node, two nodes or collinear nodes still give a proper region.
pub fn world_outline(history: &RspGraphHistory, placement: &RspPlacement) -> RspRegion {
	let Some(last) = history.graphs.last() else {
		return RspRegion::default();
	};
	let radius = placement.gap / 2.0 / (PI / 8.0).cos();
	let corners: Vec<RspPoint> = last
		.nodes
		.keys()
		.filter_map(|id| placement.positions.get(id))
		.flat_map(|p| (0..8).map(move |k| *p + unit_point(PI / 8.0 + f64::from(k) * PI / 4.0) * radius))
		.collect();
	convex_hull(&corners)
}

/// Distance from `p` to the line an edge source names.
pub fn source_distance(claims: &RspClaims, source: RspEdgeSource, p: RspPoint) -> f64 {
	match source {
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
			.edges
			.get(index)
			.map_or(f64::INFINITY, |edge| cross_point(edge.direction, p - edge.origin).abs()),
	}
}

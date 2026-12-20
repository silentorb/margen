//! Declare: what each side presents at its junctions (`docs/rsp-realization.md`, Roles are
//! per side), its capabilities and the articulations it supports.

use margen_rsp_generation::{RspClaimOwner, RspClaims, RspJunctionOwner};
use std::collections::BTreeMap;

use crate::capability::RspAccept;

/// What a side presents at a junction.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RspRole {
	/// Walkable.
	Space,
	/// Solid.
	Mass,
	/// A drop or void that can be seen into.
	Open,
	/// Beyond the world.
	Outside,
}

/// Name of every case's baseline articulation, which every side supports.
pub const BASELINE: &str = "baseline";

/// One side's declaration, read by every articulation it takes part in.
#[derive(Clone, Debug, PartialEq)]
pub struct RspSideDeclaration {
	pub role: RspRole,
	/// Wall band thickness it can meet.
	pub thickness: RspAccept,
	/// Articulations it supports besides the baseline.
	pub supports: Vec<&'static str>,
}

impl RspSideDeclaration {
	pub fn supports(&self, articulation: &str) -> bool {
		articulation == BASELINE || self.supports.contains(&articulation)
	}
}

/// The baseline declarations, before space allocation: rooms and routes present space,
/// the rest of the world (poché) is mass, and the outside is outside. Everything is generated, so
/// it accepts any thickness, and supports only the baseline.
pub fn declare_baseline(claims: &RspClaims) -> BTreeMap<RspJunctionOwner, RspSideDeclaration> {
	let side = |role| RspSideDeclaration {
		role,
		thickness: RspAccept::Any,
		supports: Vec::new(),
	};
	claims
		.claims
		.iter()
		.map(|c| {
			let role = match c.owner {
				RspClaimOwner::Node(_) | RspClaimOwner::Route { .. } => RspRole::Space,
				RspClaimOwner::Gap { .. } | RspClaimOwner::Design => RspRole::Mass,
			};
			(RspJunctionOwner::Claim(c.owner), side(role))
		})
		.chain(std::iter::once((RspJunctionOwner::Outside, side(RspRole::Outside))))
		.collect()
}

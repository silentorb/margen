//! Features and the modules that realize them (`docs/rsp-realization.md`, Features and
//! modules): each space claim of the final level is a room feature, realized by a module
//! chosen from a pool, with its own dice and a checked contract.

use margen_rsp::{region_contains, RspRegion};
use margen_rsp_generation::{RspClaimOwner, RspJunctionOwner, RspJunctions};
use mythic_dice::Dice;

use crate::mesh::{prism, RspMeshPart, RspSurface};
use crate::model::{RspArticulation, RspArticulationConfig, RspOpening};

/// A feature's id path in the feature tree: it seeds the feature's dice, so swapping one
/// module never reshuffles its siblings.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct RspFeaturePath(pub Vec<u32>);

/// Feature kinds, as the first step of a path.
pub const RSP_FEATURE_ROOM: u32 = 1;

/// A room's contract: build inside `floor` (in plan), between `bottom` and `top`; reach the
/// `openings` on the boundary.
#[derive(Clone, Debug, PartialEq)]
pub struct RspRoomFeature {
	pub claim: RspClaimOwner,
	pub path: RspFeaturePath,
	pub floor: RspRegion,
	/// Below the floor's top (z = 0) by the slab thickness.
	pub bottom: f64,
	/// The ceiling height.
	pub ceiling: f64,
	/// Above the ceiling by the slab thickness.
	pub top: f64,
	pub openings: Vec<RspOpening>,
}

/// One room feature per floor contract, with the openings on its junctions.
pub fn room_features(
	articulation: &RspArticulation,
	junctions: &RspJunctions,
	sizes: &RspArticulationConfig,
) -> Vec<RspRoomFeature> {
	articulation
		.floors
		.iter()
		.map(|floor| {
			let id = match floor.claim {
				RspClaimOwner::Node(id) => id.0,
				RspClaimOwner::Gap { split } => split.0 | 0x8000_0000,
				RspClaimOwner::Route { connection } => connection as u32 | 0x4000_0000,
				RspClaimOwner::Design => 0xC000_0000,
			};
			// Atoms: one feature per atom of the room.
			let path = match floor.atom {
				Some(atom) => vec![RSP_FEATURE_ROOM, id, atom as u32],
				None => vec![RSP_FEATURE_ROOM, id],
			};
			RspRoomFeature {
				claim: floor.claim,
				path: RspFeaturePath(path),
				floor: floor.region.clone(),
				bottom: -sizes.floor_thickness,
				ceiling: sizes.ceiling_height,
				top: sizes.ceiling_height + sizes.floor_thickness,
				openings: articulation
					.openings
					.iter()
					.filter(|o| junctions.junctions[o.junction].owners.contains(&RspJunctionOwner::Claim(floor.claim)))
					.copied()
					.collect(),
			}
		})
		.collect()
}

/// A feature's dice: from the generation seed and its path (FNV-1a).
pub fn feature_dice(seed: i32, path: &RspFeaturePath) -> Dice {
	let mut hash: u32 = 0x811c_9dc5;
	for word in std::iter::once(seed as u32).chain(path.0.iter().copied()) {
		for byte in word.to_le_bytes() {
			hash ^= u32::from(byte);
			hash = hash.wrapping_mul(0x0100_0193);
		}
	}
	Dice::new(hash as i32)
}

/// A room realizer. Modules see only their feature's contract.
#[derive(Clone, Copy, Debug)]
pub struct RspRoomModule {
	pub name: &'static str,
	pub accepts: fn(&RspRoomFeature) -> bool,
	pub realize: fn(&RspRoomFeature, &mut Dice) -> Result<Vec<RspMeshPart>, String>,
}

/// Configured modules per feature kind: alternatives first, the baseline last.
#[derive(Clone, Debug, Default)]
pub struct RspModulePool {
	pub room: Vec<RspRoomModule>,
}

impl RspModulePool {
	/// The first module that accepts `feature`.
	pub fn room_for(&self, feature: &RspRoomFeature) -> Option<&RspRoomModule> {
		self.room.iter().find(|m| (m.accepts)(feature))
	}
}

/// The baseline room: a floor slab filling the whole floor contract, and a ceiling slab over
/// it. The floor reaches every band face, so it reaches every opening.
pub fn baseline_room(feature: &RspRoomFeature, _: &mut Dice) -> Result<Vec<RspMeshPart>, String> {
	Ok(vec![
		RspMeshPart {
			surface: RspSurface::Floor,
			triangles: prism(&feature.floor, feature.bottom, 0.0),
		},
		RspMeshPart {
			surface: RspSurface::Ceiling,
			triangles: prism(&feature.floor, feature.ceiling, feature.top),
		},
	])
}

/// The baseline pool: the baseline room only.
pub fn baseline_modules() -> RspModulePool {
	RspModulePool {
		room: vec![RspRoomModule {
			name: crate::roles::BASELINE,
			accepts: |_| true,
			realize: baseline_room,
		}],
	}
}

/// Whether every point of `parts` lies inside the room's contract (within `tolerance`).
pub fn within_room(feature: &RspRoomFeature, parts: &[RspMeshPart], tolerance: f64) -> bool {
	parts.iter().flat_map(|p| p.triangles.iter().flatten()).all(|p| {
		p.z >= feature.bottom - tolerance
			&& p.z <= feature.top + tolerance
			&& region_contains(&feature.floor, margen_rsp::RspPoint::new(p.x, p.y), -tolerance)
	})
}

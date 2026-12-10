//! RSP realization (`docs/rsp-realization.md`): what happens where owners meet.
//!
//! After junction topology, sides **declare** their roles, capabilities and supported
//! articulations; every junction gets its **case** and, top-down, an **articulation** chosen by
//! consensus with ownership from provenance; and the final level's baseline articulations emit
//! **forms** (walls, lintels, corner posts, cover forms) and **contracts** (each room's floor
//! region and each connection's opening, with a threshold under it). Then each room feature
//! is realized by a module from a pool, inside its contract, and each form is meshed by the
//! articulation that built it, into one **scene** description.

mod articulation;
mod baseline;
mod capability;
mod features;
mod geometry;
mod mesh;
mod model;
mod realize;
mod resolve;
mod roles;
mod validate;

pub use articulation::{
	choose, choose_articulations, junction_case, line_owner, node_levels, node_parents, RspArticulationPool,
	RspBand, RspCornerArticulation, RspCornerContext, RspCornerResult, RspCornerWall, RspFormPiece,
	RspJunctionCase, RspSegmentArticulation, RspSegmentContext, RspSegmentResult,
};
pub use baseline::{baseline_band, baseline_edge, baseline_form_mesh, baseline_pool, baseline_post, baseline_wall};
pub use features::{
	baseline_modules, baseline_room, feature_dice, room_features, within_room, RspFeaturePath, RspModulePool,
	RspRoomFeature, RspRoomModule, RSP_FEATURE_ROOM,
};
pub use mesh::{is_closed, prism, RspChunk, RspChunkOwner, RspMeshPart, RspPoint3, RspScene, RspSurface, RspTriangle};
pub use realize::{realize_scene, validate_scene, RspRealizationError, RspSceneCheckError};
pub use capability::{accepts, intersect_accepts, pick, RspAccept};
pub use model::{
	RspArticulation, RspArticulationConfig, RspArticulationError, RspArticulationScale, RspChoice, RspCorner,
	RspFloor, RspForm, RspFormKind, RspFormOwner, RspOpening,
};
pub use resolve::{articulate, articulate_with};
pub use roles::{declare_baseline, RspRole, RspSideDeclaration, BASELINE};
pub use validate::{validate_articulation, RspArticulationCheckError};

#[cfg(test)]
mod tests;

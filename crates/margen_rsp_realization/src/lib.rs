//! RSP realization (`docs/rsp-realization.md`): what happens where owners meet.
//!
//! After junction topology, sides **declare** their roles, capabilities and supported
//! articulations; every junction gets its **case** and, top-down, an **articulation** chosen by
//! consensus with ownership from provenance; and the final level's baseline articulations emit
//! **forms** (walls, lintels, corner posts, cover forms) and **contracts** (each room's floor
//! region and each connection's opening). Realizing rooms inside their contracts is the next
//! step (baseline modules).

mod articulation;
mod baseline;
mod capability;
mod geometry;
mod model;
mod resolve;
mod roles;
mod validate;

pub use articulation::{
	choose, choose_articulations, junction_case, line_owner, node_levels, node_parents, RspArticulationPool,
	RspBand, RspCornerArticulation, RspCornerContext, RspCornerResult, RspCornerWall, RspFormPiece,
	RspJunctionCase, RspSegmentArticulation, RspSegmentContext, RspSegmentResult,
};
pub use baseline::{baseline_band, baseline_edge, baseline_pool, baseline_post, baseline_wall};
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

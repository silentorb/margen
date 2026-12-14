//! Prototype: a world generated from a seed and a list of **requirements** through the
//! [`resolution`] system: a problem of requirements and unknowns, decided by a table of
//! independent solvers whose decisions become new knowns and unknowns in one add-only store.
//!
//! Rooms are discs; connections are corridors between their edges, straight or winding through
//! waypoints. Essential requirements always hold; definition requirements give way by priority,
//! and every drop is reported. The [`ladder`] records the design steps from one room upward,
//! each adding one design goal. See `docs/requirements-prototype.md` and `docs/resolution.md`.

pub mod atoms;
pub mod checks;
pub mod conflicts;
pub mod convert;
pub mod generate;
pub mod ladder;
pub mod model;
pub mod placement;
pub mod power;
pub use margen_resolution as resolution;
pub mod route;
pub mod solvers;
pub mod statements;
pub mod svg;
pub mod unknowns;

#[cfg(test)]
mod tests;

pub use checks::{check_essential, holds};
pub use generate::generate;
pub use ladder::{conflicts, ladder, step_requirements, validate_ladder, ConflictScenario, LadderStep};
pub use model::*;

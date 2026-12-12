//! Prototype: a world generated from a seed and a list of **requirements** (the problem), met by
//! **patterns** (the solution) through a queue of locked decisions ordered by priority.
//!
//! Rooms are discs; connections are straight corridors between their edges. Essential
//! requirements always hold; definition requirements give way by priority, and every drop is
//! reported. The [`ladder`] records the design steps from one room upward, each adding one
//! design goal. See `docs/requirements-prototype.md`.

pub mod atoms;
pub mod checks;
pub mod facts;
pub mod ladder;
pub mod model;
pub mod patterns;
pub mod placement;
pub mod power;
pub mod queue;
pub mod route;
pub mod svg;

#[cfg(test)]
mod tests;

pub use checks::{check_essential, holds};
pub use ladder::{conflicts, ladder, step_requirements, validate_ladder, ConflictScenario, LadderStep};
pub use model::*;
pub use queue::generate;

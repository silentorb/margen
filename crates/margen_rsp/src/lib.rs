//! Relative Space Partitioning (RSP) core model.
//!
//! Constraints are 2D angles in margen XY (RH Z-up planar): radians with
//! **0 = +X east**, **π/2 = +Y north**. Node `level` is remaining subdivisions
//! (bottom = 0).
//!
//! The graph is relative: nodes and intended directions only. Positions are
//! [`RspPoint`]s produced by later stages (see `docs/rsp-flow.md`).

use std::collections::BTreeMap;
use std::ops::{Add, Mul, Sub};

/// Stable node identifier within an [`RspGraph`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct RspNodeId(pub u32);

/// Planar direction as radians in margen XY (0 = east / +X, π/2 = north / +Y).
pub type RspAngle = f32;

/// Node with subdivision level (remaining splits until 0).
///
/// `parent` is the immediate node this one replaced during subdivision (`None` for roots).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RspNode {
	pub id: RspNodeId,
	pub level: i32,
	pub parent: Option<RspNodeId>,
}

/// Subject lies at `angle` relative to `reference`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspConstraint {
	pub subject: RspNodeId,
	pub angle: RspAngle,
	pub reference: RspNodeId,
}

/// Relative constraint graph (no absolute placement).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspGraph {
	pub nodes: BTreeMap<RspNodeId, RspNode>,
	pub constraints: Vec<RspConstraint>,
}

/// Double-precision planar point in margen XY.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RspPoint {
	pub x: f64,
	pub y: f64,
}

impl RspPoint {
	pub const fn new(x: f64, y: f64) -> Self {
		Self { x, y }
	}
}

impl Add for RspPoint {
	type Output = Self;

	fn add(self, rhs: Self) -> Self {
		Self::new(self.x + rhs.x, self.y + rhs.y)
	}
}

impl Sub for RspPoint {
	type Output = Self;

	fn sub(self, rhs: Self) -> Self {
		Self::new(self.x - rhs.x, self.y - rhs.y)
	}
}

impl Mul<f64> for RspPoint {
	type Output = Self;

	fn mul(self, rhs: f64) -> Self {
		Self::new(self.x * rhs, self.y * rhs)
	}
}

/// 2D cross product `a × b` (z of the 3D cross).
pub fn cross_point(a: RspPoint, b: RspPoint) -> f64 {
	a.x * b.y - a.y * b.x
}

/// Dot product of two [`RspPoint`] vectors.
pub fn dot_point(a: RspPoint, b: RspPoint) -> f64 {
	a.x * b.x + a.y * b.y
}

/// Euclidean length of an [`RspPoint`] vector.
pub fn length_point(a: RspPoint) -> f64 {
	dot_point(a, a).sqrt()
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::f32::consts::FRAC_PI_2;

	#[test]
	fn graph_level_and_angle_round_trip() {
		let a = RspNodeId(0);
		let b = RspNodeId(1);
		let graph = RspGraph {
			nodes: BTreeMap::from([
				(a, RspNode {
					id: a,
					level: 2,
					parent: None,
				}),
				(b, RspNode {
					id: b,
					level: 0,
					parent: None,
				}),
			]),
			constraints: vec![RspConstraint {
				subject: a,
				angle: FRAC_PI_2,
				reference: b,
			}],
		};
		assert_eq!(graph.nodes.len(), 2);
		assert_eq!(graph.nodes.get(&a).unwrap().level, 2);
		assert_eq!(graph.constraints.len(), 1);
		assert!((graph.constraints[0].angle - FRAC_PI_2).abs() < 1e-5);
		assert_eq!(graph.constraints[0].subject, a);
		assert_eq!(graph.constraints[0].reference, b);
	}
}

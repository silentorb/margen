//! Relative Space Partitioning (RSP) core model.
//!
//! Constraints are 2D angles in margen XY (RH Z-up planar): radians with
//! **0 = +X east**, **π/2 = +Y north**. Node `level` is remaining subdivisions
//! (bottom = 0).
//!
//! Alongside the relative graph, each layer carries an [`RspPartition`]: convex
//! cells (one per node, nested inside the parent's cell), node points strictly
//! inside their cells, and one doorway per constraint on the wall shared by its
//! endpoint cells. See `docs/rsp.md` for why that rules out overlaps.

use mythic_math::Vector2;
use std::collections::BTreeMap;
use std::f32::consts::PI;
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

/// Double-precision planar point in margen XY (partition geometry).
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

/// Convex cell owned by one node: counter-clockwise vertices.
///
/// Collinear vertices are allowed and meaningful: every doorway touching the
/// cell is stored as one of its vertices.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspCell {
	pub vertices: Vec<RspPoint>,
}

/// Geometric realization of one [`RspGraph`] layer.
///
/// - `cells[id]`: the node's convex cell; cells have disjoint interiors and tile the seed cell.
/// - `points[id]`: the node's position, strictly inside its cell.
/// - `doorways[i]`: point for `graph.constraints[i]`, a vertex of both endpoint cells.
///   An edge is drawn `subject point → doorway → reference point`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspPartition {
	pub cells: BTreeMap<RspNodeId, RspCell>,
	pub points: BTreeMap<RspNodeId, RspPoint>,
	pub doorways: Vec<RspPoint>,
}

/// One subdivision stage: the relative graph plus its partition.
///
/// `radii` holds the metric room radius (layout units) of every level-0 node, rolled when
/// the node was created. Unlike the partition it is absolute: scaling the partition never
/// changes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspLayer {
	pub graph: RspGraph,
	pub partition: RspPartition,
	pub radii: BTreeMap<RspNodeId, f64>,
}

/// Range room radii are rolled from (layout units, inclusive).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspRoomRadius {
	pub min: f64,
	pub max: f64,
}

impl Default for RspRoomRadius {
	fn default() -> Self {
		Self {
			min: 18.0,
			max: 42.0,
		}
	}
}

impl RspRoomRadius {
	/// Replace values that are not finite and positive with defaults and keep `max ≥ min`.
	pub fn sanitize(self) -> Self {
		let defaults = Self::default();
		let positive = |value: f64, fallback: f64| {
			if value.is_finite() && value > 0.0 {
				value
			} else {
				fallback
			}
		};
		let min = positive(self.min, defaults.min);
		let max = positive(self.max, defaults.max.max(min)).max(min);
		Self { min, max }
	}
}

/// Subdivision snapshots: `[0]` is the pre-subdivision input, then one layer after each pass.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspHistory {
	pub layers: Vec<RspLayer>,
}

impl RspHistory {
	/// Final (leaf) layer after all subdivision passes.
	pub fn final_layer(&self) -> &RspLayer {
		self.layers
			.last()
			.expect("RspHistory must contain at least one layer")
	}

	/// Final (leaf) graph after all subdivision passes.
	pub fn final_graph(&self) -> &RspGraph {
		&self.final_layer().graph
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

/// Constraint angle from `reference` to `subject` (subject lies at this angle).
pub fn angle_between_points(reference: RspPoint, subject: RspPoint) -> RspAngle {
	let delta = subject - reference;
	delta.y.atan2(delta.x) as RspAngle
}

/// Opposite planar direction (`angle + π`).
pub fn opposite_angle(angle: RspAngle) -> RspAngle {
	angle + PI
}

/// Unit vector in margen XY for `angle` (0 = +X, π/2 = +Y).
pub fn angle_unit(angle: RspAngle) -> Vector2 {
	Vector2::new(angle.cos(), angle.sin())
}

/// Dot product of two planar vectors.
pub fn dot2(a: Vector2, b: Vector2) -> f32 {
	a.x * b.x + a.y * b.y
}

/// Largest circle inside a convex counter-clockwise polygon: `(centre, radius)`.
///
/// This is the linear program "maximise r subject to every edge line being at least r
/// away". It is bounded, so some optimum has three linearly independent active
/// constraints; every circle tangent to three edge lines is tried and the largest
/// feasible one kept. `None` only for a degenerate polygon.
pub fn inscribed_circle(cell: &RspCell) -> Option<(RspPoint, f64)> {
	// Edge lines as (unit inward normal n, offset c): distance of p is n·p − c.
	let mut lines: Vec<(RspPoint, f64)> = Vec::new();
	let n = cell.vertices.len();
	for i in 0..n {
		let a = cell.vertices[i];
		let b = cell.vertices[(i + 1) % n];
		let len = length_point(b - a);
		if len == 0.0 {
			continue;
		}
		let normal = RspPoint::new(-(b.y - a.y) / len, (b.x - a.x) / len);
		let line = (normal, dot_point(normal, a));
		// Collinear runs (doorway vertices) repeat the same line.
		let duplicate = lines.iter().any(|(m, c)| {
			cross_point(*m, normal).abs() <= 1e-12
				&& dot_point(*m, normal) > 0.0
				&& (c - line.1).abs() <= 1e-9 * len.max(1.0)
		});
		if !duplicate {
			lines.push(line);
		}
	}
	let distance = |p: RspPoint| {
		lines
			.iter()
			.map(|(m, c)| dot_point(*m, p) - c)
			.fold(f64::INFINITY, f64::min)
	};
	let mut best: Option<(RspPoint, f64)> = None;
	for i in 0..lines.len() {
		for j in (i + 1)..lines.len() {
			for k in (j + 1)..lines.len() {
				// Solve m·p − r = c for the three lines.
				let rows = [lines[i], lines[j], lines[k]];
				let Some((p, r)) = solve_tangent(rows) else {
					continue;
				};
				if r <= 0.0 {
					continue;
				}
				// Feasible when no other line is closer than r (relative slack for rounding).
				let actual = distance(p);
				if actual < r * (1.0 - 1e-9) {
					continue;
				}
				if best.map_or(true, |(_, radius)| actual > radius) {
					best = Some((p, actual));
				}
			}
		}
	}
	best
}

fn solve_tangent(rows: [(RspPoint, f64); 3]) -> Option<(RspPoint, f64)> {
	// [mx my -1] [x y r]^T = c, by Cramer's rule.
	let det3 = |m: [[f64; 3]; 3]| {
		m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
			- m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
			+ m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
	};
	let a = rows.map(|(m, _)| [m.x, m.y, -1.0]);
	let c = rows.map(|(_, c)| c);
	let det = det3(a);
	if det.abs() <= 1e-12 {
		return None;
	}
	let column = |col: usize| {
		let mut m = a;
		for row in 0..3 {
			m[row][col] = c[row];
		}
		det3(m) / det
	};
	Some((RspPoint::new(column(0), column(1)), column(2)))
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::f32::consts::{FRAC_PI_2, PI};

	#[test]
	fn opposite_angle_adds_pi() {
		assert!((opposite_angle(0.0) - PI).abs() < 1e-5);
		assert!((opposite_angle(FRAC_PI_2) - (FRAC_PI_2 + PI)).abs() < 1e-5);
	}

	#[test]
	fn angle_unit_cardinal_axes() {
		let east = angle_unit(0.0);
		assert!((east.x - 1.0).abs() < 1e-5);
		assert!(east.y.abs() < 1e-5);
		let north = angle_unit(FRAC_PI_2);
		assert!(north.x.abs() < 1e-5);
		assert!((north.y - 1.0).abs() < 1e-5);
	}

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

	#[test]
	fn inscribed_circle_of_right_triangle_and_rectangle() {
		let triangle = RspCell {
			vertices: vec![RspPoint::new(0.0, 0.0), RspPoint::new(4.0, 0.0), RspPoint::new(0.0, 3.0)],
		};
		let (center, radius) = inscribed_circle(&triangle).expect("circle");
		assert!((radius - 1.0).abs() < 1e-12);
		assert!(length_point(center - RspPoint::new(1.0, 1.0)) < 1e-12);

		// Collinear extra vertex on the bottom edge must not change the answer.
		let rectangle = RspCell {
			vertices: vec![
				RspPoint::new(0.0, 0.0),
				RspPoint::new(1.5, 0.0),
				RspPoint::new(4.0, 0.0),
				RspPoint::new(4.0, 2.0),
				RspPoint::new(0.0, 2.0),
			],
		};
		let (center, radius) = inscribed_circle(&rectangle).expect("circle");
		assert!((radius - 1.0).abs() < 1e-12);
		assert!((center.y - 1.0).abs() < 1e-12 && center.x >= 1.0 && center.x <= 3.0);
	}
}

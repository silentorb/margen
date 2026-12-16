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
/// `parent` is the immediate node this one replaced during subdivision (`None` for roots). For a
/// node layout added to an edge, it is the split that edge crosses (`None` for the design's edge).
/// `priority` (0–1) is how much the design cares that the node exists and keeps its
/// directions; it comes only from design and never exceeds the parent's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspNode {
	pub id: RspNodeId,
	pub level: i32,
	pub parent: Option<RspNodeId>,
	pub priority: f32,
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

/// Unit vector at `angle` (radians, 0 = +X east).
pub fn unit_point(angle: f64) -> RspPoint {
	RspPoint::new(angle.cos(), angle.sin())
}

/// Convex region of the plane, as its boundary points in counter-clockwise order. Empty when
/// it has fewer than three points.
///
/// Named a region rather than a polygon: it is the planar form of an owned piece of space
/// (`docs/rsp-realization.md`), which later stages may extend beyond 2D.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspRegion {
	pub points: Vec<RspPoint>,
}

impl RspRegion {
	pub fn is_empty(&self) -> bool {
		self.points.len() < 3
	}
}

/// Convex hull of `points` (Andrew's monotone chain), counter-clockwise, without collinear
/// points. Fewer than three distinct non-collinear points give an empty region.
pub fn convex_hull(points: &[RspPoint]) -> RspRegion {
	let mut sorted: Vec<RspPoint> = points.to_vec();
	sorted.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
	sorted.dedup();
	if sorted.len() < 3 {
		return RspRegion::default();
	}
	let turn = |o: RspPoint, a: RspPoint, b: RspPoint| cross_point(a - o, b - o);
	let mut hull: Vec<RspPoint> = Vec::with_capacity(sorted.len() * 2);
	for pass in [sorted.clone(), sorted.iter().rev().copied().collect()] {
		let start = hull.len();
		for p in pass {
			while hull.len() >= start + 2 && turn(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0.0 {
				hull.pop();
			}
			hull.push(p);
		}
		hull.pop();
	}
	if hull.len() < 3 {
		return RspRegion::default();
	}
	RspRegion { points: hull }
}

/// The part of `region` where `normal · x ≤ offset`. Clipping a convex region by a half-plane
/// keeps it convex and counter-clockwise.
pub fn clip_half_plane(region: &RspRegion, normal: RspPoint, offset: f64) -> RspRegion {
	let tags = vec![(); region.points.len()];
	clip_half_plane_tagged(region, &tags, normal, offset, ()).0
}

/// [`clip_half_plane`] that carries one tag per edge (edge `i` runs from point `i` to point
/// `i + 1`): kept parts of an edge keep its tag, and the new edge along the cut gets `cut_tag`.
/// Returns the clipped region and its tags (both empty when nothing is left).
pub fn clip_half_plane_tagged<T: Copy>(
	region: &RspRegion,
	tags: &[T],
	normal: RspPoint,
	offset: f64,
	cut_tag: T,
) -> (RspRegion, Vec<T>) {
	if region.is_empty() || tags.len() != region.points.len() {
		return (RspRegion::default(), Vec::new());
	}
	let side = |p: RspPoint| dot_point(normal, p) - offset;
	let n = region.points.len();
	let mut points = Vec::with_capacity(n + 1);
	let mut out_tags = Vec::with_capacity(n + 1);
	for i in 0..n {
		let p = region.points[i];
		let q = region.points[(i + 1) % n];
		let tag = tags[i];
		let (dp, dq) = (side(p), side(q));
		let crossing = || p + (q - p) * (dp / (dp - dq));
		if dp <= 0.0 {
			if dq <= 0.0 {
				// The whole edge is kept.
				points.push(p);
				out_tags.push(tag);
			} else if dp < 0.0 {
				// Leaves through the cut: keep up to the crossing, then follow the cut.
				points.push(p);
				out_tags.push(tag);
				let x = crossing();
				points.push(x);
				out_tags.push(cut_tag);
			} else {
				// Starts on the cut and leaves: the kept boundary follows the cut from here.
				points.push(p);
				out_tags.push(cut_tag);
			}
		} else if dq < 0.0 {
			// Enters through the cut: the rest of the edge is kept.
			let x = crossing();
			points.push(x);
			out_tags.push(tag);
		}
	}
	if points.len() < 3 {
		return (RspRegion::default(), Vec::new());
	}
	(RspRegion { points }, out_tags)
}

/// Signed area (positive for counter-clockwise points).
pub fn region_area(region: &RspRegion) -> f64 {
	let n = region.points.len();
	if n < 3 {
		return 0.0;
	}
	(0..n)
		.map(|i| cross_point(region.points[i], region.points[(i + 1) % n]))
		.sum::<f64>()
		* 0.5
}

/// Distance from `p` to the boundary of a convex counter-clockwise region: positive inside,
/// negative outside (the most violated edge line). `-inf` for an empty region.
pub fn region_depth(region: &RspRegion, p: RspPoint) -> f64 {
	let n = region.points.len();
	if n < 3 {
		return f64::NEG_INFINITY;
	}
	(0..n)
		.map(|i| {
			let a = region.points[i];
			let edge = region.points[(i + 1) % n] - a;
			cross_point(edge, p - a) / length_point(edge)
		})
		.fold(f64::INFINITY, f64::min)
}

/// `p` lies inside `region` with at least `margin` to every edge line.
pub fn region_contains(region: &RspRegion, p: RspPoint, margin: f64) -> bool {
	region_depth(region, p) >= margin
}

/// Every turn of the region is counter-clockwise (within `eps`, scaled by edge lengths).
pub fn region_is_convex(region: &RspRegion, eps: f64) -> bool {
	let n = region.points.len();
	if n < 3 {
		return false;
	}
	(0..n).all(|i| {
		let a = region.points[i];
		let b = region.points[(i + 1) % n];
		let c = region.points[(i + 2) % n];
		cross_point(b - a, c - b) >= -eps * length_point(b - a) * length_point(c - b)
	})
}

/// Two convex regions have disjoint interiors: some edge line of either one has the other
/// wholly on its outer side (separating axis test, with `eps` slack for shared boundaries).
pub fn regions_disjoint(a: &RspRegion, b: &RspRegion, eps: f64) -> bool {
	let separates = |from: &RspRegion, other: &RspRegion| {
		let n = from.points.len();
		(0..n).any(|i| {
			let p = from.points[i];
			let edge = from.points[(i + 1) % n] - p;
			let len = length_point(edge);
			other
				.points
				.iter()
				.all(|q| cross_point(edge, *q - p) / len <= eps)
		})
	};
	a.is_empty() || b.is_empty() || separates(a, b) || separates(b, a)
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
					priority: 1.0,
				}),
				(b, RspNode {
					id: b,
					level: 0,
					parent: None,
					priority: 1.0,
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

	fn square() -> RspRegion {
		RspRegion {
			points: vec![
				RspPoint::new(0.0, 0.0),
				RspPoint::new(2.0, 0.0),
				RspPoint::new(2.0, 2.0),
				RspPoint::new(0.0, 2.0),
			],
		}
	}

	#[test]
	fn hull_of_square_with_interior_and_collinear_points() {
		let mut points = square().points;
		points.push(RspPoint::new(1.0, 1.0));
		points.push(RspPoint::new(1.0, 0.0));
		let hull = convex_hull(&points);
		assert_eq!(hull.points.len(), 4);
		assert!((region_area(&hull) - 4.0).abs() < 1e-12);
	}

	#[test]
	fn hull_of_degenerate_points_is_empty() {
		assert!(convex_hull(&[RspPoint::new(1.0, 1.0)]).is_empty());
		let line = [RspPoint::new(0.0, 0.0), RspPoint::new(1.0, 1.0), RspPoint::new(2.0, 2.0)];
		assert!(convex_hull(&line).is_empty());
	}

	#[test]
	fn clip_keeps_all_none_or_a_part() {
		let s = square();
		let east = RspPoint::new(1.0, 0.0);
		assert_eq!(clip_half_plane(&s, east, 5.0), s);
		assert!(clip_half_plane(&s, east, -1.0).is_empty());
		let half = clip_half_plane(&s, east, 1.0);
		assert!((region_area(&half) - 2.0).abs() < 1e-12);
		assert!(region_is_convex(&half, 1e-12));
		// A diagonal cut through two vertices leaves a triangle without duplicate points.
		let diagonal = clip_half_plane(&s, RspPoint::new(1.0, 1.0), 2.0);
		assert_eq!(diagonal.points.len(), 3);
		assert!((region_area(&diagonal) - 2.0).abs() < 1e-12);
	}

	#[test]
	fn tagged_clip_keeps_edge_tags_and_tags_the_cut() {
		let s = square();
		let tags = [0, 1, 2, 3]; // south, east, north, west
		let east = RspPoint::new(1.0, 0.0);
		let (all, all_tags) = clip_half_plane_tagged(&s, &tags, east, 5.0, 9);
		assert_eq!((all, all_tags), (s.clone(), tags.to_vec()));
		assert!(clip_half_plane_tagged(&s, &tags, east, -1.0, 9).1.is_empty());
		// Keep the west half: south and north are shortened, east is replaced by the cut.
		let (half, half_tags) = clip_half_plane_tagged(&s, &tags, east, 1.0, 9);
		assert_eq!(half.points.len(), 4);
		assert_eq!(half_tags, vec![0, 9, 2, 3]);
		// Through two vertices: the diagonal replaces east and north, with no zero-length edge.
		let (tri, tri_tags) = clip_half_plane_tagged(&s, &tags, RspPoint::new(1.0, 1.0), 2.0, 9);
		assert_eq!(tri.points.len(), 3);
		assert_eq!(tri_tags, vec![0, 9, 3]);
		// Keep the east half: the cut enters through north and leaves through south.
		let (east_half, east_tags) = clip_half_plane_tagged(&s, &tags, east * -1.0, -1.0, 9);
		assert_eq!(east_half.points.len(), 4);
		let mut sorted = east_tags.clone();
		sorted.sort();
		assert_eq!(sorted, vec![0, 1, 2, 9]);
		// Each tag still names the edge's line: the cut edge lies on x = 1.
		let n = east_half.points.len();
		for i in 0..n {
			if east_tags[i] == 9 {
				assert!((east_half.points[i].x - 1.0).abs() < 1e-12);
				assert!((east_half.points[(i + 1) % n].x - 1.0).abs() < 1e-12);
			}
		}
	}

	#[test]
	fn depth_containment_and_disjointness() {
		let s = square();
		assert!((region_depth(&s, RspPoint::new(1.0, 0.5)) - 0.5).abs() < 1e-12);
		assert!(region_contains(&s, RspPoint::new(1.0, 1.0), 1.0));
		assert!(!region_contains(&s, RspPoint::new(1.0, 1.0), 1.1));
		assert!(region_depth(&s, RspPoint::new(3.0, 1.0)) < 0.0);
		let east = clip_half_plane(&s, RspPoint::new(-1.0, 0.0), -1.0);
		let west = clip_half_plane(&s, RspPoint::new(1.0, 0.0), 1.0);
		assert!(regions_disjoint(&east, &west, 1e-12));
		assert!(!regions_disjoint(&s, &east, 1e-12));
	}
}

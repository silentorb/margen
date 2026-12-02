//! Convex-cell geometry for RSP partitioning.
//!
//! Every node owns a convex cell. A split divides the parent cell into wedges
//! cast from an interior center, so child cells are convex, have disjoint
//! interiors, and exactly tile the parent. Points are copied verbatim from the
//! parent boundary into children, so any doorway stored as a parent vertex is
//! a bit-identical vertex of the child (or children) that own it.

use margen_rsp::{cross_point, dot_point, RspCell, RspPoint};

/// Seed cell: unit square centered on the origin (counter-clockwise).
pub fn seed_cell() -> RspCell {
	RspCell {
		vertices: vec![
			RspPoint::new(-0.5, -0.5),
			RspPoint::new(0.5, -0.5),
			RspPoint::new(0.5, 0.5),
			RspPoint::new(-0.5, 0.5),
		],
	}
}

/// Signed area (counter-clockwise positive).
pub fn polygon_area(cell: &RspCell) -> f64 {
	let n = cell.vertices.len();
	let mut twice = 0.0;
	for i in 0..n {
		let a = cell.vertices[i];
		let b = cell.vertices[(i + 1) % n];
		twice += cross_point(a, b);
	}
	twice * 0.5
}

/// Area centroid. Strictly interior for a convex cell with positive area.
pub fn polygon_centroid(cell: &RspCell) -> RspPoint {
	let n = cell.vertices.len();
	// Shift by the first vertex to keep the products well conditioned.
	let origin = cell.vertices[0];
	let mut twice_area = 0.0;
	let mut cx = 0.0;
	let mut cy = 0.0;
	for i in 0..n {
		let a = cell.vertices[i] - origin;
		let b = cell.vertices[(i + 1) % n] - origin;
		let c = cross_point(a, b);
		twice_area += c;
		cx += (a.x + b.x) * c;
		cy += (a.y + b.y) * c;
	}
	assert!(
		twice_area > 0.0,
		"RSP cell must have positive counter-clockwise area"
	);
	origin + RspPoint::new(cx / (3.0 * twice_area), cy / (3.0 * twice_area))
}

/// Uniformly scale a cell about the origin.
pub fn scale_cell(cell: &RspCell, factor: f64) -> RspCell {
	RspCell {
		vertices: cell.vertices.iter().map(|v| *v * factor).collect(),
	}
}

/// Cell shrunk toward `center` by `factor` in `(0, 1)`: convex and strictly inside `cell`
/// when `center` is interior.
pub fn shrink_toward(cell: &RspCell, center: RspPoint, factor: f64) -> RspCell {
	RspCell {
		vertices: cell
			.vertices
			.iter()
			.map(|v| center + (*v - center) * factor)
			.collect(),
	}
}

/// Move `point` along the segment toward `center` until it lies inside the convex `shrunk`
/// cell (`center` must be strictly inside `shrunk`). Points already inside are unchanged.
pub fn clamp_into_cell(point: RspPoint, center: RspPoint, shrunk: &RspCell) -> RspPoint {
	let n = shrunk.vertices.len();
	let mut t = 1.0f64;
	for i in 0..n {
		let a = shrunk.vertices[i];
		let b = shrunk.vertices[(i + 1) % n];
		let edge = b - a;
		let f0 = cross_point(edge, center - a);
		let f1 = cross_point(edge, point - a);
		if f1 < 0.0 && f0 > 0.0 {
			t = t.min(f0 / (f0 - f1));
		}
	}
	center + (point - center) * t
}

/// Part of a convex counter-clockwise polygon on the side `dot(normal, p − origin) ≥ 0`
/// (convex, counter-clockwise; empty when nothing remains).
pub fn clip_half_plane(polygon: &[RspPoint], origin: RspPoint, normal: RspPoint) -> Vec<RspPoint> {
	let n = polygon.len();
	let mut out = Vec::with_capacity(n + 1);
	for i in 0..n {
		let a = polygon[i];
		let b = polygon[(i + 1) % n];
		let sa = dot_point(normal, a - origin);
		let sb = dot_point(normal, b - origin);
		if sa >= 0.0 {
			out.push(a);
		}
		if (sa >= 0.0) != (sb >= 0.0) {
			out.push(a + (b - a) * (sa / (sa - sb)));
		}
	}
	out
}

/// Signed area of a counter-clockwise vertex list.
fn area_of(vertices: &[RspPoint]) -> f64 {
	let n = vertices.len();
	if n < 3 {
		return 0.0;
	}
	let origin = vertices[0];
	let mut twice = 0.0;
	for i in 1..n - 1 {
		twice += cross_point(vertices[i] - origin, vertices[i + 1] - origin);
	}
	0.5 * twice
}

/// Area of the convex `cell` inside the wedge swept counter-clockwise from `from` to `to`
/// (unit directions from the interior `center`, at most π apart).
pub fn wedge_area(cell: &RspCell, center: RspPoint, from: RspPoint, to: RspPoint) -> f64 {
	// Left of `from` and right of `to`.
	let left = clip_half_plane(&cell.vertices, center, RspPoint::new(-from.y, from.x));
	area_of(&clip_half_plane(&left, center, RspPoint::new(to.y, -to.x)))
}

/// Area shares for children weighted `weights`, blended toward equal shares just enough
/// that every share lies in `[lo, hi]` (`lo ≤ 1/n ≤ hi`).
pub fn clamped_shares(weights: &[f64], lo: f64, hi: f64) -> Vec<f64> {
	let n = weights.len() as f64;
	let equal = 1.0 / n;
	let total: f64 = weights.iter().sum();
	let raw: Vec<f64> = if total.is_finite() && total > 0.0 {
		weights.iter().map(|w| w / total).collect()
	} else {
		vec![equal; weights.len()]
	};
	// Largest λ in [0, 1] with equal + λ·(raw − equal) inside [lo, hi] for every child.
	let mut lambda = 1.0f64;
	for share in &raw {
		let delta = share - equal;
		if delta > 0.0 {
			lambda = lambda.min((hi - equal) / delta);
		} else if delta < 0.0 {
			lambda = lambda.min((lo - equal) / delta);
		}
	}
	let lambda = lambda.clamp(0.0, 1.0);
	raw.iter().map(|share| equal + lambda * (share - equal)).collect()
}

/// Bisection steps for area-matching cuts (well below `f64` resolution of the share).
const AREA_BISECTION_STEPS: u32 = 80;

/// Point on the line `{p : dot(u⊥, p) = offset}` (direction `u`, normal `u⊥ = (−u.y, u.x)`)
/// halfway along its chord through the convex `cell`, whose left side (the `u⊥` side)
/// holds `share` of the cell area. `share` must be in `(0, 1)`.
pub fn weighted_chord_midpoint(cell: &RspCell, u: RspPoint, share: f64) -> RspPoint {
	let normal = RspPoint::new(-u.y, u.x);
	let total = polygon_area(cell);
	let (mut low, mut high) = cell
		.vertices
		.iter()
		.map(|v| dot_point(normal, *v))
		.fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), d| (lo.min(d), hi.max(d)));
	let left_area = |offset: f64| {
		area_of(&clip_half_plane(&cell.vertices, normal * offset, normal))
	};
	// Left area falls from `total` to 0 as the offset rises.
	for _ in 0..AREA_BISECTION_STEPS {
		let mid = 0.5 * (low + high);
		if left_area(mid) > share * total {
			low = mid;
		} else {
			high = mid;
		}
	}
	let offset = 0.5 * (low + high);
	// Chord endpoints: where the boundary crosses the line.
	let n = cell.vertices.len();
	let (mut t_min, mut t_max) = (f64::INFINITY, f64::NEG_INFINITY);
	for i in 0..n {
		let a = cell.vertices[i];
		let b = cell.vertices[(i + 1) % n];
		let sa = dot_point(normal, a) - offset;
		let sb = dot_point(normal, b) - offset;
		if (sa >= 0.0) != (sb >= 0.0) {
			let p = a + (b - a) * (sa / (sa - sb));
			let t = dot_point(u, p);
			t_min = t_min.min(t);
			t_max = t_max.max(t);
		}
	}
	assert!(
		t_min < t_max,
		"an area-splitting line strictly inside the cell crosses its boundary twice"
	);
	normal * offset + u * (0.5 * (t_min + t_max))
}

/// Ray directions from the interior `center` for a three-way split whose wedges (ray `k`
/// to ray `k + 1`, counter-clockwise) hold `shares` of the cell area, starting at angle
/// `base`. Each share must be below 4/9 when `center` is the centroid: any half-plane
/// through the centroid holds at least 4/9 of the area (Grünbaum), so every wedge then
/// spans less than π.
pub fn weighted_ternary_directions(
	cell: &RspCell,
	center: RspPoint,
	base: f64,
	shares: [f64; 3],
) -> [RspPoint; 3] {
	let total = polygon_area(cell);
	let unit = |angle: f64| RspPoint::new(angle.cos(), angle.sin());
	// Angle after `start` (within π, and before `limit`) whose wedge holds `share`.
	let solve = |start: f64, limit: f64, share: f64| {
		let (mut low, mut high) = (start, limit.min(start + std::f64::consts::PI));
		for _ in 0..AREA_BISECTION_STEPS {
			let mid = 0.5 * (low + high);
			if wedge_area(cell, center, unit(start), unit(mid)) < share * total {
				low = mid;
			} else {
				high = mid;
			}
		}
		0.5 * (low + high)
	};
	let end = base + std::f64::consts::TAU;
	let first = solve(base, end, shares[0]);
	let second = solve(first, end, shares[1]);
	[unit(base), unit(first), unit(second)]
}

/// Result of [`split_by_rays`].
pub struct RaySplit {
	/// Child `k` is the wedge from ray `k` to ray `k + 1` (counter-clockwise).
	pub cells: Vec<RspCell>,
	/// Doorway on wall `k` (segment from the center to ray `k`'s boundary hit), when requested.
	pub wall_doorways: Vec<Option<RspPoint>>,
}

/// Where a ray leaves the cell: on vertex `index` (`param == 0`) or inside edge
/// `index → index + 1` at `param` in `(0, 1)`.
struct RayHit {
	index: usize,
	param: f64,
	point: RspPoint,
}

/// Split a convex counter-clockwise `cell` into wedges cast from the interior `center`.
///
/// `directions` must be in counter-clockwise order with consecutive gaps of at most π,
/// so every wedge ∩ cell is convex. `wall_doorway[k]` places a doorway at the midpoint
/// of wall `k` and inserts it as a vertex of both cells sharing that wall.
pub fn split_by_rays(
	cell: &RspCell,
	center: RspPoint,
	directions: &[RspPoint],
	wall_doorway: &[bool],
) -> RaySplit {
	assert_eq!(directions.len(), wall_doorway.len());
	assert!(directions.len() >= 2);
	let hits: Vec<RayHit> = directions
		.iter()
		.map(|d| ray_exit(cell, center, *d))
		.collect();

	// Boundary walk: original vertices plus edge-interior hits, tagged with the ray that hits them.
	let n = cell.vertices.len();
	let mut walk: Vec<(RspPoint, Option<usize>)> = Vec::with_capacity(n + hits.len());
	for i in 0..n {
		let vertex_ray = hits
			.iter()
			.position(|hit| hit.index == i && hit.param == 0.0);
		walk.push((cell.vertices[i], vertex_ray));
		let mut on_edge: Vec<usize> = (0..hits.len())
			.filter(|k| hits[*k].index == i && hits[*k].param > 0.0)
			.collect();
		on_edge.sort_by(|a, b| hits[*a].param.total_cmp(&hits[*b].param));
		for k in on_edge {
			walk.push((hits[k].point, Some(k)));
		}
	}
	let walk_pos: Vec<usize> = (0..hits.len())
		.map(|k| {
			walk.iter()
				.position(|(_, ray)| *ray == Some(k))
				.expect("every ray hit is on the boundary walk")
		})
		.collect();

	let wall_doorways: Vec<Option<RspPoint>> = (0..hits.len())
		.map(|k| wall_doorway[k].then(|| (center + hits[k].point) * 0.5))
		.collect();

	let count = hits.len();
	let mut cells = Vec::with_capacity(count);
	for k in 0..count {
		let next = (k + 1) % count;
		let mut vertices = vec![center];
		if let Some(door) = wall_doorways[k] {
			vertices.push(door);
		}
		let mut i = walk_pos[k];
		loop {
			vertices.push(walk[i].0);
			if i == walk_pos[next] {
				break;
			}
			i = (i + 1) % walk.len();
		}
		if let Some(door) = wall_doorways[next] {
			vertices.push(door);
		}
		vertices.dedup();
		cells.push(RspCell { vertices });
	}
	RaySplit {
		cells,
		wall_doorways,
	}
}

/// The single boundary point where the ray `center + t·direction` (`t > 0`) leaves the cell.
///
/// Uses one sign per vertex: the forward exit is the only place where
/// `cross(direction, v − center)` turns from negative to non-negative while ahead of the center.
fn ray_exit(cell: &RspCell, center: RspPoint, direction: RspPoint) -> RayHit {
	let n = cell.vertices.len();
	let side: Vec<f64> = cell
		.vertices
		.iter()
		.map(|v| cross_point(direction, *v - center))
		.collect();
	for i in 0..n {
		let a = cell.vertices[i];
		if side[i] == 0.0 && dot_point(direction, a - center) > 0.0 {
			return RayHit {
				index: i,
				param: 0.0,
				point: a,
			};
		}
		let j = (i + 1) % n;
		if side[i] < 0.0 && side[j] > 0.0 {
			let param = side[i] / (side[i] - side[j]);
			let point = a + (cell.vertices[j] - a) * param;
			if dot_point(direction, point - center) > 0.0 {
				return RayHit {
					index: i,
					param,
					point,
				};
			}
		}
	}
	panic!("ray from an interior center must leave a convex RSP cell exactly once");
}

#[cfg(test)]
mod tests {
	use super::*;
	use margen_rsp::RspPoint as P;

	fn unit(angle: f64) -> P {
		P::new(angle.cos(), angle.sin())
	}

	#[test]
	fn seed_cell_area_and_centroid() {
		let cell = seed_cell();
		assert!((polygon_area(&cell) - 1.0).abs() < 1e-12);
		let c = polygon_centroid(&cell);
		assert!(c.x.abs() < 1e-12 && c.y.abs() < 1e-12);
	}

	#[test]
	fn binary_axis_split_halves_square() {
		let cell = seed_cell();
		let split = split_by_rays(
			&cell,
			P::new(0.0, 0.0),
			&[unit(0.0), unit(std::f64::consts::PI)],
			&[false, false],
		);
		assert_eq!(split.cells.len(), 2);
		for child in &split.cells {
			assert!((polygon_area(child) - 0.5).abs() < 1e-12);
		}
	}

	#[test]
	fn binary_diagonal_split_through_vertices() {
		// The rays hit the corners exactly: hits must reuse the corner vertices verbatim.
		let cell = seed_cell();
		let d = P::new(1.0, 1.0);
		let split = split_by_rays(
			&cell,
			P::new(0.0, 0.0),
			&[d, P::new(-1.0, -1.0)],
			&[false, false],
		);
		for child in &split.cells {
			assert!((polygon_area(child) - 0.5).abs() < 1e-12);
			assert!(child.vertices.contains(&P::new(0.5, 0.5)));
			assert!(child.vertices.contains(&P::new(-0.5, -0.5)));
		}
	}

	#[test]
	fn ternary_split_tiles_parent_and_inserts_wall_doorways() {
		let cell = seed_cell();
		let base = 0.3;
		let dirs: Vec<P> = (0..3)
			.map(|k| unit(base + k as f64 * std::f64::consts::TAU / 3.0))
			.collect();
		let split = split_by_rays(&cell, P::new(0.0, 0.0), &dirs, &[true, false, true]);
		let total: f64 = split.cells.iter().map(polygon_area).sum();
		assert!((total - 1.0).abs() < 1e-12);
		for child in &split.cells {
			assert!(polygon_area(child) > 0.0);
		}
		let d0 = split.wall_doorways[0].unwrap();
		let d2 = split.wall_doorways[2].unwrap();
		assert!(split.wall_doorways[1].is_none());
		// Wall 0 is shared by children 2 and 0; wall 2 by children 1 and 2.
		assert!(split.cells[0].vertices.contains(&d0));
		assert!(split.cells[2].vertices.contains(&d0));
		assert!(split.cells[1].vertices.contains(&d2));
		assert!(split.cells[2].vertices.contains(&d2));
		assert!(!split.cells[1].vertices.contains(&d0));
	}

	#[test]
	fn parent_vertex_on_split_ray_goes_to_both_children() {
		// A doorway-like collinear vertex sits exactly on the ray at +X.
		let mut cell = seed_cell();
		cell.vertices.insert(2, P::new(0.5, 0.0));
		let split = split_by_rays(
			&cell,
			P::new(0.0, 0.0),
			&[unit(0.0), unit(std::f64::consts::PI)],
			&[false, false],
		);
		assert!(split.cells[0].vertices.contains(&P::new(0.5, 0.0)));
		assert!(split.cells[1].vertices.contains(&P::new(0.5, 0.0)));
	}

	#[test]
	fn clamped_shares_blend_toward_equal() {
		let shares = clamped_shares(&[1.0, 1.0], 0.2, 0.8);
		assert_eq!(shares, vec![0.5, 0.5]);
		let shares = clamped_shares(&[1.0, 99.0], 0.2, 0.8);
		assert!((shares[0] - 0.2).abs() < 1e-12 && (shares[1] - 0.8).abs() < 1e-12);
		let shares = clamped_shares(&[1.0, 2.0, 30.0], 0.2, 0.4);
		assert!(shares.iter().all(|s| *s >= 0.2 - 1e-12 && *s <= 0.4 + 1e-12));
		assert!((shares.iter().sum::<f64>() - 1.0).abs() < 1e-12);
		assert!(shares[0] < shares[1] && shares[1] < shares[2]);
	}

	#[test]
	fn weighted_binary_chord_hits_share() {
		let cell = RspCell {
			vertices: vec![P::new(0.0, 0.0), P::new(3.0, 0.0), P::new(4.0, 2.0), P::new(0.5, 3.0)],
		};
		let total = polygon_area(&cell);
		for (angle, share) in [(0.3, 0.25), (2.0, 0.7), (4.0, 0.5)] {
			let u = unit(angle);
			let mid = weighted_chord_midpoint(&cell, u, share);
			let split = split_by_rays(&cell, mid, &[u, u * -1.0], &[false, false]);
			assert!((polygon_area(&split.cells[0]) - share * total).abs() < 1e-9 * total);
			assert!((polygon_area(&split.cells[1]) - (1.0 - share) * total).abs() < 1e-9 * total);
		}
	}

	#[test]
	fn weighted_ternary_wedges_hit_shares_and_stay_convex() {
		let cell = RspCell {
			vertices: vec![P::new(0.0, 0.0), P::new(5.0, 0.0), P::new(5.0, 1.0), P::new(0.0, 2.0)],
		};
		let center = polygon_centroid(&cell);
		let total = polygon_area(&cell);
		for (base, shares) in [(0.0, [0.2, 0.4, 0.4]), (1.7, [0.4, 0.2, 0.4]), (4.0, [0.3, 0.3, 0.4])] {
			let dirs = weighted_ternary_directions(&cell, center, base, shares);
			let split = split_by_rays(&cell, center, &dirs, &[true, true, true]);
			for (k, child) in split.cells.iter().enumerate() {
				assert!((polygon_area(child) - shares[k] * total).abs() < 1e-9 * total);
				let n = child.vertices.len();
				for i in 0..n {
					let a = child.vertices[i];
					let b = child.vertices[(i + 1) % n];
					let c = child.vertices[(i + 2) % n];
					assert!(cross_point(b - a, c - b) >= -1e-12, "wedge {k} not convex");
				}
			}
		}
	}

	#[test]
	fn clamp_keeps_point_inside_shrunk_cell() {
		let cell = seed_cell();
		let center = polygon_centroid(&cell);
		let shrunk = shrink_toward(&cell, center, 0.8);
		let inside = P::new(0.1, -0.2);
		assert_eq!(clamp_into_cell(inside, center, &shrunk), inside);
		let clamped = clamp_into_cell(P::new(3.0, 1.0), center, &shrunk);
		assert!(clamped.x <= 0.4 + 1e-12 && clamped.y <= 0.4 + 1e-12);
		assert!((clamped.x - 0.4).abs() < 1e-12);
	}
}

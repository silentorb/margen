//! Small planar helpers for articulation.

use margen_rsp::{cross_point, dot_point, length_point, RspPoint, RspRegion};

/// The unit normal on the left of `direction`.
pub fn left_normal(direction: RspPoint) -> RspPoint {
	RspPoint::new(-direction.y, direction.x)
}

/// The band along `direction` from `origin`, between distances `a` and `b`, reaching `right`
/// to the right of the line and `left` to its left: a counter-clockwise rectangle.
pub fn band_region(origin: RspPoint, direction: RspPoint, a: f64, b: f64, right: f64, left: f64) -> RspRegion {
	let n = left_normal(direction);
	RspRegion {
		points: vec![
			origin + direction * a - n * right,
			origin + direction * b - n * right,
			origin + direction * b + n * left,
			origin + direction * a + n * left,
		],
	}
}

/// Signed area of a ring (positive counter-clockwise).
pub fn ring_area(ring: &[RspPoint]) -> f64 {
	let n = ring.len();
	(0..n).map(|i| cross_point(ring[i], ring[(i + 1) % n])).sum::<f64>() * 0.5
}

/// Drop repeated points and straight or doubled-back vertices.
pub fn simplify_ring(ring: &[RspPoint], eps: f64) -> Vec<RspPoint> {
	let mut points: Vec<RspPoint> = ring.to_vec();
	loop {
		let n = points.len();
		if n < 3 {
			return points;
		}
		let removable = (0..n).find(|&i| {
			let a = points[(i + n - 1) % n];
			let b = points[i];
			let c = points[(i + 1) % n];
			let (ab, bc) = (b - a, c - b);
			length_point(ab) <= eps
				|| cross_point(ab, bc).abs() <= eps * (length_point(ab) + length_point(bc))
		});
		match removable {
			Some(i) => {
				points.remove(i);
			}
			None => return points,
		}
	}
}

/// Every turn of a counter-clockwise ring is a left turn.
pub fn ring_is_convex(ring: &[RspPoint], eps: f64) -> bool {
	let n = ring.len();
	n >= 3
		&& (0..n).all(|i| {
			let a = ring[i];
			let b = ring[(i + 1) % n];
			let c = ring[(i + 2) % n];
			cross_point(b - a, c - b) >= -eps
		})
}

/// The part of segment `a → b` inside a convex counter-clockwise region widened by
/// `margin`, as a parameter interval within `[0, 1]`.
pub fn segment_span_in_region(region: &RspRegion, a: RspPoint, b: RspPoint, margin: f64) -> Option<(f64, f64)> {
	let n = region.points.len();
	if n < 3 {
		return None;
	}
	let (mut lo, mut hi) = (0.0f64, 1.0f64);
	for i in 0..n {
		let p = region.points[i];
		let edge = region.points[(i + 1) % n] - p;
		let len = length_point(edge);
		let f0 = cross_point(edge, a - p) / len + margin;
		let f1 = cross_point(edge, b - p) / len + margin;
		// Keep f(t) = f0 + t (f1 − f0) ≥ 0.
		if (f1 - f0).abs() < 1e-300 {
			if f0 < 0.0 {
				return None;
			}
		} else {
			let t = f0 / (f0 - f1);
			if f1 > f0 {
				lo = lo.max(t);
			} else {
				hi = hi.min(t);
			}
		}
	}
	(lo <= hi).then_some((lo, hi))
}

/// Where segment `a → b` crosses the line through `origin` along unit `direction`: the
/// distance along the line from `origin`, or `None` when parallel.
pub fn crossing_along(origin: RspPoint, direction: RspPoint, a: RspPoint, b: RspPoint) -> Option<f64> {
	let n = left_normal(direction);
	let (da, db) = (dot_point(n, a - origin), dot_point(n, b - origin));
	if (da - db).abs() < 1e-12 {
		return None;
	}
	let x = a + (b - a) * (da / (da - db));
	Some(dot_point(direction, x - origin))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn p(x: f64, y: f64) -> RspPoint {
		RspPoint::new(x, y)
	}

	#[test]
	fn convexity_of_rings() {
		let l_shape = [p(0.0, 0.0), p(2.0, 0.0), p(2.0, 1.0), p(1.0, 1.0), p(1.0, 2.0), p(0.0, 2.0)];
		assert!(!ring_is_convex(&l_shape, 1e-12));
		assert!((ring_area(&l_shape) - 3.0).abs() < 1e-12);
		assert!(ring_is_convex(&[p(0.0, 0.0), p(1.0, 0.0), p(0.0, 1.0)], 1e-12));
	}

	#[test]
	fn simplifies_rings() {
		let ring = [p(0.0, 0.0), p(1.0, 0.0), p(2.0, 0.0), p(2.0, 0.0), p(2.0, 2.0), p(0.0, 2.0)];
		assert_eq!(simplify_ring(&ring, 1e-9).len(), 4);
	}

	#[test]
	fn segment_spans() {
		let square = RspRegion {
			points: vec![p(0.0, 0.0), p(1.0, 0.0), p(1.0, 1.0), p(0.0, 1.0)],
		};
		assert_eq!(segment_span_in_region(&square, p(-1.0, 0.5), p(3.0, 0.5), 0.0), Some((0.25, 0.5)));
		// Touching from outside counts within the margin.
		let span = segment_span_in_region(&square, p(0.0, -0.0), p(1.0, -0.0), 1e-9).unwrap();
		assert!((span.0 - 0.0).abs() < 1e-9 && (span.1 - 1.0).abs() < 1e-9);
		assert_eq!(segment_span_in_region(&square, p(0.0, 2.0), p(1.0, 2.0), 0.0), None);
		assert_eq!(crossing_along(p(0.0, 0.0), p(1.0, 0.0), p(0.5, -1.0), p(0.5, 1.0)), Some(0.5));
	}
}

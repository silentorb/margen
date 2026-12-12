//! Power diagram helpers. An atom is the intersection of half-planes, one per other site: the
//! points nearer its own site in power distance (`|q − c|² − r²`). Discs that don't overlap stay
//! inside their own cells, and two touching discs divide at their touching point.

use std::f64::consts::PI;

use margen_rsp::{clip_half_plane, convex_hull, dot_point, length_point, unit_point, RspPoint, RspRegion};

use crate::model::Site;

/// Power distance from `q` to a site.
pub fn power(q: RspPoint, site: Site) -> f64 {
	let d = q - site.center;
	dot_point(d, d) - site.radius * site.radius
}

/// The half-plane `normal · x ≤ offset` of points no farther from `a` than from `b` in power
/// distance. `None` when the two sites share a centre.
pub fn power_half_plane(a: Site, b: Site) -> Option<(RspPoint, f64)> {
	let d = b.center - a.center;
	let len = length_point(d);
	if len < 1e-12 {
		return None;
	}
	let offset = (dot_point(b.center, b.center) - dot_point(a.center, a.center) - b.radius * b.radius + a.radius * a.radius) / (2.0 * len);
	Some((d * (1.0 / len), offset))
}

/// Site `i`'s cell, clipped to the world.
pub fn cell(world: &RspRegion, sites: &[Site], i: usize) -> RspRegion {
	let mut region = world.clone();
	for (j, other) in sites.iter().enumerate() {
		if j == i || region.is_empty() {
			continue;
		}
		if let Some((normal, offset)) = power_half_plane(sites[i], *other) {
			region = clip_half_plane(&region, normal, offset);
		}
	}
	region
}

/// Whether `other` would cut a locked edge `(start, end)` of the atom with site `owner`: power
/// difference is linear in position, so the edge's two ends decide it exactly.
pub fn cuts_segment(other: Site, owner: Site, start: RspPoint, end: RspPoint) -> bool {
	let tolerance = 1e-9 * (1.0 + dot_point(start, start).max(dot_point(end, end)));
	power(start, other) - power(start, owner) < -tolerance || power(end, other) - power(end, owner) < -tolerance
}

/// The convex hull around discs, each widened into an octagon whose inscribed circle is its
/// radius plus `margin` (as the RSP flow's `world_outline`).
pub fn world_outline(discs: &[Site], margin: f64) -> RspRegion {
	let corners: Vec<RspPoint> = discs
		.iter()
		.flat_map(|d| {
			let radius = (d.radius + margin) / (PI / 8.0).cos();
			(0..8).map(move |k| d.center + unit_point(PI / 8.0 + f64::from(k) * PI / 4.0) * radius)
		})
		.collect();
	convex_hull(&corners)
}

pub fn centroid(region: &RspRegion) -> Option<RspPoint> {
	let n = region.points.len();
	let (mut cx, mut cy, mut a2) = (0.0, 0.0, 0.0);
	for i in 0..n {
		let (p, q) = (region.points[i], region.points[(i + 1) % n]);
		let c = p.x * q.y - q.x * p.y;
		a2 += c;
		cx += (p.x + q.x) * c;
		cy += (p.y + q.y) * c;
	}
	(a2.abs() > 1e-12).then(|| RspPoint::new(cx / (3.0 * a2), cy / (3.0 * a2)))
}

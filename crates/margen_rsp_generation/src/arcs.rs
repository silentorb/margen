//! Sets of directions: closed arcs of the circle of angles, used to say which way something may
//! still face ([`crate::design`]).

use std::f64::consts::TAU;

/// How close two angles may be and still count as the same.
pub(crate) const ANGLE_EPS: f64 = 1e-9;

/// `angle` in `[0, τ)`.
pub(crate) fn norm(angle: f64) -> f64 {
	let a = angle.rem_euclid(TAU);
	if a >= TAU { 0.0 } else { a }
}

/// A set of directions: closed arcs `(start, length)`, each start in `[0, τ)`, disjoint and in
/// order. A length of τ is the whole circle; a length of 0 is a single direction.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Arcs(Vec<(f64, f64)>);

impl Arcs {
	pub(crate) fn full() -> Self {
		Self(vec![(0.0, TAU)])
	}

	pub(crate) fn empty() -> Self {
		Self(Vec::new())
	}

	pub(crate) fn point(angle: f64) -> Self {
		Self(vec![(norm(angle), 0.0)])
	}

	/// The arc from `start`, `length` long (clamped to the circle; nothing if negative).
	pub(crate) fn arc(start: f64, length: f64) -> Self {
		if length < -ANGLE_EPS {
			return Self::empty();
		}
		Self::from_intervals(Self(vec![(norm(start), length.clamp(0.0, TAU))]).intervals())
	}

	pub(crate) fn is_empty(&self) -> bool {
		self.0.is_empty()
	}

	pub(crate) fn is_full(&self) -> bool {
		self.0.iter().any(|(_, length)| *length >= TAU - ANGLE_EPS)
	}

	/// How much of the circle the set covers.
	pub(crate) fn measure(&self) -> f64 {
		self.0.iter().map(|(_, length)| length).sum()
	}

	#[cfg(test)]
	pub(crate) fn parts(&self) -> &[(f64, f64)] {
		&self.0
	}

	/// Every direction turned by `angle`.
	pub(crate) fn shift(&self, angle: f64) -> Self {
		if self.is_full() {
			return Self::full();
		}
		Self::from_intervals(Self(self.0.iter().map(|(start, length)| (norm(start + angle), *length)).collect()).intervals())
	}

	/// The directions in both sets.
	pub(crate) fn intersect(&self, other: &Self) -> Self {
		let (a, b) = (self.intervals(), other.intervals());
		let mut out = Vec::new();
		for (lo, hi) in &a {
			for (other_lo, other_hi) in &b {
				let (start, end) = (lo.max(*other_lo), hi.min(*other_hi));
				if start <= end + ANGLE_EPS {
					out.push((start, end.max(start)));
				}
			}
		}
		Self::from_intervals(out)
	}

	/// The directions in either set.
	pub(crate) fn union(&self, other: &Self) -> Self {
		let mut intervals = self.intervals();
		intervals.extend(other.intervals());
		Self::from_intervals(intervals)
	}

	/// The directions outside the open arc from `start`, `length` long.
	pub(crate) fn without(&self, start: f64, length: f64) -> Self {
		if length >= TAU {
			return Self::empty();
		}
		if length <= 0.0 {
			return self.clone();
		}
		self.intersect(&Self::arc(start + length, TAU - length))
	}

	pub(crate) fn contains(&self, angle: f64) -> bool {
		let a = norm(angle);
		self.intervals().iter().any(|(lo, hi)| [a, a - TAU, a + TAU].iter().any(|x| *x >= lo - ANGLE_EPS && *x <= hi + ANGLE_EPS))
	}

	/// The middle of the longest arc (ties to the first).
	pub(crate) fn middle(&self) -> Option<f64> {
		if self.is_full() {
			return Some(0.0);
		}
		self.0.iter().copied().reduce(|best, x| if x.1 > best.1 + ANGLE_EPS { x } else { best }).map(|(start, length)| norm(start + length / 2.0))
	}

	/// The direction in the set nearest `angle`.
	pub(crate) fn nearest(&self, angle: f64) -> Option<f64> {
		if self.contains(angle) {
			return Some(norm(angle));
		}
		let distance = |x: f64| angle_between(x, angle);
		self.0.iter().flat_map(|(start, length)| [*start, norm(start + length)]).reduce(|best, x| if distance(x) < distance(best) - ANGLE_EPS { x } else { best })
	}

	/// A direction chosen evenly over the set (a single direction when it has no length).
	pub(crate) fn sample(&self, at: f64) -> Option<f64> {
		let total = self.measure();
		if total <= ANGLE_EPS {
			return self.0.first().map(|(start, _)| *start);
		}
		let mut left = at.clamp(0.0, 1.0) * total;
		for (start, length) in &self.0 {
			if left <= *length {
				return Some(norm(start + left));
			}
			left -= length;
		}
		self.0.last().map(|(start, length)| norm(start + length))
	}

	/// The set as intervals within `[0, τ]`, an arc across 0 split in two.
	fn intervals(&self) -> Vec<(f64, f64)> {
		let mut out = Vec::new();
		for (start, length) in &self.0 {
			if *length >= TAU - ANGLE_EPS {
				return vec![(0.0, TAU)];
			}
			let end = start + length;
			if end <= TAU {
				out.push((*start, end));
			} else {
				out.push((*start, TAU));
				out.push((0.0, end - TAU));
			}
		}
		out
	}

	/// Intervals within `[0, τ]` as arcs: sorted, touching ones merged, across 0 joined.
	fn from_intervals(mut intervals: Vec<(f64, f64)>) -> Self {
		intervals.sort_by(|a, b| a.0.total_cmp(&b.0));
		let mut merged: Vec<(f64, f64)> = Vec::new();
		for (lo, hi) in intervals {
			match merged.last_mut() {
				Some(last) if lo <= last.1 + ANGLE_EPS => last.1 = last.1.max(hi),
				_ => merged.push((lo, hi)),
			}
		}
		if merged.len() == 1 && merged[0].0 <= ANGLE_EPS && merged[0].1 >= TAU - ANGLE_EPS {
			return Self::full();
		}
		if merged.len() > 1 && merged[0].0 <= ANGLE_EPS && merged.last().is_some_and(|last| last.1 >= TAU - ANGLE_EPS) {
			let first = merged.remove(0);
			let last = merged.last_mut().expect("more than one");
			last.1 = TAU + first.1;
		}
		Self(merged.into_iter().map(|(lo, hi)| (norm(lo), (hi - lo).max(0.0))).collect())
	}
}

/// The smaller angle between two directions, in `[0, π]`.
pub(crate) fn angle_between(a: f64, b: f64) -> f64 {
	let d = norm(a - b);
	d.min(TAU - d)
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::f64::consts::PI;

	#[test]
	fn arcs_intersect_across_zero() {
		let a = Arcs::arc(-0.5, 1.0);
		let b = Arcs::arc(0.25, 2.0);
		let both = a.intersect(&b);
		assert_eq!(both.parts().len(), 1);
		assert!((both.parts()[0].0 - 0.25).abs() < 1e-12 && (both.parts()[0].1 - 0.25).abs() < 1e-12);
		assert!(a.contains(-0.25) && a.contains(0.25) && !a.contains(1.0));
	}

	#[test]
	fn points_and_removal() {
		let p = Arcs::point(PI);
		assert!(p.contains(PI) && !p.is_empty() && p.measure() == 0.0);
		assert!(Arcs::full().intersect(&p).contains(PI));
		let left = Arcs::full().without(PI - 0.5, 1.0);
		assert!(!left.contains(PI) && left.contains(0.0) && left.contains(PI - 0.5));
		assert!((left.measure() - (TAU - 1.0)).abs() < 1e-12);
		assert!(Arcs::arc(0.0, TAU).is_full());
		assert_eq!(Arcs::full().shift(1.0), Arcs::full());
		assert!((Arcs::arc(1.0, 1.0).nearest(3.0).unwrap() - 2.0).abs() < 1e-12);
		assert!((Arcs::arc(1.0, 1.0).middle().unwrap() - 1.5).abs() < 1e-12);
	}
}

//! Capabilities: what a feature's chosen realization can accept for one parameter of a
//! junction (`docs/rsp-realization.md`, Capabilities and cover forms).
//!
//! A generated mesh accepts anything, a rigid prefab one value, a stretchable prefab an
//! interval, and a bundle of size variants a discrete set. Articulations intersect what every
//! side accepts and never branch on the kind of realization.

/// Values a side accepts for one parameter.
#[derive(Clone, Debug, PartialEq)]
pub enum RspAccept {
	/// Anything (a generated mesh).
	Any,
	/// Exactly one value (a rigid prefab).
	Value(f64),
	/// A closed interval (a stretchable prefab).
	Interval(f64, f64),
	/// A discrete set (a bundle of size variants).
	Set(Vec<f64>),
}

const EPS: f64 = 1e-9;

/// `value` is acceptable to `accept`.
pub fn accepts(accept: &RspAccept, value: f64) -> bool {
	match accept {
		RspAccept::Any => true,
		RspAccept::Value(v) => (v - value).abs() <= EPS,
		RspAccept::Interval(lo, hi) => *lo - EPS <= value && value <= *hi + EPS,
		RspAccept::Set(values) => values.iter().any(|v| (v - value).abs() <= EPS),
	}
}

fn intersect_two(a: &RspAccept, b: &RspAccept) -> Option<RspAccept> {
	use RspAccept::*;
	match (a, b) {
		(Any, other) | (other, Any) => Some(other.clone()),
		(Value(v), other) | (other, Value(v)) => accepts(other, *v).then_some(Value(*v)),
		(Set(values), other) | (other, Set(values)) => {
			let kept: Vec<f64> = values.iter().copied().filter(|v| accepts(other, *v)).collect();
			(!kept.is_empty()).then_some(Set(kept))
		}
		(Interval(a0, a1), Interval(b0, b1)) => {
			let (lo, hi) = (a0.max(*b0), a1.min(*b1));
			(lo <= hi + EPS).then_some(Interval(lo, hi.max(lo)))
		}
	}
}

/// What every side accepts, or `None` when no value suits them all.
pub fn intersect_accepts(accepts: &[RspAccept]) -> Option<RspAccept> {
	accepts.iter().try_fold(RspAccept::Any, |acc, a| intersect_two(&acc, a))
}

/// The accepted value nearest `preferred` (the lower one on a tie).
pub fn pick(accept: &RspAccept, preferred: f64) -> f64 {
	match accept {
		RspAccept::Any => preferred,
		RspAccept::Value(v) => *v,
		RspAccept::Interval(lo, hi) => preferred.clamp(*lo, *hi),
		RspAccept::Set(values) => values
			.iter()
			.copied()
			.min_by(|a, b| (a - preferred).abs().total_cmp(&(b - preferred).abs()).then(a.total_cmp(b)))
			.unwrap_or(preferred),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use RspAccept::*;

	#[test]
	fn intersections() {
		assert_eq!(intersect_accepts(&[]), Some(Any));
		assert_eq!(intersect_accepts(&[Any, Value(0.2)]), Some(Value(0.2)));
		assert_eq!(intersect_accepts(&[Value(0.2), Interval(0.1, 0.3)]), Some(Value(0.2)));
		assert_eq!(intersect_accepts(&[Value(0.2), Value(0.3)]), None);
		assert_eq!(intersect_accepts(&[Interval(0.1, 0.3), Interval(0.2, 0.5)]), Some(Interval(0.2, 0.3)));
		assert_eq!(intersect_accepts(&[Interval(0.1, 0.2), Interval(0.3, 0.5)]), None);
		assert_eq!(intersect_accepts(&[Set(vec![0.1, 0.2, 0.4]), Interval(0.15, 0.5)]), Some(Set(vec![0.2, 0.4])));
		assert_eq!(intersect_accepts(&[Set(vec![0.1]), Set(vec![0.2])]), None);
		assert_eq!(intersect_accepts(&[Any, Any]), Some(Any));
	}

	#[test]
	fn picks_the_nearest_value() {
		assert_eq!(pick(&Any, 0.2), 0.2);
		assert_eq!(pick(&Value(0.3), 0.2), 0.3);
		assert_eq!(pick(&Interval(0.25, 0.5), 0.2), 0.25);
		assert_eq!(pick(&Interval(0.1, 0.5), 0.2), 0.2);
		assert_eq!(pick(&Set(vec![0.1, 0.35, 0.6]), 0.2), 0.1);
		assert_eq!(pick(&Set(vec![0.15, 0.6]), 0.4), 0.6);
	}
}

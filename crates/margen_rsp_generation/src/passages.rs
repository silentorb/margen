//! Passages by construction: the space a door needs, and where every connection's doors go
//! (`docs/rsp.md`, Passages).
//!
//! A connection's path is a straight leg between two nodes, from their arms' ends where they reach
//! along it (`docs/rsp.md`, Reach). Its atoms are planned before any
//! other: **sites** along the leg, with a **door** on the bisector of each neighbouring pair. A
//! door is real when nothing else cuts it ([`cuts_segment`]), which takes two things from layout,
//! both in [`RspDoorFit`]: a distance between a leg and everything it doesn't join, and an angle
//! between two legs leaving one node.

use margen_rsp::{length_point, RspPoint};

/// Distance a leg keeps from every node it doesn't join, as a share of the gap.
pub(crate) const PATH_CLEARANCE: f64 = 0.5;

/// Widest door, as a share of the gap: the widest at which the atoms along a path are still at
/// least half as deep as the door is wide (4/3 · √(1/4 − d/2) ≥ d/2).
pub const MAX_DOOR: f64 = 0.44;

/// What a door `door` gaps wide needs. Lengths are in gaps.
///
/// **Sites along a leg** start at `inner` from each of its nodes and divide the rest evenly, at a
/// distance between `0.75 · spacing` and `1.5 · spacing` (`MIN_STEP`, `MAX_STEP`). A door's ends
/// lie `√((step/2)² + (door/2)²)` from its two sites, and nothing else may be closer.
///
/// **Other paths and nodes** are at least `PATH_CLEARANCE` from the leg, so at least that less
/// half a door from a door's ends. `spacing` is the largest whose longest step stays within it.
///
/// **Legs at the same node** come closest at the first door. All their first sites sit at `inner`
/// and their second ones at least `inner + 0.75 · spacing` out, so the angle that clears the two
/// extreme first doors (the nearest one, and the one with the longest step) clears all of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspDoorFit {
	/// Half the door's width.
	pub half: f64,
	/// The usual distance between the atoms along a leg.
	pub spacing: f64,
	/// How far from a node the first site of each of its legs sits.
	pub inner: f64,
	/// The smallest angle between two legs at one node. Always under 60°, the smallest angle
	/// between intended directions.
	pub angle: f64,
}

pub(crate) const MIN_STEP: f64 = 0.75;
pub(crate) const MAX_STEP: f64 = 1.5;

impl RspDoorFit {
	/// `None` when a door that wide doesn't fit the gap.
	pub fn new(door: f64) -> Option<Self> {
		if !(door > 0.0 && door <= MAX_DOOR) {
			return None;
		}
		let half = door / 2.0;
		let spacing = 2.0 / MAX_STEP * ((PATH_CLEARANCE - half).powi(2) - half * half).sqrt();
		let inner = 0.5 - spacing / 2.0;
		let second = inner + MIN_STEP * spacing;
		// The angle at which a site `second` from the node is as close to the first door's near end
		// as the door's own sites, for a step that long.
		let angle = |step: f64| {
			let at = inner + step * spacing / 2.0;
			let end = (at * at + half * half).sqrt();
			let own = (step * spacing / 2.0).powi(2) + half * half;
			((end * end + second * second - own) / (2.0 * end * second)).clamp(-1.0, 1.0).acos() + (half / at).atan()
		};
		Some(Self { half, spacing, inner, angle: angle(MIN_STEP).max(angle(MAX_STEP)) })
	}

	/// The sites along a leg of `length` (in gaps, at least 1), as distances from its start.
	pub(crate) fn sites(&self, length: f64) -> Vec<f64> {
		self.steps(length - 2.0 * self.inner)
	}

	/// The sites along an arm shorter than a leg, whose end no leg leaves: the first at `inner`
	/// like every leg's, then on to the arm's end where it is at least a step further.
	pub(crate) fn arm_sites(&self, length: f64) -> Vec<f64> {
		if length - self.inner < MIN_STEP * self.spacing {
			return vec![self.inner];
		}
		self.steps(length - self.inner)
	}

	/// Sites from `inner` on over `between`, divided into steps between `MIN_STEP` and `MAX_STEP`
	/// times the spacing (one step when it is shorter).
	fn steps(&self, between: f64) -> Vec<f64> {
		let steps = (between / self.spacing).round().max(1.0) as usize;
		(0..=steps).map(|i| self.inner + between * i as f64 / steps as f64).collect()
	}
}

/// Whether `other` would cut a door `(start, end)` of the atom with site `owner`: it would be
/// nearer to either end than the owner is. The owner's cell is convex, so the two ends decide it.
pub(crate) fn cuts_segment(other: RspPoint, owner: RspPoint, start: RspPoint, end: RspPoint) -> bool {
	let tolerance = 1e-9 * (1.0 + length_point(start).max(length_point(end)));
	length_point(start - other) < length_point(start - owner) - tolerance || length_point(end - other) < length_point(end - owner) - tolerance
}

/// A door between two atoms, as its two ends.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlannedDoor {
	pub atoms: [usize; 2],
	pub start: RspPoint,
	pub end: RspPoint,
}

/// Every connection's atoms along its path, and their doors.
pub(crate) struct PassagePlan {
	pub sites: Vec<RspPoint>,
	/// Each connection's atoms, from its first room's to its second's: at least those two.
	pub atoms: Vec<Vec<usize>>,
	pub doors: Vec<PlannedDoor>,
}

impl PassagePlan {
	/// Sites at `distances` (in gaps) from `start` toward `toward`, with a door between each
	/// neighbouring pair. Returns the new sites' indices.
	pub(crate) fn chain(&mut self, start: RspPoint, toward: RspPoint, distances: &[f64], gap: f64, fit: &RspDoorFit) -> Vec<usize> {
		let across = toward - start;
		let along = across * (1.0 / length_point(across));
		let half = RspPoint::new(-along.y, along.x) * (fit.half * gap);
		let first = self.sites.len();
		self.sites.extend(distances.iter().map(|at| start + along * (at * gap)));
		let atoms: Vec<usize> = (first..self.sites.len()).collect();
		for pair in atoms.windows(2) {
			let middle = (self.sites[pair[0]] + self.sites[pair[1]]) * 0.5;
			self.doors.push(PlannedDoor { atoms: [pair[0], pair[1]], start: middle - half, end: middle + half });
		}
		atoms
	}
}

/// Plan the passages of connections running between the given ends.
pub(crate) fn plan_passages(ends: &[[RspPoint; 2]], gap: f64, fit: &RspDoorFit) -> PassagePlan {
	let mut plan = PassagePlan { sites: Vec::new(), atoms: Vec::with_capacity(ends.len()), doors: Vec::new() };
	for [a, b] in ends {
		let atoms = plan.chain(*a, *b, &fit.sites(length_point(*b - *a) / gap), gap, fit);
		plan.atoms.push(atoms);
	}
	plan
}

#[cfg(test)]
mod tests {
	use super::*;

	fn doors() -> impl Iterator<Item = (f64, RspDoorFit)> {
		(1..=44).map(|i| f64::from(i) / 100.0).map(|door| (door, RspDoorFit::new(door).unwrap()))
	}

	#[test]
	fn every_door_up_to_the_widest_fits() {
		for (door, fit) in doors() {
			assert!(fit.angle < 59.0_f64.to_radians(), "{door}: {}", fit.angle.to_degrees());
			assert!(fit.inner > 0.0 && fit.spacing >= door / 2.0, "{door} {fit:?}");
		}
		for door in [0.0, -0.1, 0.45, f64::NAN, f64::INFINITY] {
			assert_eq!(RspDoorFit::new(door), None);
		}
	}

	#[test]
	fn steps_stay_in_range_for_every_length() {
		for (door, fit) in doors() {
			for i in 0..4000 {
				let length = 1.0 + f64::from(i) * 0.002;
				let short = fit.inner + f64::from(i) * (1.0 - fit.inner) / 4000.0;
				for sites in [fit.sites(length), fit.arm_sites(short)] {
					assert!((sites[0] - fit.inner).abs() < 1e-12, "door {door}: first site at {}", sites[0]);
					for pair in sites.windows(2) {
						let step = (pair[1] - pair[0]) / fit.spacing;
						assert!((MIN_STEP - 1e-9..=MAX_STEP + 1e-9).contains(&step), "door {door} length {length}: step {step}");
					}
				}
				assert!(short - fit.arm_sites(short).last().unwrap() < MIN_STEP * fit.spacing, "door {door}: arm {short}");
			}
		}
	}

	/// Two legs at one node, at the smallest angle allowed and wider, never cut each other's doors.
	#[test]
	fn legs_at_the_smallest_angle_keep_their_doors() {
		for (door, fit) in doors() {
			let lengths: Vec<f64> = (0..60).map(|i| 1.0 + f64::from(i) * 0.05 * fit.spacing.max(0.2)).chain([7.3]).collect();
			for widen in [1e-6, 0.05, 0.4, 1.0, 2.0] {
				let angle = fit.angle + widen;
				let other = RspPoint::new(angle.cos(), angle.sin());
				for a in &lengths {
					let sites = fit.sites(*a);
					for b in &lengths {
						let others: Vec<RspPoint> = fit.sites(*b).into_iter().map(|r| other * r).collect();
						for pair in sites.windows(2) {
							let middle = (pair[0] + pair[1]) / 2.0;
							let (start, end) = (RspPoint::new(middle, -fit.half), RspPoint::new(middle, fit.half));
							let cut = others.iter().any(|q| cuts_segment(*q, RspPoint::new(pair[0], 0.0), start, end));
							assert!(!cut, "door {door}, angle {}, legs {a} and {b}, door at {middle}", angle.to_degrees());
						}
					}
				}
			}
		}
	}
}

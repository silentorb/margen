//! The locked store of facts. Facts are only added: a requirement dropped during placement is
//! itself a new fact, after which the constraints it committed no longer count.

use std::collections::{BTreeMap, BTreeSet};

use crate::model::{pair, RequirementsConfig, RoomId};

/// A range constraint committed by a requirement (`source`: index into the input).
#[derive(Clone, Debug, PartialEq)]
pub struct RangeFact {
	pub rooms: (RoomId, RoomId),
	pub min: f64,
	pub max: f64,
	pub source: usize,
}

/// A direction constraint: `rooms.1` lies at `angle` from `rooms.0`, within `tolerance`.
#[derive(Clone, Debug, PartialEq)]
pub struct DirectionFact {
	pub rooms: (RoomId, RoomId),
	pub angle: f64,
	pub tolerance: f64,
	pub source: usize,
}

/// An approach committed by a child requirement: the connection's path arrives at `to` at
/// `angle` from the vector between the rooms, winding round `to` on `side` (+1 counter-clockwise,
/// −1 clockwise, seen from `to`).
#[derive(Clone, Debug, PartialEq)]
pub struct ApproachFact {
	pub connection: (RoomId, RoomId),
	pub to: RoomId,
	pub angle: f64,
	pub side: f64,
	pub source: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
	/// Locked by a room-count requirement.
	pub count: Option<usize>,
	/// Rooms that exist.
	pub rooms: usize,
	/// Connections (lower id first) and the requirement that asked for each (`None`: a default).
	pub connections: BTreeMap<(RoomId, RoomId), Option<usize>>,
	/// Radius ranges (`rooms.0 == rooms.1`).
	pub sizes: Vec<RangeFact>,
	/// Gap ranges between two rooms' edges (lower id first).
	pub gaps: Vec<RangeFact>,
	pub directions: Vec<DirectionFact>,
	pub approaches: Vec<ApproachFact>,
	/// Requirements dropped after their facts were committed.
	pub dropped: BTreeSet<usize>,
}

pub fn is_active(facts: &Facts, source: usize) -> bool {
	!facts.dropped.contains(&source)
}

pub fn is_connected(facts: &Facts, a: RoomId, b: RoomId) -> bool {
	facts.connections.contains_key(&pair(a, b))
}

/// Requirement-set radius range, without the default pattern (`None`: no requirement sizes it).
pub fn required_radius(facts: &Facts, room: RoomId, config: &RequirementsConfig) -> Option<(f64, f64)> {
	let mut range = None;
	for fact in facts.sizes.iter().filter(|f| f.rooms.0 == room && is_active(facts, f.source)) {
		let (lo, hi) = range.unwrap_or((config.min_radius, f64::INFINITY));
		range = Some((lo.max(fact.min), hi.min(fact.max)));
	}
	range
}

/// The room's radius range: requirements, or the default pattern when none sizes it.
pub fn radius_range(facts: &Facts, room: RoomId, config: &RequirementsConfig) -> (f64, f64) {
	required_radius(facts, room, config).unwrap_or((config.default_radius.0.max(config.min_radius), config.default_radius.1.max(config.min_radius)))
}

/// Requirement-set gap range between two rooms, without defaults.
pub fn required_gap(facts: &Facts, a: RoomId, b: RoomId) -> Option<(f64, f64)> {
	let key = pair(a, b);
	let mut range: Option<(f64, f64)> = None;
	for fact in facts.gaps.iter().filter(|f| f.rooms == key && is_active(facts, f.source)) {
		let (lo, hi) = range.unwrap_or((0.0, f64::INFINITY));
		range = Some((lo.max(fact.min), hi.min(fact.max)));
	}
	range
}

/// The gap range two rooms' edges must keep: requirements, else the default for a connection,
/// else (unconnected) at least the clearance. Essential floors always apply: connected rooms
/// may touch (a door), others keep the clearance.
pub fn gap_range(facts: &Facts, a: RoomId, b: RoomId, config: &RequirementsConfig) -> (f64, f64) {
	let connected = is_connected(facts, a, b);
	let floor = if connected { 0.0 } else { config.clearance };
	let (lo, hi) = match required_gap(facts, a, b) {
		Some(range) => range,
		None if connected => config.default_gap,
		None => (floor, f64::INFINITY),
	};
	(lo.max(floor), hi)
}

/// Active direction constraints between two rooms, expressed from `from` to `to`.
pub fn directions_between(facts: &Facts, from: RoomId, to: RoomId) -> Vec<(f64, f64, usize)> {
	use std::f64::consts::PI;
	facts
		.directions
		.iter()
		.filter(|f| is_active(facts, f.source))
		.filter_map(|f| {
			if f.rooms == (from, to) {
				Some((f.angle, f.tolerance, f.source))
			} else if f.rooms == (to, from) {
				Some((f.angle + PI, f.tolerance, f.source))
			} else {
				None
			}
		})
		.collect()
}

/// The active approach of a connection, if any.
pub fn approach_of(facts: &Facts, a: RoomId, b: RoomId) -> Option<&ApproachFact> {
	let key = pair(a, b);
	facts.approaches.iter().find(|f| f.connection == key && is_active(facts, f.source))
}

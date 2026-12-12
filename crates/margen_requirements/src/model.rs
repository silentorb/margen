//! Requirements (the problem) and the world they produce.

use margen_rsp::RspPoint;

/// Index of a room. Rooms are numbered from 0.
pub type RoomId = usize;

/// A definition requirement: what a world's design asks for, with the priority that orders its
/// decisions and decides what gives way in a conflict (0–1, higher wins).
#[derive(Clone, Debug, PartialEq)]
pub struct Requirement {
	pub kind: RequirementKind,
	pub priority: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RequirementKind {
	/// Exactly this many rooms.
	RoomCount(usize),
	/// The two rooms are connected.
	Connected(RoomId, RoomId),
	/// Each consecutive pair is connected.
	Chain(Vec<RoomId>),
	/// Each consecutive pair is connected, and the last to the first.
	Loop(Vec<RoomId>),
	/// `to` lies in direction `angle` from `from` (radians, 0 = +X east, counter-clockwise), within
	/// `tolerance`.
	Direction { from: RoomId, to: RoomId, angle: f64, tolerance: f64 },
	/// The room's radius, metres.
	SizeRange { room: RoomId, min: f64, max: f64 },
	/// The gap between the two discs' edges, metres.
	DistanceRange { a: RoomId, b: RoomId, min: f64, max: f64 },
}

/// Settings for essential requirements and default patterns. Proportions only: none decides
/// whether a design succeeds.
#[derive(Clone, Debug)]
pub struct RequirementsConfig {
	/// Essential: the smallest radius a room may have (the player must fit).
	pub min_radius: f64,
	/// Essential: the smallest gap between rooms that aren't connected.
	pub clearance: f64,
	/// Default pattern: radius range of a room no requirement sizes.
	pub default_radius: (f64, f64),
	/// Default pattern: gap range of a connection no requirement measures.
	pub default_gap: (f64, f64),
	/// Provisional: directions tried around a placed room (over a full turn).
	pub direction_candidates: usize,
	/// Provisional: gaps tried within a gap range.
	pub gap_candidates: usize,
}

impl Default for RequirementsConfig {
	fn default() -> Self {
		Self {
			min_radius: 2.0,
			clearance: 1.0,
			default_radius: (2.5, 8.0),
			default_gap: (0.0, 10.0),
			direction_candidates: 72,
			gap_candidates: 8,
		}
	}
}

/// A room: a disc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
	pub center: RspPoint,
	pub radius: f64,
}

/// Why a requirement was dropped.
#[derive(Clone, Debug, PartialEq)]
pub struct Dropped {
	/// Index into the input requirements.
	pub requirement: usize,
	pub reason: String,
}

/// One resolved decision, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
	pub decision: Decision,
	pub outcome: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Decision {
	/// Apply a definition requirement's pattern (index into the input).
	Requirement(usize),
	/// Default patterns for everything no requirement settled.
	Defaults,
	/// Give a room its concrete radius and position.
	Place(RoomId),
}

/// A generated world. Connections are pairs with the lower id first, as straight corridors
/// between the discs' edges (zero length: a door where the discs touch).
#[derive(Clone, Debug, PartialEq)]
pub struct World {
	pub rooms: Vec<Room>,
	pub connections: Vec<(RoomId, RoomId)>,
	pub dropped: Vec<Dropped>,
	pub log: Vec<LogEntry>,
}

/// Generation can't produce a world: the input is malformed, or essential requirements can't
/// be kept.
#[derive(Clone, Debug, PartialEq)]
pub enum GenerationError {
	InvalidRequirement { requirement: usize, reason: String },
	NoPlacement { room: RoomId },
}

/// Normalized pair: lower id first.
pub fn pair(a: RoomId, b: RoomId) -> (RoomId, RoomId) {
	(a.min(b), a.max(b))
}

/// Connections a requirement asks for.
pub fn requirement_connections(kind: &RequirementKind) -> Vec<(RoomId, RoomId)> {
	match kind {
		RequirementKind::Connected(a, b) => vec![pair(*a, *b)],
		RequirementKind::Chain(rooms) => rooms.windows(2).map(|w| pair(w[0], w[1])).collect(),
		RequirementKind::Loop(rooms) => {
			let mut edges: Vec<_> = rooms.windows(2).map(|w| pair(w[0], w[1])).collect();
			if let (Some(first), Some(last)) = (rooms.first(), rooms.last()) {
				edges.push(pair(*last, *first));
			}
			edges
		}
		_ => Vec::new(),
	}
}

/// Rooms a requirement refers to.
pub fn requirement_rooms(kind: &RequirementKind) -> Vec<RoomId> {
	match kind {
		RequirementKind::RoomCount(_) => Vec::new(),
		RequirementKind::Connected(a, b) => vec![*a, *b],
		RequirementKind::Chain(rooms) | RequirementKind::Loop(rooms) => rooms.clone(),
		RequirementKind::Direction { from, to, .. } => vec![*from, *to],
		RequirementKind::SizeRange { room, .. } => vec![*room],
		RequirementKind::DistanceRange { a, b, .. } => vec![*a, *b],
	}
}

/// Short human-readable form, for logs and drawings.
pub fn describe(requirement: &Requirement) -> String {
	let kind = match &requirement.kind {
		RequirementKind::RoomCount(n) => format!("{n} rooms"),
		RequirementKind::Connected(a, b) => format!("{a}–{b} connected"),
		RequirementKind::Chain(rooms) => format!("chain {}", join(rooms, "–")),
		RequirementKind::Loop(rooms) => format!("loop {}", join(rooms, "–")),
		RequirementKind::Direction { from, to, angle, tolerance } => {
			format!("{to} at {:.0}° from {from} ±{:.0}°", angle.to_degrees(), tolerance.to_degrees())
		}
		RequirementKind::SizeRange { room, min, max } => format!("room {room} radius {min}–{max} m"),
		RequirementKind::DistanceRange { a, b, min, max } => format!("{a}–{b} gap {min}–{max} m"),
	};
	format!("{kind} (p {})", requirement.priority)
}

fn join(rooms: &[RoomId], separator: &str) -> String {
	rooms.iter().map(|r| r.to_string()).collect::<Vec<_>>().join(separator)
}

/// Signed smallest difference between two angles, in (−π, π].
pub fn angle_difference(a: f64, b: f64) -> f64 {
	use std::f64::consts::PI;
	let d = (a - b).rem_euclid(2.0 * PI);
	if d > PI {
		d - 2.0 * PI
	} else {
		d
	}
}

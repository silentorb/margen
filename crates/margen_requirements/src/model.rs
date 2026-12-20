//! Requirements (the problem) and the world they produce.

use margen_rsp::{RspGraph, RspNodeId, RspPoint};
use margen_rsp_generation::{RspClaimOwner, RspClaims, RspGraphHistory, RspGraphSubdivisionConfig, RspPlacement, DEFAULT_LOOP_WEIGHT, DEFAULT_WEAK_ANGLE_TOLERANCE, RspDistanceConfig};

use margen_resolution::{Entered, LogEntry, Statement, Unknown};
use crate::statements::StatementKind;
use crate::unknowns::UnknownKind;

/// Index of a room. Rooms are numbered from 0.
pub type RoomId = usize;

/// A definition requirement: what a world's design asks for, with the priority that orders its
/// decisions and decides what gives way in a conflict (0–1, higher wins).
#[derive(Clone, Debug, PartialEq)]
pub struct Requirement {
	pub kind: RequirementKind,
	pub priority: f32,
	/// The requirement this one refines (index into the input), as an adjective refines a noun. A
	/// child waits on its parent, is capped by its priority and is dropped with it.
	pub parent: Option<usize>,
}

impl Requirement {
	pub fn new(kind: RequirementKind, priority: f32) -> Self {
		Self { kind, priority, parent: None }
	}

	/// A child requirement refining `parent`.
	pub fn refining(parent: usize, kind: RequirementKind, priority: f32) -> Self {
		Self { kind, priority, parent: Some(parent) }
	}
}

#[derive(Clone, Debug, PartialEq)]
pub enum RequirementKind {
	/// Exactly this many rooms.
	RoomCount(usize),
	/// Every room is a design node subdivided `n` times (RSP's graph subdivision): its leaves
	/// are what the world is made of.
	Depth(usize),
	/// The two rooms are connected.
	Connected(RoomId, RoomId),
	/// Each consecutive pair is connected.
	Chain(Vec<RoomId>),
	/// Each consecutive pair is connected, and the last to the first.
	Loop(Vec<RoomId>),
	/// `to` lies in direction `angle` from `from` (radians, 0 = +X east, counter-clockwise), within
	/// `tolerance`.
	Direction { from: RoomId, to: RoomId, angle: f64, tolerance: f64 },
	/// The two rooms are at least `min` metres apart (centre to centre): a long connection
	/// states how long it must be.
	MinimumDistance { a: RoomId, b: RoomId, min: f64 },
	/// Refines `Connected(a, b)`: the angle between the direction of travel as the path enters `b`
	/// and the vector from `a` to `b` (radians, 0 = straight, π/2 = a right angle, π = reversed).
	/// The path winds through waypoint nodes around `b` to arrive that way.
	Approach { min_angle: f64, max_angle: f64 },
	/// Decided, never given: every leaf under node `subject` lies on the `angle` side of a line,
	/// and every leaf under node `reference` on the other, the minimum distance apart across it
	/// (RSP's separation). Added by the decision that freezes the edge it runs along: a design
	/// room's links, or a split.
	Separation { reference: usize, subject: usize, angle: f64 },
}

/// An approach from a range of dot products between the arrival direction and the vector from
/// `a` to `b` (1 = straight, 0 = a right angle, −1 = reversed).
pub fn approach_from_dot(lo: f64, hi: f64) -> RequirementKind {
	RequirementKind::Approach { min_angle: hi.clamp(-1.0, 1.0).acos(), max_angle: lo.clamp(-1.0, 1.0).acos() }
}

/// Whether a child kind can refine a parent kind.
pub fn refines(child: &RequirementKind, parent: &RequirementKind) -> bool {
	matches!((child, parent), (RequirementKind::Approach { .. }, RequirementKind::Connected(..)))
}

/// Whether a kind only exists as a refinement of a parent.
pub fn is_child_kind(kind: &RequirementKind) -> bool {
	matches!(kind, RequirementKind::Approach { .. })
}

/// Settings for essential requirements and default patterns. Proportions only: none decides
/// whether a design succeeds.
#[derive(Clone, Debug)]
pub struct RequirementsConfig {
	/// Essential: the smallest distance between any two nodes (rooms and waypoints). A node is one
	/// atom, so this is about an atom's width.
	pub min_distance: f64,
	/// Essential: the width of every door edge (a 2.4 m opening plus wall).
	pub door_span: f64,
	/// Provisional: directions tried around a placed room (over a full turn).
	pub direction_candidates: usize,
	/// Provisional: the step between the distances tried, from a link's lower bound upward.
	pub distance_step: f64,
	/// Provisional: how many distance steps are tried before a link is given up.
	pub distance_steps: usize,
	/// Proportion: the spacing of space atoms, and the most leg length per corridor atom.
	pub atom_spacing: f64,
	/// Lloyd rounds relaxing the space atoms.
	pub relax_rounds: usize,
	/// The world outline's margin around every node.
	pub world_margin: f64,
	/// Proportion: how much farther than the minimum distance the waypoints winding round a room
	/// orbit it.
	pub waypoint_orbit_gap: f64,
	/// Default pattern: the share of ternary closed splits in each level's form pool (RSP's
	/// `loop_weight`).
	pub loop_weight: f32,
	/// RSP's subdivision settings: the orientation jitter and the off-route priority.
	pub subdivision: RspGraphSubdivisionConfig,
	/// Essential: how far a priority-1 leaf edge may turn from its frozen direction (RSP's
	/// `angle_tolerance`).
	pub angle_tolerance: f64,
	/// Essential: how far a priority-0 leaf edge may turn (RSP's `weak_angle_tolerance`). An
	/// edge takes its weaker endpoint's priority, and its tolerance widens linearly between the
	/// two.
	pub weak_angle_tolerance: f64,
}

impl RequirementsConfig {
	/// RSP's distance settings: the minimum distance as the gap, and the edge tolerances. The
	/// prototype's own routes add nodes, so RSP's turns are off.
	pub fn distance_config(&self) -> RspDistanceConfig {
		RspDistanceConfig { gap: self.min_distance, angle_tolerance: self.angle_tolerance, weak_angle_tolerance: self.weak_angle_tolerance, turns: false, ..RspDistanceConfig::default() }
	}

	/// A leaf edge's tolerance, from its weaker endpoint's priority (RSP's rule).
	pub fn leaf_edge_tolerance(&self, graph: &RspGraph, edge: &margen_rsp::RspConstraint) -> f64 {
		self.distance_config().edge_tolerance(margen_rsp_generation::edge_priority(graph, edge))
	}
}

impl Default for RequirementsConfig {
	fn default() -> Self {
		Self {
			min_distance: 6.0,
			door_span: 3.2,
			direction_candidates: 72,
			distance_step: 0.5,
			distance_steps: 80,
			atom_spacing: 6.0,
			relax_rounds: 2,
			world_margin: 6.0,
			waypoint_orbit_gap: 3.0,
			loop_weight: DEFAULT_LOOP_WEIGHT,
			subdivision: RspGraphSubdivisionConfig::default(),
			angle_tolerance: 20f64.to_radians(),
			weak_angle_tolerance: DEFAULT_WEAK_ANGLE_TOLERANCE,
		}
	}
}

/// A connection as the world realizes it: a leaf edge (lower id first), the design connection
/// it carries if any, the waypoint nodes its route winds through, and its legs (constraints of
/// the final graph, from the first leaf to the second). Without a depth, leaves are the design
/// rooms and every connection carries itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
	pub rooms: (RoomId, RoomId),
	/// The design connection (lower room first) this edge carries down to the leaves.
	pub carries: Option<(RoomId, RoomId)>,
	pub waypoints: Vec<RspNodeId>,
	/// Indices into the graph's constraints.
	pub legs: Vec<usize>,
}

/// A locked door edge between two atoms, at least a door span wide.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Door {
	pub atoms: (usize, usize),
	pub start: RspPoint,
	pub end: RspPoint,
}

/// Why a requirement was dropped.
#[derive(Clone, Debug, PartialEq)]
pub struct Dropped {
	/// Index into the input requirements.
	pub requirement: usize,
	pub reason: String,
}

/// A generated world, in margen's own structures: the hierarchy (design room `r` is node `r`;
/// split children and waypoints follow), its placement, and atom claims. Every leg of a
/// connection is a constraint of the final graph, and has a passage in the atom layout.
#[derive(Clone, Debug, PartialEq)]
pub struct World {
	/// One graph per level above the leaves (the design first) with their splits, then the
	/// final graph: leaves and waypoints, with legs.
	pub history: RspGraphHistory,
	/// Every final node at its position; every split node at the mean of its leaves.
	pub placement: RspPlacement,
	pub claims: RspClaims,
	/// Every level's graph from the design down to the leaves, with its frozen edge directions.
	pub levels: Vec<RspGraph>,
	/// The number of design rooms.
	pub rooms: usize,
	/// The leaves, in id order.
	pub leaves: Vec<RspNodeId>,
	pub connections: Vec<Connection>,
	/// Every locked door edge: along each leg, from node to corridor atom to node.
	pub doors: Vec<Door>,
	pub dropped: Vec<Dropped>,
	/// The resolution store every fact above was read from: given and decided statements.
	pub statements: Vec<Statement<StatementKind>>,
	pub unknowns: Vec<Unknown<UnknownKind>>,
	/// Requirements as they entered the store: in force, or dropped by a conflict.
	pub entered: Vec<Entered>,
	/// One entry per decision, in order.
	pub log: Vec<LogEntry>,
}

impl World {
	/// A node's position.
	pub fn position(&self, node: RspNodeId) -> RspPoint {
		self.placement.positions[&node]
	}

	/// Design room `r`'s position: its own without a depth, the mean of its leaves otherwise.
	pub fn room(&self, room: RoomId) -> RspPoint {
		self.position(RspNodeId(room as u32))
	}

	/// The final graph: leaves and waypoints, with legs.
	pub fn graph(&self) -> &RspGraph {
		self.history.graphs.last().unwrap()
	}

	/// The connection carrying design connection `a`–`b`.
	pub fn connection(&self, a: RoomId, b: RoomId) -> Option<&Connection> {
		self.connections.iter().find(|c| c.carries == Some(pair(a, b)))
	}

	/// Separations the hierarchy decided and placement dropped (none, when every subtree fits).
	pub fn dropped_separations(&self) -> usize {
		self.statements
			.iter()
			.filter(|s| matches!(s.status, margen_resolution::Status::Dropped(_)) && matches!(s.requirement, StatementKind::Requirement(RequirementKind::Separation { .. })))
			.count()
	}

	/// The design room a node descends from.
	pub fn design_room(&self, node: RspNodeId) -> RoomId {
		let mut at = node;
		for graph in self.history.graphs.iter().rev() {
			if let Some(parent) = graph.nodes.get(&at).and_then(|n| n.parent) {
				at = parent;
			}
		}
		at.0 as usize
	}

	/// The leaf under design room `room` that carries connection `room`–`other`.
	pub fn carrier_end(&self, room: RoomId, other: RoomId) -> Option<RspNodeId> {
		let (a, b) = self.connection(room, other)?.rooms;
		let (a, b) = (RspNodeId(a as u32), RspNodeId(b as u32));
		Some(if self.design_room(a) == room { a } else { b })
	}

	/// Atoms (claims) owned by this owner.
	pub fn atoms_of(&self, owner: RspClaimOwner) -> Vec<usize> {
		(0..self.claims.claims.len()).filter(|i| self.claims.claims[*i].owner == owner).collect()
	}
}

/// Generation can't produce a world: the input is malformed, or essential requirements can't
/// be kept.
#[derive(Clone, Debug, PartialEq)]
pub enum GenerationError {
	InvalidRequirement { requirement: usize, reason: String },
	NoPlacement { room: RoomId },
	/// Resolution failed in another way (no solver, stalled, or the decision bound).
	Resolution { reason: String },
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
		RequirementKind::RoomCount(_) | RequirementKind::Depth(_) => Vec::new(),
		RequirementKind::Connected(a, b) => vec![*a, *b],
		RequirementKind::Chain(rooms) | RequirementKind::Loop(rooms) => rooms.clone(),
		RequirementKind::Direction { from, to, .. } => vec![*from, *to],
		RequirementKind::MinimumDistance { a, b, .. } => vec![*a, *b],
		RequirementKind::Approach { .. } | RequirementKind::Separation { .. } => Vec::new(),
	}
}

/// Rooms a requirement refers to, through its parent for a child.
pub fn requirement_rooms_in(requirements: &[Requirement], index: usize) -> Vec<RoomId> {
	match requirements[index].parent {
		Some(parent) if parent < requirements.len() && parent != index => requirement_rooms(&requirements[parent].kind),
		_ => requirement_rooms(&requirements[index].kind),
	}
}

/// Short human-readable form, for logs and drawings.
pub fn describe(requirement: &Requirement) -> String {
	let kind = describe_kind(&requirement.kind);
	match requirement.parent {
		Some(parent) => format!("{kind}, refines [{parent}] (p {})", requirement.priority),
		None => format!("{kind} (p {})", requirement.priority),
	}
}

pub fn describe_kind(kind: &RequirementKind) -> String {
	match kind {
		RequirementKind::RoomCount(n) => format!("{n} rooms"),
		RequirementKind::Depth(n) => format!("depth {n}"),
		RequirementKind::Connected(a, b) => format!("{a}–{b} connected"),
		RequirementKind::Chain(rooms) => format!("chain {}", join(rooms, "–")),
		RequirementKind::Loop(rooms) => format!("loop {}", join(rooms, "–")),
		RequirementKind::Direction { from, to, angle, tolerance } => {
			format!("{to} at {:.0}° from {from} ±{:.0}°", angle.to_degrees(), tolerance.to_degrees())
		}
		RequirementKind::MinimumDistance { a, b, min } => format!("{a}–{b} at least {min} m apart"),
		RequirementKind::Approach { min_angle, max_angle } => format!("arrival {:.0}–{:.0}°", min_angle.to_degrees(), max_angle.to_degrees()),
		RequirementKind::Separation { reference, subject, angle } => format!("node {subject}'s subtree beyond node {reference}'s at {:.0}°", angle.to_degrees()),
	}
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

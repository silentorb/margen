//! Designs (`docs/rsp.md`, Designs): what a world is asked to be, as prioritized requirements,
//! and how layout arranges the design's rooms before it zooms into them.
//!
//! Requirements enter strongest first ([`DesignModel::enter`]). One that can't hold beside those
//! already in force gives way; every other one is fulfilled. What they leave open is decided from
//! the seed ([`arrange`]): free directions, and connections joining rooms that nothing joins.
//!
//! **The arrangement is built by construction**, by these rules:
//! - The rooms that loops join (a biconnected block, a **loop group**) form one convex shape: its
//!   outer loop round the outside, and each side that two of its loops share as a chord across it.
//!   Each loop is a regular polygon with sides of one length, so a loop of four is a square.
//! - Every other connection is a **branch**.
//! - At every room, connections leave at least [`MIN_CONNECTION_ANGLE`] apart: each loop group at
//!   the room is a corner of that shape, each branch one direction.
//! - Rooms hang from the **centre** as a tree of loop groups and branches. Each room with
//!   something hanging from it is a **design region**: the room in the middle, and as its members
//!   the rooms of its branches and of its loop groups (or their own design regions), placed as the
//!   arrangement draws them.
//!
//! Everything is decided as directions at rooms: which way each branch leaves, and how each loop
//! group is turned. A direction requirement fixes one. Each room works out, from what hangs from
//! it, which directions its own connection to its parent may still take ([`Arcs`]), and the
//! arrangement then chooses from the centre outwards within them, so every choice fits.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::{PI, TAU};

use margen_rsp::{RspPoint, unit_point};
use mythic_dice::Dice;

use crate::arcs::{angle_between, norm, Arcs, ANGLE_EPS};
use crate::reach::RspArm;

/// A design room. Its node is `RspNodeId(room)`.
pub type RspRoom = u32;

/// The least angle between two connections leaving a room (60°).
pub const MIN_CONNECTION_ANGLE: f64 = PI / 3.0;

/// The most rooms a design may have.
pub const MAX_DESIGN_ROOMS: usize = 1024;

const GAP: f64 = MIN_CONNECTION_ANGLE;

/// What a design asks for.
#[derive(Clone, Debug, PartialEq)]
pub enum RspRequirementKind {
	/// The design has this many rooms. Rooms that other requirements name exist without it.
	Rooms(usize),
	/// The two rooms are connected.
	Connected(RspRoom, RspRoom),
	/// The connection from `from` to `to` leads in direction `angle` (radians, 0 = +x,
	/// counter-clockwise).
	Direction { from: RspRoom, to: RspRoom, angle: f64 },
	/// The room reaches `length` gaps beyond its point toward `toward` (`docs/rsp.md`, Reach): along
	/// its connection to a room, or in a direction with no connection (a free arm), which keeps
	/// [`MIN_CONNECTION_ANGLE`] from its connections and other free arms.
	Reach { room: RspRoom, toward: RspReachToward, length: f64 },
}

/// Where a reach leads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RspReachToward {
	/// Along the connection to this room.
	Room(RspRoom),
	/// In this direction (radians, 0 = +x, counter-clockwise), where no connection leads.
	Angle(f64),
}

/// A requirement and its priority, from 0 to 1: the order requirements enter in, and which gives
/// way in a conflict.
#[derive(Clone, Debug, PartialEq)]
pub struct RspRequirement {
	pub kind: RspRequirementKind,
	pub priority: f32,
}

/// A design: its requirements, and how many times each room subdivides.
#[derive(Clone, Debug, PartialEq)]
pub struct RspDesign {
	pub requirements: Vec<RspRequirement>,
	pub depth: i32,
}

impl RspDesign {
	pub fn new(depth: i32) -> Self {
		Self { requirements: Vec::new(), depth }
	}

	pub fn with(mut self, kind: RspRequirementKind, priority: f32) -> Self {
		self.requirements.push(RspRequirement { kind, priority });
		self
	}

	pub fn rooms(self, count: usize, priority: f32) -> Self {
		self.with(RspRequirementKind::Rooms(count), priority)
	}

	pub fn connect(self, a: RspRoom, b: RspRoom, priority: f32) -> Self {
		self.with(RspRequirementKind::Connected(a, b), priority)
	}

	/// Each consecutive pair connected.
	pub fn chain(self, rooms: &[RspRoom], priority: f32) -> Self {
		rooms.windows(2).fold(self, |design, pair| design.connect(pair[0], pair[1], priority))
	}

	/// Each consecutive pair connected, and the last to the first.
	pub fn cycle(self, rooms: &[RspRoom], priority: f32) -> Self {
		let design = self.chain(rooms, priority);
		match (rooms.first(), rooms.last()) {
			(Some(first), Some(last)) if rooms.len() > 2 => design.connect(*last, *first, priority),
			_ => design,
		}
	}

	pub fn direction(self, from: RspRoom, to: RspRoom, angle: f64, priority: f32) -> Self {
		self.with(RspRequirementKind::Direction { from, to, angle }, priority)
	}

	/// `room` reaches `length` gaps along its connection to `to`.
	pub fn reach_to(self, room: RspRoom, to: RspRoom, length: f64, priority: f32) -> Self {
		self.with(RspRequirementKind::Reach { room, toward: RspReachToward::Room(to), length }, priority)
	}

	/// `room` reaches `length` gaps in direction `angle`, where no connection leads.
	pub fn reach_at(self, room: RspRoom, angle: f64, length: f64, priority: f32) -> Self {
		self.with(RspRequirementKind::Reach { room, toward: RspReachToward::Angle(angle), length }, priority)
	}
}

/// One room at `depth`.
pub fn single_node_design(depth: i32) -> RspDesign {
	RspDesign::new(depth).rooms(1, 1.0)
}

/// The start (room 0) and the end (room 1), the end east of the start.
pub fn start_end_design(depth: i32) -> RspDesign {
	RspDesign::new(depth).connect(0, 1, 1.0).direction(0, 1, 0.0, 1.0)
}

/// The sample designs hosts offer, by index: their names.
pub const SAMPLE_DESIGNS: [&str; 7] = ["single", "start_end", "branching", "loop", "loops", "conflict", "sizes"];

/// Sample design `index` of [`SAMPLE_DESIGNS`] at `depth`, if there is one:
/// - `single`: one room.
/// - `start_end`: the start (room 0) and the end (room 1), the end east of the start.
/// - `branching`: a main route east, 0 to 3, with side branches of lower priority.
/// - `loop`: an entrance from the west into a ring of five rooms, with two branches off it.
/// - `loops`: two squares sharing a side (rooms 0 to 5), a triangle at room 5, and an entrance.
/// - `conflict`: the start and the end, with a weaker requirement that the end lie west and
///   another that there be one room; both give way.
/// - `sizes`: room 0 with rooms 1 east, 2 north and 3 west, asking for reach: room 1 a long hall
///   from room 0 eastward, room 2 deep to the north, and room 0 further toward room 3 than
///   toward the others.
pub fn sample_design(index: u32, depth: i32) -> Option<RspDesign> {
	let design = RspDesign::new(depth);
	Some(match index {
		0 => single_node_design(depth),
		1 => start_end_design(depth),
		2 => design
			.chain(&[0, 1, 2, 3], 1.0)
			.direction(0, 1, 0.0, 1.0)
			.direction(2, 3, 0.0, 0.8)
			.connect(1, 4, 0.6)
			.connect(2, 5, 0.6)
			.connect(5, 6, 0.5),
		3 => design.connect(5, 0, 1.0).direction(5, 0, 0.0, 1.0).cycle(&[0, 1, 2, 3, 4], 0.9).connect(2, 6, 0.6).connect(3, 7, 0.5),
		4 => design
			.connect(8, 0, 1.0)
			.direction(8, 0, 0.0, 1.0)
			.cycle(&[0, 1, 4, 3], 0.9)
			.cycle(&[1, 2, 5, 4], 0.9)
			.cycle(&[5, 6, 7], 0.7),
		5 => start_end_design(depth).direction(0, 1, PI, 0.5).rooms(1, 0.4),
		6 => design
			.connect(0, 1, 1.0)
			.direction(0, 1, 0.0, 1.0)
			.connect(0, 2, 1.0)
			.direction(0, 2, PI / 2.0, 1.0)
			.connect(0, 3, 0.9)
			.direction(0, 3, PI, 0.9)
			.reach_to(1, 0, 1.5, 0.8)
			.reach_at(1, 0.0, 1.5, 0.8)
			.reach_at(2, PI / 2.0, 3.0, 0.8)
			.reach_to(0, 3, 2.5, 0.7),
		_ => return None,
	})
}

/// Every sample design at `depth`, in the order of [`SAMPLE_DESIGNS`].
pub fn sample_designs(depth: i32) -> Vec<RspDesign> {
	(0..SAMPLE_DESIGNS.len() as u32).filter_map(|index| sample_design(index, depth)).collect()
}

/// The requirements in force, as a design.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct DesignModel {
	/// The required room count and its priority.
	count: Option<(usize, f32)>,
	/// Connections in the order they came into force, with their priority.
	connections: Vec<(RspRoom, RspRoom, f32)>,
	/// The direction of each connection that has one, from its first room to its second.
	directions: BTreeMap<usize, f64>,
	/// Rooms in the order requirements named them.
	order: Vec<RspRoom>,
	/// Each named room's priority: the highest of the requirements naming it.
	priorities: BTreeMap<RspRoom, f32>,
	/// Each room's reaches along its connections (by connection) and in free directions.
	reach_along: BTreeMap<(RspRoom, usize), f64>,
	free_arms: BTreeMap<RspRoom, Vec<(f64, f64)>>,
}

impl DesignModel {
	pub(crate) fn room_count(&self) -> usize {
		let named = self.order.iter().map(|r| *r as usize + 1).max().unwrap_or(0);
		self.count.map_or(0, |(n, _)| n).max(named).max(1)
	}

	/// A room's priority: the highest of the requirements naming it; a room only counted has the
	/// count's.
	pub(crate) fn priority(&self, room: RspRoom) -> f32 {
		self.priorities.get(&room).copied().unwrap_or_else(|| self.count.map_or(1.0, |(_, p)| p))
	}

	fn connection(&self, a: RspRoom, b: RspRoom) -> Option<usize> {
		self.connections.iter().position(|(x, y, _)| (*x, *y) == (a, b) || (*x, *y) == (b, a))
	}

	fn name(&mut self, room: RspRoom, priority: f32) {
		if !self.order.contains(&room) {
			self.order.push(room);
		}
		let p = self.priorities.entry(room).or_insert(priority);
		*p = p.max(priority);
	}

	fn check_room(&self, room: RspRoom) -> Result<(), String> {
		if room as usize >= MAX_DESIGN_ROOMS {
			return Err(format!("room {room} is beyond the {MAX_DESIGN_ROOMS} rooms a design may have"));
		}
		match self.count {
			Some((n, _)) if room as usize >= n => Err(format!("room {room} exceeds the required {n} rooms")),
			_ => Ok(()),
		}
	}

	/// The design with `kind` in force too, or the conflict that keeps it out.
	pub(crate) fn enter(&self, kind: &RspRequirementKind, priority: f32) -> Result<Self, String> {
		let mut next = self.clone();
		match *kind {
			RspRequirementKind::Rooms(n) => {
				if n == 0 {
					return Err("a design has at least one room".into());
				}
				if n > MAX_DESIGN_ROOMS {
					return Err(format!("a design has at most {MAX_DESIGN_ROOMS} rooms"));
				}
				if let Some((m, _)) = self.count {
					return if m == n { Ok(next) } else { Err(format!("{m} rooms are already required")) };
				}
				if let Some(room) = self.order.iter().find(|r| **r as usize >= n) {
					return Err(format!("room {room} is already required"));
				}
				next.count = Some((n, priority));
				return Ok(next);
			}
			RspRequirementKind::Connected(a, b) => {
				self.check_room(a)?;
				self.check_room(b)?;
				if a == b {
					return Err(format!("room {a} can't connect to itself"));
				}
				next.name(a, priority);
				next.name(b, priority);
				if self.connection(a, b).is_some() {
					return Ok(next);
				}
				next.connections.push((a, b, priority));
			}
			RspRequirementKind::Direction { from, to, angle } => {
				if !angle.is_finite() {
					return Err("a direction is a finite angle".into());
				}
				self.check_room(from)?;
				self.check_room(to)?;
				let Some(c) = self.connection(from, to).filter(|_| from != to) else {
					return Err(format!("rooms {from} and {to} aren't connected"));
				};
				let along = if self.connections[c].0 == from { angle } else { angle + PI };
				next.name(from, priority);
				next.name(to, priority);
				if let Some(existing) = self.directions.get(&c) {
					return if angle_between(*existing, along) <= 1e-6 {
						Ok(next)
					} else {
						Err(format!("a stronger requirement already sets the {from}–{to} direction"))
					};
				}
				next.directions.insert(c, norm(along));
			}
			RspRequirementKind::Reach { room, toward, length } => {
				if !(length.is_finite() && length > 0.0) {
					return Err("a reach is a positive length".into());
				}
				self.check_room(room)?;
				next.name(room, priority);
				match toward {
					RspReachToward::Room(to) => {
						self.check_room(to)?;
						let Some(c) = self.connection(room, to).filter(|_| room != to) else {
							return Err(format!("rooms {room} and {to} aren't connected"));
						};
						if let Some(existing) = self.reach_along.get(&(room, c)) {
							return if (existing - length).abs() <= 1e-9 {
								Ok(next)
							} else {
								Err(format!("a stronger requirement already sets room {room}'s reach toward room {to}"))
							};
						}
						next.reach_along.insert((room, c), length);
						return Ok(next);
					}
					RspReachToward::Angle(angle) => {
						if !angle.is_finite() {
							return Err("a direction is a finite angle".into());
						}
						next.free_arms.entry(room).or_default().push((norm(angle), length));
					}
				}
			}
		}
		Structure::build(&next)?.fits()?;
		Ok(next)
	}
}

/// The design's connections as loop groups and branches.
struct Structure<'a> {
	model: &'a DesignModel,
	rooms: usize,
	/// Each room's connections: the other room and the connection.
	adjacency: Vec<Vec<(RspRoom, usize)>>,
	blocks: Vec<Block>,
	/// The loop group of each connection (`None`: a branch).
	block_of: Vec<Option<usize>>,
}

/// A loop group, drawn as one convex shape with sides of length 1.
struct Block {
	rooms: Vec<RspRoom>,
	connections: Vec<usize>,
	/// Its outer loop, in order round the shape (counter-clockwise when not mirrored).
	outer: Vec<RspRoom>,
	/// Where each room sits in the shape, not mirrored.
	positions: BTreeMap<RspRoom, RspPoint>,
	/// The shape's corner at each room.
	corners: BTreeMap<RspRoom, f64>,
	/// The turn and mirroring its directions fix, if any.
	pin: Option<(f64, bool)>,
}

impl Block {
	fn position(&self, room: RspRoom, mirror: bool) -> RspPoint {
		let p = self.positions[&room];
		if mirror { RspPoint::new(p.x, -p.y) } else { p }
	}

	/// Where the shape's corner at `room` starts: the direction of one of its outer sides there,
	/// the corner sweeping counter-clockwise to the other.
	fn corner_start(&self, room: RspRoom, mirror: bool) -> f64 {
		let k = self.outer.len();
		let i = self.outer.iter().position(|r| *r == room).expect("room of the block");
		let at = self.position(room, mirror);
		let direction = |other: RspRoom| {
			let d = self.position(other, mirror) - at;
			d.y.atan2(d.x)
		};
		let (next, previous) = (direction(self.outer[(i + 1) % k]), direction(self.outer[(i + k - 1) % k]));
		if (norm(previous - next) - self.corners[&room]).abs() < 1e-6 { norm(next) } else { norm(previous) }
	}

	fn direction(&self, from: RspRoom, to: RspRoom, mirror: bool) -> f64 {
		let d = self.position(to, mirror) - self.position(from, mirror);
		d.y.atan2(d.x)
	}
}

fn rooms_list(rooms: &[RspRoom]) -> String {
	rooms.iter().map(|r| r.to_string()).collect::<Vec<_>>().join(", ")
}

impl<'a> Structure<'a> {
	fn build(model: &'a DesignModel) -> Result<Self, String> {
		let rooms = model.room_count();
		let mut adjacency = vec![Vec::new(); rooms];
		for (c, (a, b, _)) in model.connections.iter().enumerate() {
			adjacency[*a as usize].push((*b, c));
			adjacency[*b as usize].push((*a, c));
		}
		for list in &mut adjacency {
			list.sort();
		}
		let mut structure = Structure { model, rooms, adjacency, blocks: Vec::new(), block_of: vec![None; model.connections.len()] };
		for component in structure.biconnected() {
			if component.len() < 2 {
				continue;
			}
			let block = structure.block(component)?;
			for c in &block.connections {
				structure.block_of[*c] = Some(structure.blocks.len());
			}
			structure.blocks.push(block);
		}
		Ok(structure)
	}

	fn ends(&self, c: usize) -> (RspRoom, RspRoom) {
		let (a, b, _) = self.model.connections[c];
		(a, b)
	}

	/// The connections of each biconnected block (one connection: a branch).
	fn biconnected(&self) -> Vec<Vec<usize>> {
		struct Search<'s> {
			adjacency: &'s [Vec<(RspRoom, usize)>],
			discovered: Vec<Option<usize>>,
			low: Vec<usize>,
			time: usize,
			stack: Vec<usize>,
			out: Vec<Vec<usize>>,
		}
		fn visit(s: &mut Search, u: usize, parent: Option<usize>) {
			s.discovered[u] = Some(s.time);
			s.low[u] = s.time;
			s.time += 1;
			for &(v, c) in s.adjacency[u].iter() {
				let v = v as usize;
				if Some(c) == parent {
					continue;
				}
				match s.discovered[v] {
					None => {
						s.stack.push(c);
						visit(s, v, Some(c));
						s.low[u] = s.low[u].min(s.low[v]);
						if s.low[v] >= s.discovered[u].expect("visited") {
							let mut component = Vec::new();
							while let Some(top) = s.stack.pop() {
								component.push(top);
								if top == c {
									break;
								}
							}
							component.sort();
							s.out.push(component);
						}
					}
					Some(d) if d < s.discovered[u].expect("visited") => {
						s.stack.push(c);
						s.low[u] = s.low[u].min(d);
					}
					_ => {}
				}
			}
		}
		let mut search = Search { adjacency: &self.adjacency, discovered: vec![None; self.rooms], low: vec![0; self.rooms], time: 0, stack: Vec::new(), out: Vec::new() };
		for u in 0..self.rooms {
			if search.discovered[u].is_none() {
				visit(&mut search, u, None);
			}
		}
		search.out
	}

	/// A loop group's shape, or why it has none: its loops must form one convex shape.
	fn block(&self, connections: Vec<usize>) -> Result<Block, String> {
		let mut rooms: Vec<RspRoom> = connections.iter().flat_map(|c| {
			let (a, b) = self.ends(*c);
			[a, b]
		}).collect();
		rooms.sort();
		rooms.dedup();
		let not_convex = || format!("the loops through rooms {} can't be drawn as one convex shape", rooms_list(&rooms));
		let neighbours = |room: RspRoom| -> Vec<(RspRoom, usize)> {
			connections.iter().filter_map(|c| {
				let (a, b) = self.ends(*c);
				if a == room { Some((b, *c)) } else if b == room { Some((a, *c)) } else { None }
			}).collect()
		};
		// A side of the outer loop leaves the rest joined when its two rooms are taken away; a
		// chord doesn't.
		let joined_without = |x: RspRoom, y: RspRoom| {
			let rest: Vec<RspRoom> = rooms.iter().copied().filter(|r| *r != x && *r != y).collect();
			let Some(first) = rest.first() else { return true };
			let mut seen = BTreeSet::from([*first]);
			let mut stack = vec![*first];
			while let Some(r) = stack.pop() {
				for (n, _) in neighbours(r) {
					if n != x && n != y && seen.insert(n) {
						stack.push(n);
					}
				}
			}
			seen.len() == rest.len()
		};
		let outer_connections: BTreeSet<usize> = connections.iter().copied().filter(|c| {
			let (a, b) = self.ends(*c);
			joined_without(a, b)
		}).collect();
		let outer_of = |room: RspRoom| -> Vec<RspRoom> { neighbours(room).into_iter().filter(|(_, c)| outer_connections.contains(c)).map(|(n, _)| n).collect() };
		if rooms.iter().any(|r| outer_of(*r).len() != 2) {
			return Err(not_convex());
		}
		let mut outer = vec![rooms[0]];
		let mut next = *outer_of(rooms[0]).iter().min().expect("two outer sides");
		while next != rooms[0] {
			if outer.len() > rooms.len() {
				return Err(not_convex());
			}
			let previous = *outer.last().expect("non-empty");
			outer.push(next);
			next = *outer_of(next).iter().find(|n| **n != previous).expect("two outer sides");
		}
		if outer.len() != rooms.len() {
			return Err(not_convex());
		}
		let k = outer.len();
		let at: BTreeMap<RspRoom, usize> = outer.iter().enumerate().map(|(i, r)| (*r, i)).collect();
		let chords: Vec<(usize, usize)> = connections.iter().filter(|c| !outer_connections.contains(c)).map(|c| {
			let (a, b) = self.ends(*c);
			(at[&a].min(at[&b]), at[&a].max(at[&b]))
		}).collect();
		for (i, (a, b)) in chords.iter().enumerate() {
			for (c, d) in &chords[i + 1..] {
				if (a < c && c < b && b < d) || (c < a && a < d && d < b) {
					return Err(not_convex());
				}
			}
		}

		// Faces: with the outer loop counter-clockwise, each room's neighbours lie in the order of
		// the outer loop from it, and a face continues at each room with the neighbour before the
		// one it came from.
		let sorted: BTreeMap<RspRoom, Vec<RspRoom>> = rooms.iter().map(|r| {
			let mut list: Vec<RspRoom> = neighbours(*r).into_iter().map(|(n, _)| n).collect();
			list.sort_by_key(|n| (at[n] + k - at[r]) % k);
			(*r, list)
		}).collect();
		let mut used: BTreeSet<(RspRoom, RspRoom)> = BTreeSet::new();
		let mut faces: Vec<Vec<RspRoom>> = Vec::new();
		let half_edges: Vec<(RspRoom, RspRoom)> = rooms.iter().flat_map(|r| sorted[r].iter().map(move |n| (*r, *n))).collect();
		for start in half_edges {
			if used.contains(&start) {
				continue;
			}
			let mut face = Vec::new();
			let (mut u, mut v) = start;
			while used.insert((u, v)) {
				face.push(u);
				let list = &sorted[&v];
				let i = list.iter().position(|n| *n == u).expect("neighbour");
				let w = list[(i + list.len() - 1) % list.len()];
				(u, v) = (v, w);
				if face.len() > 2 * rooms.len() + 2 {
					return Err(not_convex());
				}
			}
			// The outer face runs backwards round the outer loop.
			let outer_face = face.len() == k && face.len() >= 2 && at[&face[1]] == (at[&face[0]] + k - 1) % k;
			if !outer_face {
				faces.push(face);
			}
		}

		// Each face a regular polygon with sides of length 1, placed from one already placed
		// across the side they share.
		let mut positions: BTreeMap<RspRoom, RspPoint> = BTreeMap::new();
		let mut placed = vec![false; faces.len()];
		let first = faces.iter().position(|f| f.windows(2).any(|w| (w[0], w[1]) == (outer[0], outer[1])) || (f.last() == Some(&outer[0]) && f.first() == Some(&outer[1]))).unwrap_or(0);
		let walk = |face: &[RspRoom], from: usize, positions: &mut BTreeMap<RspRoom, RspPoint>| {
			let m = face.len();
			for step in 2..m {
				let (a, b) = (face[(from + step - 2) % m], face[(from + step - 1) % m]);
				let d = positions[&b] - positions[&a];
				let p = positions[&b] + unit_point(d.y.atan2(d.x) + TAU / m as f64);
				positions.entry(face[(from + step) % m]).or_insert(p);
			}
		};
		positions.insert(faces[first][0], RspPoint::new(0.0, 0.0));
		positions.insert(faces[first][1], RspPoint::new(1.0, 0.0));
		walk(&faces[first], 0, &mut positions);
		placed[first] = true;
		let mut queue = vec![first];
		while let Some(f) = queue.pop() {
			let face = faces[f].clone();
			for i in 0..face.len() {
				let (a, b) = (face[i], face[(i + 1) % face.len()]);
				for g in 0..faces.len() {
					if placed[g] {
						continue;
					}
					let other = &faces[g];
					if let Some(j) = (0..other.len()).find(|j| (other[*j], other[(j + 1) % other.len()]) == (b, a)) {
						walk(other, j, &mut positions);
						placed[g] = true;
						queue.push(g);
					}
				}
			}
		}
		if placed.iter().any(|p| !p) || positions.len() != rooms.len() {
			return Err(not_convex());
		}
		let mut corners: BTreeMap<RspRoom, f64> = rooms.iter().map(|r| (*r, 0.0)).collect();
		for face in &faces {
			let m = face.len() as f64;
			for r in face {
				*corners.get_mut(r).expect("room of the block") += (m - 2.0) * PI / m;
			}
		}
		if let Some((room, _)) = corners.iter().find(|(_, corner)| **corner > PI + 1e-9) {
			return Err(format!("the loops sharing room {room} add up to more than 180° there, so their shape isn't convex"));
		}
		let mut block = Block { rooms: rooms.clone(), connections, outer, positions, corners, pin: None };

		// Directions on its connections turn (and perhaps mirror) the whole shape.
		let pins: Vec<(RspRoom, RspRoom, f64)> = block.connections.iter().filter_map(|c| {
			let (a, b) = self.ends(*c);
			self.model.directions.get(c).map(|angle| (a, b, *angle))
		}).collect();
		if let Some(&(a, b, angle)) = pins.first() {
			let pin = [false, true].into_iter().find_map(|mirror| {
				let turn = norm(angle - block.direction(a, b, mirror));
				pins.iter().all(|(x, y, theta)| angle_between(*theta, turn + block.direction(*x, *y, mirror)) <= 1e-6).then_some((turn, mirror))
			});
			match pin {
				Some(pin) => block.pin = Some(pin),
				None => return Err(format!("the directions around the loops through rooms {} don't fit their shape", rooms_list(&rooms))),
			}
		}
		Ok(block)
	}

	/// The direction of connection `c` leaving `room`, if a requirement sets it.
	fn pin_at(&self, room: RspRoom, c: usize) -> Option<f64> {
		self.model.directions.get(&c).map(|angle| if self.ends(c).0 == room { *angle } else { norm(angle + PI) })
	}

	/// Whether the design in force can be arranged: every room's connections fit round it, and
	/// every room not yet joined to the centre can be.
	fn fits(&self) -> Result<(), String> {
		let rooted = Rooted::new(self);
		for (k, root) in rooted.roots.iter().enumerate() {
			let rooms: Vec<RspRoom> = rooted.order.iter().copied().filter(|r| rooted.root_of[*r as usize] == *root).collect();
			let allowed = rooted.allowed(self, &rooms);
			let ok = if k == 0 { rooted.root_fits(self, *root, &allowed) } else { !allowed[*root as usize].is_empty() };
			if !ok {
				let blocked = rooms.iter().copied().find(|r| allowed[*r as usize].is_empty()).unwrap_or(*root);
				return Err(format!("the connections at room {blocked} no longer fit round it, at least 60° apart"));
			}
		}
		Ok(())
	}
}

/// Something at a room: a branch leaving it, or a loop group it is part of.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Item {
	Branch { connection: usize, to: RspRoom },
	Block(usize),
}

/// The rooms as trees hanging from their roots: the centre first, then a root for each part of
/// the design nothing joins to it yet.
struct Rooted {
	roots: Vec<RspRoom>,
	/// Rooms in the order visited: parents before what hangs from them.
	order: Vec<RspRoom>,
	root_of: Vec<RspRoom>,
	parent: Vec<Option<Item>>,
	children: Vec<Vec<Item>>,
	/// The room each loop group hangs from.
	block_root: BTreeMap<usize, RspRoom>,
}

/// How wide an item is at a room.
fn width(structure: &Structure, room: RspRoom, item: Item) -> f64 {
	match item {
		Item::Branch { .. } => 0.0,
		Item::Block(b) => structure.blocks[b].corners[&room],
	}
}

fn mirror_of(block: &Block) -> bool {
	block.pin.is_some_and(|(_, mirror)| mirror)
}

impl Rooted {
	fn new(structure: &Structure) -> Self {
		let n = structure.rooms;
		let mut rooted = Rooted { roots: Vec::new(), order: Vec::new(), root_of: vec![0; n], parent: vec![None; n], children: vec![Vec::new(); n], block_root: BTreeMap::new() };
		let mut seen = vec![false; n];
		let mut entered = vec![false; structure.blocks.len()];
		let candidates: Vec<RspRoom> = structure.model.order.iter().copied().chain(0..n as RspRoom).collect();
		for root in candidates {
			if seen[root as usize] {
				continue;
			}
			rooted.roots.push(root);
			seen[root as usize] = true;
			let mut stack = vec![root];
			while let Some(u) = stack.pop() {
				rooted.order.push(u);
				rooted.root_of[u as usize] = root;
				let mut pushed = Vec::new();
				for &(v, c) in &structure.adjacency[u as usize] {
					match structure.block_of[c] {
						None => {
							if !seen[v as usize] {
								seen[v as usize] = true;
								rooted.children[u as usize].push(Item::Branch { connection: c, to: v });
								rooted.parent[v as usize] = Some(Item::Branch { connection: c, to: u });
								pushed.push(v);
							}
						}
						Some(b) => {
							if !entered[b] {
								entered[b] = true;
								rooted.children[u as usize].push(Item::Block(b));
								rooted.block_root.insert(b, u);
								for w in &structure.blocks[b].outer {
									if *w != u && !seen[*w as usize] {
										seen[*w as usize] = true;
										rooted.parent[*w as usize] = Some(Item::Block(b));
										pushed.push(*w);
									}
								}
							}
						}
					}
				}
				stack.extend(pushed.into_iter().rev());
			}
		}
		rooted
	}

	/// For each of `rooms` (one tree, parents first), the directions where its parent item may start:
	/// what hangs from it still fits round it then.
	fn allowed(&self, structure: &Structure, rooms: &[RspRoom]) -> Vec<Arcs> {
		let mut allowed = vec![Arcs::full(); structure.rooms];
		for &u in rooms.iter().rev() {
			let slots = self.slots(structure, u, &allowed);
			let parent_width = self.parent[u as usize].map_or(0.0, |item| width(structure, u, item));
			allowed[u as usize] = allowed_parent(parent_width, &slots);
		}
		allowed
	}

	/// The items hanging from `u`, each with its width and the directions it may start at.
	fn slots(&self, structure: &Structure, u: RspRoom, allowed: &[Arcs]) -> Vec<Slot> {
		self.children[u as usize]
			.iter()
			.map(|item| {
				let set = match *item {
					Item::Branch { connection, to } => {
						let set = allowed[to as usize].shift(-PI);
						match structure.pin_at(u, connection) {
							Some(angle) => set.intersect(&Arcs::point(angle)),
							None => set,
						}
					}
					Item::Block(b) => {
						let block = &structure.blocks[b];
						let mirror = mirror_of(block);
						let mut turns = block.pin.map_or_else(Arcs::full, |(turn, _)| Arcs::point(turn));
						for w in block.rooms.iter().filter(|w| **w != u) {
							turns = turns.intersect(&allowed[*w as usize].shift(-block.corner_start(*w, mirror)));
						}
						turns.shift(block.corner_start(u, mirror))
					}
				};
				Slot { width: width(structure, u, *item), allowed: set }
			})
			// Free arms: fixed directions that take no width, after the items they keep clear of.
			.chain(structure.model.free_arms.get(&u).into_iter().flatten().map(|(angle, _)| Slot { width: 0.0, allowed: Arcs::point(*angle) }))
			.collect()
	}

	fn root_fits(&self, structure: &Structure, root: RspRoom, allowed: &[Arcs]) -> bool {
		let slots = self.slots(structure, root, allowed);
		slots.iter().all(|s| !s.allowed.is_empty()) && plan_room(None, &slots).is_some()
	}
}

/// An item hanging from a room, as the room places it.
#[derive(Clone, Debug)]
struct Slot {
	width: f64,
	allowed: Arcs,
}

/// Room left between two fixed items, for the items placed freely.
#[derive(Clone, Copy, Debug)]
struct Gap {
	/// Where the first item in it may start, and where the last may end.
	start: f64,
	end: f64,
}

impl Gap {
	/// What items in it may take up, each its width and the least angle before the next.
	fn capacity(&self) -> f64 {
		self.end - self.start + GAP
	}
}

/// The items with fewer directions open placed one by one, fewest first, each nearest the middle
/// of its widest stretch, clear of those placed. `None` if one has nowhere left.
fn place_fixed(slots: &[Slot]) -> Option<Vec<Option<f64>>> {
	let mut starts: Vec<Option<f64>> = vec![None; slots.len()];
	let mut restricted: Vec<usize> = (0..slots.len()).filter(|i| !slots[*i].allowed.is_full()).collect();
	restricted.sort_by(|a, b| slots[*a].allowed.measure().total_cmp(&slots[*b].allowed.measure()).then(a.cmp(b)));
	for i in restricted {
		let mut open = slots[i].allowed.clone();
		for (j, start) in starts.iter().enumerate() {
			if let Some(s) = start {
				let w = slots[i].width + slots[j].width + 2.0 * GAP;
				open = open.without(s - slots[i].width - GAP, w);
			}
		}
		let preferred = slots[i].allowed.middle()?;
		starts[i] = Some(open.nearest(preferred)?);
	}
	Some(starts)
}

/// The gaps between fixed items, in order round the room.
fn gaps(fixed: &[(f64, f64)]) -> Vec<Gap> {
	let mut sorted = fixed.to_vec();
	sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
	(0..sorted.len())
		.map(|k| {
			let (start, w) = sorted[k];
			let end = start + w;
			let next = if sorted.len() == 1 { start + TAU } else { sorted[(k + 1) % sorted.len()].0 };
			let space = if sorted.len() == 1 { TAU - w } else { norm(next - end) };
			Gap { start: end + GAP, end: end + space - GAP }
		})
		.collect()
}

/// The free items (widest first) shared out over the gaps, each to the one with most room left.
fn share_out(free: &[(usize, f64)], capacity: &mut [f64]) -> Option<Vec<Vec<usize>>> {
	let mut order = free.to_vec();
	order.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
	let mut assigned = vec![Vec::new(); capacity.len()];
	for (i, w) in order {
		let g = (0..capacity.len()).reduce(|best, g| if capacity[g] > capacity[best] + ANGLE_EPS { g } else { best })?;
		if capacity[g] < w + GAP - ANGLE_EPS {
			return None;
		}
		capacity[g] -= w + GAP;
		assigned[g].push(i);
	}
	Some(assigned)
}

/// How a room places its items around the gap its parent item takes (if any).
struct RoomPlan {
	gaps: Vec<Gap>,
	/// For each gap the free items in it, with the gap the parent item takes and the arcs it may
	/// start in there: first, then with the free items before it.
	assigned: Vec<Vec<usize>>,
	parent: Option<(usize, Arcs, Arcs)>,
}

/// The free items, each with its width.
fn free_items(slots: &[Slot], fixed: &[Option<f64>]) -> Vec<(usize, f64)> {
	(0..slots.len()).filter(|i| fixed[*i].is_none()).map(|i| (i, slots[i].width)).collect()
}

fn footprint(slots: &[Slot], items: &[usize]) -> f64 {
	items.iter().map(|i| slots[*i].width + GAP).sum()
}

/// A room's plan with its parent item in gap `g` (or with no parent), when everything fits.
fn plan_room_in(parent_width: Option<f64>, slots: &[Slot], fixed: Vec<Option<f64>>, host: Option<usize>) -> Option<RoomPlan> {
	let placed: Vec<(f64, f64)> = fixed.iter().enumerate().filter_map(|(i, s)| s.map(|s| (s, slots[i].width))).collect();
	let gaps = gaps(&placed);
	let free = free_items(slots, &fixed);
	let mut capacity: Vec<f64> = gaps.iter().map(Gap::capacity).collect();
	if let (Some(w), Some(g)) = (parent_width, host) {
		if capacity[g] < w + GAP - ANGLE_EPS {
			return None;
		}
		capacity[g] -= w + GAP;
	}
	let assigned = share_out(&free, &mut capacity)?;
	let parent = match (parent_width, host) {
		(Some(w), Some(g)) => {
			let gap = gaps[g];
			let taken = footprint(slots, &assigned[g]);
			let length = gap.end - gap.start - w - taken;
			Some((g, Arcs::arc(gap.start, length), Arcs::arc(gap.start + taken, length)))
		}
		_ => None,
	};
	Some(RoomPlan { gaps, assigned, parent })
}

/// A room with no fixed item: everything placed freely round it.
fn fits_round(parent_width: Option<f64>, slots: &[Slot]) -> bool {
	let items = slots.len() + usize::from(parent_width.is_some());
	let total = parent_width.map_or(0.0, |w| w + GAP) + slots.iter().map(|s| s.width + GAP).sum::<f64>();
	items < 2 || total <= TAU + ANGLE_EPS
}

/// Whether a room with no parent item fits everything hanging from it.
fn plan_room(parent_width: Option<f64>, slots: &[Slot]) -> Option<()> {
	let fixed = place_fixed(slots)?;
	if fixed.iter().all(Option::is_none) {
		return fits_round(parent_width, slots).then_some(());
	}
	plan_room_in(parent_width, slots, fixed, None).map(|_| ())
}

/// The directions a room's parent item may start at, `parent_width` wide, with everything
/// hanging from the room still fitting round it.
fn allowed_parent(parent_width: f64, slots: &[Slot]) -> Arcs {
	if slots.iter().any(|s| s.allowed.is_empty()) {
		return Arcs::empty();
	}
	let Some(fixed) = place_fixed(slots) else {
		return Arcs::empty();
	};
	if fixed.iter().all(Option::is_none) {
		return if fits_round(Some(parent_width), slots) { Arcs::full() } else { Arcs::empty() };
	}
	let count = fixed.iter().filter(|s| s.is_some()).count();
	let mut out = Arcs::empty();
	for g in 0..count {
		if let Some(RoomPlan { parent: Some((_, first, after)), .. }) = plan_room_in(Some(parent_width), slots, fixed.clone(), Some(g)) {
			out = out.union(&first).union(&after);
		}
	}
	out
}

/// Where each item hanging from a room starts, given where its parent item starts (if it has
/// one): fixed items where [`place_fixed`] puts them, free items spread evenly through their gaps
/// in an order from the seed.
fn place_room(parent: Option<(f64, f64)>, slots: &[Slot], dice: &mut Dice) -> Vec<f64> {
	let fixed = place_fixed(slots).expect("the room fits what hangs from it");
	let mut starts: Vec<f64> = fixed.iter().map(|s| s.unwrap_or(0.0)).collect();
	let free = free_items(slots, &fixed);
	let shuffled = |items: &[usize], dice: &mut Dice| {
		let mut left = items.to_vec();
		let mut out = Vec::new();
		while !left.is_empty() {
			out.push(dice.remove_from_vec(&mut left));
		}
		out
	};
	let spread = |from: f64, to: f64, items: &[usize], starts: &mut Vec<f64>| {
		let n = items.len() as f64;
		let taken: f64 = items.iter().map(|i| slots[*i].width).sum::<f64>() + GAP * (n - 1.0);
		let share = ((to - from) - taken).max(0.0) / (n + 1.0);
		let mut cursor = from + share;
		for i in items {
			starts[*i] = norm(cursor);
			cursor += slots[*i].width + GAP + share;
		}
	};
	if fixed.iter().all(Option::is_none) {
		let items: Vec<usize> = shuffled(&free.iter().map(|(i, _)| *i).collect::<Vec<_>>(), dice);
		if items.is_empty() {
			return starts;
		}
		match parent {
			Some((start, w)) => spread(start + w + GAP, start + TAU - GAP, &items, &mut starts),
			None => {
				let turn = f64::from(dice.get_float_range(0.0, 1.0)) * TAU;
				let total: f64 = items.iter().map(|i| slots[*i].width + GAP).sum();
				let share = (TAU - total).max(0.0) / items.len() as f64;
				let mut cursor = turn;
				for i in items {
					starts[i] = norm(cursor);
					cursor += slots[i].width + GAP + share;
				}
			}
		}
		return starts;
	}
	let count = fixed.iter().filter(|s| s.is_some()).count();
	let plan = match parent {
		Some((start, w)) => (0..count)
			.filter_map(|g| plan_room_in(Some(w), slots, fixed.clone(), Some(g)))
			.find(|plan| plan.parent.as_ref().is_some_and(|(_, first, after)| first.contains(start) || after.contains(start)))
			.expect("the parent item starts where the room allows"),
		None => plan_room_in(None, slots, fixed.clone(), None).expect("the room fits what hangs from it"),
	};
	for (g, items) in plan.assigned.iter().enumerate() {
		if items.is_empty() {
			continue;
		}
		let items = shuffled(items, dice);
		let gap = plan.gaps[g];
		let (from, to) = match (&plan.parent, parent) {
			(Some((host, first, _)), Some((start, w))) if *host == g => {
				let offset = norm(start - gap.start);
				let start = gap.start + offset;
				if first.contains(start) { (start + w + GAP, gap.end) } else { (gap.start, start - GAP) }
			}
			_ => (gap.start, gap.end),
		};
		spread(from, to, &items, &mut starts);
	}
	starts
}

/// A member of a design region: a design room, or another design region.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum RspGroupMember {
	Room(RspRoom),
	Group(usize),
}

/// A design region: a room and what hangs from it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RspDesignGroup {
	/// The room in its middle, at its anchor.
	pub room: RspRoom,
	/// The design region it is a member of (`None`: the centre's).
	pub parent: Option<usize>,
	/// Its members, the room first, each with its offset from the anchor (sides of length 1).
	pub members: Vec<(RspGroupMember, RspPoint)>,
	/// The connections leaving it: those of the room's parent item.
	pub exits: Vec<usize>,
}

/// A design connection as arranged: its reference, its subject, the direction from the one to the
/// other, and the design region whose members it joins.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RspArrangedConnection {
	pub reference: RspRoom,
	pub subject: RspRoom,
	pub angle: f64,
	pub group: usize,
	/// Added to join rooms nothing joined (not required).
	pub default: bool,
}

/// The design as arranged.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RspArrangement {
	pub rooms: usize,
	pub priorities: Vec<f32>,
	pub connections: Vec<RspArrangedConnection>,
	/// Parents before their members.
	pub groups: Vec<RspDesignGroup>,
	/// The design region each room is a direct member of (`None` for a lone room).
	pub room_group: Vec<Option<usize>>,
	/// The design region each room has in its middle, if anything hangs from it.
	pub own_group: Vec<Option<usize>>,
	/// Each room's arms: its reaches, `toward` naming the connection by index.
	pub arms: Vec<Vec<RspArm>>,
}

impl RspArrangement {
	/// The member of design region `g` that holds `room`: the room itself when it sits in `g`
	/// (or in its middle), or its own design region.
	pub(crate) fn member_holding(&self, g: usize, room: RspRoom) -> RspGroupMember {
		match self.own_group[room as usize] {
			Some(own) if own != g => RspGroupMember::Group(own),
			_ => RspGroupMember::Room(room),
		}
	}
}

/// Arrange the design in force: decide every free direction, join the rooms nothing joins, and
/// build the design regions.
pub(crate) fn arrange(model: &DesignModel, dice: &mut Dice) -> Result<RspArrangement, String> {
	let structure = Structure::build(model)?;
	let rooted = Rooted::new(&structure);
	let n = structure.rooms;
	// Directions decided: where each room's items start, and each loop group's turn.
	let mut starts: Vec<Vec<(Item, f64)>> = vec![Vec::new(); n];
	let mut turns: BTreeMap<usize, f64> = BTreeMap::new();
	let mut parent_start: Vec<Option<f64>> = vec![None; n];
	let mut joins: Vec<(RspRoom, RspRoom, f64)> = Vec::new();
	let mut arranged: Vec<RspRoom> = Vec::new();

	for (k, root) in rooted.roots.iter().enumerate() {
		let rooms: Vec<RspRoom> = rooted.order.iter().copied().filter(|r| rooted.root_of[*r as usize] == *root).collect();
		let allowed = rooted.allowed(&structure, &rooms);
		if k > 0 {
			// Join this part at its root to a room already arranged, in a direction free there and
			// one its root allows. The room furthest out in that direction always has it free.
			let wanted = allowed[*root as usize].shift(-PI);
			let mut options: Vec<(RspRoom, Arcs)> = Vec::new();
			for host in &arranged {
				let mut taken: Vec<(f64, f64)> = starts[*host as usize].iter().map(|(item, s)| (*s, width(&structure, *host, *item))).collect();
				if let (Some(start), Some(item)) = (parent_start[*host as usize], rooted.parent[*host as usize]) {
					taken.push((start, width(&structure, *host, item)));
				}
				taken.extend(joins.iter().filter(|(h, _, _)| h == host).map(|(_, _, angle)| (*angle, 0.0)));
				taken.extend(joins.iter().filter(|(_, r, _)| r == host).map(|(_, _, angle)| (norm(angle + PI), 0.0)));
				taken.extend(model.free_arms.get(host).into_iter().flatten().map(|(angle, _)| (*angle, 0.0)));
				let mut free = Arcs::full();
				for (s, w) in &taken {
					free = free.without(s - GAP, w + 2.0 * GAP);
				}
				let open = free.intersect(&wanted);
				if !open.is_empty() {
					options.push((*host, open));
				}
			}
			if options.is_empty() {
				return Err(format!("no room can join room {root}"));
			}
			let (host, open) = dice.from_slice(&options);
			let angle = open.sample(f64::from(dice.get_float_range(0.0, 1.0))).expect("not empty");
			joins.push((host, *root, angle));
			parent_start[*root as usize] = Some(norm(angle + PI));
		} else if !rooted.root_fits(&structure, *root, &allowed) {
			return Err(format!("the connections at room {root} don't fit round it"));
		}
		for &u in &rooms {
			let slots = rooted.slots(&structure, u, &allowed);
			let parent = match (parent_start[u as usize], rooted.parent[u as usize]) {
				(Some(start), Some(item)) => Some((start, width(&structure, u, item))),
				(Some(start), None) => Some((start, 0.0)),
				_ => None,
			};
			let placed = place_room(parent, &slots, dice);
			for (item, start) in rooted.children[u as usize].iter().zip(placed) {
				starts[u as usize].push((*item, start));
				match *item {
					Item::Branch { to, .. } => parent_start[to as usize] = Some(norm(start + PI)),
					Item::Block(b) => {
						let block = &structure.blocks[b];
						let mirror = mirror_of(block);
						let turn = norm(start - block.corner_start(u, mirror));
						turns.insert(b, turn);
						for w in block.rooms.iter().filter(|w| **w != u) {
							parent_start[*w as usize] = Some(norm(turn + block.corner_start(*w, mirror)));
						}
					}
				}
			}
			arranged.push(u);
		}
	}

	// Design regions: one for each room with something hanging from it, parents first.
	let hanging: Vec<bool> = (0..n).map(|u| !starts[u].is_empty() || joins.iter().any(|(host, _, _)| *host as usize == u)).collect();
	let mut own_group: Vec<Option<usize>> = vec![None; n];
	let mut hosts: Vec<RspRoom> = Vec::new();
	for u in &arranged {
		if hanging[*u as usize] {
			own_group[*u as usize] = Some(hosts.len());
			hosts.push(*u);
		}
	}
	let member_of = |r: RspRoom| own_group[r as usize].map_or(RspGroupMember::Room(r), RspGroupMember::Group);
	let origin = RspPoint::new(0.0, 0.0);
	let mut groups: Vec<RspDesignGroup> =
		hosts.iter().map(|u| RspDesignGroup { room: *u, parent: None, members: vec![(RspGroupMember::Room(*u), origin)], exits: Vec::new() }).collect();
	let mut room_group: Vec<Option<usize>> = own_group.clone();
	// Each room's offset from the anchor of the design region it hangs in.
	let mut offsets: BTreeMap<(usize, RspRoom), RspPoint> = BTreeMap::new();
	for (g, u) in hosts.iter().enumerate() {
		offsets.insert((g, *u), origin);
		let mut members: Vec<(RspRoom, RspPoint)> = Vec::new();
		for (item, start) in &starts[*u as usize] {
			match *item {
				Item::Branch { to, .. } => members.push((to, unit_point(*start))),
				Item::Block(b) => {
					let block = &structure.blocks[b];
					let mirror = mirror_of(block);
					let at = block.position(*u, mirror);
					let i = block.outer.iter().position(|r| r == u).expect("room of the block");
					for step in 1..block.outer.len() {
						let w = block.outer[(i + step) % block.outer.len()];
						members.push((w, rotate(block.position(w, mirror) - at, turns[&b])));
					}
				}
			}
		}
		members.extend(joins.iter().filter(|(host, _, _)| host == u).map(|(_, root, angle)| (*root, unit_point(*angle))));
		for (r, offset) in members {
			groups[g].members.push((member_of(r), offset));
			offsets.insert((g, r), offset);
			match own_group[r as usize] {
				Some(h) => groups[h].parent = Some(g),
				None => room_group[r as usize] = Some(g),
			}
		}
	}

	// Connections: those required, in the order they came into force, then the joins. Each runs
	// between two members of the design region of the room its branch or loop group hangs from.
	let mut connections: Vec<RspArrangedConnection> = Vec::new();
	let mut arrange_connection = |reference: RspRoom, subject: RspRoom, from: RspRoom, default: bool| {
		let g = own_group[from as usize].expect("a connection hangs from a design region");
		let d = offsets[&(g, subject)] - offsets[&(g, reference)];
		connections.push(RspArrangedConnection { reference, subject, angle: d.y.atan2(d.x), group: g, default });
	};
	for (c, (a, b, _)) in model.connections.iter().enumerate() {
		let from = match structure.block_of[c] {
			Some(block) => rooted.block_root[&block],
			None if rooted.parent[*b as usize] == Some(Item::Branch { connection: c, to: *a }) => *a,
			None => *b,
		};
		arrange_connection(*a, *b, from, false);
	}
	for (host, root, _) in &joins {
		arrange_connection(*host, *root, *host, true);
	}
	// Each design region's exits: the connections leaving its room for the region it hangs in.
	for (c, connection) in connections.iter().enumerate() {
		for room in [connection.reference, connection.subject] {
			if let Some(own) = own_group[room as usize].filter(|own| *own != connection.group) {
				groups[own].exits.push(c);
			}
		}
	}
	let priorities = (0..n as RspRoom).map(|r| model.priority(r)).collect();
	let mut arms: Vec<Vec<RspArm>> = vec![Vec::new(); n];
	for ((room, c), length) in &model.reach_along {
		let connection = &connections[*c];
		let angle = if connection.reference == *room { connection.angle } else { norm(connection.angle + PI) };
		arms[*room as usize].push(RspArm { angle, length: *length, toward: Some(*c) });
	}
	for (room, free) in &model.free_arms {
		arms[*room as usize].extend(free.iter().map(|(angle, length)| RspArm { angle: *angle, length: *length, toward: None }));
	}
	Ok(RspArrangement { rooms: n, priorities, connections, groups, room_group, own_group, arms })
}

fn rotate(p: RspPoint, angle: f64) -> RspPoint {
	let (s, c) = angle.sin_cos();
	RspPoint::new(p.x * c - p.y * s, p.x * s + p.y * c)
}

#[cfg(test)]
pub(crate) mod tests {
	use super::*;
	use crate::{
		resolve_layout, validate_clear_paths, validate_placement, validate_priorities, RspDistanceConfig, RspGraphSubdivisionConfig,
		RspLayoutDecisions, RspLayoutStatement, DEFAULT_LOOP_WEIGHT,
	};
	use crate::graph_subdivision::wrap_angle;

	fn lay_out(design: &RspDesign, seed: i32, config: &RspDistanceConfig) -> RspLayoutDecisions {
		resolve_layout(design, &mut Dice::new(seed), DEFAULT_LOOP_WEIGHT, &RspGraphSubdivisionConfig::default(), config)
			.unwrap_or_else(|e| panic!("{e:?}: seed {seed} {design:?}"))
	}

	/// The requirements in force, by index.
	fn in_force(layout: &RspLayoutDecisions) -> Vec<(usize, RspRequirement)> {
		layout
			.state
			.entered
			.iter()
			.filter(|e| e.conflict.is_none())
			.filter_map(|e| match &layout.state.statements[e.statement].requirement {
				RspLayoutStatement::Requirement(r) => Some((e.statement, r.clone())),
				_ => None,
			})
			.collect()
	}

	/// A complete, valid world in which every requirement in force holds.
	fn check(design: &RspDesign, seed: i32, config: &RspDistanceConfig) -> RspLayoutDecisions {
		let layout = lay_out(design, seed, config);
		let context = format!("seed {seed} {design:?}");
		let history = &layout.history;
		assert!(history.graphs.last().unwrap().nodes.values().all(|n| n.level == 0), "{context}");
		assert_eq!(validate_priorities(history), Ok(()), "{context}");
		assert_eq!(validate_placement(history, &layout.separations, &layout.placement, config), Ok(()), "{context}");
		if config.turns {
			assert_eq!(validate_clear_paths(history, &layout.placement, config), Ok(()), "{context}");
		}
		let arranged = &history.graphs[0];
		let between = |a: RspRoom, b: RspRoom| {
			arranged.constraints.iter().find_map(|c| match (c.reference.0, c.subject.0) {
				(x, y) if (x, y) == (a, b) => Some(f64::from(c.angle)),
				(x, y) if (x, y) == (b, a) => Some(f64::from(c.angle) + PI),
				_ => None,
			})
		};
		for (_, r) in in_force(&layout) {
			match r.kind {
				RspRequirementKind::Rooms(n) => assert_eq!(arranged.nodes.len(), n, "{context}"),
				RspRequirementKind::Connected(a, b) => assert!(between(a, b).is_some(), "{context}: {a}–{b}"),
				RspRequirementKind::Direction { from, to, angle } => {
					let actual = between(from, to).expect("connected");
					assert!(wrap_angle(actual - angle).abs() < 1e-5, "{context}: {from}→{to} at {actual}, not {angle}");
				}
				RspRequirementKind::Reach { room, toward, length } => {
					let angle = match toward {
						RspReachToward::Room(to) => between(room, to).expect("connected"),
						RspReachToward::Angle(angle) => angle,
					};
					let arms = layout.placement.arms(margen_rsp::RspNodeId(room));
					assert!(
						arms.iter().any(|arm| wrap_angle(arm.angle - angle).abs() < 1e-5 && arm.length >= length - 1e-9),
						"{context}: room {room} doesn't reach {length} at {angle}: {arms:?}"
					);
				}
			}
		}
		assert_eq!(layout.dropped.len(), design.requirements.len() - in_force(&layout).len(), "{context}");
		layout
	}

	#[test]
	fn sample_designs_lay_out() {
		let config = RspDistanceConfig::default();
		for index in 0..SAMPLE_DESIGNS.len() as u32 {
			for depth in 0..=3 {
				for seed in 0..12 {
					let design = sample_design(index, depth).unwrap();
					let layout = check(&design, seed, &config);
					let dropped = layout.dropped.len();
					assert_eq!(dropped, if SAMPLE_DESIGNS[index as usize] == "conflict" { 2 } else { 0 }, "{}", SAMPLE_DESIGNS[index as usize]);
				}
			}
		}
		assert_eq!(sample_design(SAMPLE_DESIGNS.len() as u32, 0), None);
	}

	/// The world as an SVG: every final edge, and every leaf coloured by the design room it lies in,
	/// with the design's connections drawn faintly between the rooms' anchors.
	fn svg(layout: &RspLayoutDecisions) -> String {
		let positions = &layout.placement.positions;
		let parents: BTreeMap<_, _> = layout.history.graphs.iter().flat_map(|g| g.nodes.values().map(|n| (n.id, n.parent))).collect();
		let room_of = |mut id: margen_rsp::RspNodeId| {
			while let Some(Some(parent)) = parents.get(&id) {
				id = *parent;
			}
			id.0
		};
		let (mut lo, mut hi) = (RspPoint::new(f64::MAX, f64::MAX), RspPoint::new(f64::MIN, f64::MIN));
		for p in positions.keys().flat_map(|id| layout.placement.points(*id)) {
			lo = RspPoint::new(lo.x.min(p.x), lo.y.min(p.y));
			hi = RspPoint::new(hi.x.max(p.x), hi.y.max(p.y));
		}
		let scale = 760.0 / (hi.x - lo.x).max(hi.y - lo.y).max(1.0);
		let at = |p: RspPoint| ((p.x - lo.x) * scale + 20.0, (hi.y - p.y) * scale + 20.0);
		let colour = |room: u32| format!("hsl({}, 70%, 45%)", (room * 137) % 360);
		let mut out = String::from("<svg xmlns='http://www.w3.org/2000/svg' width='800' height='800' style='background:white'>\n");
		let arranged = &layout.history.graphs[0];
		for c in &arranged.constraints {
			let ((x1, y1), (x2, y2)) = (at(positions[&c.reference]), at(positions[&c.subject]));
			out += &format!("<line x1='{x1:.1}' y1='{y1:.1}' x2='{x2:.1}' y2='{y2:.1}' stroke='#ccc' stroke-width='6'/>\n");
		}
		let last = layout.history.graphs.last().unwrap();
		for c in &last.constraints {
			let ((x1, y1), (x2, y2)) = (at(positions[&c.reference]), at(positions[&c.subject]));
			out += &format!("<line x1='{x1:.1}' y1='{y1:.1}' x2='{x2:.1}' y2='{y2:.1}' stroke='#333' stroke-width='1.5'/>\n");
		}
		for id in last.nodes.keys() {
			for [a, b] in layout.placement.outline_segments(*id, last) {
				let ((x1, y1), (x2, y2)) = (at(a), at(b));
				out += &format!("<line x1='{x1:.1}' y1='{y1:.1}' x2='{x2:.1}' y2='{y2:.1}' stroke='{}' stroke-width='3' opacity='0.5'/>\n", colour(room_of(*id)));
			}
		}
		for id in last.nodes.keys() {
			let (x, y) = at(positions[id]);
			out += &format!("<circle cx='{x:.1}' cy='{y:.1}' r='4' fill='{}'/>\n", colour(room_of(*id)));
		}
		for id in arranged.nodes.keys() {
			let (x, y) = at(positions[id]);
			out += &format!("<text x='{:.1}' y='{:.1}' font-size='16' fill='{}'>{}</text>\n", x + 6.0, y - 6.0, colour(id.0), id.0);
		}
		out + "</svg>\n"
	}

	/// Writes `target/rsp-layout/<design>-depth-<d>.svg` and its decision log for each sample design.
	#[test]
	fn writes_sample_designs() {
		let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/rsp-layout");
		std::fs::create_dir_all(dir).unwrap();
		for (index, name) in SAMPLE_DESIGNS.iter().enumerate() {
			for depth in [0, 2] {
				let layout = lay_out(&sample_design(index as u32, depth).unwrap(), 1, &RspDistanceConfig::default());
				std::fs::write(format!("{dir}/{name}-depth-{depth}.svg"), svg(&layout)).unwrap();
				std::fs::write(format!("{dir}/{name}-depth-{depth}.decisions.md"), crate::layout_decisions_markdown(&layout.state)).unwrap();
			}
		}
	}

	/// A design of up to 12 rooms: branches, loops, loops sharing sides and loops at loops, with
	/// requirements that may conflict.
	pub(crate) fn random_design(seed: i32) -> RspDesign {
		let mut dice = Dice::new(seed);
		let mut design = RspDesign::new(dice.get_int_range(0, 2));
		let target = dice.get_int_range(1, 12) as u32;
		let mut rooms = 1u32;
		let mut connections: Vec<(RspRoom, RspRoom)> = Vec::new();
		let priority = |dice: &mut Dice| dice.get_float_range(0.1, 1.0);
		while rooms < target {
			match dice.get_int(3) {
				0 | 1 => {
					let from = dice.get_int_range(0, rooms as i32 - 1) as u32;
					let p = priority(&mut dice);
					design = design.connect(from, rooms, p);
					connections.push((from, rooms));
					rooms += 1;
				}
				_ => {
					// A loop: from a room, or along a side already there.
					let sides = dice.get_int_range(3, 6) as u32;
					let shared = (!connections.is_empty() && dice.get_boolean()).then(|| dice.from_slice(&connections));
					let mut ring: Vec<RspRoom> = match shared {
						Some((a, b)) => vec![a, b],
						None => vec![dice.get_int_range(0, rooms as i32 - 1) as u32],
					};
					while (ring.len() as u32) < sides && rooms < MAX_DESIGN_ROOMS as u32 {
						ring.push(rooms);
						rooms += 1;
					}
					let p = priority(&mut dice);
					design = design.cycle(&ring, p);
					connections.extend(ring.windows(2).map(|w| (w[0], w[1])));
				}
			}
		}
		for _ in 0..dice.get_int(4) {
			let (a, b) = (dice.get_int_range(0, rooms as i32 - 1) as u32, dice.get_int_range(0, rooms as i32 - 1) as u32);
			let p = priority(&mut dice);
			let length = f64::from(dice.get_float_range(0.1, 3.0));
			design = match dice.get_int(5) {
				0 => design.connect(a, b, p),
				4 => {
					let (a, b) = if connections.is_empty() { (a, b) } else { dice.from_slice(&connections) };
					design.reach_to(a, b, length, p)
				}
				5 => design.reach_at(a, f64::from(dice.get_float_range(0.0, 6.3)), length, p),
				1 => {
					let (a, b) = if connections.is_empty() { (a, b) } else { dice.from_slice(&connections) };
					design.direction(a, b, f64::from(dice.get_float_range(0.0, 6.3)), p)
				}
				2 => design.direction(a, b, f64::from(dice.get_float_range(0.0, 6.3)), p),
				_ => design.rooms(dice.get_int_range(1, 14) as usize, p),
			};
		}
		design
	}

	#[test]
	fn any_design_lays_out() {
		let config = RspDistanceConfig::default();
		let (mut loops, mut dropped, mut rooms) = (0, 0, 0);
		for seed in 0..300 {
			let design = random_design(seed);
			let layout = check(&design, seed, &config);
			let arranged = &layout.history.graphs[0];
			loops += arranged.constraints.len() + 1 - arranged.nodes.len().min(arranged.constraints.len() + 1);
			dropped += layout.dropped.len();
			rooms += arranged.nodes.len();
		}
		eprintln!("rooms {rooms}, loops {loops}, dropped {dropped}");
		assert!(loops > 100 && dropped > 20, "{loops} {dropped}");
	}

	/// Rooms with today's sizes as arms: every room reaches in up to five directions.
	fn sized() -> RspDistanceConfig {
		RspDistanceConfig { dead_end_directions: 5, room_directions: 3, hub_directions: 4, ..RspDistanceConfig::default() }
	}

	#[test]
	fn any_design_with_reach_lays_out() {
		let (mut arms, mut reaches) = (0, 0);
		for seed in 0..300 {
			let design = random_design(seed);
			let layout = check(&design, seed, &sized());
			arms += layout.placement.reaches.values().map(Vec::len).sum::<usize>();
			// A region's arms pass down at full length: some room under it reaches as far.
			let parents: BTreeMap<_, _> = layout.history.graphs.iter().flat_map(|g| g.nodes.values().map(|n| (n.id, n.parent))).collect();
			let under = |leaf: margen_rsp::RspNodeId, region: margen_rsp::RspNodeId| {
				let mut at = Some(leaf);
				while let Some(id) = at {
					if id == region {
						return true;
					}
					at = parents.get(&id).copied().flatten();
				}
				false
			};
			let rooms = layout.history.graphs.last().unwrap().nodes.keys();
			for (region, region_arms) in &layout.placement.reaches {
				let longest = rooms
					.clone()
					.filter(|room| under(**room, *region))
					.flat_map(|room| layout.placement.arms(*room).iter().map(|arm| arm.length))
					.fold(0.0, f64::max);
				for arm in region_arms {
					assert!(longest >= arm.length - 1e-9, "seed {seed}: region {region:?} reaches {} but its rooms only {longest}", arm.length);
				}
			}
			reaches += in_force(&layout).iter().filter(|(_, r)| matches!(r.kind, RspRequirementKind::Reach { .. })).count();
		}
		assert!(arms > 1000 && reaches > 50, "{arms} {reaches}");
	}

	/// The requirements of `design` dropped, by index.
	fn dropped(design: &RspDesign) -> Vec<usize> {
		let layout = check(design, 0, &RspDistanceConfig::default());
		let mut out: Vec<usize> = layout.dropped.iter().map(|(i, _)| *i).collect();
		out.sort();
		out
	}

	/// Each kind of conflict drops the weaker requirement, whichever order they are given in.
	#[test]
	fn the_weaker_side_of_a_conflict_gives_way() {
		let d = || RspDesign::new(1);
		assert_eq!(dropped(&d().rooms(0, 1.0)), vec![0]);
		assert_eq!(dropped(&d().rooms(MAX_DESIGN_ROOMS + 1, 1.0)), vec![0]);
		assert_eq!(dropped(&d().rooms(3, 1.0).rooms(4, 0.5)), vec![1]);
		assert_eq!(dropped(&d().rooms(4, 0.5).rooms(3, 1.0)), vec![0]);
		assert_eq!(dropped(&d().rooms(3, 0.5).rooms(3, 1.0)), Vec::<usize>::new());
		assert_eq!(dropped(&d().rooms(2, 1.0).connect(0, 2, 0.5)), vec![1]);
		assert_eq!(dropped(&d().connect(0, 2, 0.5).rooms(2, 1.0)), vec![0]);
		assert_eq!(dropped(&d().connect(0, 2, 1.0).rooms(2, 0.5)), vec![1]);
		assert_eq!(dropped(&d().connect(1, 1, 1.0)), vec![0]);
		assert_eq!(dropped(&d().connect(0, MAX_DESIGN_ROOMS as u32, 1.0)), vec![0]);
		assert_eq!(dropped(&d().connect(0, 1, 1.0).connect(1, 0, 0.5)), Vec::<usize>::new());
		assert_eq!(dropped(&d().connect(0, 1, 1.0).direction(0, 1, f64::NAN, 1.0)), vec![1]);
		assert_eq!(dropped(&d().connect(0, 1, 0.5).direction(0, 2, 0.0, 1.0)), vec![1]);
		// A direction needs its connection in force first.
		assert_eq!(dropped(&d().connect(0, 1, 0.5).direction(0, 1, 0.0, 1.0)), vec![1]);
		let opposite = |a: f32, b: f32| d().connect(0, 1, 1.0).direction(0, 1, 0.0, a).direction(0, 1, PI, b);
		assert_eq!(dropped(&opposite(1.0, 0.5)), vec![2]);
		assert_eq!(dropped(&opposite(0.5, 1.0)), vec![1]);
		assert_eq!(dropped(&d().connect(0, 1, 1.0).direction(0, 1, 0.5, 1.0).direction(1, 0, 0.5 + PI, 0.5)), Vec::<usize>::new());
		// Two connections pinned closer than 60° apart at a room.
		let close = |a: f32, b: f32| d().connect(0, 1, 1.0).connect(0, 2, 1.0).direction(0, 1, 0.0, a).direction(0, 2, 0.5, b);
		assert_eq!(dropped(&close(1.0, 0.5)), vec![3]);
		assert_eq!(dropped(&close(0.5, 1.0)), vec![2]);
		// A loop's directions must fit its shape: a square's sides turn by 90°.
		let square = d().cycle(&[0, 1, 2, 3], 1.0).direction(0, 1, 0.0, 0.9).direction(1, 2, 1.0, 0.8).direction(1, 2, PI / 2.0, 0.7);
		assert_eq!(dropped(&square), vec![5]);
		// Loops whose corners add up to more than 180° at a room, or that can't be one convex shape.
		let crowded = d().cycle(&[0, 1, 2, 3], 1.0).cycle(&[0, 3, 4, 5], 1.0).cycle(&[0, 5, 6], 1.0).connect(0, 1, 1.0).connect(0, 7, 0.5);
		assert_eq!(dropped(&crowded), vec![10]);
	}

	/// Six connections fit round a room, 60° apart; a seventh doesn't.
	#[test]
	fn six_connections_fit_at_a_room() {
		let star = |n: u32| (1..=n).fold(RspDesign::new(1), |design, room| design.connect(0, room, 1.0 - room as f32 * 0.01));
		assert!(dropped(&star(6)).is_empty());
		assert_eq!(dropped(&star(7)), vec![6]);
	}

	/// Arrangements of loops that aren't one convex shape lose connections until they are: a 3×3
	/// grid, and a hub joined to every room of a ring. What remains lays out.
	#[test]
	fn grids_and_hubs_give_way() {
		let mut grid = RspDesign::new(1);
		for row in 0..3u32 {
			grid = grid.chain(&[row * 3, row * 3 + 1, row * 3 + 2], 1.0);
		}
		for column in 0..3u32 {
			grid = grid.chain(&[column, column + 3, column + 6], 0.9);
		}
		let grid_dropped = dropped(&grid);
		assert!(!grid_dropped.is_empty() && grid_dropped.iter().all(|i| *i >= 6), "{grid_dropped:?}");
		let hub = (0..5).fold(RspDesign::new(1).cycle(&[0, 1, 2, 3, 4], 1.0), |design, room| design.connect(5, room, 0.5));
		let hub_dropped = dropped(&hub);
		assert!(!hub_dropped.is_empty() && hub_dropped.iter().all(|i| *i >= 5), "{hub_dropped:?}");
	}

	/// Every dropped requirement conflicts with those stronger than it that are in force.
	#[test]
	fn every_dropped_requirement_conflicts_with_stronger_ones() {
		for seed in 0..100 {
			let design = random_design(seed);
			let layout = check(&design, seed, &RspDistanceConfig::default());
			let mut model = DesignModel::default();
			for entered in &layout.state.entered {
				let RspLayoutStatement::Requirement(r) = &layout.state.statements[entered.statement].requirement else { continue };
				match model.enter(&r.kind, entered.priority) {
					Ok(next) => {
						assert!(entered.conflict.is_none(), "seed {seed}");
						model = next;
					}
					Err(_) => assert!(entered.conflict.is_some(), "seed {seed}"),
				}
				assert!(layout.state.entered.iter().take_while(|e| e.statement != entered.statement).all(|e| e.priority >= entered.priority));
			}
		}
	}

	/// Settings change what worlds are like, never whether they work (`docs/flexible-settings.md`).
	#[test]
	fn any_design_lays_out_at_any_setting() {
		for seed in 0..60 {
			let design = random_design(1000 + seed);
			let i = seed as usize;
			let subdivision = RspGraphSubdivisionConfig {
				orientation_jitter: [0.0f64, 15.0, 90.0][i % 3].to_radians(),
				off_route_priority: [0.05, 0.6, 1.0][(i / 3) % 3],
				line_up: i % 2 == 0,
			};
			let (strict, weak) = [(2.0f64, 2.0f64), (20.0, 60.0), (45.0, 85.0)][(i / 9) % 3];
			let config = RspDistanceConfig {
				gap: [1.0, 0.3, 7.0][i % 3],
				angle_tolerance: strict.to_radians(),
				weak_angle_tolerance: weak.to_radians(),
				turns: i % 5 != 0,
				door: [0.02, crate::DEFAULT_DOOR, crate::MAX_DOOR][(i / 2) % 3],
				..RspDistanceConfig::default()
			};
			let loop_weight = [0.0, 0.5, 1.0][(i / 4) % 3];
			let layout = resolve_layout(&design, &mut Dice::new(seed), loop_weight, &subdivision, &config)
				.unwrap_or_else(|e| panic!("{e:?}: seed {seed} {subdivision:?} {config:?}"));
			let context = format!("seed {seed} {subdivision:?} {config:?}");
			assert_eq!(validate_priorities(&layout.history), Ok(()), "{context}");
			assert_eq!(validate_placement(&layout.history, &layout.separations, &layout.placement, &config), Ok(()), "{context}");
			if config.turns {
				assert_eq!(validate_clear_paths(&layout.history, &layout.placement, &config), Ok(()), "{context}");
			}
		}
	}

	/// Times large designs: `cargo test --release -p margen_rsp_generation report_design_time --
	/// --ignored --nocapture`.
	#[test]
	#[ignore = "a timing report"]
	fn report_design_time() {
		for rooms in [12u32, 40, 100] {
			for depth in [0, 2] {
				let mut slowest = std::time::Duration::ZERO;
				for seed in 0..5 {
					let mut dice = Dice::new(seed);
					let mut design = RspDesign::new(depth);
					let mut next = 1;
					while next < rooms {
						let from = dice.get_int_range(0, next as i32 - 1) as u32;
						design = if dice.get_boolean() {
							next += 3;
							design.cycle(&[from, next - 3, next - 2, next - 1], 0.8)
						} else {
							next += 1;
							design.connect(from, next - 1, 0.9)
						};
					}
					let start = std::time::Instant::now();
					let layout = lay_out(&design, seed, &RspDistanceConfig::default());
					slowest = slowest.max(start.elapsed());
					assert!(layout.history.graphs[0].nodes.len() as u32 >= rooms);
				}
				eprintln!("{rooms} rooms, depth {depth}: slowest {:.1} ms", slowest.as_secs_f64() * 1000.0);
			}
		}
	}
}

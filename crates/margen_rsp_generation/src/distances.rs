//! Compaction: how layout finds distances (`docs/rsp-flow.md`).
//!
//! The forces rule: connected nodes sit as close as they can be, and stretch only as far
//! as the constraints require. Solved by **hierarchical compaction**: bottom-up, each split
//! places its children's subtrees at the pattern's directions, spaced by the smallest
//! distance that satisfies the split's separations (with a gap) and keeps every edge that
//! crosses the split within its angle tolerance. Those bounds are closed-form; keeping paths clear
//! (below) steps up from them. Positions are in relative units.
//!
//! **Turns:** keeping a direction can push two sides far apart when an edge's endpoints sit
//! sideways of each other. Such an edge may turn instead, through two added nodes
//! ([`compact_with_turns`]): it leaves and arrives in its intended direction and crosses over
//! between them.
//!
//! **Clear paths:** every edge, and every way out of the region, keeps the room its doors need
//! (`clearance.rs`). Moving the children apart always gets there: a region's exits leave from the
//! children facing them, so the others fall behind or to the side, and an edge that turns follows
//! its own exit out of each side.
//!
//! Layout decides the spacings through the resolution system (`layout_decisions.rs`); this module
//! holds the bounds themselves ([`compact`]), the positions that follow, and their validator.
//!
//! **Orientation priority:** an edge's tolerance depends on its priority, the lower of its
//! two endpoints' priorities: `angle_tolerance` at priority 1, widening linearly to
//! `weak_angle_tolerance` at priority 0. Red routes keep strict directions; weak edges bend.

use margen_rsp::{cross_point, dot_point, length_point, RspNodeId, RspPoint};
use std::collections::BTreeMap;

use crate::clearance::{Moving, Scene, Way};
use crate::graph_subdivision::{wrap_angle, RspGraphHistory};
use crate::passages::{RspDoorFit, PATH_CLEARANCE};
use crate::reach::{outline_edges, RspArm, RspOutlineVertex};
use crate::separations::{node_parents, parting_sides, RspSeparation};

/// Distance parameters of [`crate::resolve_layout`] (relative units).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspDistanceConfig {
	/// Minimum distance between the two sides of every separation.
	pub gap: f64,
	/// Largest deviation (radians) of a priority-1 edge from its intended direction; must
	/// lie in `(0, π/2)`.
	pub angle_tolerance: f64,
	/// Largest deviation (radians) of a priority-0 edge; must lie in `[angle_tolerance, π/2)`.
	pub weak_angle_tolerance: f64,
	/// Whether an edge may turn through two added nodes where keeping its direction would push
	/// its two sides further apart. Off, every edge runs straight and nothing keeps paths clear:
	/// only for comparing layouts, since doors need not fit then.
	pub turns: bool,
	/// The width of a door, as a share of the gap: what paths are kept clear for ([`RspDoorFit`]).
	/// Up to [`crate::MAX_DOOR`].
	pub door: f64,
	/// How many directions a room reaches in, its connections included: a dead end, a room with
	/// two or three connections, and any other. Its free arms ([`crate::RspArm`]) make up the rest,
	/// one atom long, as many as keep 60° apart ([`crate::reach`]).
	pub dead_end_directions: usize,
	pub room_directions: usize,
	pub hub_directions: usize,
}

/// Default [`RspDistanceConfig::door`]: a 3.2 m door at a 10 m gap.
pub const DEFAULT_DOOR: f64 = 0.32;

/// Default [`RspDistanceConfig::weak_angle_tolerance`] (60°).
pub const DEFAULT_WEAK_ANGLE_TOLERANCE: f64 = std::f64::consts::FRAC_PI_3;

impl Default for RspDistanceConfig {
	fn default() -> Self {
		Self {
			gap: 1.0,
			angle_tolerance: 20.0_f64.to_radians(),
			weak_angle_tolerance: DEFAULT_WEAK_ANGLE_TOLERANCE,
			turns: true,
			door: DEFAULT_DOOR,
			dead_end_directions: 5,
			room_directions: 3,
			hub_directions: 4,
		}
	}
}

impl RspDistanceConfig {
	/// How many directions a room with `connections` connections reaches in.
	pub(crate) fn directions(&self, connections: usize) -> usize {
		match connections {
			1 => self.dead_end_directions,
			2 | 3 => self.room_directions,
			_ => self.hub_directions,
		}
	}

	/// Tolerance of an edge of `priority`: `angle_tolerance` at 1, `weak_angle_tolerance` at 0.
	pub fn edge_tolerance(&self, priority: f32) -> f64 {
		let weakness = 1.0 - f64::from(priority.clamp(0.0, 1.0));
		self.angle_tolerance + weakness * (self.weak_angle_tolerance - self.angle_tolerance)
	}

	pub(crate) fn is_valid(&self) -> bool {
		let positive = |v: f64| v.is_finite() && v > 0.0;
		let half_pi = std::f64::consts::FRAC_PI_2;
		positive(self.gap)
			&& positive(self.angle_tolerance)
			&& self.angle_tolerance < half_pi
			&& self.weak_angle_tolerance.is_finite()
			&& self.weak_angle_tolerance >= self.angle_tolerance
			&& self.weak_angle_tolerance < half_pi
			&& RspDoorFit::new(self.door).is_some()
	}
}

/// Priority of an edge: the lower of its endpoints' (1 when an endpoint is unknown).
pub fn edge_priority(graph: &margen_rsp::RspGraph, c: &margen_rsp::RspConstraint) -> f32 {
	let of = |id: RspNodeId| graph.nodes.get(&id).map_or(1.0, |n| n.priority);
	of(c.reference).min(of(c.subject))
}

/// Layout's positions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspPlacement {
	/// Every node in the history. Leaves sit at their point; a split node is the anchor
	/// (pattern centre) its children are placed around. Layout's added nodes are leaves too.
	pub positions: BTreeMap<RspNodeId, RspPoint>,
	/// Spacing chosen for each split, by parent: child `k` sits at `spacing · unit(rotation +
	/// offset_k)` from the parent's anchor.
	pub spacings: BTreeMap<RspNodeId, f64>,
	/// The design regions, parents first: each member sits at `spacing · offset` from the region's
	/// anchor. None for a design of one room.
	pub design: Vec<RspDesignRegion>,
	/// The gap the placement keeps between the two sides of every separation: layout's
	/// (relative, usually 1), or metres after absolute scale ([`crate::apply_absolute_scale`]).
	pub gap: f64,
	/// Every node's arms, regions' included; a node with none isn't listed. Arm lengths are in
	/// gaps, and an arm's `toward` is the index of its constraint in the final graph.
	pub reaches: BTreeMap<RspNodeId, Vec<RspArm>>,
}

impl RspPlacement {
	/// A node's arms (none for most).
	pub fn arms(&self, id: RspNodeId) -> &[RspArm] {
		self.reaches.get(&id).map_or(&[], Vec::as_slice)
	}

	/// Where the room's part of constraint `edge` ends at `node`: its arm's end, or its point.
	pub fn edge_end(&self, node: RspNodeId, edge: usize) -> Option<RspPoint> {
		let at = *self.positions.get(&node)?;
		Some(self.arms(node).iter().find(|a| a.toward == Some(edge)).map_or(at, |arm| arm.end(at, self.gap)))
	}

	/// A node's point and its arms' ends.
	pub fn points(&self, node: RspNodeId) -> Vec<RspPoint> {
		let Some(at) = self.positions.get(&node).copied() else {
			return Vec::new();
		};
		std::iter::once(at).chain(self.arms(node).iter().map(|arm| arm.end(at, self.gap))).collect()
	}

	/// A node's outline as segments: its arms, and the edges between neighbouring arm ends
	/// ([`Self::outline_edges`]).
	pub fn outline_segments(&self, node: RspNodeId, graph: &margen_rsp::RspGraph) -> Vec<[RspPoint; 2]> {
		let Some(at) = self.positions.get(&node).copied() else {
			return Vec::new();
		};
		let arms = self.arms(node);
		let mut out: Vec<[RspPoint; 2]> = arms.iter().map(|arm| [at, arm.end(at, self.gap)]).collect();
		out.extend(self.outline_edges(node, graph).into_iter().map(|[a, b]| [arms[a].end(at, self.gap), arms[b].end(at, self.gap)]));
		out
	}

	/// The edges of a node's outline between two arms' ends, by arm ([`crate::outline`]): the rest
	/// of the outline is its arms. `graph` holds its connections.
	pub fn outline_edges(&self, node: RspNodeId, graph: &margen_rsp::RspGraph) -> Vec<[usize; 2]> {
		let arms = self.arms(node);
		if arms.is_empty() {
			return Vec::new();
		}
		let bare: Vec<f64> = graph
			.constraints
			.iter()
			.enumerate()
			.filter(|(edge, _)| !arms.iter().any(|a| a.toward == Some(*edge)))
			.filter_map(|(_, c)| {
				let angle = f64::from(c.angle);
				if c.reference == node {
					Some(angle)
				} else if c.subject == node {
					Some(angle + std::f64::consts::PI)
				} else {
					None
				}
			})
			.collect();
		outline_edges(arms, &bare)
			.into_iter()
			.filter_map(|edge| match edge {
				[RspOutlineVertex::Arm(a), RspOutlineVertex::Arm(b)] => Some([a, b]),
				_ => None,
			})
			.collect()
	}
}

/// A design region as placed: a design room with what hangs from it (`design.rs`). Its id counts
/// down from `u32::MAX`, and only layout's store and the placement hold it, not the history: the
/// design rooms have no parent there.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspDesignRegion {
	pub id: RspNodeId,
	/// The design region it is a member of.
	pub parent: Option<RspNodeId>,
	/// Its members (design rooms or design regions), each with its offset from the anchor at
	/// spacing 1. The room in the middle comes first, at the anchor.
	pub members: Vec<(RspNodeId, RspPoint)>,
	pub spacing: f64,
}

/// A placement that breaks a constraint (see [`validate_placement`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RspPlacementError {
	MissingPosition(RspNodeId),
	SeparationViolated { reference: RspNodeId, subject: RspNodeId },
	EdgeOutOfTolerance { edge: usize },
	/// A node lies closer to an edge than its doors allow.
	EdgeNotClear { edge: usize, node: RspNodeId },
	/// Two edges cross, or leave a node at a smaller angle than their doors allow.
	EdgesTooClose { a: usize, b: usize },
}

/// A final-graph edge, seen at the split (or design level) where its endpoints part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspCrossingEdge {
	/// Index in the final graph's constraints.
	pub edge: usize,
	/// Split where the endpoints part (`None`: between design rooms).
	pub parent: Option<RspNodeId>,
	/// The children of `parent` (or design rooms) the reference and the subject lie under.
	pub reference_side: RspNodeId,
	pub subject_side: RspNodeId,
}

pub(crate) fn unit(angle: f64) -> RspPoint {
	RspPoint::new(angle.cos(), angle.sin())
}

/// Every final-graph edge with the split where its endpoints part.
pub fn crossing_edges(history: &RspGraphHistory) -> Vec<RspCrossingEdge> {
	let Some(last) = history.graphs.last() else {
		return Vec::new();
	};
	let parents = node_parents(history);
	last.constraints
		.iter()
		.enumerate()
		.filter_map(|(edge, c)| {
			let (reference_side, subject_side) = parting_sides(&parents, c.reference, c.subject)?;
			Some(RspCrossingEdge {
				edge,
				parent: parents.get(&reference_side).copied().flatten(),
				reference_side,
				subject_side,
			})
		})
		.collect()
}

/// A subtree's leaves with their positions relative to the subtree's anchor.
pub(crate) type Subtree = Vec<(RspNodeId, RspPoint)>;

/// One child of a split (or a member of a design region) as [`compact`] sees it.
pub(crate) struct Member<'a> {
	pub id: RspNodeId,
	/// Offset of the child from the anchor at spacing 1 (a unit direction for a pattern's child).
	pub direction: RspPoint,
	pub subtree: &'a Subtree,
	/// The legs inside it, by their two nodes.
	pub legs: &'a [[RspNodeId; 2]],
}

/// The kind of requirement a spacing is as small as.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RspBound {
	/// A separation keeping its gap.
	Separation,
	/// An edge keeping within its direction's tolerance.
	Direction,
	/// A path, or a way out of the region, keeping clear.
	Clearance,
}

/// What set a split's spacing: the spacing, the kind of bound, and the two leaves of the binding
/// bound (the farthest-reaching leaves of a separation, or the endpoints of a crossing edge).
/// `leaves` is empty (and `bound` is `None`) when nothing pushes the members apart. Where an
/// added node reaches farthest, its leaf is the endpoint of its edge on that side.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspBinding {
	pub spacing: f64,
	pub bound: Option<RspBound>,
	pub leaves: Vec<RspNodeId>,
}

impl RspBinding {
	fn take(&mut self, value: f64, bound: RspBound, leaves: [RspNodeId; 2]) {
		if value > self.spacing {
			self.spacing = value;
			self.bound = Some(bound);
			self.leaves = leaves.to_vec();
		}
	}
}

/// A crossing edge as [`compact`] sees it: the sides it joins, its endpoints, the endpoint
/// offset within the sides, its intended angle and the tangent of its tolerance.
pub(crate) type CrossingInput = (RspNodeId, RspNodeId, RspNodeId, RspNodeId, RspPoint, f64, f64);

/// An edge that turns, with its two added nodes' positions: the first on its reference's side,
/// the second on its subject's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Turn {
	/// Index in the crossings given to [`compact_with_turns`].
	pub crossing: usize,
	pub points: [RspPoint; 2],
}

/// Smallest spacing `s` at which members placed at `s · direction` satisfy every
/// separation between them (with `gap`) and keep every crossing edge within its tolerance.
pub(crate) fn compact(
	members: &[Member],
	separations: &BTreeMap<(RspNodeId, RspNodeId), f64>,
	crossings: &[CrossingInput],
	gap: f64,
) -> Result<RspBinding, String> {
	compact_turned(members, separations, crossings, &[], gap)
}

/// How [`compact_with_turns`] chooses the edges that turn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum TurnSearch {
	/// Every choice: the smallest clear spacing of any, and the fewest turns among equals. For a
	/// pattern, which has few edges.
	Every,
	/// Starting with none, the one more turn that makes the spacing smallest, while one does. For a
	/// design region, which may have many edges. With one edge, the same as [`TurnSearch::Every`].
	OneAtATime,
}

/// [`compact`], where edges may also turn and every path keeps clear: the smallest clear spacing
/// of the choices of edges to turn that `search` tries, and the fewest turns among equals.
/// `exits` are the region's own ways out: the leaf each leaves from, and its direction.
///
/// A turning edge leaves its reference in its intended direction up to one gap beyond everything
/// on that side, where its first added node sits, and arrives at its subject the same way. The
/// separations cover both nodes, and its direction no longer bounds the spacing.
pub(crate) fn compact_with_turns(
	members: &[Member],
	separations: &BTreeMap<(RspNodeId, RspNodeId), f64>,
	crossings: &[CrossingInput],
	exits: &[(RspNodeId, f64)],
	gap: f64,
	fit: &RspDoorFit,
	search: TurnSearch,
	rooms: &BTreeMap<RspNodeId, RspNodeId>,
) -> Result<(RspBinding, Vec<Turn>), String> {
	let able: Vec<Turn> = (0..crossings.len()).filter_map(|k| turn_of(members, crossings, k, gap)).collect();
	let mut best: Option<(RspBinding, Vec<Turn>)> = None;
	// The choice's clear spacing, if smaller than the best so far; and whether no choice can beat it.
	let consider = |turns: Vec<Turn>, best: &mut Option<(RspBinding, Vec<Turn>)>| -> Result<bool, String> {
		let mut binding = compact_turned(members, separations, crossings, &turns, gap)?;
		let limit = best.as_ref().map_or(f64::INFINITY, |(b, _)| b.spacing - 1e-9 * gap);
		if binding.spacing >= limit {
			return Ok(false);
		}
		let scene = scene(members, crossings, &turns, exits, rooms);
		let Some((spacing, set_by)) = scene.clear_spacing(binding.spacing, limit, gap, fit) else {
			return Ok(false);
		};
		if let Some(leaves) = set_by {
			binding.take(spacing, RspBound::Clearance, leaves);
		}
		// Turns only add to what the separations must clear, so they can't beat a separation's bound.
		let done = turns.is_empty() && binding.bound == Some(RspBound::Separation);
		*best = Some((binding, turns));
		Ok(done)
	};
	match search {
		TurnSearch::Every => {
			let mut choices: Vec<Vec<Turn>> = (0..1usize << able.len())
				.map(|chosen| able.iter().enumerate().filter(|(i, _)| (chosen >> i) & 1 == 1).map(|(_, turn)| *turn).collect())
				.collect();
			choices.sort_by_key(Vec::len);
			for turns in choices {
				if consider(turns, &mut best)? {
					break;
				}
			}
		}
		TurnSearch::OneAtATime => {
			let mut chosen: Vec<Turn> = Vec::new();
			if !consider(Vec::new(), &mut best)? {
				loop {
					let before = best.as_ref().map(|(_, turns)| turns.len());
					for turn in able.iter().filter(|t| !chosen.iter().any(|c| c.crossing == t.crossing)) {
						let mut turns = chosen.clone();
						turns.push(*turn);
						consider(turns, &mut best)?;
					}
					match &best {
						Some((_, turns)) if Some(turns.len()) != before && turns.len() == chosen.len() + 1 => chosen = turns.clone(),
						_ => break,
					}
				}
			}
		}
	}
	let (binding, mut turns) = best.ok_or("no spacing keeps every path clear")?;
	for turn in &mut turns {
		let (reference_side, subject_side, ..) = crossings[turn.crossing];
		turn.points[0] = turn.points[0] + direction_of(members, reference_side) * binding.spacing;
		turn.points[1] = turn.points[1] + direction_of(members, subject_side) * binding.spacing;
	}
	Ok((binding, turns))
}

/// Where crossing `k` would turn, each point relative to its own side's anchor.
fn turn_of(members: &[Member], crossings: &[CrossingInput], k: usize, gap: f64) -> Option<Turn> {
	let (reference_side, subject_side, reference, subject, _, angle, _) = crossings[k];
	let along = unit(angle);
	let subtree = |side: RspNodeId| members.iter().find(|m| m.id == side).map(|m| m.subtree);
	let beyond = |side: RspNodeId, leaf: RspNodeId, out: RspPoint| {
		let subtree = subtree(side)?;
		let p = relative(subtree, leaf);
		let reach = subtree.iter().map(|(_, q)| dot_point(out, *q)).fold(f64::NEG_INFINITY, f64::max);
		Some(p + out * (reach + gap - dot_point(out, p)))
	};
	Some(Turn {
		crossing: k,
		points: [beyond(reference_side, reference, along)?, beyond(subject_side, subject, along * -1.0)?],
	})
}

/// The region's nodes and ways as its children move apart, with the edges in `turns` turning.
/// `rooms` gives the room of each arm's end; every other node is its own.
fn scene(members: &[Member], crossings: &[CrossingInput], turns: &[Turn], exits: &[(RspNodeId, f64)], rooms: &BTreeMap<RspNodeId, RspNodeId>) -> Scene {
	let mut nodes: Vec<Moving> = Vec::new();
	let mut index: BTreeMap<RspNodeId, usize> = BTreeMap::new();
	let mut inner = Vec::new();
	for (side, m) in members.iter().enumerate() {
		for (id, p) in m.subtree {
			index.insert(*id, nodes.len());
			let room = rooms.get(id).copied().unwrap_or(*id);
			nodes.push(Moving { base: *p, velocity: m.direction, side, leaf: room, room: Some(room) });
		}
		inner.extend(m.legs.iter().map(|[a, b]| Way::Leg(index[a], index[b])));
	}
	let added = nodes.len();
	let mut crossing = Vec::new();
	for (k, (reference_side, subject_side, reference, subject, ..)) in crossings.iter().enumerate() {
		let (from, to) = (index[reference], index[subject]);
		let Some(turn) = turns.iter().find(|t| t.crossing == k) else {
			crossing.push(Way::Leg(from, to));
			continue;
		};
		let first = nodes.len();
		for (id, p, leaf) in [(reference_side, turn.points[0], reference), (subject_side, turn.points[1], subject)] {
			let side = members.iter().position(|m| m.id == *id).expect("crossing edge side is a member");
			nodes.push(Moving { base: p, velocity: members[side].direction, side, leaf: rooms.get(leaf).copied().unwrap_or(*leaf), room: None });
		}
		crossing.extend([Way::Leg(from, first), Way::Leg(first, first + 1), Way::Leg(first + 1, to)]);
	}
	let exits = exits.iter().map(|(leaf, angle)| Way::Exit(index[leaf], unit(*angle))).collect();
	Scene { nodes, added, inner, crossing, exits }
}

/// Distance from `p` to the segment from `a` to `b`.
pub(crate) fn distance_to_segment(p: RspPoint, a: RspPoint, b: RspPoint) -> f64 {
	let d = b - a;
	let squared = dot_point(d, d);
	let t = if squared > 0.0 { (dot_point(p - a, d) / squared).clamp(0.0, 1.0) } else { 0.0 };
	length_point(p - (a + d * t))
}

fn direction_of(members: &[Member], id: RspNodeId) -> RspPoint {
	members.iter().find(|m| m.id == id).map(|m| m.direction).expect("crossing edge side is a member")
}

/// [`compact`] with the edges in `turns` turning there (points relative to their sides).
fn compact_turned(
	members: &[Member],
	separations: &BTreeMap<(RspNodeId, RspNodeId), f64>,
	crossings: &[CrossingInput],
	turns: &[Turn],
	gap: f64,
) -> Result<RspBinding, String> {
	let mut binding = RspBinding::default();
	// Separations: s · n·(u_j − u_i) ≥ gap + max_{p∈i} n·p + max_{q∈j} −n·q. An edge's own two
	// added nodes are exempt from each other: they are kept a gap apart as they are (`Scene`).
	for (i, a) in members.iter().enumerate() {
		for b in &members[i + 1..] {
			let (reference, subject, angle) = match separations.get(&(a.id, b.id)) {
				Some(angle) => (a, b, *angle),
				None => match separations.get(&(b.id, a.id)) {
					Some(angle) => (b, a, *angle),
					None => {
						return Err(format!("no separation between {} and {}", a.id.0, b.id.0));
					}
				},
			};
			let normal = unit(angle);
			// How far a side reaches: its leaves, then each of its added nodes, with their edge.
			let reaches = |member: &Member, sign: f64| {
				let leaves = member
					.subtree
					.iter()
					.map(|(id, p)| (sign * dot_point(normal, *p), *id))
					.fold((f64::NEG_INFINITY, RspNodeId(0)), |best, x| if x.0 > best.0 { x } else { best });
				let mut out = vec![(leaves.0, leaves.1, None)];
				for turn in turns {
					let (reference_side, subject_side, reference, subject, ..) = crossings[turn.crossing];
					for (side, leaf, p) in [(reference_side, reference, turn.points[0]), (subject_side, subject, turn.points[1])] {
						if side == member.id {
							out.push((sign * dot_point(normal, p), leaf, Some(turn.crossing)));
						}
					}
				}
				out
			};
			let denominator = dot_point(normal, subject.direction - reference.direction);
			let subject_reaches = reaches(subject, -1.0);
			for (r, r_leaf, r_edge) in reaches(reference, 1.0) {
				for (t, t_leaf, t_edge) in &subject_reaches {
					if r_edge.is_none() || r_edge != *t_edge {
						binding.take((gap + r + t) / denominator, RspBound::Separation, [r_leaf, *t_leaf]);
					}
				}
			}
		}
	}
	// Straight crossing edges: d = s·D + w within the tolerance of θ, as two linear bounds on s.
	for (k, &(reference_side, subject_side, reference, subject, offset, angle, tan)) in crossings.iter().enumerate() {
		if turns.iter().any(|t| t.crossing == k) {
			continue;
		}
		let along = unit(angle);
		let d = direction_of(members, subject_side) - direction_of(members, reference_side);
		let (a_par, a_perp) = (dot_point(d, along), cross_point(along, d));
		let (b_par, b_perp) = (dot_point(offset, along), cross_point(along, offset));
		binding.take((b_perp - tan * b_par) / (tan * a_par - a_perp), RspBound::Direction, [reference, subject]);
		binding.take((-b_perp - tan * b_par) / (tan * a_par + a_perp), RspBound::Direction, [reference, subject]);
	}
	Ok(binding)
}

/// Position of `leaf` within `subtree`.
pub(crate) fn relative(subtree: &Subtree, leaf: RspNodeId) -> RspPoint {
	subtree
		.iter()
		.find(|(id, _)| *id == leaf)
		.map(|(_, p)| *p)
		.expect("edge endpoint lies in its side's subtree")
}

/// The anchor of every design region, and where each of its members sits: the outermost at the
/// origin, each member at `spacing · offset` from its region's anchor.
pub fn design_anchors(design: &[RspDesignRegion]) -> BTreeMap<RspNodeId, RspPoint> {
	let mut anchors: BTreeMap<RspNodeId, RspPoint> = BTreeMap::new();
	for region in design {
		let anchor = anchors.get(&region.id).copied().unwrap_or_default();
		anchors.insert(region.id, anchor);
		for (member, offset) in &region.members {
			anchors.insert(*member, anchor + *offset * region.spacing);
		}
	}
	anchors
}

/// Positions of every node from the spacings: design rooms first, where their design regions put
/// them (a design of one room at the origin), then each split's children at
/// `spacing · unit(direction)` from their parent's anchor.
pub fn place_from_spacings(history: &RspGraphHistory, design: &[RspDesignRegion], spacings: &BTreeMap<RspNodeId, f64>) -> BTreeMap<RspNodeId, RspPoint> {
	let anchors = design_anchors(design);
	let mut positions: BTreeMap<RspNodeId, RspPoint> =
		history.graphs.first().map_or_else(BTreeMap::new, |g| g.nodes.keys().map(|id| (*id, anchors.get(id).copied().unwrap_or_default())).collect());
	for pass in &history.splits {
		for (parent, split) in pass {
			let anchor = positions[parent];
			let spacing = spacings.get(parent).copied().unwrap_or(0.0);
			for (child, direction) in split.child_directions() {
				positions.insert(child, anchor + unit(direction) * spacing);
			}
		}
	}
	positions
}

/// Independent check of a placement: every separation holds on the final nodes with
/// `gap`, and every final edge lies within its own tolerance
/// ([`RspDistanceConfig::edge_tolerance`]) of its intended direction.
pub fn validate_placement(
	history: &RspGraphHistory,
	separations: &[RspSeparation],
	placement: &RspPlacement,
	config: &RspDistanceConfig,
) -> Result<(), RspPlacementError> {
	let Some(last) = history.graphs.last() else {
		return Ok(());
	};
	let mut leaves: Vec<(RspNodeId, RspPoint)> = Vec::new();
	for id in last.nodes.keys() {
		let p = placement
			.positions
			.get(id)
			.ok_or(RspPlacementError::MissingPosition(*id))?;
		leaves.push((*id, *p));
		leaves.extend(placement.points(*id).into_iter().skip(1).map(|end| (*id, end)));
	}
	let extent = leaves
		.iter()
		.map(|(_, p)| p.x.abs().max(p.y.abs()))
		.fold(1.0f64, f64::max);
	let eps = 1e-9 * extent;

	let parents = node_parents(history);
	let under = |leaf: RspNodeId, ancestor: RspNodeId| {
		let mut walk = Some(leaf);
		while let Some(id) = walk {
			if id == ancestor {
				return true;
			}
			walk = parents.get(&id).copied().flatten();
		}
		false
	};
	for s in separations {
		let normal = unit(f64::from(s.angle));
		for (_, p) in leaves.iter().filter(|(id, _)| under(*id, s.reference)) {
			for (_, q) in leaves.iter().filter(|(id, _)| under(*id, s.subject)) {
				if dot_point(normal, *q - *p) < config.gap - eps {
					return Err(RspPlacementError::SeparationViolated {
						reference: s.reference,
						subject: s.subject,
					});
				}
			}
		}
	}
	for (edge, c) in last.constraints.iter().enumerate() {
		let end = |node: RspNodeId| placement.edge_end(node, edge).ok_or(RspPlacementError::MissingPosition(node));
		let d = end(c.subject)? - end(c.reference)?;
		if length_point(d) <= eps {
			return Err(RspPlacementError::EdgeOutOfTolerance { edge });
		}
		let deviation = wrap_angle(d.y.atan2(d.x) - f64::from(c.angle)).abs();
		if deviation > config.edge_tolerance(edge_priority(last, c)) + 1e-9 {
			return Err(RspPlacementError::EdgeOutOfTolerance { edge });
		}
	}
	Ok(())
}

/// Independent check that every edge of the final graph has room for its doors
/// ([`RspDoorFit`]). An edge runs between its rooms' ends of it (an arm's end, or the room's
/// point). No other room's point, arm or outline comes closer to it than the path clearance; no
/// edge crosses it or an outline; and where it starts beside its own room's arms, outline edges or
/// another edge, it leaves at no smaller angle than the doors allow. Holds for every layout with
/// [`RspDistanceConfig::turns`].
pub fn validate_clear_paths(history: &RspGraphHistory, placement: &RspPlacement, config: &RspDistanceConfig) -> Result<(), RspPlacementError> {
	let (Some(last), Some(fit)) = (history.graphs.last(), RspDoorFit::new(config.door)) else {
		return Ok(());
	};
	let end = |node: RspNodeId, edge: usize| placement.edge_end(node, edge).ok_or(RspPlacementError::MissingPosition(node));
	let extent = placement
		.positions
		.keys()
		.flat_map(|id| placement.points(*id))
		.map(|p| p.x.abs().max(p.y.abs()))
		.fold(placement.gap, f64::max);
	let eps = 1e-8 * extent;
	let clearance = PATH_CLEARANCE * placement.gap - eps;
	let side = |from: RspPoint, to: RspPoint, x: RspPoint| cross_point(to - from, x - from);
	let crosses = |a: RspPoint, b: RspPoint, p: RspPoint, q: RspPoint| side(a, b, p) * side(a, b, q) < 0.0 && side(p, q, a) * side(p, q, b) < 0.0;
	let angle_at = |from: RspPoint, u: RspPoint, v: RspPoint| {
		let (u, v) = (u - from, v - from);
		cross_point(u, v).abs().atan2(dot_point(u, v))
	};
	let near = |x: RspPoint, y: RspPoint| length_point(x - y) <= eps;
	for (edge, c) in last.constraints.iter().enumerate() {
		let (a, b) = (end(c.reference, edge)?, end(c.subject, edge)?);
		for node in last.nodes.keys() {
			if *node == c.reference || *node == c.subject {
				// Its own room: nothing of it crosses the edge, and what meets it where it starts does so
				// at a wide enough angle.
				let start = if *node == c.reference { a } else { b };
				let other = if *node == c.reference { b } else { a };
				for [p, q] in placement.outline_segments(*node, last) {
					let meets = if near(p, start) { Some(q) } else if near(q, start) { Some(p) } else { None };
					match meets {
						Some(far) if !near(far, start) && angle_at(start, other, far) < fit.angle - 1e-7 => {
							return Err(RspPlacementError::EdgeNotClear { edge, node: *node });
						}
						Some(_) => {}
						None if crosses(a, b, p, q) => return Err(RspPlacementError::EdgeNotClear { edge, node: *node }),
						None => {}
					}
				}
				continue;
			}
			for p in placement.points(*node) {
				if distance_to_segment(p, a, b) < clearance {
					return Err(RspPlacementError::EdgeNotClear { edge, node: *node });
				}
			}
			for [p, q] in placement.outline_segments(*node, last) {
				if crosses(a, b, p, q) || distance_to_segment(a, p, q) < clearance || distance_to_segment(b, p, q) < clearance {
					return Err(RspPlacementError::EdgeNotClear { edge, node: *node });
				}
			}
		}
		for (other, d) in last.constraints.iter().enumerate().skip(edge + 1) {
			let (p, q) = (end(d.reference, other)?, end(d.subject, other)?);
			// Two edges meet where they start at the same point of one room.
			let shared = [(c.reference, a), (c.subject, b)]
				.into_iter()
				.find(|(n, x)| [(d.reference, p), (d.subject, q)].iter().any(|(m, y)| m == n && near(*x, *y)));
			let close = match shared {
				Some((_, from)) => {
					let u = if near(from, a) { b } else { a };
					let v = if near(from, p) { q } else { p };
					angle_at(from, u, v) < fit.angle - 1e-7
				}
				None => crosses(a, b, p, q),
			};
			if close {
				return Err(RspPlacementError::EdgesTooClose { a: edge, b: other });
			}
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::design::{single_node_design, start_end_design, RspDesign};
	use crate::graph_subdivision::RspGraphSubdivisionConfig;
	use crate::layout::RspLayoutError;
	use crate::layout_decisions::{layout_decisions_markdown, resolve_layout, RspLayoutDecisions, RspLayoutState, RspLayoutStatement, RspLayoutUnknown};
	use crate::DEFAULT_LOOP_WEIGHT;
	use margen_resolution::{Origin, Status};
	use margen_rsp::RspNode;
	use mythic_dice::Dice;
	use std::collections::BTreeSet;

	/// A world to lay out.
	struct Case {
		design: RspDesign,
		seed: i32,
		loop_weight: f32,
	}

	impl Case {
		fn try_layout(&self, config: &RspDistanceConfig) -> Result<RspLayoutDecisions, RspLayoutError> {
			resolve_layout(&self.design, &mut Dice::new(self.seed), self.loop_weight, &RspGraphSubdivisionConfig::default(), config)
		}

		fn layout(&self, config: &RspDistanceConfig) -> RspLayoutDecisions {
			self.try_layout(config).unwrap()
		}

		/// Every level, with no added nodes.
		fn history(&self) -> RspGraphHistory {
			self.layout(&RspDistanceConfig { turns: false, ..RspDistanceConfig::default() }).history
		}
	}

	fn case(design: RspDesign, seed: i32, loop_weight: f32) -> Case {
		Case { design, seed, loop_weight }
	}

	fn cases() -> Vec<Case> {
		let mut out = Vec::new();
		for seed in 0..15 {
			for levels in 0..=3 {
				for loop_weight in [0.0, 0.5, DEFAULT_LOOP_WEIGHT, 1.0] {
					out.push(case(single_node_design(levels), seed, loop_weight));
					out.push(case(start_end_design(levels), seed, loop_weight));
				}
			}
			out.push(case(single_node_design(4), seed, DEFAULT_LOOP_WEIGHT));
			out.push(case(start_end_design(4), seed, DEFAULT_LOOP_WEIGHT));
		}
		out
	}

	fn tolerances() -> [f64; 3] {
		[5.0_f64.to_radians(), 20.0_f64.to_radians(), 45.0_f64.to_radians()]
	}

	/// Every edge straight, and rooms with no arms: what the plain loop below handles.
	fn config(angle_tolerance: f64) -> RspDistanceConfig {
		RspDistanceConfig {
			gap: 1.0,
			angle_tolerance,
			turns: false,
			..bare()
		}
	}

	/// Rooms with no arms: each a point that keeps half a gap all round.
	fn bare() -> RspDistanceConfig {
		RspDistanceConfig { dead_end_directions: 0, room_directions: 0, hub_directions: 0, ..RspDistanceConfig::default() }
	}

	/// Compaction as a plain bottom-up loop over separations derived beforehand, as it was before
	/// it ran on the resolution system: the reference the decisions must match exactly. Without
	/// turns.
	fn resolve_by_loop(
		history: &RspGraphHistory,
		separations: &[RspSeparation],
		regions: &[RspDesignRegion],
		config: &RspDistanceConfig,
	) -> Result<(RspPlacement, BTreeMap<RspNodeId, RspBinding>), String> {
		let by_pair: BTreeMap<(RspNodeId, RspNodeId), f64> = separations
			.iter()
			.map(|s| ((s.reference, s.subject), f64::from(s.angle)))
			.collect();
		let design = regions.first().map_or_else(Vec::new, |r| r.members.clone());
		let last = history.graphs.last().expect("history has a graph");

		// Crossing edges grouped by the split (or design level) where they part, with the
		// edge's endpoints, intended angle and the tangent of its tolerance.
		type Crossing = (RspCrossingEdge, RspNodeId, RspNodeId, f64, f64);
		let mut crossings: BTreeMap<Option<RspNodeId>, Vec<Crossing>> = BTreeMap::new();
		for crossing in crossing_edges(history) {
			let c = last.constraints[crossing.edge];
			let tan = config.edge_tolerance(edge_priority(last, &c)).tan();
			crossings
				.entry(crossing.parent)
				.or_default()
				.push((crossing, c.reference, c.subject, f64::from(c.angle), tan));
		}
		let crossing_inputs = |parent: Option<RspNodeId>, subtrees: &BTreeMap<RspNodeId, Subtree>| {
			crossings
				.get(&parent)
				.map(|list| {
					list.iter()
						.map(|(crossing, reference, subject, angle, tan)| {
							let r = relative(&subtrees[&crossing.reference_side], *reference);
							let t = relative(&subtrees[&crossing.subject_side], *subject);
							(crossing.reference_side, crossing.subject_side, *reference, *subject, t - r, *angle, *tan)
						})
						.collect::<Vec<_>>()
				})
				.unwrap_or_default()
		};

		// Bottom-up: leaves first, then splits from the deepest pass up.
		let mut subtrees: BTreeMap<RspNodeId, Subtree> = last
			.nodes
			.keys()
			.map(|id| (*id, vec![(*id, RspPoint::default())]))
			.collect();
		let mut spacings: BTreeMap<RspNodeId, f64> = BTreeMap::new();
		let mut bindings: BTreeMap<RspNodeId, RspBinding> = BTreeMap::new();
		for pass in history.splits.iter().rev() {
			for (parent, split) in pass {
				let directions: Vec<RspPoint> = split.child_directions().map(|(_, d)| unit(d)).collect();
				let binding = {
					let members: Vec<Member> = split
						.children
						.iter()
						.zip(&directions)
						.map(|(id, direction)| Member {
							id: *id,
							direction: *direction,
							subtree: &subtrees[id],
							legs: &[],
						})
						.collect();
					compact(&members, &by_pair, &crossing_inputs(Some(*parent), &subtrees), config.gap)?
				};
				let spacing = binding.spacing;
				let mut merged: Subtree = Vec::new();
				for (child, direction) in split.children.iter().zip(&directions) {
					let shift = *direction * spacing;
					merged.extend(subtrees[child].iter().map(|(leaf, p)| (*leaf, *p + shift)));
				}
				subtrees.insert(*parent, merged);
				spacings.insert(*parent, spacing);
				bindings.insert(*parent, binding);
			}
		}

		let design_spacing = if design.len() == 2 {
			let members: Vec<Member> = design
				.iter()
				.map(|(id, direction)| Member {
					id: *id,
					direction: *direction,
					subtree: &subtrees[id],
					legs: &[],
				})
				.collect();
			let binding = compact(&members, &by_pair, &crossing_inputs(None, &subtrees), config.gap)?;
			let spacing = binding.spacing;
			bindings.insert(regions[0].id, binding);
			spacing
		} else {
			0.0
		};

		let regions: Vec<RspDesignRegion> = regions.iter().map(|r| RspDesignRegion { spacing: design_spacing, ..r.clone() }).collect();
		let placement = RspPlacement { positions: place_from_spacings(history, &regions, &spacings), spacings, design: regions, gap: config.gap, reaches: BTreeMap::new() };
		Ok((placement, bindings))
	}

	/// What bound each spacing, by split or design region.
	fn bindings(state: &RspLayoutState) -> BTreeMap<RspNodeId, RspBinding> {
		state
			.statements
			.iter()
			.filter_map(|s| match &s.requirement {
				RspLayoutStatement::Spacing { split, binding, .. } => Some((*split, binding.clone())),
				_ => None,
			})
			.collect()
	}

	#[test]
	fn decisions_match_the_loop() {
		for case in cases() {
			for tolerance in tolerances() {
				let config = config(tolerance);
				let layout = case.layout(&config);
				let history = layout.history;
				let separations = layout.separations.clone();
				let bindings = bindings(&layout.state);
				let by_loop = resolve_by_loop(&history, &separations, &layout.placement.design, &config);
				assert_eq!(Ok((layout.placement, bindings)), by_loop);
			}
		}
	}

	#[test]
	fn every_spacing_is_one_decision_after_its_children() {
		for case in cases() {
			let RspLayoutDecisions { history, state, .. } = case.layout(&RspDistanceConfig::default());
			let order: Vec<RspNodeId> = state
				.log
				.iter()
				.filter_map(|entry| match state.unknowns[entry.unknown].kind {
					RspLayoutUnknown::Spacing(split) => Some(split),
					RspLayoutUnknown::Split(_) | RspLayoutUnknown::Arrangement => None,
				})
				.collect();
			assert_eq!(state.log.len() - order.len(), 1 + history.splits.iter().map(BTreeMap::len).sum::<usize>());
			let splits: BTreeMap<RspNodeId, _> = history.splits.iter().flatten().map(|(id, s)| (*id, s)).collect();
			let design = usize::from(history.graphs[0].nodes.len() == 2);
			assert_eq!(order.len(), splits.len() + design);
			assert!(state.drops.is_empty());
			let at = |split: RspNodeId| order.iter().position(|s| *s == split).expect("decided");
			for (parent, split) in &splits {
				for child in split.children.iter().filter(|c| splits.contains_key(c)) {
					assert!(at(*child) < at(*parent));
				}
			}
			if design == 1 {
				assert_eq!(order.last(), Some(&RspNodeId(u32::MAX)));
			}
		}
	}

	#[test]
	fn separations_refine_the_split_they_come_from() {
		for case in cases() {
			let RspLayoutDecisions { history, state, separations, .. } = case.layout(&RspDistanceConfig::default());
			let nodes: BTreeMap<RspNodeId, RspNode> = history.graphs.iter().flat_map(|g| g.nodes.values().map(|n| (n.id, *n))).collect();
			let mut found = 0;
			for statement in &state.statements {
				let RspLayoutStatement::Separation { within, separation: s } = &statement.requirement else {
					continue;
				};
				found += 1;
				let source = statement.parent.expect("refines a split or a design region");
				assert_eq!(statement.status, Status::Active);
				assert_eq!(statement.priority, state.statements[source].priority);
				assert_eq!(statement.origin, state.statements[source].origin);
				match &state.statements[source].requirement {
					RspLayoutStatement::Split { parent, split, .. } => {
						assert_eq!(*within, *parent);
						assert!([s.reference, s.subject].iter().all(|side| split.children.contains(side)));
						assert_eq!(statement.priority, nodes[parent].priority);
					}
					RspLayoutStatement::DesignRegion { region, members, .. } => {
						assert_eq!(*within, *region);
						assert!([s.reference, s.subject].iter().all(|side| members.iter().any(|(m, _)| m == side)));
						assert_eq!(statement.priority, 1.0);
					}
					other => panic!("{other:?}"),
				}
			}
			assert_eq!(found, separations.len());
		}
	}

	/// Splits go in priority order, whatever their level: a region splits before any weaker one
	/// that exists when its turn comes. Distances don't wait for the whole world to be split.
	#[test]
	fn regions_split_in_priority_order_across_levels() {
		let (mut deeper_first, mut spaced_early) = (0, 0);
		for case in cases() {
			let state = case.layout(&RspDistanceConfig::default()).state;
			let regions: BTreeMap<RspNodeId, RspNode> = state
				.statements
				.iter()
				.filter_map(|s| match s.requirement {
					RspLayoutStatement::Region(node) => Some((node.id, node)),
					_ => None,
				})
				.collect();
			// When each split could first be decided: a design room's once the design was arranged, and
			// any other once its parent's split was.
			let design_regions: BTreeSet<RspNodeId> = state
				.statements
				.iter()
				.filter_map(|s| match s.requirement {
					RspLayoutStatement::DesignRegion { region, .. } => Some(region),
					_ => None,
				})
				.collect();
			let mut waiting: Vec<RspNode> = regions
				.values()
				.filter(|n| n.level > 0 && !design_regions.contains(&n.id) && n.parent.map_or(true, |p| design_regions.contains(&p)))
				.copied()
				.collect();
			let mut spaced = false;
			for entry in &state.log {
				let id = match state.unknowns[entry.unknown].kind {
					RspLayoutUnknown::Split(id) => id,
					RspLayoutUnknown::Spacing(_) => {
						spaced = true;
						continue;
					}
					RspLayoutUnknown::Arrangement => continue,
				};
				let node = regions[&id];
				assert!(waiting.iter().all(|other| other.priority <= node.priority), "{id:?}");
				deeper_first += usize::from(waiting.iter().any(|other| other.level > node.level));
				spaced_early += usize::from(spaced);
				waiting.retain(|other| other.id != id);
				waiting.extend(regions.values().filter(|n| n.parent == Some(id) && n.level > 0));
			}
			assert!(waiting.is_empty());
		}
		assert!(deeper_first > 100 && spaced_early > 100, "{deeper_first} {spaced_early}");
	}

	/// Each place is known before the region that fits it splits, and that region passes the
	/// connection there when it has no other connection and the place is within its turn.
	#[test]
	fn regions_fit_the_places_already_known() {
		let (mut fitted, mut exact) = (0, 0);
		for case in cases() {
			let state = case.layout(&RspDistanceConfig::default()).state;
			let decided = |origin: Origin| match origin {
				Origin::Decided(n) => n,
				other => panic!("{other:?}"),
			};
			let splits: BTreeMap<RspNodeId, (usize, &crate::RspGraphSplit)> = state
				.statements
				.iter()
				.filter_map(|s| match &s.requirement {
					RspLayoutStatement::Split { parent, split, .. } => Some((*parent, (decided(s.origin), split))),
					_ => None,
				})
				.collect();
			let mut levels = BTreeMap::new();
			let mut exits: BTreeMap<RspNodeId, Vec<(usize, f64)>> = BTreeMap::new();
			for s in &state.statements {
				match s.requirement {
					RspLayoutStatement::Region(node) => {
						levels.insert(node.id, node.level);
					}
					RspLayoutStatement::Exit { edge, region, angle, .. } => exits.entry(region).or_default().push((edge, angle)),
					_ => {}
				}
			}
			for s in &state.statements {
				let RspLayoutStatement::Place { edge, region, level, place } = s.requirement else {
					continue;
				};
				let (at, split) = splits[&region];
				assert!(decided(s.origin) < at, "a place arrives before its region splits");
				assert!(level <= levels[&region] && place.abs() <= 1.0);
				if level != levels[&region] {
					continue;
				}
				fitted += 1;
				let limit = RspGraphSubdivisionConfig::default().orientation_jitter.sin();
				if let [(only, angle)] = exits[&region].as_slice() {
					if place.abs() <= limit {
						assert_eq!(*only, edge);
						let direction = split.child_directions().find(|(child, _)| *child == split.exit_children[&edge]).unwrap().1;
						assert!((crate::crossing_place(direction, *angle) - place).abs() < 1e-9);
						exact += 1;
					}
				}
			}
		}
		assert!(fitted > 1000 && exact > 100, "{fitted} {exact}");
	}

	/// Settings change what worlds are like, never whether they work (`docs/flexible-settings.md`).
	#[test]
	fn every_setting_gives_a_complete_layout() {
		for seed in 0..4 {
			for depth in 0..=4 {
				for design in [single_node_design(depth), start_end_design(depth)] {
					for loop_weight in [0.0, 0.5, 1.0] {
						for off_route_priority in [0.05, 0.6, 1.0] {
							for jitter in [0.0, 15.0, 90.0f64] {
								for (strict, weak) in [(2.0f64, 2.0f64), (20.0, 60.0), (45.0, 85.0)] {
									for line_up in [true, false] {
										let subdivision =
											RspGraphSubdivisionConfig { orientation_jitter: jitter.to_radians(), off_route_priority, line_up };
										let config = RspDistanceConfig {
											angle_tolerance: strict.to_radians(),
											weak_angle_tolerance: weak.to_radians(),
											..RspDistanceConfig::default()
										};
										let layout = resolve_layout(&design, &mut Dice::new(seed), loop_weight, &subdivision, &config).unwrap();
										assert!(layout.history.graphs.last().unwrap().nodes.values().all(|n| n.level == 0));
										assert_eq!(crate::validate_priorities(&layout.history), Ok(()));
										assert_eq!(
											validate_placement(&layout.history, &layout.separations, &layout.placement, &config),
											Ok(()),
											"seed {seed} depth {depth} {subdivision:?} {config:?}"
										);
									}
								}
							}
						}
					}
				}
			}
		}
	}

	/// Every path has room for its doors, whatever the settings: door widths over their whole range,
	/// tolerances, jitters, loops and both designs.
	#[test]
	fn every_setting_keeps_paths_clear() {
		let mut widened = 0;
		for seed in 0..12 {
			for depth in 0..=4 {
				for design in [single_node_design(depth), start_end_design(depth)] {
					for (i, door) in [0.02, 0.2, DEFAULT_DOOR, 0.4, crate::MAX_DOOR].into_iter().enumerate() {
						for (strict, weak) in [(2.0f64, 2.0f64), (20.0, 60.0), (45.0, 85.0)] {
							let subdivision = RspGraphSubdivisionConfig {
								orientation_jitter: [0.0f64, 15.0, 90.0][(seed as usize + i) % 3].to_radians(),
								off_route_priority: [0.05, 0.6, 1.0][(seed as usize / 3) % 3],
								line_up: seed % 2 == 0,
							};
							let config = RspDistanceConfig {
								angle_tolerance: strict.to_radians(),
								weak_angle_tolerance: weak.to_radians(),
								door,
								..RspDistanceConfig::default()
							};
							let loop_weight = [0.0, 0.5, 1.0][seed as usize % 3];
							let layout = resolve_layout(&design, &mut Dice::new(seed), loop_weight, &subdivision, &config);
							let layout = layout.unwrap_or_else(|e| panic!("{e:?}: seed {seed} depth {depth} {subdivision:?} {config:?}"));
							let context = || format!("seed {seed} depth {depth} {subdivision:?} {config:?}");
							assert_eq!(validate_placement(&layout.history, &layout.separations, &layout.placement, &config), Ok(()), "{}", context());
							assert_eq!(validate_clear_paths(&layout.history, &layout.placement, &config), Ok(()), "{}", context());
							widened += bindings(&layout.state).values().filter(|b| b.bound == Some(RspBound::Clearance)).count();
						}
					}
				}
			}
		}
		assert!(widened > 100, "{widened}");
	}

	/// Writes `target/rsp-layout/start-end-depth-{2,3}.decisions.md`: the first seed of each without
	/// and with a turn.
	#[test]
	fn writes_decision_logs() {
		let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../target/rsp-layout");
		std::fs::create_dir_all(dir).unwrap();
		for (levels, turns) in [(2, false), (3, true)] {
			let log = (0..50)
				.map(|seed| case(start_end_design(levels), seed, DEFAULT_LOOP_WEIGHT).layout(&RspDistanceConfig::default()))
				.map(|decisions| layout_decisions_markdown(&decisions.state))
				.find(|log| log.contains("turns at added nodes") == turns)
				.expect("a world of each kind");
			assert!(log.contains("spacing of design region D0") && log.contains("split 0: ") && log.contains("refines"));
			assert!(log.contains("; fits edge ["));
			std::fs::write(format!("{dir}/start-end-depth-{levels}.decisions.md"), log).unwrap();
		}
	}

	#[test]
	fn placements_satisfy_every_constraint() {
		for case in cases() {
			for tolerance in tolerances() {
				for turns in [false, true] {
					let config = RspDistanceConfig { turns, ..config(tolerance) };
					let layout = case.layout(&config);
					assert_eq!(validate_placement(&layout.history, &layout.separations, &layout.placement, &config), Ok(()));
				}
			}
		}
	}

	#[test]
	fn every_spacing_is_minimal() {
		for case in cases().into_iter().step_by(3) {
			let history = case.history();
			for tolerance in tolerances() {
				let config = config(tolerance);
				let RspLayoutDecisions { placement, separations, .. } = case.layout(&config);
				for (parent, spacing) in &placement.spacings {
					let mut shrunk = placement.spacings.clone();
					shrunk.insert(*parent, spacing * 0.99);
					let squeezed = RspPlacement { positions: place_from_spacings(&history, &placement.design, &shrunk), ..placement.clone() };
					assert!(validate_placement(&history, &separations, &squeezed, &config).is_err());
				}
				for k in 0..placement.design.len() {
					let mut design = placement.design.clone();
					design[k].spacing *= 0.99;
					let squeezed = RspPlacement { positions: place_from_spacings(&history, &design, &placement.spacings), ..placement.clone() };
					assert!(validate_placement(&history, &separations, &squeezed, &config).is_err());
				}
			}
		}
	}

	#[test]
	fn small_cases() {
		let config = bare();
		let resolve = |case: &Case| case.layout(&config).placement;

		let single = resolve(&case(single_node_design(0), 1, DEFAULT_LOOP_WEIGHT));
		assert_eq!(single.positions, BTreeMap::from([(RspNodeId(0), RspPoint::default())]));

		let pair = resolve(&case(start_end_design(0), 1, DEFAULT_LOOP_WEIGHT));
		assert_eq!(pair.positions[&RspNodeId(0)], RspPoint::default());
		let end = pair.positions[&RspNodeId(1)];
		assert!((end.x - 1.0).abs() < 1e-12 && end.y.abs() < 1e-12, "{end:?}");

		// loop_weight 0 deals no closed triangles; take a seed that starts with a binary split.
		let (binary_case, binary) = (0..20)
			.map(|seed| case(single_node_design(1), seed, 0.0))
			.map(|case| (case.history(), case))
			.find(|(history, _)| history.splits[0][&RspNodeId(0)].children.len() == 2)
			.map(|(history, case)| (case, history))
			.expect("a binary split");
		let placed = resolve(&binary_case);
		let children = &binary.splits[0][&RspNodeId(0)].children;
		let distance = length_point(placed.positions[&children[1]] - placed.positions[&children[0]]);
		assert!((distance - 1.0).abs() < 1e-12, "{distance}");
	}

	#[test]
	fn children_sit_exactly_along_their_pattern_directions() {
		for case in cases().into_iter().step_by(5) {
			let RspLayoutDecisions { history, placement, .. } = case.layout(&RspDistanceConfig::default());
			for (parent, split) in history.splits.iter().flatten() {
				for (child, direction) in split.child_directions() {
					let d = placement.positions[&child] - placement.positions[parent];
					let deviation = wrap_angle(d.y.atan2(d.x) - direction).abs();
					assert!(deviation < 1e-9, "{deviation}");
				}
			}
		}
	}

	#[test]
	fn resolution_is_deterministic() {
		let case = case(start_end_design(3), 9, DEFAULT_LOOP_WEIGHT);
		let config = RspDistanceConfig::default();
		assert_eq!(case.layout(&config), case.layout(&config));
	}

	#[test]
	fn unsupported_inputs_are_errors() {
		let try_layout = |design: RspDesign| case(design, 0, DEFAULT_LOOP_WEIGHT).try_layout(&RspDistanceConfig::default());
		for priority in [-0.1, 1.5, f32::NAN] {
			assert_eq!(try_layout(start_end_design(0).connect(1, 2, priority)), Err(RspLayoutError::InvalidConfig));
		}
		let ok = case(start_end_design(1), 2, DEFAULT_LOOP_WEIGHT);
		for bad in [
			RspDistanceConfig { gap: 0.0, ..Default::default() },
			RspDistanceConfig { angle_tolerance: 0.0, ..Default::default() },
			RspDistanceConfig { weak_angle_tolerance: 0.1, ..Default::default() },
			RspDistanceConfig { weak_angle_tolerance: 1.6, ..Default::default() },
		] {
			assert_eq!(ok.try_layout(&bad), Err(RspLayoutError::InvalidConfig));
		}
	}

	#[test]
	fn report_compactness() {
		let mut total = 0.0;
		let mut count = 0usize;
		for case in cases() {
			let RspLayoutDecisions { history, placement, .. } = case.layout(&config(20.0_f64.to_radians()));
			for c in &history.graphs.last().unwrap().constraints {
				total += length_point(placement.positions[&c.subject] - placement.positions[&c.reference]);
				count += 1;
			}
		}
		eprintln!("hierarchical compaction, every edge straight: mean edge length {:.2} gaps", total / count as f64);
	}

	fn at(x: f64, y: f64) -> RspPoint {
		RspPoint::new(x, y)
	}

	/// Two sides along +X, and one edge from node `reference` of the first to node `subject` of the
	/// second, east within 20°.
	fn two_sides(a: Subtree, b: Subtree, reference: u32, subject: u32) -> Result<(RspBinding, Vec<Turn>), String> {
		let (reference, subject) = (RspNodeId(reference), RspNodeId(subject));
		let offset = relative(&b, subject) - relative(&a, reference);
		let (left, right) = (RspNodeId(100), RspNodeId(200));
		let members = [
			Member { id: left, direction: at(-0.5, 0.0), subtree: &a, legs: &[] },
			Member { id: right, direction: at(0.5, 0.0), subtree: &b, legs: &[] },
		];
		let crossing = (left, right, reference, subject, offset, 0.0, 20.0_f64.to_radians().tan());
		compact_with_turns(&members, &BTreeMap::from([((left, right), 0.0)]), &[crossing], &[], 1.0, &RspDoorFit::new(DEFAULT_DOOR).unwrap(), TurnSearch::Every, &BTreeMap::new())
	}

	#[test]
	fn an_edge_turns_where_its_direction_would_stretch() {
		// Four gaps sideways: straight, the edge needs 4 / tan 20° ≈ 11 gaps between the sides.
		let (binding, turns) = two_sides(vec![(RspNodeId(1), at(0.0, 0.0))], vec![(RspNodeId(2), at(0.0, 4.0))], 1, 2).unwrap();
		assert_eq!((binding.spacing, binding.bound), (2.0, Some(RspBound::Separation)));
		// Out one gap, across, in one gap.
		assert_eq!(turns, vec![Turn { crossing: 0, points: [at(0.0, 0.0), at(0.0, 4.0)] }]);

		// A quarter gap sideways keeps its direction at one gap, so it stays straight.
		let (binding, turns) = two_sides(vec![(RspNodeId(1), at(0.0, 0.0))], vec![(RspNodeId(2), at(0.0, 0.25))], 1, 2).unwrap();
		assert_eq!((binding.spacing, turns), (1.0, vec![]));

		// Less than a gap sideways, the sides stay far enough apart to keep its added nodes a gap apart.
		let (binding, turns) = two_sides(vec![(RspNodeId(1), at(0.0, 0.0))], vec![(RspNodeId(2), at(0.0, 0.9))], 1, 2).unwrap();
		assert_eq!((binding.bound, turns.len()), (Some(RspBound::Clearance), 1));
		assert!(binding.spacing < 0.9 / 20.0_f64.to_radians().tan());
		assert!((length_point(turns[0].points[1] - turns[0].points[0]) - 1.0).abs() < 1e-8);
	}

	#[test]
	fn an_edge_turns_one_gap_beyond_everything_on_its_side() {
		// Node 3 reaches two gaps further than the edge's own endpoint.
		let left = vec![(RspNodeId(1), at(0.0, 0.0)), (RspNodeId(3), at(2.0, -3.0))];
		let (binding, turns) = two_sides(left, vec![(RspNodeId(2), at(0.0, 6.0))], 1, 2).unwrap();
		assert_eq!(binding.spacing, 4.0);
		assert_eq!(turns, vec![Turn { crossing: 0, points: [at(1.0, 0.0), at(1.0, 6.0)] }]);
	}

	#[test]
	fn an_edge_does_not_turn_through_another_node() {
		// Node 3 sits right in the way out, so only the straight edge is clear.
		let left = vec![(RspNodeId(1), at(0.0, 0.0)), (RspNodeId(3), at(2.0, 0.0))];
		let (binding, turns) = two_sides(left, vec![(RspNodeId(2), at(0.0, 4.0))], 1, 2).unwrap();
		assert_eq!((binding.bound, turns), (Some(RspBound::Direction), vec![]));
	}

	/// Every edge of the final graph turns at most once and keeps its direction where it leaves and
	/// arrives; nothing else about the history changes.
	#[test]
	fn turns_add_two_nodes_and_change_nothing_else() {
		let mut turned = 0;
		for case in cases() {
			let turning = RspDistanceConfig::default();
			let with = case.layout(&turning);
			let without = case.layout(&RspDistanceConfig { turns: false, ..turning });
			let history = without.history.clone();
			let (before, after) = (history.graphs.last().unwrap(), with.history.graphs.last().unwrap());
			assert_eq!(with.history.splits, history.splits);
			assert_eq!(with.history.graphs[..history.graphs.len() - 1], history.graphs[..history.graphs.len() - 1]);
			assert_eq!(with.separations, without.separations);

			let parts: BTreeMap<usize, Option<RspNodeId>> = crossing_edges(&history).iter().map(|c| (c.edge, c.parent)).collect();
			let (mut added, mut edges) = (0, std::collections::BTreeSet::new());
			for statement in &with.state.statements {
				let RspLayoutStatement::AddedNodes { edge, split, nodes: [first, second] } = statement.requirement else {
					continue;
				};
				let edge = with.edges[edge];
				turned += 1;
				assert!(edges.insert(edge), "edge {edge} turns twice");
				let original = before.constraints[edge];
				let split = (!with.placement.design.iter().any(|r| r.id == split)).then_some(split);
				assert_eq!(split, parts[&edge]);
				for node in [first, second].map(|id| after.nodes[&id]) {
					assert_eq!((node.parent, node.level, node.priority), (split, 0, edge_priority(before, &original)));
					assert!(node.id.0 >= history.next_id());
				}
				assert_eq!(after.constraints[edge], margen_rsp::RspConstraint { subject: first, ..original });
				let legs = &after.constraints[before.constraints.len() + added..][..2];
				assert_eq!((legs[0].reference, legs[0].subject), (first, second));
				assert_eq!(legs[1], margen_rsp::RspConstraint { reference: second, ..original });
				for (a, b) in [(original.reference, first), (second, original.subject)] {
					let d = with.placement.positions[&b] - with.placement.positions[&a];
					assert!(wrap_angle(d.y.atan2(d.x) - f64::from(original.angle)).abs() < 1e-6);
				}
				added += 2;
			}
			assert_eq!(after.nodes.len(), before.nodes.len() + added);
			assert_eq!(after.constraints.len(), before.constraints.len() + added);
			// Straight edges are compared without clear paths, so a spacing may differ for those.
			let cleared = bindings(&with.state).values().any(|b| b.bound == Some(RspBound::Clearance));
			if added == 0 && !cleared {
				assert_eq!(with.placement, without.placement);
			}
		}
		assert!(turned > 50, "{turned}");
	}

	#[test]
	fn weak_edges_bend_further_and_strong_ones_do_not() {
		let config = RspDistanceConfig::default();
		assert_eq!(config.edge_tolerance(1.0), config.angle_tolerance);
		assert!((config.edge_tolerance(0.0) - config.weak_angle_tolerance).abs() < 1e-12);
		assert!((config.edge_tolerance(0.5) - 40.0_f64.to_radians()).abs() < 1e-12);
		// With priorities below 1, some edges bend past the strict tolerance and none past their own.
		let mut bent = false;
		for case in cases() {
			let RspLayoutDecisions { history, separations, placement, .. } = case.layout(&config);
			assert_eq!(validate_placement(&history, &separations, &placement, &config), Ok(()));
			let last = history.graphs.last().unwrap();
			for c in &last.constraints {
				let d = placement.positions[&c.subject] - placement.positions[&c.reference];
				let deviation = wrap_angle(d.y.atan2(d.x) - f64::from(c.angle)).abs();
				if edge_priority(last, c) == 1.0 {
					assert!(deviation <= config.angle_tolerance + 1e-9);
				} else if deviation > config.angle_tolerance + 1e-6 {
					bent = true;
				}
			}
		}
		assert!(bent);
	}
}

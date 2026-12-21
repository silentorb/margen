//! Layout (`docs/rsp-flow.md`): turns a design into a placed graph, by decisions in the
//! resolution system (`margen_resolution`, `docs/resolution.md`).
//!
//! The design's requirements ([`RspRequirement`]) enter first, strongest first; one that conflicts
//! with those already in force is dropped. Then the world is one region like any other, defined
//! by relative facts that arrive in any order, its distances last:
//! - **Arrangement** (unknown): how the design's rooms lie around each other (`design.rs`). It
//!   adds the rooms, the design regions above them (a room with what hangs from it), the sides
//!   between each design region's members, and the connections that cross them.
//! - **Split** (unknown): a room's or region's contents. It can be decided as soon as the region
//!   exists, at the region's priority, so regions split in priority order whatever their level. It
//!   adds the children, the sides between them (separations), the edges that cross those sides,
//!   and which child carries each of the region's own connections.
//! - **Place** (known): where along the side between two regions their connection passes
//!   ([`crossing_place`]). It is a piece of both regions' boundary. Whichever splits first
//!   decides it, and the other turns its pattern to fit.
//! - **Spacing** (unknown): how far apart a region's children (or a design region's members) sit.
//!   It waits for its region's whole contents but lends them no priority. Solved by `compaction`,
//!   the smallest spacing that keeps its separations, its directions, and every path and way out
//!   of the region clear, deciding with it which of the edges that part there turn
//!   ([`compact_with_turns`]). Each edge that turns adds two nodes, which are leaves of that region
//!   from then on.
//!
//! No decision states a largest distance: every fact is a direction, a place or a minimum. So a
//! region can always be completed, whatever is already known about it, by sitting further out.
//!
//! Layout decisions only add: none removes a node. Every node splits at most once and an edge
//! turns at most once, so the number of decisions is bounded by the design's levels.

use margen_resolution::{
	columns_key, decisions_markdown, key_markdown, resolve, solvers_key, statements_markdown, Conflict, Origin, Outcome, Problem, Rules, Scope, Solver,
	State, Statement, StatementId, Status, Task, Unknown, UnknownId,
};
use margen_rsp::{RspAngle, RspConstraint, RspGraph, RspNode, RspNodeId, RspPoint};
use mythic_dice::Dice;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::f64::consts::PI;

use crate::design::{arrange, DesignModel, RspArrangement, RspDesign, RspGroupMember, RspRequirement, MAX_DESIGN_ROOMS};
use crate::distances::{
	compact, compact_with_turns, design_anchors, edge_priority, place_from_spacings, relative, unit, CrossingInput, Member, RspBinding, RspBound,
	RspDesignRegion, RspDistanceConfig, RspPlacement, Subtree, TurnSearch,
};
use crate::graph_subdivision::{
	clamp_off_route_priority, crossing_place, history_from_splits, split_exits, RspAim, RspExit, RspGraphHistory, RspGraphSplit,
	RspGraphSubdivisionConfig,
};
use crate::layout::RspLayoutError;
use crate::passages::RspDoorFit;
use crate::reach::{outline_edges, pass_arms, spread_arms, RspArm, RspOutlineVertex, LONG_ARM};
use crate::separations::{derive_separations, separations_of_split, RspSeparation};
use crate::FormSequence;

/// One entry of the layout store: a requirement, or a known decided from them.
///
/// Edges are numbered in the order they are made: the design's first, then each split's.
/// [`RspLayoutDecisions::edges`] gives each one's index in the final graph. `within` is the region
/// a fact lies inside: a design region, or the room or region that split.
#[derive(Clone, Debug, PartialEq)]
pub enum RspLayoutStatement {
	/// Given: what the design asks for.
	Requirement(RspRequirement),
	/// Known: the design as arranged, its rooms and its connections with their directions. The
	/// last `joins` connections join rooms that nothing else joined.
	Design { rooms: Vec<RspNode>, connections: Vec<RspConstraint>, joins: usize },
	/// A region exists: a design room, a design region, or a split's child.
	Region(RspNode),
	/// Known: a design region's members (rooms or design regions), each with its offset from the
	/// region's anchor, and the member carrying each of its exits.
	DesignRegion { region: RspNodeId, members: Vec<(RspNodeId, RspPoint)>, exits: Vec<(usize, RspNodeId)> },
	/// Two regions are connected, the subject at `angle` from the reference. The edge keeps within
	/// its tolerance of it: all of it, or where it leaves and arrives when it turns
	/// ([`RspLayoutStatement::AddedNodes`]).
	Edge {
		edge: usize,
		within: RspNodeId,
		reference: RspNodeId,
		subject: RspNodeId,
		angle: f64,
	},
	/// An edge leaves a region, which may be the one it was made for or a descendant carrying it.
	Exit { edge: usize, region: RspNodeId, angle: f64, is_reference: bool },
	/// Known: where an edge passes the side between two regions of `level`, for the region that has
	/// yet to fit it (or the ancestor that will hand it down).
	Place { edge: usize, region: RspNodeId, level: i32, place: f64 },
	/// Known: a region's children, in its pattern, and the child carrying each of its exits.
	/// `siblings` numbers the split's own edges. Separations between its children refine it.
	Split { parent: RspNodeId, split: RspGraphSplit, siblings: Vec<usize> },
	/// Everything under `subject` lies at least the gap beyond everything under `reference`.
	Separation { within: RspNodeId, separation: RspSeparation },
	/// Known: the spacing of a region's children, where it puts the leaves under it relative to its
	/// anchor, the leaf at the end of each of its exits with its priority, and the legs of every
	/// path inside it, by their two nodes. `within` is the region around it.
	Spacing {
		split: RspNodeId,
		within: Option<RspNodeId>,
		binding: RspBinding,
		subtree: Vec<(RspNodeId, RspPoint)>,
		ends: Vec<(usize, RspNodeId, f32)>,
		legs: Vec<[RspNodeId; 2]>,
	},
	/// Known: an edge turns at two added nodes, its reference's side first. The spacing decided
	/// with it places them. `split` is the region the edge crosses.
	AddedNodes { edge: usize, split: RspNodeId, nodes: [RspNodeId; 2] },
	/// Known: a region's arms (`docs/rsp.md`, Reach), from the design or its parent's, and a room's
	/// free arms that make up its size. An arm's `toward` is an edge number.
	Reach { node: RspNodeId, arms: Vec<RspArm> },
}

/// A question layout answers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RspLayoutUnknown {
	/// How the design's rooms lie around each other.
	Arrangement,
	/// What a region is made of.
	Split(RspNodeId),
	/// How far a region's children (or a design region's members) sit from its anchor.
	Spacing(RspNodeId),
}

/// A finished or stopped layout resolution: its requirements, knowns, unknowns and log.
pub type RspLayoutState = State<RspLayoutStatement, RspLayoutUnknown>;

/// The children of a split (or the members of a design region), each with its offset from the
/// anchor at spacing 1.
type Members = Vec<(RspNodeId, RspPoint)>;

/// What solvers and conversion use besides the store.
struct LayoutContext<'a> {
	dice: &'a mut Dice,
	loop_weight: f32,
	subdivision: &'a RspGraphSubdivisionConfig,
	distance: &'a RspDistanceConfig,
	/// How many times each design room subdivides.
	depth: i32,
	/// The design's requirements in force so far.
	model: DesignModel,
	/// The forms still to deal, by level.
	forms: BTreeMap<i32, FormSequence>,
	/// The regions at each edge's two ends so far (reference, subject), by edge.
	ends: Vec<[RspNode; 2]>,
	/// The next child's id, and the next added node's. Added nodes are numbered after every child
	/// there could be, so that turning an edge renumbers nothing else.
	next_child: u32,
	next_added: u32,
	/// Every region's arms so far, `toward` by edge number.
	arms: BTreeMap<RspNodeId, Vec<RspArm>>,
	/// The point at each arm's end of a room, parallel to its arms. Layout places them as leaves of
	/// the room's own contents; they are numbered down from below the design regions' ids.
	arm_ends: BTreeMap<RspNodeId, Vec<RspNodeId>>,
	/// The room of each arm's end.
	arm_rooms: BTreeMap<RspNodeId, RspNodeId>,
	/// Each room's arms and outline edges, as legs between its point and its arms' ends.
	arm_legs: BTreeMap<RspNodeId, Vec<[RspNodeId; 2]>>,
	next_arm: u32,
}

/// The id of the first arm's end: below every design region's, counting down.
const FIRST_ARM_END: u32 = u32::MAX - MAX_DESIGN_ROOMS as u32;

enum LayoutDecision {
	Arrangement(RspArrangement),
	Split(SplitDecision),
	Spacing(SpacingDecision),
}

struct SplitDecision {
	region: RspNode,
	split: RspGraphSplit,
	/// The region's exits: the edge, its angle, and whether the region is its reference.
	exits: Vec<(usize, f64, bool)>,
	/// Every place known for them: the edge, the level it is for, and the place.
	places: Vec<(usize, i32, f64)>,
	/// The edge the pattern turned to fit, and its place.
	fits: Option<(usize, f64)>,
}

struct SpacingDecision {
	split: RspNodeId,
	/// The region around the split.
	within: Option<RspNodeId>,
	binding: RspBinding,
	/// Where the spacing puts the leaves under the split, relative to its anchor.
	subtree: Subtree,
	ends: Vec<(usize, RspNodeId, f32)>,
	/// The legs of every path inside the split, except those of the edges that turn here.
	legs: Vec<[RspNodeId; 2]>,
	turns: Vec<EdgeTurn>,
}

/// An edge that turns: the leaves it joins, and where it turns, relative to the split's anchor.
struct EdgeTurn {
	edge: usize,
	ends: [RspNodeId; 2],
	priority: f32,
	points: [RspPoint; 2],
}

type LayoutRules<'a> = Rules<RspLayoutStatement, RspLayoutUnknown, LayoutDecision, LayoutContext<'a>>;
type LayoutSolver<'a> = Solver<RspLayoutStatement, RspLayoutUnknown, LayoutDecision, LayoutContext<'a>>;
type LayoutOutcome = Outcome<RspLayoutStatement, RspLayoutUnknown>;

/// Layout's output, with the decisions behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct RspLayoutDecisions {
	/// Every level, with layout's added nodes in the final graph ([`with_added_nodes`]). The first
	/// is the design as arranged.
	pub history: RspGraphHistory,
	/// The design's separations (one per pair of rooms), then each split's, in pass order.
	pub separations: Vec<RspSeparation>,
	pub placement: RspPlacement,
	/// Each edge's index in the final graph, by its number in the store.
	pub edges: Vec<usize>,
	/// The requirements dropped, by their index in the design, each with the conflict that
	/// dropped it.
	pub dropped: Vec<(usize, String)>,
	/// The resolution's store and log ([`layout_decisions_markdown`]).
	pub state: RspLayoutState,
}

/// The id of design region `g`: counted down from the top, so no room, child or added node ever
/// takes it.
fn group_id(g: usize) -> RspNodeId {
	RspNodeId(u32::MAX - g as u32)
}

/// Layout: `design`'s requirements in force (the weaker side of each conflict dropped), its rooms
/// arranged and subdivided until every node is at level 0, with every node as close to its
/// neighbours as the separations (with `distance.gap`) and each edge's direction tolerance allow,
/// in relative units. With `distance.turns`, an edge may turn through two added nodes instead of
/// pushing its sides apart.
pub fn resolve_layout(
	design: &RspDesign,
	dice: &mut Dice,
	loop_weight: f32,
	subdivision: &RspGraphSubdivisionConfig,
	distance: &RspDistanceConfig,
) -> Result<RspLayoutDecisions, RspLayoutError> {
	if !distance.is_valid() || design.requirements.iter().any(|r| !(0.0..=1.0).contains(&r.priority)) {
		return Err(RspLayoutError::InvalidConfig);
	}
	let depth = design.depth.max(0);
	let rooms = most_rooms(design) as u32;
	let splits = most_splits(depth);
	let max_decisions = (rooms as usize).saturating_mul((splits as usize).saturating_mul(2).saturating_add(1)).saturating_add(1);
	let rules = layout_rules(max_decisions);
	let forms = (1..=depth).map(|level| (level, FormSequence::new(dice))).collect();
	let mut context = LayoutContext {
		dice,
		loop_weight,
		subdivision,
		distance,
		depth,
		model: DesignModel::default(),
		forms,
		ends: Vec::new(),
		next_child: 0,
		next_added: 0,
		arms: BTreeMap::new(),
		arm_ends: BTreeMap::new(),
		arm_rooms: BTreeMap::new(),
		arm_legs: BTreeMap::new(),
		next_arm: FIRST_ARM_END,
	};
	let state = resolve(layout_problem(design), &rules, &mut context).map_err(|_| RspLayoutError::Unresolved)?;

	let arranged = state.statements.iter().find_map(|s| match &s.requirement {
		RspLayoutStatement::Design { rooms, connections, .. } => Some(RspGraph { nodes: rooms.iter().map(|n| (n.id, *n)).collect(), constraints: connections.clone() }),
		_ => None,
	});
	let arranged = arranged.ok_or(RspLayoutError::Unresolved)?;
	let (history, final_edges) = history_from_splits(&arranged, &decided_splits(&state), clamp_off_route_priority(subdivision.off_route_priority));
	let mut edges = vec![0; final_edges.len()];
	for (index, edge) in final_edges.into_iter().enumerate() {
		edges[edge] = index;
	}
	let design_regions = decided_design_regions(&state);
	let separations = derive_separations(&history, &design_separations(&state, &design_regions));
	let spacings: BTreeMap<RspNodeId, f64> = decided_spacings(&state).into_iter().filter(|(id, _)| !design_regions.iter().any(|r| r.id == *id)).collect();
	let mut positions = place_from_spacings(&history, &design_regions, &spacings);
	let anchors = design_anchors(&design_regions);
	let turns = decided_turns(&state, &edges);
	for turn in &turns {
		let anchor = positions.get(&turn.split).or_else(|| anchors.get(&turn.split)).copied().unwrap_or_default();
		positions.extend(turn.nodes.iter().zip(turn.offsets).map(|(node, offset)| (*node, anchor + offset)));
	}
	let region_ids: Vec<RspNodeId> = design_regions.iter().map(|r| r.id).collect();
	let before = history.graphs.last().map_or(0, |g| g.constraints.len());
	let reaches = final_reaches(&context.arms, &edges, &turns, &history, before);
	let history = with_added_nodes(&history, &turns, &positions, &region_ids);
	let placement = RspPlacement { positions, spacings, design: design_regions, gap: distance.gap, reaches };
	let dropped = state
		.entered
		.iter()
		.filter_map(|e| match (&e.conflict, state.statements[e.statement].origin) {
			(Some(conflict), Origin::Given(index)) => Some((index, conflict.clone())),
			_ => None,
		})
		.collect();
	Ok(RspLayoutDecisions { history, separations, placement, edges, dropped, state })
}

/// Every node's arms with `toward` as the index of its constraint in the final graph: `edges` maps
/// edge numbers, and an edge that turns leaves its subject from the third of its three
/// constraints, appended after the `before` the final graph had.
fn final_reaches(
	arms: &BTreeMap<RspNodeId, Vec<RspArm>>,
	edges: &[usize],
	turns: &[DecidedTurn],
	history: &RspGraphHistory,
	before: usize,
) -> BTreeMap<RspNodeId, Vec<RspArm>> {
	let last = history.graphs.last();
	arms.iter()
		.filter(|(_, arms)| !arms.is_empty())
		.map(|(node, arms)| {
			let arms = arms
				.iter()
				.map(|arm| {
					let toward = arm.toward.map(|e| {
						let index = edges[e];
						let turned = turns.iter().position(|t| t.edge == index);
						match (turned, last.map(|g| g.constraints[index].subject)) {
							(Some(k), Some(subject)) if subject == *node => before + 2 * k + 1,
							_ => index,
						}
					});
					RspArm { toward, ..*arm }
				})
				.collect();
			(*node, arms)
		})
		.collect()
}

/// A region's arms from the design or its parent; a room (level 0) also gets free arms up to its
/// size ([`RspDistanceConfig::directions`]), one atom long, and its arms along connections are at
/// least [`LONG_ARM`]. A room's arm ends are numbered.
/// `connections` are the region's edges with the direction each leaves it in.
fn settle_arms(node: &RspNode, mut arms: Vec<RspArm>, connections: &[(usize, f64)], context: &mut LayoutContext) -> Option<RspLayoutStatement> {
	if node.level == 0 {
		for arm in arms.iter_mut().filter(|a| a.toward.is_some()) {
			arm.length = arm.length.max(LONG_ARM);
		}
		let free = arms.iter().filter(|a| a.toward.is_none()).count();
		let wanted = context.distance.directions(connections.len()).saturating_sub(connections.len() + free);
		if wanted > 0 {
			let length = RspDoorFit::new(context.distance.door).map_or(0.0, |fit| fit.inner);
			let directions: Vec<f64> = connections.iter().map(|(_, a)| *a).chain(arms.iter().filter(|a| a.toward.is_none()).map(|a| a.angle)).collect();
			arms.extend(spread_arms(&directions, wanted, length, 0.0));
		}
		let ends: Vec<RspNodeId> = arms
			.iter()
			.map(|_| {
				let id = RspNodeId(context.next_arm);
				context.next_arm -= 1;
				context.arm_rooms.insert(id, node.id);
				id
			})
			.collect();
		if !ends.is_empty() {
			let bare: Vec<f64> = connections.iter().filter(|(edge, _)| !arms.iter().any(|a| a.toward == Some(*edge))).map(|(_, angle)| *angle).collect();
			let vertex = |v: RspOutlineVertex| match v {
				RspOutlineVertex::Point => node.id,
				RspOutlineVertex::Arm(k) => ends[k],
			};
			let mut legs: Vec<[RspNodeId; 2]> = ends.iter().map(|id| [node.id, *id]).collect();
			legs.extend(outline_edges(&arms, &bare).into_iter().map(|[a, b]| [vertex(a), vertex(b)]));
			context.arm_legs.insert(node.id, legs);
			context.arm_ends.insert(node.id, ends);
		}
	}
	if arms.is_empty() {
		return None;
	}
	context.arms.insert(node.id, arms.clone());
	Some(RspLayoutStatement::Reach { node: node.id, arms })
}

/// The most rooms `design` can have: those it counts or names, up to [`MAX_DESIGN_ROOMS`].
fn most_rooms(design: &RspDesign) -> usize {
	use crate::design::RspRequirementKind as K;
	let most = design
		.requirements
		.iter()
		.map(|r| match r.kind {
			K::Rooms(n) => n,
			K::Connected(a, b) | K::Direction { from: a, to: b, .. } => a.max(b) as usize + 1,
			K::Reach { room, toward: crate::design::RspReachToward::Room(to), .. } => room.max(to) as usize + 1,
			K::Reach { room, .. } => room as usize + 1,
		})
		.max()
		.unwrap_or(1);
	most.clamp(1, MAX_DESIGN_ROOMS)
}

/// The most splits a node of `level` can lead to: three children each time, down to level 0.
fn most_splits(level: i32) -> u32 {
	(0..level.max(0)).try_fold(0u32, |splits, _| splits.checked_mul(3)?.checked_add(1)).unwrap_or(u32::MAX)
}

/// A decided turn: its edge (by index in the final graph), the region it crosses, and its added
/// nodes with their offsets from that region's anchor.
struct DecidedTurn {
	edge: usize,
	split: RspNodeId,
	nodes: [RspNodeId; 2],
	offsets: [RspPoint; 2],
}

/// Every decided turn, in the order their nodes were added.
fn decided_turns(state: &RspLayoutState, edges: &[usize]) -> Vec<DecidedTurn> {
	let subtrees: BTreeMap<RspNodeId, &Subtree> = state
		.statements
		.iter()
		.filter_map(|s| match &s.requirement {
			RspLayoutStatement::Spacing { split, subtree, .. } => Some((*split, subtree)),
			_ => None,
		})
		.collect();
	state
		.statements
		.iter()
		.filter_map(|s| match s.requirement {
			RspLayoutStatement::AddedNodes { edge, split, nodes } => {
				Some(DecidedTurn { edge: edges[edge], split, nodes, offsets: nodes.map(|node| relative(subtrees[&split], node)) })
			}
			_ => None,
		})
		.collect()
}

/// `history` with each turning edge of its final graph replaced by three, through its two added
/// nodes. The first keeps the edge's index; the other two are appended. The outer two keep the
/// edge's intended direction, and the middle one's is the direction it runs in.
///
/// An added node has the edge's priority, and its parent is the split the edge crosses (none for a
/// design region's). Only the final graph holds it: no split made it, so `splits` stays as it was.
fn with_added_nodes(
	history: &RspGraphHistory,
	turns: &[DecidedTurn],
	positions: &BTreeMap<RspNodeId, RspPoint>,
	design_regions: &[RspNodeId],
) -> RspGraphHistory {
	let mut history = history.clone();
	if let Some(last) = history.graphs.last_mut() {
		for turn in turns {
			let c = last.constraints[turn.edge];
			let priority = edge_priority(last, &c);
			let [first, second] = turn.nodes;
			let parent = (!design_regions.contains(&turn.split)).then_some(turn.split);
			for id in turn.nodes {
				last.nodes.insert(id, RspNode { id, level: 0, parent, priority });
			}
			let across = positions[&second] - positions[&first];
			last.constraints[turn.edge].subject = first;
			last.constraints.push(RspConstraint { reference: first, subject: second, angle: across.y.atan2(across.x) as f32 });
			last.constraints.push(RspConstraint { reference: second, subject: c.subject, angle: c.angle });
		}
	}
	history
}

/// The design's requirements, waiting to enter, and the one question to start from: how its
/// rooms are arranged.
fn layout_problem(design: &RspDesign) -> Problem<RspLayoutStatement, RspLayoutUnknown> {
	let statements = design
		.requirements
		.iter()
		.enumerate()
		.map(|(i, r)| Statement {
			requirement: RspLayoutStatement::Requirement(r.clone()),
			priority: r.priority,
			origin: Origin::Given(i),
			parent: None,
			scope: Scope::World,
			status: Status::Waiting,
		})
		.collect();
	let arrangement = Unknown { kind: RspLayoutUnknown::Arrangement, priority: 1.0, scope: Scope::World, prerequisites: Vec::new(), lends: true };
	Problem { statements, unknowns: vec![arrangement] }
}

/// What to decide about a region: its split, and its spacing, which waits for the split (and then
/// for the spacings inside it). `next` is the id the first gets; the spacing's is returned, always
/// one more than its split's.
fn post_region(region: &RspNode, next: UnknownId, unknowns: &mut Vec<Unknown<RspLayoutUnknown>>) -> UnknownId {
	let unknown = |kind, prerequisites, lends| Unknown { kind, priority: region.priority, scope: node_scope([region.id]), prerequisites, lends };
	unknowns.push(unknown(RspLayoutUnknown::Split(region.id), Vec::new(), true));
	unknowns.push(unknown(RspLayoutUnknown::Spacing(region.id), vec![vec![next]], false));
	next + 1
}

/// A new edge, and where it leaves the two regions it joins.
fn edge_statements(edge: usize, within: RspNodeId, c: &RspConstraint, priority: f32) -> [(RspLayoutStatement, f32, Scope); 3] {
	let angle = f64::from(c.angle);
	let exit = |region, is_reference| (RspLayoutStatement::Exit { edge, region, angle, is_reference }, priority, node_scope([region]));
	[
		(
			RspLayoutStatement::Edge { edge, within, reference: c.reference, subject: c.subject, angle },
			priority,
			node_scope([c.reference, c.subject, within]),
		),
		exit(c.reference, true),
		exit(c.subject, false),
	]
}

fn node_scope(nodes: impl IntoIterator<Item = RspNodeId>) -> Scope {
	Scope::Nodes(nodes.into_iter().map(|id| id.0 as usize).collect())
}

fn layout_rules<'a>(max_decisions: usize) -> LayoutRules<'a> {
	Rules { solvers: solver_table(), relevant, convert, enter, describe: describe_decision, max_decisions }
}

/// The arrangement sees the requirements in force; a split sees its region and what is known of
/// its boundary; a spacing sees what lies directly inside its region.
fn relevant(unknown: &Unknown<RspLayoutUnknown>, statement: &Statement<RspLayoutStatement>) -> bool {
	match unknown.kind {
		RspLayoutUnknown::Arrangement => matches!(statement.requirement, RspLayoutStatement::Requirement(_)),
		RspLayoutUnknown::Split(id) => match &statement.requirement {
			RspLayoutStatement::Region(node) => node.id == id,
			RspLayoutStatement::Exit { region, .. } | RspLayoutStatement::Place { region, .. } => *region == id,
			_ => false,
		},
		RspLayoutUnknown::Spacing(id) => match &statement.requirement {
			RspLayoutStatement::Region(node) => node.parent == Some(id) || node.id == id,
			RspLayoutStatement::Exit { region, .. } => *region == id,
			RspLayoutStatement::Split { parent, .. } => *parent == id,
			RspLayoutStatement::DesignRegion { region, .. } => *region == id,
			RspLayoutStatement::Separation { within, .. } | RspLayoutStatement::Edge { within, .. } => *within == id,
			RspLayoutStatement::Spacing { within, .. } => *within == Some(id),
			_ => false,
		},
	}
}

/// A requirement comes into force, unless it conflicts with those already in force.
fn enter(id: StatementId, state: &RspLayoutState, context: &mut LayoutContext) -> Result<LayoutOutcome, Conflict> {
	let entering = &state.statements[id];
	if let RspLayoutStatement::Requirement(requirement) = &entering.requirement {
		context.model = context.model.enter(&requirement.kind, entering.priority)?;
	}
	Ok(Outcome::default())
}

/// A statement added by an entry or a decision: the system sets its origin.
fn added(requirement: RspLayoutStatement, priority: f32, scope: Scope) -> Statement<RspLayoutStatement> {
	Statement { requirement, priority, origin: Origin::Decided(0), parent: None, scope, status: Status::Active }
}

fn separation_statement(within: RspNodeId, separation: RspSeparation, priority: f32, source: StatementId) -> Statement<RspLayoutStatement> {
	let scope = node_scope([separation.reference, separation.subject, within]);
	Statement { parent: Some(source), ..added(RspLayoutStatement::Separation { within, separation }, priority, scope) }
}

fn solver_table<'a>() -> Vec<LayoutSolver<'a>> {
	vec![
		Solver {
			name: "design-arrangement",
			description: "Arrangement: every loop group a convex shape of regular loops, every other connection a branch, at least 60° apart at every room; directions the requirements leave free chosen from the seed within what still fits, and each part nothing joins joined to the rest where there is room.",
			applies: |task| matches!(task.unknown.kind, RspLayoutUnknown::Arrangement),
			solve: solve_arrangement,
		},
		Solver {
			name: "pattern-split",
			description: "Split: the level's next form, turned to face the region's exits. Where the region at the other end of a connection has split already, the pattern turns within its limit to pass the strongest such connection at the same place; otherwise it takes a small random turn.",
			applies: |task| matches!(task.unknown.kind, RspLayoutUnknown::Split(_)),
			solve: solve_split,
		},
		Solver {
			name: "compaction",
			description: "Spacing: the smallest at which every separation between the children keeps the gap and every edge that parts there stays within its tolerance (the forces rule), and every path and way out of the region has room for its doors. Where keeping directions would push the children apart, the edges that make it smallest turn through two added nodes instead.",
			applies: |task| matches!(task.unknown.kind, RspLayoutUnknown::Spacing(_)),
			solve: solve_compaction,
		},
	]
}

fn solve_arrangement(_: &Task<RspLayoutStatement, RspLayoutUnknown>, context: &mut LayoutContext) -> Result<LayoutDecision, String> {
	Ok(LayoutDecision::Arrangement(arrange(&context.model, context.dice)?))
}

fn solve_split(task: &Task<RspLayoutStatement, RspLayoutUnknown>, context: &mut LayoutContext) -> Result<LayoutDecision, String> {
	let relevant = || task.relevant.iter().map(|s| &task.state.statements[*s].requirement);
	let region = relevant()
		.find_map(|s| match s {
			RspLayoutStatement::Region(node) => Some(*node),
			_ => None,
		})
		.ok_or("the region is unknown")?;
	let exits: Vec<(usize, f64, bool)> = relevant()
		.filter_map(|s| match s {
			RspLayoutStatement::Exit { edge, angle, is_reference, .. } => Some((*edge, *angle, *is_reference)),
			_ => None,
		})
		.collect();
	// The strongest connection with a place to fit; ties to the earlier edge.
	let strength = |edge: usize| context.ends[edge].iter().map(|n| n.priority).fold(1.0, f32::min);
	let places: Vec<(usize, i32, f64)> = relevant()
		.filter_map(|s| match s {
			RspLayoutStatement::Place { edge, level, place, .. } => Some((*edge, *level, *place)),
			_ => None,
		})
		.collect();
	let fits = places
		.iter()
		.filter(|(_, level, _)| *level == region.level)
		.map(|(edge, _, place)| (*edge, *place))
		.max_by(|(a, _), (b, _)| strength(*a).total_cmp(&strength(*b)).then(b.cmp(a)));
	let aim = fits.and_then(|(edge, place)| {
		let exit = exits.iter().position(|(e, ..)| *e == edge)?;
		let (_, edge_angle, is_reference) = exits[exit];
		Some(RspAim { exit, edge_angle, is_reference, place })
	});
	let directed: Vec<RspExit> =
		exits.iter().map(|(edge, angle, is_reference)| RspExit { edge: *edge, direction: if *is_reference { *angle } else { angle + PI } }).collect();
	let form = context.forms.get_mut(&region.level).ok_or("no forms at this level")?.deal(context.loop_weight);
	let split = split_exits(&directed, form, aim.as_ref(), &mut context.next_child, context.dice, context.subdivision);
	Ok(LayoutDecision::Split(SplitDecision { region, split, exits, places, fits }))
}

fn solve_compaction(task: &Task<RspLayoutStatement, RspLayoutUnknown>, context: &mut LayoutContext) -> Result<LayoutDecision, String> {
	let RspLayoutUnknown::Spacing(split) = task.unknown.kind else {
		return Err("not a spacing".into());
	};
	let relevant = || task.relevant.iter().map(|s| &task.state.statements[*s].requirement);
	let (members, carriers, search) = relevant().find_map(members_of).ok_or("nothing says how its nodes are arranged")?;
	let contents = child_contents(relevant(), &context.arms, &context.arm_ends, &context.arm_legs, context.distance.gap);
	let member_list: Vec<Member> =
		members.iter().map(|(id, direction)| Member { id: *id, direction: *direction, subtree: &contents[id].subtree, legs: &contents[id].legs }).collect();
	let separations: BTreeMap<(RspNodeId, RspNodeId), f64> = relevant()
		.filter_map(|s| match s {
			RspLayoutStatement::Separation { separation: s, .. } => Some(((s.reference, s.subject), f64::from(s.angle))),
			_ => None,
		})
		.collect();
	let mut edges: Vec<(usize, f32)> = Vec::new();
	let mut crossings: Vec<CrossingInput> = Vec::new();
	for s in relevant() {
		if let RspLayoutStatement::Edge { edge, reference: reference_side, subject: subject_side, angle, .. } = s {
			let (reference, a) = contents[reference_side].end(*edge);
			let (subject, b) = contents[subject_side].end(*edge);
			let offset = relative(&contents[subject_side].subtree, subject) - relative(&contents[reference_side].subtree, reference);
			let priority = a.min(b);
			edges.push((*edge, priority));
			crossings.push((*reference_side, *subject_side, reference, subject, offset, *angle, context.distance.edge_tolerance(priority).tan()));
		}
	}
	let ends: Vec<(usize, RspNodeId, f32)> = carriers
		.iter()
		.map(|(edge, child)| {
			let (leaf, priority) = contents[child].end(*edge);
			(*edge, leaf, priority)
		})
		.collect();
	let exits: Vec<(RspNodeId, f64)> = relevant()
		.filter_map(|s| match s {
			RspLayoutStatement::Exit { edge, angle, is_reference, .. } => {
				let (_, leaf, _) = ends.iter().find(|(e, ..)| e == edge)?;
				Some((*leaf, if *is_reference { *angle } else { angle + PI }))
			}
			_ => None,
		})
		.collect();
	let gap = context.distance.gap;
	let (mut binding, turns) = if context.distance.turns {
		let fit = RspDoorFit::new(context.distance.door).ok_or("the door doesn't fit the gap")?;
		compact_with_turns(&member_list, &separations, &crossings, &exits, gap, &fit, search, &context.arm_rooms)?
	} else {
		(compact(&member_list, &separations, &crossings, gap)?, Vec::new())
	};
	// A binding names rooms, not their arms' ends.
	for leaf in &mut binding.leaves {
		*leaf = context.arm_rooms.get(leaf).copied().unwrap_or(*leaf);
	}
	let mut legs: Vec<[RspNodeId; 2]> = contents.values().flat_map(|c| c.legs.iter()).copied().collect();
	for (k, (_, _, reference, subject, ..)) in crossings.iter().enumerate() {
		if !turns.iter().any(|turn| turn.crossing == k) {
			legs.push([*reference, *subject]);
		}
	}
	let turns = turns
		.into_iter()
		.map(|turn| {
			let (edge, priority) = edges[turn.crossing];
			let (_, _, reference, subject, ..) = crossings[turn.crossing];
			EdgeTurn { edge, ends: [reference, subject], priority, points: turn.points }
		})
		.collect();
	let mut subtree: Subtree = Vec::new();
	for (child, direction) in &members {
		let shift = *direction * binding.spacing;
		subtree.extend(contents[child].subtree.iter().map(|(leaf, p)| (*leaf, *p + shift)));
	}
	let within = relevant().find_map(|s| match s {
		RspLayoutStatement::Region(node) if node.id == split => Some(node.parent),
		_ => None,
	});
	Ok(LayoutDecision::Spacing(SpacingDecision { split, within: within.flatten(), binding, subtree, ends, legs, turns }))
}

/// The members a split or a design region places, each with its offset from the anchor at
/// spacing 1; the member carrying each of its exits; and how to search for the edges that turn.
/// A pattern has few edges, so every choice is tried; a design region may have many, so turns are
/// added one at a time while each makes the spacing smaller.
fn members_of(statement: &RspLayoutStatement) -> Option<(Members, Vec<(usize, RspNodeId)>, TurnSearch)> {
	match statement {
		RspLayoutStatement::DesignRegion { members, exits, .. } => Some((members.clone(), exits.clone(), TurnSearch::OneAtATime)),
		RspLayoutStatement::Split { split, .. } => Some((
			split.child_directions().map(|(child, direction)| (child, unit(direction))).collect(),
			split.exit_children.iter().map(|(edge, child)| (*edge, *child)).collect(),
			TurnSearch::Every,
		)),
		_ => None,
	}
}

/// A child of the region being spaced: its leaves around its anchor, where its exits end, and the
/// legs inside it.
struct Contents<'a> {
	node: RspNode,
	subtree: Cow<'a, Subtree>,
	ends: Cow<'a, [(usize, RspNodeId, f32)]>,
	legs: Cow<'a, [[RspNodeId; 2]]>,
}

impl Contents<'_> {
	/// The leaf at the end of one of the child's edges, with its priority: a room's arm's end where
	/// an arm leads along the edge. A room is otherwise its own end.
	fn end(&self, edge: usize) -> (RspNodeId, f32) {
		self.ends.iter().find(|(e, ..)| *e == edge).map_or((self.node.id, self.node.priority), |(_, leaf, priority)| (*leaf, *priority))
	}
}

/// What each child holds: what its spacing placed, or a room at its own anchor with its arms' ends
/// around it and its arms and outline as legs.
fn child_contents<'a>(
	statements: impl Iterator<Item = &'a RspLayoutStatement>,
	arms: &BTreeMap<RspNodeId, Vec<RspArm>>,
	arm_ends: &BTreeMap<RspNodeId, Vec<RspNodeId>>,
	arm_legs: &BTreeMap<RspNodeId, Vec<[RspNodeId; 2]>>,
	gap: f64,
) -> BTreeMap<RspNodeId, Contents<'a>> {
	let mut out: BTreeMap<RspNodeId, Contents> = BTreeMap::new();
	for s in statements {
		match s {
			RspLayoutStatement::Region(node) => {
				let mut contents = Contents { node: *node, subtree: Cow::Owned(vec![(node.id, RspPoint::default())]), ends: Cow::Borrowed(&[]), legs: Cow::Borrowed(&[]) };
				if let (Some(arms), Some(ids), Some(legs)) = (arms.get(&node.id), arm_ends.get(&node.id), arm_legs.get(&node.id)) {
					let mut subtree = vec![(node.id, RspPoint::default())];
					subtree.extend(arms.iter().zip(ids).map(|(arm, id)| (*id, arm.end(RspPoint::default(), gap))));
					let legs = legs.clone();
					let ends: Vec<(usize, RspNodeId, f32)> = arms.iter().zip(ids).filter_map(|(arm, id)| Some((arm.toward?, *id, node.priority))).collect();
					contents = Contents { subtree: Cow::Owned(subtree), ends: Cow::Owned(ends), legs: Cow::Owned(legs), ..contents };
				}
				out.insert(node.id, contents);
			}
			// Always later in the store than its region.
			RspLayoutStatement::Spacing { split: id, subtree, ends, legs, .. } => {
				if let Some(child) = out.get_mut(id) {
					(child.subtree, child.ends, child.legs) = (Cow::Borrowed(subtree), Cow::Borrowed(ends.as_slice()), Cow::Borrowed(legs.as_slice()));
				}
			}
			_ => {}
		}
	}
	out
}

fn convert(id: UnknownId, decision: &LayoutDecision, state: &RspLayoutState, context: &mut LayoutContext) -> LayoutOutcome {
	match decision {
		LayoutDecision::Arrangement(arrangement) => convert_arrangement(arrangement, state, context),
		LayoutDecision::Split(decision) => convert_split(id, decision, state, context),
		LayoutDecision::Spacing(decision) => convert_spacing(id, decision, state, context),
	}
}

/// The arrangement adds the design: its rooms, its design regions with their members and the
/// separations between them, and its connections, each crossing the design region whose members
/// it joins and leaving the rooms (and design regions) at its two ends. Each room then splits,
/// and each design region's spacing waits for its members'.
fn convert_arrangement(arrangement: &RspArrangement, state: &RspLayoutState, context: &mut LayoutContext) -> LayoutOutcome {
	let level = context.depth;
	let member_id = |member: RspGroupMember| match member {
		RspGroupMember::Room(room) => RspNodeId(room),
		RspGroupMember::Group(g) => group_id(g),
	};
	let rooms: Vec<RspNode> = (0..arrangement.rooms)
		.map(|r| RspNode { id: RspNodeId(r as u32), level, parent: None, priority: arrangement.priorities[r] })
		.collect();
	let connections: Vec<RspConstraint> = arrangement
		.connections
		.iter()
		.map(|c| RspConstraint { reference: RspNodeId(c.reference), subject: RspNodeId(c.subject), angle: c.angle as RspAngle })
		.collect();
	let joins = arrangement.connections.iter().filter(|c| c.default).count();
	let regions: Vec<RspNode> = arrangement
		.groups
		.iter()
		.enumerate()
		.map(|(g, group)| RspNode { id: group_id(g), level: level + 1, parent: group.parent.map(group_id), priority: arrangement.priorities[group.room as usize] })
		.collect();

	let mut statements = vec![added(RspLayoutStatement::Design { rooms: rooms.clone(), connections: connections.clone(), joins }, 1.0, Scope::World)];
	for room in &rooms {
		let within = arrangement.room_group[room.id.0 as usize].map(group_id);
		let node = RspNode { parent: within, ..*room };
		statements.push(added(RspLayoutStatement::Region(node), room.priority, node_scope([room.id].into_iter().chain(within))));
		let leaving: Vec<(usize, f64)> = connections
			.iter()
			.enumerate()
			.filter_map(|(edge, c)| {
				let angle = f64::from(c.angle);
				if c.reference == room.id {
					Some((edge, angle))
				} else if c.subject == room.id {
					Some((edge, angle + PI))
				} else {
					None
				}
			})
			.collect();
		if let Some(reach) = settle_arms(room, arrangement.arms[room.id.0 as usize].clone(), &leaving, context) {
			statements.push(added(reach, room.priority, node_scope([room.id])));
		}
	}
	for region in &regions {
		statements.push(added(RspLayoutStatement::Region(*region), region.priority, node_scope([region.id].into_iter().chain(region.parent))));
	}
	for (g, group) in arrangement.groups.iter().enumerate() {
		let region = &regions[g];
		let members: Members = group.members.iter().map(|(m, offset)| (member_id(*m), *offset)).collect();
		let exits: Vec<(usize, RspNodeId)> = group.exits.iter().map(|c| (*c, RspNodeId(group.room))).collect();
		let source = state.statements.len() + statements.len();
		statements.push(added(RspLayoutStatement::DesignRegion { region: region.id, members: members.clone(), exits }, region.priority, node_scope([region.id])));
		// Members sit at their rooms' offsets, so two members whose rooms a connection joins are
		// separated along it: they take its orientation and exact angle, as a split's children take
		// their sibling edge's.
		let member_room = |member: RspGroupMember| match member {
			RspGroupMember::Room(room) => room,
			RspGroupMember::Group(g) => arrangement.groups[g].room,
		};
		for (i, (a, p)) in group.members.iter().enumerate() {
			for (b, q) in &group.members[i + 1..] {
				let (ra, rb) = (member_room(*a), member_room(*b));
				let (a, b) = (member_id(*a), member_id(*b));
				let joining = connections.iter().find(|c| [c.reference.0, c.subject.0] == [ra, rb] || [c.reference.0, c.subject.0] == [rb, ra]);
				let separation = match joining {
					Some(c) if c.reference.0 == ra => RspSeparation { reference: a, subject: b, angle: c.angle },
					Some(c) => RspSeparation { reference: b, subject: a, angle: c.angle },
					None => {
						let d = *q - *p;
						RspSeparation { reference: a, subject: b, angle: d.y.atan2(d.x) as RspAngle }
					}
				};
				statements.push(separation_statement(region.id, separation, region.priority, source));
			}
		}
	}
	for (edge, (c, arranged)) in connections.iter().zip(&arrangement.connections).enumerate() {
		let within = group_id(arranged.group);
		let (a, b) = (rooms[c.reference.0 as usize], rooms[c.subject.0 as usize]);
		context.ends.push([a, b]);
		let priority = a.priority.min(b.priority);
		let sides = [c.reference, c.subject].map(|room| member_id(arrangement.member_holding(arranged.group, room.0)));
		let crossing = RspConstraint { reference: sides[0], subject: sides[1], ..*c };
		let [edge_statement, ..] = edge_statements(edge, within, &crossing, priority);
		statements.push(added(edge_statement.0, edge_statement.1, edge_statement.2));
		let angle = f64::from(c.angle);
		for (k, room) in [c.reference, c.subject].into_iter().enumerate() {
			let is_reference = k == 0;
			let mut leaving = vec![room];
			if sides[k] != room {
				leaving.push(sides[k]);
			}
			for region in leaving {
				statements.push(added(RspLayoutStatement::Exit { edge, region, angle, is_reference }, priority, node_scope([region])));
			}
		}
	}

	let first_child = arrangement.rooms as u32;
	context.next_child = first_child;
	context.next_added = first_child.saturating_add((arrangement.rooms as u32).saturating_mul(most_splits(level)).saturating_mul(3));
	let mut unknowns = Vec::new();
	let next = state.unknowns.len();
	let mut spacing_of: BTreeMap<RspNodeId, UnknownId> = BTreeMap::new();
	for room in rooms.iter().filter(|n| n.level > 0) {
		spacing_of.insert(room.id, post_region(room, next + unknowns.len(), &mut unknowns));
	}
	for (g, group) in arrangement.groups.iter().enumerate().rev() {
		let region = &regions[g];
		let prerequisites = group.members.iter().filter_map(|(m, _)| spacing_of.get(&member_id(*m)).map(|s| vec![*s])).collect();
		spacing_of.insert(region.id, next + unknowns.len());
		unknowns.push(Unknown { kind: RspLayoutUnknown::Spacing(region.id), priority: region.priority, scope: node_scope([region.id]), prerequisites, lends: false });
	}
	Outcome { statements, unknowns, ..Outcome::default() }
}

/// A decided split adds its children as regions, their separations and edges, hands the region's
/// exits down to the children carrying them, and gives each connection's place to the region at
/// its other end. The region's spacing now waits for its children's too.
fn convert_split(id: UnknownId, decision: &SplitDecision, state: &RspLayoutState, context: &mut LayoutContext) -> LayoutOutcome {
	let SplitDecision { region: parent, split, exits, places, .. } = decision;
	let within = parent.id;
	let off_route = clamp_off_route_priority(context.subdivision.off_route_priority);
	let children: BTreeMap<RspNodeId, RspNode> = split.child_nodes(parent, off_route).into_iter().map(|n| (n.id, n)).collect();
	let first_edge = context.ends.len();
	let siblings: Vec<usize> = (first_edge..first_edge + split.sibling_edges.len()).collect();

	let source = state.statements.len();
	let scope = node_scope(split.children.iter().copied().chain([within]));
	let mut statements = vec![added(RspLayoutStatement::Split { parent: parent.id, split: split.clone(), siblings: siblings.clone() }, parent.priority, scope)];
	statements.extend(separations_of_split(split).into_iter().map(|s| separation_statement(within, s, parent.priority, source)));
	statements.extend(children.values().map(|n| added(RspLayoutStatement::Region(*n), n.priority, node_scope([n.id, within]))));
	for (edge, c) in siblings.iter().zip(&split.sibling_edges) {
		let ends = [children[&c.reference], children[&c.subject]];
		context.ends.push(ends);
		let priority = ends[0].priority.min(ends[1].priority);
		statements.extend(edge_statements(*edge, within, c, priority).map(|(requirement, priority, scope)| added(requirement, priority, scope)));
	}

	// Each child's connections, with the direction each leaves it in; then its arms.
	let mut leaving: BTreeMap<RspNodeId, Vec<(usize, f64)>> = BTreeMap::new();
	for (edge, c) in siblings.iter().zip(&split.sibling_edges) {
		let angle = f64::from(c.angle);
		leaving.entry(c.reference).or_default().push((*edge, angle));
		leaving.entry(c.subject).or_default().push((*edge, angle + PI));
	}
	for &(edge, angle, is_reference) in exits {
		leaving.entry(split.exit_children[&edge]).or_default().push((edge, if is_reference { angle } else { angle + PI }));
	}
	let child_order: Vec<(RspNodeId, f64)> = split.child_directions().collect();
	let inputs: Vec<(f64, Vec<(usize, f64)>)> = child_order.iter().map(|(child, direction)| (*direction, leaving.get(child).cloned().unwrap_or_default())).collect();
	let parent_arms = context.arms.get(&parent.id).cloned().unwrap_or_default();
	let passed = pass_arms(&parent_arms, &inputs, |edge| {
		let carrier = split.exit_children.get(&edge)?;
		child_order.iter().position(|(child, _)| child == carrier)
	});
	for ((child, _), (arms, (_, connections))) in child_order.iter().zip(passed.into_iter().zip(&inputs)) {
		let node = children[child];
		if let Some(reach) = settle_arms(&node, arms, connections, context) {
			statements.push(added(reach, node.priority, node_scope([node.id])));
		}
	}

	let directions: BTreeMap<RspNodeId, f64> = split.child_directions().collect();
	for &(edge, angle, is_reference) in exits {
		let child = split.exit_children[&edge];
		let [reference, subject] = context.ends[edge];
		let other = if is_reference { subject } else { reference };
		let priority = reference.priority.min(subject.priority);
		context.ends[edge][usize::from(!is_reference)] = children[&child];
		statements.push(added(RspLayoutStatement::Exit { edge, region: child, angle, is_reference }, priority, node_scope([child])));
		// A region that has already split at this level, or never will, has nothing to fit.
		if context.subdivision.line_up && other.level >= parent.level {
			let place = crossing_place(directions[&child], angle);
			let piece = RspLayoutStatement::Place { edge, region: other.id, level: parent.level, place };
			statements.push(added(piece, priority, node_scope([other.id])));
		}
	}
	// Places for lower levels go on to the children that will fit them.
	for &(edge, level, place) in places.iter().filter(|(_, level, _)| *level < parent.level) {
		let child = split.exit_children[&edge];
		statements.push(added(RspLayoutStatement::Place { edge, region: child, level, place }, children[&child].priority, node_scope([child])));
	}

	let mut unknowns = Vec::new();
	let mut waits = Vec::new();
	let next = state.unknowns.len();
	for child in children.values().filter(|n| n.level > 0) {
		let spacing = post_region(child, next + unknowns.len(), &mut unknowns);
		waits.push((id + 1, vec![spacing]));
	}
	Outcome { statements, unknowns, waits, ..Outcome::default() }
}

/// A decided spacing becomes a known, which the region around it sees. Each edge it turns adds its
/// two nodes, as leaves of the spacing's subtree.
fn convert_spacing(id: UnknownId, decision: &SpacingDecision, state: &RspLayoutState, context: &mut LayoutContext) -> LayoutOutcome {
	let within = decision.within;
	let scope = || node_scope([decision.split].into_iter().chain(within));
	let mut subtree = decision.subtree.clone();
	let mut legs = decision.legs.clone();
	let mut turned = Vec::new();
	for turn in &decision.turns {
		let nodes = [RspNodeId(context.next_added), RspNodeId(context.next_added + 1)];
		context.next_added += 2;
		subtree.extend(nodes.into_iter().zip(turn.points));
		legs.extend([[turn.ends[0], nodes[0]], nodes, [nodes[1], turn.ends[1]]]);
		turned.push(added(RspLayoutStatement::AddedNodes { edge: turn.edge, split: decision.split, nodes }, turn.priority, scope()));
	}
	let spacing = RspLayoutStatement::Spacing { split: decision.split, within, binding: decision.binding.clone(), subtree, ends: decision.ends.clone(), legs };
	let mut statements = vec![added(spacing, state.unknowns[id].priority, scope())];
	statements.extend(turned);
	Outcome { statements, ..Outcome::default() }
}

/// Every decided split, by region, with the numbers of its own edges.
fn decided_splits(state: &RspLayoutState) -> BTreeMap<RspNodeId, (&RspGraphSplit, &[usize])> {
	state
		.statements
		.iter()
		.filter_map(|s| match &s.requirement {
			RspLayoutStatement::Split { parent, split, siblings } => Some((*parent, (split, siblings.as_slice()))),
			_ => None,
		})
		.collect()
}

/// Every decided spacing, by region.
fn decided_spacings(state: &RspLayoutState) -> BTreeMap<RspNodeId, f64> {
	state
		.statements
		.iter()
		.filter_map(|s| match &s.requirement {
			RspLayoutStatement::Spacing { split, binding, .. } => Some((*split, binding.spacing)),
			_ => None,
		})
		.collect()
}

/// The design regions as placed, parents first.
fn decided_design_regions(state: &RspLayoutState) -> Vec<RspDesignRegion> {
	let spacings = decided_spacings(state);
	let parents: BTreeMap<RspNodeId, Option<RspNodeId>> = state
		.statements
		.iter()
		.filter_map(|s| match &s.requirement {
			RspLayoutStatement::Region(node) => Some((node.id, node.parent)),
			_ => None,
		})
		.collect();
	state
		.statements
		.iter()
		.filter_map(|s| match &s.requirement {
			RspLayoutStatement::DesignRegion { region, members, .. } => Some(RspDesignRegion {
				id: *region,
				parent: parents.get(region).copied().flatten(),
				members: members.clone(),
				spacing: spacings.get(region).copied().unwrap_or(0.0),
			}),
			_ => None,
		})
		.collect()
}

/// The design's separations, one for each pair of rooms: the one between the members holding
/// them in the design region where they part. Design region by design region, parents first, in
/// the order of their members' separations.
fn design_separations(state: &RspLayoutState, regions: &[RspDesignRegion]) -> Vec<RspSeparation> {
	let members: BTreeMap<RspNodeId, &RspDesignRegion> = regions.iter().map(|r| (r.id, r)).collect();
	fn rooms_under(id: RspNodeId, members: &BTreeMap<RspNodeId, &RspDesignRegion>, out: &mut Vec<RspNodeId>) {
		match members.get(&id) {
			Some(region) => {
				for (member, _) in &region.members {
					rooms_under(*member, members, out);
				}
			}
			None => out.push(id),
		}
	}
	let under = |id: RspNodeId| {
		let mut out = Vec::new();
		rooms_under(id, &members, &mut out);
		out
	};
	let mut out = Vec::new();
	for region in regions {
		for s in &state.statements {
			if let RspLayoutStatement::Separation { within, separation } = &s.requirement {
				if *within == region.id {
					for reference in under(separation.reference) {
						for subject in under(separation.subject) {
							out.push(RspSeparation { reference, subject, angle: separation.angle });
						}
					}
				}
			}
		}
	}
	out
}

fn describe_unknown(unknown: &RspLayoutUnknown) -> String {
	match unknown {
		RspLayoutUnknown::Arrangement => "arrangement of the design".to_string(),
		RspLayoutUnknown::Split(region) => format!("split of region {}", region.0),
		RspLayoutUnknown::Spacing(split) if split.0 > u32::MAX - MAX_DESIGN_ROOMS as u32 => format!("spacing of design region {}", describe_node(*split)),
		RspLayoutUnknown::Spacing(split) => format!("spacing of split {}", split.0),
	}
}

/// A node's id; a design region's as `D` and its number.
fn describe_node(id: RspNodeId) -> String {
	if id.0 > u32::MAX - MAX_DESIGN_ROOMS as u32 { format!("D{}", u32::MAX - id.0) } else { id.0.to_string() }
}

fn describe_split(split: &RspGraphSplit) -> String {
	let children: Vec<String> = split.children.iter().map(|child| child.0.to_string()).collect();
	format!("{:?} at {:.0}°, children {}", split.form, split.rotation.to_degrees(), children.join(", "))
}

fn describe_requirement(requirement: &RspRequirement) -> String {
	use crate::design::RspRequirementKind as K;
	match requirement.kind {
		K::Rooms(n) => format!("requires {n} rooms"),
		K::Connected(a, b) => format!("requires rooms {a} and {b} connected"),
		K::Direction { from, to, angle } => format!("requires room {to} at {:.0}° from room {from}", angle.to_degrees()),
		K::Reach { room, toward: crate::design::RspReachToward::Room(to), length } => format!("requires room {room} to reach {length:.2} gaps toward room {to}"),
		K::Reach { room, toward: crate::design::RspReachToward::Angle(angle), length } => {
			format!("requires room {room} to reach {length:.2} gaps at {:.0}°", angle.to_degrees())
		}
	}
}

fn describe_statement(statement: &RspLayoutStatement) -> String {
	match statement {
		RspLayoutStatement::Requirement(requirement) => describe_requirement(requirement),
		RspLayoutStatement::Design { rooms, connections, joins } => {
			let connections: Vec<String> =
				connections.iter().map(|c| format!("{}–{} at {:.0}°", c.reference.0, c.subject.0, c.angle.to_degrees())).collect();
			let joined = if *joins > 0 { format!(", the last {joins} joining parts nothing else joins") } else { String::new() };
			format!("design: {} rooms; connections {}{joined}", rooms.len(), if connections.is_empty() { "none".to_string() } else { connections.join(", ") })
		}
		RspLayoutStatement::Region(node) => format!("region {}, level {}", describe_node(node.id), node.level),
		RspLayoutStatement::DesignRegion { region, members, .. } => {
			let members: Vec<String> = members.iter().map(|(m, _)| describe_node(*m)).collect();
			format!("design region {}: {}", describe_node(*region), members.join(", "))
		}
		RspLayoutStatement::Edge { edge, reference, subject, angle, .. } => {
			format!("edge [{edge}]: {}–{} at {:.0}°", describe_node(*reference), describe_node(*subject), angle.to_degrees())
		}
		RspLayoutStatement::Exit { edge, region, .. } => format!("edge [{edge}] leaves region {}", describe_node(*region)),
		RspLayoutStatement::Place { edge, region, level, place } => {
			format!("edge [{edge}] passes region {} at {place:.2}, for level {level}", region.0)
		}
		RspLayoutStatement::Split { parent, split, .. } => format!("split {}: {}", parent.0, describe_split(split)),
		RspLayoutStatement::Separation { separation: s, .. } => {
			format!("{} separated from {} at {:.0}°", describe_node(s.subject), describe_node(s.reference), s.angle.to_degrees())
		}
		RspLayoutStatement::Spacing { split, binding, subtree, .. } => {
			format!("{}: {:.2}, {} leaves placed", describe_unknown(&RspLayoutUnknown::Spacing(*split)), binding.spacing, subtree.len())
		}
		RspLayoutStatement::AddedNodes { edge, nodes: [a, b], .. } => format!("edge [{edge}] turns at added nodes {} and {}", a.0, b.0),
		RspLayoutStatement::Reach { node, arms } => {
			let arms: Vec<String> = arms
				.iter()
				.map(|arm| match arm.toward {
					Some(edge) => format!("{:.2} along edge [{edge}]", arm.length),
					None => format!("{:.2} at {:.0}°", arm.length, arm.angle.to_degrees()),
				})
				.collect();
			format!("region {} reaches {}", describe_node(*node), arms.join(", "))
		}
	}
}

fn describe_decision(decision: &LayoutDecision) -> String {
	let decision = match decision {
		LayoutDecision::Arrangement(arrangement) => {
			let regions: Vec<String> = arrangement
				.groups
				.iter()
				.enumerate()
				.map(|(g, group)| format!("D{g} around room {}", group.room))
				.collect();
			let joins = arrangement.connections.iter().filter(|c| c.default).count();
			return format!(
				"{} rooms, {} connections ({joins} joining parts); {}",
				arrangement.rooms,
				arrangement.connections.len(),
				if regions.is_empty() { "a single room".to_string() } else { regions.join(", ") }
			);
		}
		LayoutDecision::Split(SplitDecision { split, fits: None, .. }) => return describe_split(split),
		LayoutDecision::Split(SplitDecision { split, fits: Some((edge, place)), .. }) => {
			return format!("{}; fits edge [{edge}] at {place:.2}", describe_split(split));
		}
		LayoutDecision::Spacing(decision) => decision,
	};
	let spacing = format!("{:.2}", decision.binding.spacing);
	let spacing = match (decision.binding.bound, decision.binding.leaves.as_slice()) {
		(Some(RspBound::Separation), [a, b]) => format!("{spacing}, to separate {} and {}", a.0, b.0),
		(Some(RspBound::Clearance), [a, b]) => format!("{spacing}, to keep the paths at {} and {} clear", a.0, b.0),
		(Some(RspBound::Direction), [a, b]) => format!("{spacing}, to keep the direction of {}–{}", a.0, b.0),
		_ => spacing,
	};
	let turns: Vec<String> = decision.turns.iter().map(|turn| format!("[{}]", turn.edge)).collect();
	match turns.as_slice() {
		[] => spacing,
		[edge] => format!("{spacing}; edge {edge} turns"),
		edges => format!("{spacing}; edges {} turn", edges.join(", ")),
	}
}

/// The decision log of a layout resolution as Markdown: the requirements as they entered, one row
/// per decision, the store (given requirement `[i]` is row i), and the keys.
pub fn layout_decisions_markdown(state: &RspLayoutState) -> String {
	let unknowns = [
		("arrangement of the design", "How the design's rooms lie around each other: every connection's direction, the design regions, and the connections joining parts nothing else joins."),
		("split of region *n*", "What region n is made of: its form, how it is turned, and which child carries each of its connections."),
		("spacing of split *n*", "How far the children of node n sit from its anchor, along their pattern's directions."),
		("spacing of design region D*g*", "How far the members of design region g sit from its anchor, along their directions from it."),
	];
	let decisions = [
		("*n* rooms, *c* connections; D*g* around room *r*", "The design's rooms and connections as arranged, and each design region: a room and what hangs from it."),
		("*form* at *r*°, children …", "The region splits in that form, turned by r."),
		("fits edge [*e*] at *p*", "The region at the other end of edge e split first and passes it at p: −1 to 1 across the side, 0 in the middle. This region turns towards passing it at the same place."),
		("*s*, to separate *a* and *b*", "Spacing s, in gaps: any closer and nodes a and b (or an added node beside one) would break the separation between their sides."),
		("*s*, to keep the direction of *a*–*b*", "Spacing s, in gaps: any closer and the edge from a to b would leave its tolerance."),
		("*s*, to keep the paths at *a* and *b* clear", "Spacing s, in gaps: any closer and a path or a way out of the region at node a would leave too little room for its doors beside node b or its paths."),
		("edge [*e*] turns", "Edge e (numbered in the order edges are made) runs through two added nodes: straight, it would need a larger spacing or pass too close to another node."),
	];
	let key = |rows: &[(&str, &str)]| rows.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
	[
		entered_markdown(state),
		decisions_markdown(&state.statements, &state.unknowns, &state.log, describe_unknown),
		statements_markdown(&state.statements, describe_statement),
		key_markdown("Column", &columns_key()),
		key_markdown("Unknown", &key(&unknowns)),
		key_markdown("Solver", &solvers_key(&solver_table())),
		key_markdown("Decision", &key(&decisions)),
	]
	.join("\n")
}

/// The requirements in the order they entered, with the conflict that dropped each one that didn't.
fn entered_markdown(state: &RspLayoutState) -> String {
	let mut out = String::from("| Requirement | Priority | Outcome |\n| --- | --- | --- |\n");
	for entered in &state.entered {
		let outcome = match &entered.conflict {
			Some(conflict) => format!("dropped: {conflict}"),
			None => "in force".to_string(),
		};
		let requirement = describe_statement(&state.statements[entered.statement].requirement);
		out.push_str(&format!("| [{}] {requirement} | {:.2} | {outcome} |\n", entered.statement, entered.priority));
	}
	out
}

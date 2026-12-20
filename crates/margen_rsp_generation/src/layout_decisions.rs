//! Layout (`docs/rsp-flow.md`): turns a design into a placed graph, by decisions in the
//! resolution system (`margen_resolution`, `docs/resolution.md`).
//!
//! RSP's layout stages merge into this one, one at a time (task 0014). Graph subdivision,
//! separations and distances have. A region is defined by relative facts that arrive in any
//! order, and its distances come last:
//! - **Split** (unknown): a region's contents. It can be decided as soon as the region exists, at
//!   the region's priority, so regions split in priority order whatever their level. It adds the
//!   children, the sides between them (separations), the edges that cross those sides, and which
//!   child carries each of the region's own connections.
//! - **Place** (known): where along the side between two regions their connection passes
//!   ([`crossing_place`]). It is a piece of both regions' boundary. Whichever splits first
//!   decides it, and the other turns its pattern to fit.
//! - **Spacing** (unknown): how far apart a region's children sit. It waits for its region's whole
//!   contents but lends them no priority. Solved by `compaction`, the smallest spacing that keeps
//!   its separations, its directions, and every path and way out of the region clear, deciding with
//!   it which of the edges that part there turn ([`compact_with_turns`]).
//!   Each edge that turns adds two nodes, which are leaves of that region from then on.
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
use margen_rsp::{RspConstraint, RspGraph, RspNode, RspNodeId, RspPoint};
use mythic_dice::Dice;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::f64::consts::PI;

use crate::distances::{
	compact, compact_with_turns, design_directions, design_pair_directions, edge_priority, place_from_spacings, relative, unit, CrossingInput, Member,
	RspBinding, RspBound, RspDistanceConfig, RspPlacement, Subtree,
};
use crate::graph_subdivision::{
	clamp_off_route_priority, crossing_place, history_from_splits, split_exits, RspAim, RspExit, RspGraphHistory, RspGraphSplit,
	RspGraphSubdivisionConfig,
};
use crate::layout::RspLayoutError;
use crate::passages::RspDoorFit;
use crate::separations::{derive_separations, design_separation, separations_of_split, RspSeparation};
use crate::FormSequence;

/// One entry of the layout store: a requirement, or a known decided from them.
///
/// Edges are numbered in the order they are made: the design's first, then each split's.
/// [`RspLayoutDecisions::edges`] gives each one's index in the final graph. `within` is the region
/// a fact lies inside (`None`: the design).
#[derive(Clone, Debug, PartialEq)]
pub enum RspLayoutStatement {
	/// The two design nodes lie along the edge joining them. Entering adds their separation.
	Design(RspSeparation),
	/// A region exists: a design node, or a split's child.
	Region(RspNode),
	/// Two regions are connected, the subject at `angle` from the reference. The edge keeps within
	/// its tolerance of it: all of it, or where it leaves and arrives when it turns
	/// ([`RspLayoutStatement::AddedNodes`]).
	Edge {
		edge: usize,
		within: Option<RspNodeId>,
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
	Separation { within: Option<RspNodeId>, separation: RspSeparation },
	/// Known: the spacing of a region's children, where it puts the leaves under it relative to its
	/// anchor, the leaf at the end of each of its exits with its priority, and the legs of every
	/// path inside it, by their two nodes. `within` is the region around it.
	Spacing {
		split: Option<RspNodeId>,
		within: Option<RspNodeId>,
		binding: RspBinding,
		subtree: Vec<(RspNodeId, RspPoint)>,
		ends: Vec<(usize, RspNodeId, f32)>,
		legs: Vec<[RspNodeId; 2]>,
	},
	/// Known: an edge turns at two added nodes, its reference's side first. The spacing decided
	/// with it places them. `split` is the region the edge crosses.
	AddedNodes { edge: usize, split: Option<RspNodeId>, nodes: [RspNodeId; 2] },
}

/// A question layout answers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RspLayoutUnknown {
	/// What a region is made of.
	Split(RspNodeId),
	/// How far a region's children sit from its anchor (`None`: how far apart the design nodes sit).
	Spacing(Option<RspNodeId>),
}

/// A finished or stopped layout resolution: its requirements, knowns, unknowns and log.
pub type RspLayoutState = State<RspLayoutStatement, RspLayoutUnknown>;

/// The children of a split (or the design nodes), each with its direction from the anchor.
type Arrangement = Vec<(RspNodeId, RspPoint)>;

/// What solvers and conversion use besides the store.
struct LayoutContext<'a> {
	dice: &'a mut Dice,
	loop_weight: f32,
	subdivision: &'a RspGraphSubdivisionConfig,
	distance: &'a RspDistanceConfig,
	/// The forms still to deal, by level.
	forms: BTreeMap<i32, FormSequence>,
	/// The regions at each edge's two ends so far (reference, subject), by edge.
	ends: Vec<[RspNode; 2]>,
	/// The next child's id, and the next added node's. Added nodes are numbered after every child
	/// there could be, so that turning an edge renumbers nothing else.
	next_child: u32,
	next_added: u32,
}

enum LayoutDecision {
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
	split: Option<RspNodeId>,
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
	/// Every level, with layout's added nodes in the final graph ([`with_added_nodes`]).
	pub history: RspGraphHistory,
	/// The design's separation, then each split's, in pass order.
	pub separations: Vec<RspSeparation>,
	pub placement: RspPlacement,
	/// Each edge's index in the final graph, by its number in the store.
	pub edges: Vec<usize>,
	/// The resolution's store and log ([`layout_decisions_markdown`]).
	pub state: RspLayoutState,
}

/// Layout: `design` subdivided until every node is at level 0, with every node as close to its
/// neighbours as the separations (with `distance.gap`) and each edge's direction tolerance allow,
/// in relative units. With `distance.turns`, an edge may turn through two added nodes instead of
/// pushing its sides apart.
pub fn resolve_layout(
	design: &RspGraph,
	dice: &mut Dice,
	loop_weight: f32,
	subdivision: &RspGraphSubdivisionConfig,
	distance: &RspDistanceConfig,
) -> Result<RspLayoutDecisions, RspLayoutError> {
	let separation = design_separation(design)?;
	if !distance.is_valid() {
		return Err(RspLayoutError::InvalidConfig);
	}
	let problem = layout_problem(design, separation);
	let most_splits = design.nodes.values().map(|n| most_splits(n.level)).fold(0u32, u32::saturating_add);
	let rules = layout_rules((most_splits as usize).saturating_mul(2).saturating_add(1));
	let first_child = design.nodes.keys().last().map_or(0, |id| id.0.saturating_add(1));
	let levels = design.nodes.values().map(|n| n.level).max().unwrap_or(0);
	let forms = (1..=levels).map(|level| (level, FormSequence::new(dice))).collect();
	let mut context = LayoutContext {
		dice,
		loop_weight,
		subdivision,
		distance,
		forms,
		ends: design.constraints.iter().map(|c| [design.nodes[&c.reference], design.nodes[&c.subject]]).collect(),
		next_child: first_child,
		next_added: first_child.saturating_add(most_splits.saturating_mul(3)),
	};
	let state = resolve(problem, &rules, &mut context).map_err(|_| RspLayoutError::Unresolved)?;

	let (history, final_edges) = history_from_splits(design, &decided_splits(&state), clamp_off_route_priority(subdivision.off_route_priority));
	let mut edges = vec![0; final_edges.len()];
	for (index, edge) in final_edges.into_iter().enumerate() {
		edges[edge] = index;
	}
	let separations = derive_separations(&history)?;
	let decided = decided_spacings(&state);
	let spacings: BTreeMap<RspNodeId, f64> = decided.iter().filter_map(|(split, spacing)| split.map(|id| (id, *spacing))).collect();
	let design_spacing = decided.get(&None).copied().unwrap_or(0.0);
	let mut positions = place_from_spacings(&history, &design_directions(&history, separation.as_ref()), design_spacing, &spacings);
	let turns = decided_turns(&state, &edges);
	for turn in &turns {
		let anchor = turn.split.map_or_else(RspPoint::default, |split| positions[&split]);
		positions.extend(turn.nodes.iter().zip(turn.offsets).map(|(node, offset)| (*node, anchor + offset)));
	}
	let history = with_added_nodes(&history, &turns, &positions);
	let placement = RspPlacement { positions, spacings, design_spacing, gap: distance.gap };
	Ok(RspLayoutDecisions { history, separations, placement, edges, state })
}

/// The most splits a node of `level` can lead to: three children each time, down to level 0.
fn most_splits(level: i32) -> u32 {
	(0..level.max(0)).try_fold(0u32, |splits, _| splits.checked_mul(3)?.checked_add(1)).unwrap_or(u32::MAX)
}

/// A decided turn: its edge (by index in the final graph), the split it crosses, and its added nodes with their offsets from
/// that split's anchor.
struct DecidedTurn {
	edge: usize,
	split: Option<RspNodeId>,
	nodes: [RspNodeId; 2],
	offsets: [RspPoint; 2],
}

/// Every decided turn, in the order their nodes were added.
fn decided_turns(state: &RspLayoutState, edges: &[usize]) -> Vec<DecidedTurn> {
	let subtrees: BTreeMap<Option<RspNodeId>, &Subtree> = state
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
/// An added node has the edge's priority, and its parent is the split the edge crosses (none for
/// the design's). Only the final graph holds it: no split made it, so `splits` stays as it was.
fn with_added_nodes(history: &RspGraphHistory, turns: &[DecidedTurn], positions: &BTreeMap<RspNodeId, RspPoint>) -> RspGraphHistory {
	let mut history = history.clone();
	if let Some(last) = history.graphs.last_mut() {
		for turn in turns {
			let c = last.constraints[turn.edge];
			let priority = edge_priority(last, &c);
			let [first, second] = turn.nodes;
			for id in turn.nodes {
				last.nodes.insert(id, RspNode { id, level: 0, parent: turn.split, priority });
			}
			let across = positions[&second] - positions[&first];
			last.constraints[turn.edge].subject = first;
			last.constraints.push(RspConstraint { reference: first, subject: second, angle: across.y.atan2(across.x) as f32 });
			last.constraints.push(RspConstraint { reference: second, subject: c.subject, angle: c.angle });
		}
	}
	history
}

/// The design as requirements, and what to decide about each of its nodes. The design's spacing
/// waits for theirs.
fn layout_problem(design: &RspGraph, separation: Option<RspSeparation>) -> Problem<RspLayoutStatement, RspLayoutUnknown> {
	let mut requirements: Vec<(RspLayoutStatement, f32, Scope)> =
		separation.iter().map(|s| (RspLayoutStatement::Design(*s), 1.0, node_scope([s.reference, s.subject]))).collect();
	requirements.extend(design.nodes.values().map(|n| (RspLayoutStatement::Region(*n), n.priority, node_scope([n.id]))));
	for (edge, c) in design.constraints.iter().enumerate() {
		requirements.extend(edge_statements(edge, None, c, edge_priority(design, c)));
	}
	let statements = requirements
		.into_iter()
		.enumerate()
		.map(|(i, (requirement, priority, scope))| Statement { requirement, priority, origin: Origin::Given(i), parent: None, scope, status: Status::Waiting })
		.collect();

	let mut unknowns = Vec::new();
	let mut contents = Vec::new();
	for node in design.nodes.values().filter(|n| n.level > 0) {
		contents.push(vec![post_region(node, unknowns.len(), &mut unknowns)]);
	}
	if let Some(s) = separation {
		unknowns.push(Unknown {
			kind: RspLayoutUnknown::Spacing(None),
			priority: 1.0,
			scope: node_scope([s.reference, s.subject]),
			prerequisites: contents,
			lends: false,
		});
	}
	Problem { statements, unknowns }
}

/// What to decide about a region: its split, and its spacing, which waits for the split (and then
/// for the spacings inside it). `next` is the id the first gets; the spacing's is returned, always
/// one more than its split's.
fn post_region(region: &RspNode, next: UnknownId, unknowns: &mut Vec<Unknown<RspLayoutUnknown>>) -> UnknownId {
	let unknown = |kind, prerequisites, lends| Unknown { kind, priority: region.priority, scope: node_scope([region.id]), prerequisites, lends };
	unknowns.push(unknown(RspLayoutUnknown::Split(region.id), Vec::new(), true));
	unknowns.push(unknown(RspLayoutUnknown::Spacing(Some(region.id)), vec![vec![next]], false));
	next + 1
}

/// A new edge, and where it leaves the two regions it joins.
fn edge_statements(edge: usize, within: Option<RspNodeId>, c: &RspConstraint, priority: f32) -> [(RspLayoutStatement, f32, Scope); 3] {
	let angle = f64::from(c.angle);
	let exit = |region, is_reference| (RspLayoutStatement::Exit { edge, region, angle, is_reference }, priority, node_scope([region]));
	[
		(
			RspLayoutStatement::Edge { edge, within, reference: c.reference, subject: c.subject, angle },
			priority,
			node_scope([c.reference, c.subject].into_iter().chain(within)),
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

/// A split sees its region and what is known of its boundary; a spacing sees what lies directly
/// inside its region.
fn relevant(unknown: &Unknown<RspLayoutUnknown>, statement: &Statement<RspLayoutStatement>) -> bool {
	match unknown.kind {
		RspLayoutUnknown::Split(id) => match &statement.requirement {
			RspLayoutStatement::Region(node) => node.id == id,
			RspLayoutStatement::Exit { region, .. } | RspLayoutStatement::Place { region, .. } => *region == id,
			_ => false,
		},
		RspLayoutUnknown::Spacing(id) => match &statement.requirement {
			RspLayoutStatement::Design(_) => id.is_none(),
			RspLayoutStatement::Region(node) => node.parent == id || Some(node.id) == id,
			RspLayoutStatement::Exit { region, .. } => Some(*region) == id,
			RspLayoutStatement::Split { parent, .. } => Some(*parent) == id,
			RspLayoutStatement::Separation { within, .. } | RspLayoutStatement::Edge { within, .. } => *within == id,
			RspLayoutStatement::Spacing { split, within, .. } => split.is_some() && *within == id,
			_ => false,
		},
	}
}

/// A requirement comes into force; the design adds its separation.
fn enter(id: StatementId, state: &RspLayoutState, _: &mut LayoutContext) -> Result<LayoutOutcome, Conflict> {
	let entering = &state.statements[id];
	let statements = match &entering.requirement {
		RspLayoutStatement::Design(separation) => vec![separation_statement(None, *separation, entering.priority, id)],
		_ => Vec::new(),
	};
	Ok(Outcome { statements, ..Outcome::default() })
}

/// A statement added by an entry or a decision: the system sets its origin.
fn added(requirement: RspLayoutStatement, priority: f32, scope: Scope) -> Statement<RspLayoutStatement> {
	Statement { requirement, priority, origin: Origin::Decided(0), parent: None, scope, status: Status::Active }
}

fn separation_statement(within: Option<RspNodeId>, separation: RspSeparation, priority: f32, source: StatementId) -> Statement<RspLayoutStatement> {
	let scope = node_scope([separation.reference, separation.subject].into_iter().chain(within));
	Statement { parent: Some(source), ..added(RspLayoutStatement::Separation { within, separation }, priority, scope) }
}

fn solver_table<'a>() -> Vec<LayoutSolver<'a>> {
	vec![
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
	let arrangement = relevant().find_map(arrangement_of).ok_or("nothing says how its nodes are arranged")?;
	let contents = child_contents(relevant());
	let members: Vec<Member> =
		arrangement.iter().map(|(id, direction)| Member { id: *id, direction: *direction, subtree: &contents[id].subtree, legs: contents[id].legs }).collect();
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
	let ends: Vec<(usize, RspNodeId, f32)> = relevant()
		.find_map(|s| match s {
			RspLayoutStatement::Split { split, .. } => Some(&split.exit_children),
			_ => None,
		})
		.into_iter()
		.flatten()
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
	let (binding, turns) = if context.distance.turns {
		let fit = RspDoorFit::new(context.distance.door).ok_or("the door doesn't fit the gap")?;
		compact_with_turns(&members, &separations, &crossings, &exits, gap, &fit)?
	} else {
		(compact(&members, &separations, &crossings, gap)?, Vec::new())
	};
	let mut legs: Vec<[RspNodeId; 2]> = contents.values().flat_map(|c| c.legs).copied().collect();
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
	for (child, direction) in &arrangement {
		let shift = *direction * binding.spacing;
		subtree.extend(contents[child].subtree.iter().map(|(leaf, p)| (*leaf, *p + shift)));
	}
	let within = relevant().find_map(|s| match s {
		RspLayoutStatement::Region(node) if Some(node.id) == split => node.parent,
		_ => None,
	});
	Ok(LayoutDecision::Spacing(SpacingDecision { split, within, binding, subtree, ends, legs, turns }))
}

/// The nodes a split or the design arranges, each with its unit direction from the anchor.
fn arrangement_of(statement: &RspLayoutStatement) -> Option<Arrangement> {
	match statement {
		RspLayoutStatement::Design(s) => Some(design_pair_directions(s)),
		RspLayoutStatement::Split { split, .. } => Some(split.child_directions().map(|(child, direction)| (child, unit(direction))).collect()),
		_ => None,
	}
}

/// A child of the region being spaced: its leaves around its anchor, where its exits end, and the
/// legs inside it.
struct Contents<'a> {
	node: RspNode,
	subtree: Cow<'a, Subtree>,
	ends: &'a [(usize, RspNodeId, f32)],
	legs: &'a [[RspNodeId; 2]],
}

impl Contents<'_> {
	/// The leaf at the end of one of the child's edges, with its priority. A leaf is its own end.
	fn end(&self, edge: usize) -> (RspNodeId, f32) {
		self.ends.iter().find(|(e, ..)| *e == edge).map_or((self.node.id, self.node.priority), |(_, leaf, priority)| (*leaf, *priority))
	}
}

/// What each child holds: what its spacing placed, or just itself at its own anchor.
fn child_contents<'a>(statements: impl Iterator<Item = &'a RspLayoutStatement>) -> BTreeMap<RspNodeId, Contents<'a>> {
	let mut out: BTreeMap<RspNodeId, Contents> = BTreeMap::new();
	for s in statements {
		match s {
			RspLayoutStatement::Region(node) => {
				out.insert(node.id, Contents { node: *node, subtree: Cow::Owned(vec![(node.id, RspPoint::default())]), ends: &[], legs: &[] });
			}
			// Always later in the store than its region.
			RspLayoutStatement::Spacing { split: Some(id), subtree, ends, legs, .. } => {
				if let Some(child) = out.get_mut(id) {
					(child.subtree, child.ends, child.legs) = (Cow::Borrowed(subtree), ends, legs);
				}
			}
			_ => {}
		}
	}
	out
}

fn convert(id: UnknownId, decision: &LayoutDecision, state: &RspLayoutState, context: &mut LayoutContext) -> LayoutOutcome {
	match decision {
		LayoutDecision::Split(decision) => convert_split(id, decision, state, context),
		LayoutDecision::Spacing(decision) => convert_spacing(id, decision, state, context),
	}
}

/// A decided split adds its children as regions, their separations and edges, hands the region's
/// exits down to the children carrying them, and gives each connection's place to the region at
/// its other end. The region's spacing now waits for its children's too.
fn convert_split(id: UnknownId, decision: &SplitDecision, state: &RspLayoutState, context: &mut LayoutContext) -> LayoutOutcome {
	let SplitDecision { region: parent, split, exits, places, .. } = decision;
	let within = Some(parent.id);
	let off_route = clamp_off_route_priority(context.subdivision.off_route_priority);
	let children: BTreeMap<RspNodeId, RspNode> = split.child_nodes(parent, off_route).into_iter().map(|n| (n.id, n)).collect();
	let first_edge = context.ends.len();
	let siblings: Vec<usize> = (first_edge..first_edge + split.sibling_edges.len()).collect();

	let source = state.statements.len();
	let scope = node_scope(split.children.iter().copied().chain(within));
	let mut statements = vec![added(RspLayoutStatement::Split { parent: parent.id, split: split.clone(), siblings: siblings.clone() }, parent.priority, scope)];
	statements.extend(separations_of_split(split).into_iter().map(|s| separation_statement(within, s, parent.priority, source)));
	statements.extend(children.values().map(|n| added(RspLayoutStatement::Region(*n), n.priority, node_scope([n.id].into_iter().chain(within)))));
	for (edge, c) in siblings.iter().zip(&split.sibling_edges) {
		let ends = [children[&c.reference], children[&c.subject]];
		context.ends.push(ends);
		let priority = ends[0].priority.min(ends[1].priority);
		statements.extend(edge_statements(*edge, within, c, priority).map(|(requirement, priority, scope)| added(requirement, priority, scope)));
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
	let scope = || if decision.split.is_none() { Scope::World } else { node_scope(decision.split.into_iter().chain(within)) };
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

/// Every decided spacing, by split (`None`: the design).
fn decided_spacings(state: &RspLayoutState) -> BTreeMap<Option<RspNodeId>, f64> {
	state
		.statements
		.iter()
		.filter_map(|s| match &s.requirement {
			RspLayoutStatement::Spacing { split, binding, .. } => Some((*split, binding.spacing)),
			_ => None,
		})
		.collect()
}

fn describe_unknown(unknown: &RspLayoutUnknown) -> String {
	match unknown {
		RspLayoutUnknown::Split(region) => format!("split of region {}", region.0),
		RspLayoutUnknown::Spacing(Some(split)) => format!("spacing of split {}", split.0),
		RspLayoutUnknown::Spacing(None) => "spacing of the design".to_string(),
	}
}

fn describe_split(split: &RspGraphSplit) -> String {
	let children: Vec<String> = split.children.iter().map(|child| child.0.to_string()).collect();
	format!("{:?} at {:.0}°, children {}", split.form, split.rotation.to_degrees(), children.join(", "))
}

fn describe_statement(statement: &RspLayoutStatement) -> String {
	match statement {
		RspLayoutStatement::Design(s) => format!("design: {} from {} at {:.0}°", s.subject.0, s.reference.0, s.angle.to_degrees()),
		RspLayoutStatement::Region(node) => format!("region {}, level {}", node.id.0, node.level),
		RspLayoutStatement::Edge { edge, reference, subject, angle, .. } => {
			format!("edge [{edge}]: {}–{} at {:.0}°", reference.0, subject.0, angle.to_degrees())
		}
		RspLayoutStatement::Exit { edge, region, .. } => format!("edge [{edge}] leaves region {}", region.0),
		RspLayoutStatement::Place { edge, region, level, place } => {
			format!("edge [{edge}] passes region {} at {place:.2}, for level {level}", region.0)
		}
		RspLayoutStatement::Split { parent, split, .. } => format!("split {}: {}", parent.0, describe_split(split)),
		RspLayoutStatement::Separation { separation: s, .. } => {
			format!("{} separated from {} at {:.0}°", s.subject.0, s.reference.0, s.angle.to_degrees())
		}
		RspLayoutStatement::Spacing { split, binding, subtree, .. } => {
			format!("{}: {:.2}, {} leaves placed", describe_unknown(&RspLayoutUnknown::Spacing(*split)), binding.spacing, subtree.len())
		}
		RspLayoutStatement::AddedNodes { edge, nodes: [a, b], .. } => format!("edge [{edge}] turns at added nodes {} and {}", a.0, b.0),
	}
}

fn describe_decision(decision: &LayoutDecision) -> String {
	let decision = match decision {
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

/// The decision log of a layout resolution as Markdown: one row per decision, the store (given
/// requirement `[i]` is row i), and the keys.
pub fn layout_decisions_markdown(state: &RspLayoutState) -> String {
	let unknowns = [
		("split of region *n*", "What region n is made of: its form, how it is turned, and which child carries each of its connections."),
		("spacing of split *n*", "How far the children of node n sit from its anchor, along their pattern's directions."),
		("spacing of the design", "How far apart the two design nodes sit."),
	];
	let decisions = [
		("*form* at *r*°, children …", "The region splits in that form, turned by r."),
		("fits edge [*e*] at *p*", "The region at the other end of edge e split first and passes it at p: −1 to 1 across the side, 0 in the middle. This region turns towards passing it at the same place."),
		("*s*, to separate *a* and *b*", "Spacing s, in gaps: any closer and nodes a and b (or an added node beside one) would break the separation between their sides."),
		("*s*, to keep the direction of *a*–*b*", "Spacing s, in gaps: any closer and the edge from a to b would leave its tolerance."),
		("*s*, to keep the paths at *a* and *b* clear", "Spacing s, in gaps: any closer and a path or a way out of the region at node a would leave too little room for its doors beside node b or its paths."),
		("edge [*e*] turns", "Edge e (numbered in the order edges are made) runs through two added nodes: straight, it would need a larger spacing or pass too close to another node."),
	];
	let key = |rows: &[(&str, &str)]| rows.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>();
	[
		decisions_markdown(&state.statements, &state.unknowns, &state.log, describe_unknown),
		statements_markdown(&state.statements, describe_statement),
		key_markdown("Column", &columns_key()),
		key_markdown("Unknown", &key(&unknowns)),
		key_markdown("Solver", &solvers_key(&solver_table())),
		key_markdown("Decision", &key(&decisions)),
	]
	.join("\n")
}

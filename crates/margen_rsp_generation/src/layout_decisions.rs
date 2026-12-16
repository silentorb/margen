//! Layout (`docs/rsp-flow.md`): turns the subdivided graph into positions, by decisions in the
//! resolution system (`margen_resolution`, `docs/resolution.md`).
//!
//! RSP's layout stages merge into this one, one at a time (task 0014). Separations and distances
//! have, so for now it has one kind of unknown: the **spacing** of a split, or of the two design
//! nodes.
//! - **Requirements:** the design, every split, and every final edge's direction within its
//!   tolerance. All are essential, so entering never conflicts. The design and each split add
//!   their separations as they enter, refining them.
//! - **Order:** a spacing waits on the spacings of its own children's splits. Everything under the
//!   top spacing inherits its priority, so the order is bottom-up whatever the priorities are.
//! - **Solver:** `compaction`, the closed-form smallest spacing, deciding with it which of the
//!   edges that part there turn ([`compact_with_turns`]).
//! - **Conversion:** a decided spacing becomes a known, with the positions it gives its subtree's
//!   leaves around the split's anchor. Each edge that turns adds two nodes, which are leaves of
//!   that subtree from then on.
//!
//! Layout decisions only add: none removes a node. An edge turns at most once, so layout adds at
//! most two nodes per edge of the final graph.

use margen_resolution::{
	columns_key, decisions_markdown, key_markdown, resolve, solvers_key, statements_markdown, Conflict, Origin, Outcome, Problem, Rules, Scope, Solver,
	State, Statement, StatementId, Status, Task, Unknown,
};
use margen_rsp::{RspConstraint, RspNode, RspNodeId, RspPoint};
use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::distances::{
	compact, compact_with_turns, crossing_edges, design_directions, design_pair_directions, edge_priority, place_from_spacings, relative, unit, CrossingInput, Member,
	RspBinding, RspBound, RspDistanceConfig, RspPlacement, Subtree,
};
use crate::graph_subdivision::{pattern_for, RspGraphHistory, RspGraphSplit};
use crate::layout::RspLayoutError;
use crate::separations::{design_separation, pattern_separations, RspSeparation};
use crate::RspSplitForm;

/// One entry of the layout store: a requirement, or a known decided from them.
#[derive(Clone, Debug, PartialEq)]
pub enum RspLayoutStatement {
	/// The two design nodes lie along the edge joining them. Entering adds their separation.
	Design(RspSeparation),
	/// A split's children sit around its anchor in its pattern, turned to its rotation. Entering
	/// adds one separation per pair of them.
	Split {
		parent: RspNodeId,
		form: RspSplitForm,
		rotation: f64,
		/// One child per direction of the pattern, in its order.
		children: Vec<RspNodeId>,
	},
	/// Everything under `subject` lies at least the gap beyond everything under `reference`.
	Separation(RspSeparation),
	/// A final edge keeps within `tolerance` (radians) of its intended `angle`: all of it, or
	/// where it leaves and arrives when it turns ([`RspLayoutStatement::AddedNodes`]).
	EdgeDirection {
		/// Index in the final graph's constraints.
		edge: usize,
		reference: RspNodeId,
		subject: RspNodeId,
		/// The siblings (or design nodes) the endpoints lie under, where their ancestry parts.
		reference_side: RspNodeId,
		subject_side: RspNodeId,
		angle: f64,
		tolerance: f64,
	},
	/// Known: a split's spacing (`None`: the design's), and where it puts the leaves under it,
	/// relative to its anchor.
	Spacing {
		split: Option<RspNodeId>,
		binding: RspBinding,
		subtree: Vec<(RspNodeId, RspPoint)>,
	},
	/// Known: a final edge turns at two added nodes, its reference's side first. The spacing
	/// decided with it places them.
	AddedNodes {
		/// Index in the final graph's constraints.
		edge: usize,
		/// The split the edge crosses (`None`: the design).
		split: Option<RspNodeId>,
		nodes: [RspNodeId; 2],
	},
}

/// A question layout answers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RspLayoutUnknown {
	/// How far a split's children sit from its anchor (`None`: how far apart the design nodes sit).
	Spacing(Option<RspNodeId>),
}

/// A finished or stopped layout resolution: its requirements, knowns, unknowns and log.
pub type RspLayoutState = State<RspLayoutStatement, RspLayoutUnknown>;

/// The children of a split (or the design nodes), each with its direction from the anchor.
type Arrangement = Vec<(RspNodeId, RspPoint)>;

/// What the solver uses besides the store.
struct LayoutContext {
	gap: f64,
	turns: bool,
	/// The next added node's id.
	next_id: u32,
}

/// A solver's decision.
struct SpacingDecision {
	split: Option<RspNodeId>,
	binding: RspBinding,
	/// Where the spacing puts the leaves under the split, relative to its anchor.
	subtree: Subtree,
	turns: Vec<EdgeTurn>,
}

/// A final edge that turns, and where, relative to the split's anchor.
struct EdgeTurn {
	edge: usize,
	priority: f32,
	points: [RspPoint; 2],
}

type LayoutRules = Rules<RspLayoutStatement, RspLayoutUnknown, SpacingDecision, LayoutContext>;
type LayoutOutcome = Outcome<RspLayoutStatement, RspLayoutUnknown>;

/// Layout's output, with the decisions behind it.
#[derive(Clone, Debug, PartialEq)]
pub struct RspLayoutDecisions {
	/// The history given, with layout's added nodes in its final graph ([`with_added_nodes`]).
	pub history: RspGraphHistory,
	/// The design's separation, then each split's, in pass order.
	pub separations: Vec<RspSeparation>,
	pub placement: RspPlacement,
	/// The resolution's store and log ([`layout_decisions_markdown`]).
	pub state: RspLayoutState,
}

/// Layout: every node of `history` as close to its neighbours as the separations (with
/// `config.gap`) and each edge's direction tolerance allow, in relative units. With
/// `config.turns`, an edge may turn through two added nodes instead of pushing its sides apart.
pub fn resolve_layout(history: &RspGraphHistory, config: &RspDistanceConfig) -> Result<RspLayoutDecisions, RspLayoutError> {
	let design = history.graphs.first().map_or(Ok(None), design_separation)?;
	if !config.is_valid() {
		return Err(RspLayoutError::InvalidConfig);
	}
	let problem = layout_problem(history, design, config);
	let rules = layout_rules(problem.unknowns.len());
	let mut context = LayoutContext { gap: config.gap, turns: config.turns, next_id: history.next_id() };
	let state = resolve(problem, &rules, &mut context).map_err(|_| RspLayoutError::Unresolved)?;
	let decided = decided_spacings(&state);
	let spacings: BTreeMap<RspNodeId, f64> = decided.iter().filter_map(|(split, spacing)| split.map(|id| (id, *spacing))).collect();
	let design_spacing = decided.get(&None).copied().unwrap_or(0.0);
	let mut positions = place_from_spacings(history, &design_directions(history, design.as_ref()), design_spacing, &spacings);
	let turns = decided_turns(&state);
	for turn in &turns {
		let anchor = turn.split.map_or_else(RspPoint::default, |split| positions[&split]);
		positions.extend(turn.nodes.iter().zip(turn.offsets).map(|(node, offset)| (*node, anchor + offset)));
	}
	let history = with_added_nodes(history, &turns, &positions);
	let placement = RspPlacement { positions, spacings, design_spacing, gap: config.gap };
	Ok(RspLayoutDecisions { history, separations: separations_in_order(&state), placement, state })
}

/// A decided turn: its edge, the split it crosses, and its added nodes with their offsets from
/// that split's anchor.
struct DecidedTurn {
	edge: usize,
	split: Option<RspNodeId>,
	nodes: [RspNodeId; 2],
	offsets: [RspPoint; 2],
}

/// Every decided turn, in the order their nodes were added.
fn decided_turns(state: &RspLayoutState) -> Vec<DecidedTurn> {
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
				Some(DecidedTurn { edge, split, nodes, offsets: nodes.map(|node| relative(subtrees[&split], node)) })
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

/// The requirements (the design, then splits in pass order, then edges in order: the first of two
/// equal bounds sets a spacing) and one spacing unknown per split, deepest first, then the
/// design's. The unknowns are posted up front, not as splits enter: a split enters before the
/// splits under it, so its spacing would have to wait on unknowns that don't exist yet.
fn layout_problem(history: &RspGraphHistory, design: Option<RspSeparation>, config: &RspDistanceConfig) -> Problem<RspLayoutStatement, RspLayoutUnknown> {
	let priorities: BTreeMap<RspNodeId, f32> = history.graphs.iter().flat_map(|g| g.nodes.values().map(|n| (n.id, n.priority))).collect();
	let priority_of = |node: RspNodeId| priorities.get(&node).copied().unwrap_or(1.0);

	let mut requirements: Vec<(RspLayoutStatement, f32, Scope)> =
		design.iter().map(|s| (RspLayoutStatement::Design(*s), 1.0, node_scope([s.reference, s.subject]))).collect();
	requirements.extend(history.splits.iter().flatten().map(|(parent, split)| {
		let statement =
			RspLayoutStatement::Split { parent: *parent, form: split.form, rotation: split.rotation, children: split.children.clone() };
		(statement, priority_of(*parent), node_scope(split.children.iter().copied()))
	}));
	if let Some(last) = history.graphs.last() {
		requirements.extend(crossing_edges(history).into_iter().map(|crossing| {
			let c = last.constraints[crossing.edge];
			let priority = edge_priority(last, &c);
			let statement = RspLayoutStatement::EdgeDirection {
				edge: crossing.edge,
				reference: c.reference,
				subject: c.subject,
				reference_side: crossing.reference_side,
				subject_side: crossing.subject_side,
				angle: f64::from(c.angle),
				tolerance: config.edge_tolerance(priority),
			};
			(statement, priority, node_scope([crossing.reference_side, crossing.subject_side]))
		}));
	}
	let statements = requirements
		.into_iter()
		.enumerate()
		.map(|(i, (requirement, priority, scope))| Statement {
			requirement,
			priority,
			origin: Origin::Given(i),
			parent: None,
			scope,
			status: Status::Waiting,
		})
		.collect();

	let splits: Vec<(RspNodeId, &RspGraphSplit)> = history.splits.iter().rev().flatten().map(|(parent, split)| (*parent, split)).collect();
	let ids: BTreeMap<RspNodeId, usize> = splits.iter().enumerate().map(|(id, (parent, _))| (*parent, id)).collect();
	let spacing = |split: Option<RspNodeId>, priority: f32, children: &[RspNodeId]| Unknown {
		kind: RspLayoutUnknown::Spacing(split),
		priority,
		scope: node_scope(children.iter().copied()),
		prerequisites: children.iter().filter_map(|child| ids.get(child)).map(|id| vec![*id]).collect(),
	};
	let unknowns = splits
		.iter()
		.map(|(parent, split)| spacing(Some(*parent), priority_of(*parent), &split.children))
		.chain(design.iter().map(|s| spacing(None, 1.0, &[s.reference, s.subject])))
		.collect();
	Problem { statements, unknowns }
}

fn node_scope(nodes: impl IntoIterator<Item = RspNodeId>) -> Scope {
	Scope::Nodes(nodes.into_iter().map(|id| id.0 as usize).collect())
}

fn layout_rules(unknowns: usize) -> LayoutRules {
	Rules {
		solvers: solver_table(),
		// Scopes do the selecting: a split's unknown overlaps exactly the split itself, the
		// separations between its children, the edges that part there, and its children's spacings.
		relevant: |_, _| true,
		convert,
		enter,
		describe: describe_decision,
		max_decisions: unknowns,
	}
}

/// A requirement comes into force; the design and each split add their separations.
fn enter(id: StatementId, state: &RspLayoutState, _: &mut LayoutContext) -> Result<LayoutOutcome, Conflict> {
	let entering = &state.statements[id];
	let separations = match &entering.requirement {
		RspLayoutStatement::Design(separation) => vec![*separation],
		RspLayoutStatement::Split { form, rotation, children, .. } => pattern_separations(*form, *rotation, children),
		_ => Vec::new(),
	};
	let statements = separations
		.into_iter()
		.map(|s| Statement {
			requirement: RspLayoutStatement::Separation(s),
			priority: entering.priority,
			origin: Origin::Entered(id),
			parent: Some(id),
			scope: node_scope([s.reference, s.subject]),
			status: Status::Active,
		})
		.collect();
	Ok(Outcome { statements, ..Outcome::default() })
}

fn solver_table() -> Vec<Solver<RspLayoutStatement, RspLayoutUnknown, SpacingDecision, LayoutContext>> {
	vec![Solver {
		name: "compaction",
		description: "Spacing: the smallest at which every separation between the children keeps the gap and every edge that parts there stays within its tolerance (the forces rule, in closed form). Where keeping directions would push the children apart, the edges that make it smallest turn through two added nodes instead.",
		applies: |_| true,
		solve: solve_compaction,
	}]
}

fn solve_compaction(task: &Task<RspLayoutStatement, RspLayoutUnknown>, context: &mut LayoutContext) -> Result<SpacingDecision, String> {
	let RspLayoutUnknown::Spacing(split) = task.unknown.kind;
	let relevant = || task.relevant.iter().map(|s| &task.state.statements[*s].requirement);
	let arrangement = relevant().find_map(arrangement_of).ok_or("nothing says how its nodes are arranged")?;
	let subtrees = child_subtrees(&arrangement, relevant());
	let members: Vec<Member> = arrangement
		.iter()
		.map(|(id, direction)| Member { id: *id, direction: *direction, subtree: &subtrees[id] })
		.collect();
	let separations: BTreeMap<(RspNodeId, RspNodeId), f64> = relevant()
		.filter_map(|s| match s {
			RspLayoutStatement::Separation(s) => Some(((s.reference, s.subject), f64::from(s.angle))),
			_ => None,
		})
		.collect();
	let edges: Vec<(usize, f32)> = task
		.relevant
		.iter()
		.map(|s| &task.state.statements[*s])
		.filter_map(|s| match s.requirement {
			RspLayoutStatement::EdgeDirection { edge, .. } => Some((edge, s.priority)),
			_ => None,
		})
		.collect();
	let crossings: Vec<CrossingInput> = relevant()
		.filter_map(|s| match s {
			RspLayoutStatement::EdgeDirection { reference, subject, reference_side, subject_side, angle, tolerance, .. } => {
				let offset = relative(&subtrees[subject_side], *subject) - relative(&subtrees[reference_side], *reference);
				Some((*reference_side, *subject_side, *reference, *subject, offset, *angle, tolerance.tan()))
			}
			_ => None,
		})
		.collect();
	let (binding, turns) = if context.turns {
		compact_with_turns(&members, &separations, &crossings, context.gap)?
	} else {
		(compact(&members, &separations, &crossings, context.gap)?, Vec::new())
	};
	let turns = turns
		.into_iter()
		.map(|turn| {
			let (edge, priority) = edges[turn.crossing];
			EdgeTurn { edge, priority, points: turn.points }
		})
		.collect();
	let mut subtree: Subtree = Vec::new();
	for (child, direction) in &arrangement {
		let shift = *direction * binding.spacing;
		subtree.extend(subtrees[child].iter().map(|(leaf, p)| (*leaf, *p + shift)));
	}
	Ok(SpacingDecision { split, binding, subtree, turns })
}

/// The nodes a split or the design arranges, each with its unit direction from the anchor.
fn arrangement_of(statement: &RspLayoutStatement) -> Option<Arrangement> {
	match statement {
		RspLayoutStatement::Design(s) => Some(design_pair_directions(s)),
		RspLayoutStatement::Split { form, rotation, children, .. } => {
			let offsets = pattern_for(*form).offsets;
			Some(children.iter().zip(offsets).map(|(child, offset)| (*child, unit(rotation + offset))).collect())
		}
		_ => None,
	}
}

/// Each child's subtree from the decided spacings; a child without one is a leaf at its own anchor.
fn child_subtrees<'a>(arrangement: &Arrangement, statements: impl Iterator<Item = &'a RspLayoutStatement>) -> BTreeMap<RspNodeId, Cow<'a, Subtree>> {
	let decided: BTreeMap<RspNodeId, &Subtree> = statements
		.filter_map(|s| match s {
			RspLayoutStatement::Spacing { split: Some(id), subtree, .. } => Some((*id, subtree)),
			_ => None,
		})
		.collect();
	arrangement
		.iter()
		.map(|(id, _)| (*id, decided.get(id).map_or_else(|| Cow::Owned(vec![(*id, RspPoint::default())]), |s| Cow::Borrowed(*s))))
		.collect()
}

/// A decided spacing becomes a known, scoped to its split's node, where the split above sees it.
/// Each edge it turns adds its two nodes, as leaves of the spacing's subtree.
fn convert(id: usize, decision: &SpacingDecision, state: &RspLayoutState, context: &mut LayoutContext) -> LayoutOutcome {
	let known = |requirement: RspLayoutStatement, priority: f32| Statement {
		requirement,
		priority,
		origin: Origin::Decided(state.log.len()),
		parent: None,
		scope: decision.split.map_or(Scope::World, |split| node_scope([split])),
		status: Status::Active,
	};
	let mut subtree = decision.subtree.clone();
	let mut added = Vec::new();
	for turn in &decision.turns {
		let nodes = [RspNodeId(context.next_id), RspNodeId(context.next_id + 1)];
		context.next_id += 2;
		subtree.extend(nodes.into_iter().zip(turn.points));
		added.push(known(RspLayoutStatement::AddedNodes { edge: turn.edge, split: decision.split, nodes }, turn.priority));
	}
	let spacing = RspLayoutStatement::Spacing { split: decision.split, binding: decision.binding.clone(), subtree };
	let mut statements = vec![known(spacing, state.unknowns[id].priority)];
	statements.extend(added);
	Outcome { statements, ..Outcome::default() }
}

/// Every separation, in the order of the design and splits they refine (they were added in the
/// order those entered, by priority). Line-cut claims index into this order.
fn separations_in_order(state: &RspLayoutState) -> Vec<RspSeparation> {
	let mut out: Vec<(Option<StatementId>, RspSeparation)> = state
		.statements
		.iter()
		.filter_map(|s| match s.requirement {
			RspLayoutStatement::Separation(separation) => Some((s.parent, separation)),
			_ => None,
		})
		.collect();
	out.sort_by_key(|(parent, _)| *parent);
	out.into_iter().map(|(_, separation)| separation).collect()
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
		RspLayoutUnknown::Spacing(Some(split)) => format!("spacing of split {}", split.0),
		RspLayoutUnknown::Spacing(None) => "spacing of the design".to_string(),
	}
}

fn describe_statement(statement: &RspLayoutStatement) -> String {
	match statement {
		RspLayoutStatement::Design(s) => format!("design: {} from {} at {:.0}°", s.subject.0, s.reference.0, s.angle.to_degrees()),
		RspLayoutStatement::Split { parent, form, rotation, children } => {
			let children: Vec<String> = children.iter().map(|child| child.0.to_string()).collect();
			format!("split {}: {form:?} at {:.0}°, children {}", parent.0, rotation.to_degrees(), children.join(", "))
		}
		RspLayoutStatement::Separation(s) => format!("{} separated from {} at {:.0}°", s.subject.0, s.reference.0, s.angle.to_degrees()),
		RspLayoutStatement::EdgeDirection { reference, subject, angle, tolerance, .. } => {
			format!("edge {}–{} at {:.0}° ± {:.0}°", reference.0, subject.0, angle.to_degrees(), tolerance.to_degrees())
		}
		RspLayoutStatement::Spacing { split, binding, subtree } => {
			format!("{}: {:.2}, {} leaves placed", describe_unknown(&RspLayoutUnknown::Spacing(*split)), binding.spacing, subtree.len())
		}
		RspLayoutStatement::AddedNodes { edge, nodes: [a, b], .. } => format!("edge [{edge}] turns at added nodes {} and {}", a.0, b.0),
	}
}

fn describe_decision(decision: &SpacingDecision) -> String {
	let spacing = format!("{:.2}", decision.binding.spacing);
	let spacing = match (decision.binding.bound, decision.binding.leaves.as_slice()) {
		(Some(RspBound::Separation), [a, b]) => format!("{spacing}, to separate {} and {}", a.0, b.0),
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
	let unknowns = [("spacing of split *n*", "How far the children of node n sit from its anchor, along their pattern's directions."), ("spacing of the design", "How far apart the two design nodes sit.")];
	let decisions = [
		("*s*, to separate *a* and *b*", "Spacing s, in gaps: any closer and nodes a and b (or an added node beside one) would break the separation between their sides."),
		("*s*, to keep the direction of *a*–*b*", "Spacing s, in gaps: any closer and the edge from a to b would leave its tolerance."),
		("edge [*e*] turns", "Edge e (its index in the final graph) runs through two added nodes: straight, it would need a larger spacing or pass too close to another node."),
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

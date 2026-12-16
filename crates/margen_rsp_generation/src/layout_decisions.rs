//! Layout as decisions (`docs/rsp-flow.md`): the domain distance resolution gives the resolution
//! system (`margen_resolution`, `docs/resolution.md`).
//!
//! Distance resolution is the first stage of RSP's layout to run on it, and the one the others
//! merge into (task 0014), so for now it has one kind of unknown: the **spacing** of a split, or
//! of the two design nodes.
//! - **Requirements:** every separation, and every final edge's direction within its tolerance.
//!   All are essential, so entering never conflicts.
//! - **Order:** a spacing waits on the spacings of its own children's splits. Everything under the
//!   top spacing inherits its priority, so the order is bottom-up whatever the priorities are.
//! - **Solver:** `compaction`, the closed-form smallest spacing ([`compact`]).
//! - **Conversion:** a decided spacing becomes a known, with the positions it gives its subtree's
//!   leaves around the split's anchor.
//!
//! Layout decisions only add. Yield, which removes nodes, stays outside (`layout.rs`).

use margen_resolution::{
	columns_key, decisions_markdown, key_markdown, resolve, solvers_key, statements_markdown, Failure, Origin, Outcome, Problem, Rules, Scope, Solver,
	State, Statement, Status, Task, Unknown,
};
use margen_rsp::{RspNodeId, RspPoint};
use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::distances::{compact, crossing_edges, edge_priority, relative, unit, CrossingInput, Member, RspBinding, RspBound, RspDistanceConfig, Subtree};
use crate::graph_subdivision::RspGraphHistory;
use crate::separations::RspSeparation;

/// One entry of the layout store: a requirement, or a known decided from them.
#[derive(Clone, Debug, PartialEq)]
pub enum RspLayoutStatement {
	/// Everything under `subject` lies at least the gap beyond everything under `reference`.
	Separation(RspSeparation),
	/// A final edge keeps within `tolerance` (radians) of its intended `angle`.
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

/// What the solver and conversion use besides the store.
struct LayoutContext {
	gap: f64,
	arrangements: BTreeMap<Option<RspNodeId>, Arrangement>,
}

/// A solver's decision.
struct SpacingDecision {
	split: Option<RspNodeId>,
	binding: RspBinding,
	/// Where the spacing puts the leaves under the split, relative to its anchor.
	subtree: Subtree,
}

type LayoutRules = Rules<RspLayoutStatement, RspLayoutUnknown, SpacingDecision, LayoutContext>;
type LayoutOutcome = Outcome<RspLayoutStatement, RspLayoutUnknown>;

/// Decide every spacing of `history`, whose design nodes sit along `design`. Every two siblings
/// must have a separation.
pub(crate) fn decide_spacings(
	history: &RspGraphHistory,
	design: &[(RspNodeId, RspPoint)],
	separations: &[RspSeparation],
	config: &RspDistanceConfig,
) -> Result<RspLayoutState, Failure> {
	let mut context = LayoutContext { gap: config.gap, arrangements: arrangements(history, design) };
	let problem = spacing_problem(history, &context.arrangements, separations, config);
	let rules = layout_rules(problem.unknowns.len());
	resolve(problem, &rules, &mut context).map_err(|(failure, _)| failure)
}

/// Every split's children with their directions, and the design's when it has two nodes.
fn arrangements(history: &RspGraphHistory, design: &[(RspNodeId, RspPoint)]) -> BTreeMap<Option<RspNodeId>, Arrangement> {
	let mut out: BTreeMap<Option<RspNodeId>, Arrangement> = history
		.splits
		.iter()
		.flatten()
		.map(|(parent, split)| (Some(*parent), split.child_directions().map(|(child, angle)| (child, unit(angle))).collect()))
		.collect();
	if design.len() == 2 {
		out.insert(None, design.to_vec());
	}
	out
}

/// The requirements (separations in order, then edges in order: the first of two equal bounds
/// sets a spacing) and one spacing unknown per arrangement, deepest splits first.
fn spacing_problem(
	history: &RspGraphHistory,
	arrangements: &BTreeMap<Option<RspNodeId>, Arrangement>,
	separations: &[RspSeparation],
	config: &RspDistanceConfig,
) -> Problem<RspLayoutStatement, RspLayoutUnknown> {
	let nodes: BTreeMap<RspNodeId, (f32, Option<RspNodeId>)> =
		history.graphs.iter().flat_map(|g| g.nodes.values().map(|n| (n.id, (n.priority, n.parent)))).collect();
	// A split's priority is its node's; the design's is 1.
	let split_priority = |split: Option<RspNodeId>| split.and_then(|id| nodes.get(&id)).map_or(1.0, |(priority, _)| *priority);

	let mut requirements: Vec<(RspLayoutStatement, f32, Scope)> = separations
		.iter()
		.map(|s| {
			let parent = nodes.get(&s.reference).and_then(|(_, parent)| *parent);
			(RspLayoutStatement::Separation(*s), split_priority(parent), node_scope([s.reference, s.subject]))
		})
		.collect();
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

	let mut order: Vec<Option<RspNodeId>> = history.splits.iter().rev().flat_map(|pass| pass.keys().copied().map(Some)).collect();
	if arrangements.contains_key(&None) {
		order.push(None);
	}
	let ids: BTreeMap<Option<RspNodeId>, usize> = order.iter().enumerate().map(|(id, split)| (*split, id)).collect();
	let unknowns = order
		.iter()
		.map(|split| {
			let children = &arrangements[split];
			Unknown {
				kind: RspLayoutUnknown::Spacing(*split),
				priority: split_priority(*split),
				scope: node_scope(children.iter().map(|(child, _)| *child)),
				prerequisites: children.iter().filter_map(|(child, _)| ids.get(&Some(*child))).map(|id| vec![*id]).collect(),
			}
		})
		.collect();
	Problem { statements, unknowns }
}

fn node_scope(nodes: impl IntoIterator<Item = RspNodeId>) -> Scope {
	Scope::Nodes(nodes.into_iter().map(|id| id.0 as usize).collect())
}

fn layout_rules(unknowns: usize) -> LayoutRules {
	Rules {
		solvers: solver_table(),
		// Scopes do the selecting: a split's unknown overlaps exactly the separations between its
		// children, the edges that part there, and its children's own spacings.
		relevant: |_, _| true,
		convert,
		enter: |_, _, _| Ok(Outcome::default()),
		describe: describe_decision,
		max_decisions: unknowns,
	}
}

fn solver_table() -> Vec<Solver<RspLayoutStatement, RspLayoutUnknown, SpacingDecision, LayoutContext>> {
	vec![Solver {
		name: "compaction",
		description: "Spacing: the smallest at which every separation between the children keeps the gap and every edge that parts there stays within its tolerance (the forces rule, in closed form).",
		applies: |_| true,
		solve: solve_compaction,
	}]
}

fn solve_compaction(task: &Task<RspLayoutStatement, RspLayoutUnknown>, context: &mut LayoutContext) -> Result<SpacingDecision, String> {
	let RspLayoutUnknown::Spacing(split) = task.unknown.kind;
	let arrangement = &context.arrangements[&split];
	let relevant = || task.relevant.iter().map(|s| &task.state.statements[*s].requirement);
	let subtrees = child_subtrees(arrangement, relevant());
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
	let crossings: Vec<CrossingInput> = relevant()
		.filter_map(|s| match s {
			RspLayoutStatement::EdgeDirection { reference, subject, reference_side, subject_side, angle, tolerance, .. } => {
				let offset = relative(&subtrees[subject_side], *subject) - relative(&subtrees[reference_side], *reference);
				Some((*reference_side, *subject_side, *reference, *subject, offset, *angle, tolerance.tan()))
			}
			_ => None,
		})
		.collect();
	let binding = compact(&members, &separations, &crossings, context.gap).map_err(|e| format!("{e:?}"))?;
	let mut subtree: Subtree = Vec::new();
	for (child, direction) in arrangement {
		let shift = *direction * binding.spacing;
		subtree.extend(subtrees[child].iter().map(|(leaf, p)| (*leaf, *p + shift)));
	}
	Ok(SpacingDecision { split, binding, subtree })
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
fn convert(id: usize, decision: &SpacingDecision, state: &RspLayoutState, _: &mut LayoutContext) -> LayoutOutcome {
	Outcome {
		statements: vec![Statement {
			requirement: RspLayoutStatement::Spacing { split: decision.split, binding: decision.binding.clone(), subtree: decision.subtree.clone() },
			priority: state.unknowns[id].priority,
			origin: Origin::Decided(state.log.len()),
			parent: None,
			scope: decision.split.map_or(Scope::World, |split| node_scope([split])),
			status: Status::Active,
		}],
		..Outcome::default()
	}
}

/// Every decided spacing and what bound it, by split (`None`: the design).
pub(crate) fn decided_bindings(state: &RspLayoutState) -> BTreeMap<Option<RspNodeId>, RspBinding> {
	state
		.statements
		.iter()
		.filter_map(|s| match &s.requirement {
			RspLayoutStatement::Spacing { split, binding, .. } => Some((*split, binding.clone())),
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
		RspLayoutStatement::Separation(s) => format!("{} separated from {} at {:.0}°", s.subject.0, s.reference.0, s.angle.to_degrees()),
		RspLayoutStatement::EdgeDirection { reference, subject, angle, tolerance, .. } => {
			format!("edge {}–{} at {:.0}° ± {:.0}°", reference.0, subject.0, angle.to_degrees(), tolerance.to_degrees())
		}
		RspLayoutStatement::Spacing { split, binding, subtree } => {
			format!("{}: {:.2}, {} leaves placed", describe_unknown(&RspLayoutUnknown::Spacing(*split)), binding.spacing, subtree.len())
		}
	}
}

fn describe_decision(decision: &SpacingDecision) -> String {
	let spacing = format!("{:.2}", decision.binding.spacing);
	match (decision.binding.bound, decision.binding.leaves.as_slice()) {
		(Some(RspBound::Separation), [a, b]) => format!("{spacing}, to separate {} and {}", a.0, b.0),
		(Some(RspBound::Direction), [a, b]) => format!("{spacing}, to keep the direction of {}–{}", a.0, b.0),
		_ => spacing,
	}
}

/// The decision log of a layout resolution as Markdown: one row per decision, the store (given
/// requirement `[i]` is row i), and the keys.
pub fn layout_decisions_markdown(state: &RspLayoutState) -> String {
	let unknowns = [("spacing of split *n*", "How far the children of node n sit from its anchor, along their pattern's directions."), ("spacing of the design", "How far apart the two design nodes sit.")];
	let decisions = [
		("*s*, to separate *a* and *b*", "Spacing s, in gaps: any closer and nodes a and b would break the separation between their sides."),
		("*s*, to keep the direction of *a*–*b*", "Spacing s, in gaps: any closer and the edge from a to b would leave its tolerance."),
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

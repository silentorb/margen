//! The resolution system: resolves a **problem** made of **requirements** and **unknowns**.
//!
//! - **Statements** are one add-only store of requirements. A known is just a decided statement:
//!   the narrowest statement is an exact value. Each statement has a priority, an origin (given,
//!   or decided by a decision), an optional parent it refines, and a scope (the nodes it
//!   constrains, or the world).
//! - **Unknowns** have a kind, a priority, a scope and prerequisites. An unknown's relevant
//!   requirements are the active statements whose scope overlaps its own and whose kind the domain
//!   says it cares about.
//! - **Solvers** are a configured table. The first solver that applies to an unknown and its
//!   relevant requirements solves it, returning a decision. Solvers never see each other.
//! - **Conversion**, a separate domain operation, turns a decision into new statements, new
//!   unknowns, admissions and drops.
//!
//! The loop resolves the highest-priority ready unknown until none is left. Priority is
//! predefined and cascading: a statement is capped by its parent's priority, and an unknown waited
//! on by higher-priority unknowns inherits their priority. Nothing is ever removed; a dropped
//! statement is marked, and its descendants with it. A decision bound turns a runaway into a
//! reported failure.
//!
//! Domain-neutral: nothing here knows about the domain's types.

mod log;

pub use log::log_markdown;

use std::collections::{BTreeMap, BTreeSet};

pub type StatementId = usize;
pub type UnknownId = usize;
pub type NodeId = usize;

/// Where a statement came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
	/// Given as input (index into the input requirements).
	Given(usize),
	/// Added by the conversion of a decision (index into the log).
	Decided(usize),
}

/// What a statement constrains, or what an unknown is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
	World,
	Nodes(Vec<NodeId>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
	/// Given, but not yet admitted: not in force.
	Pending,
	Active,
	Dropped(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Statement<R> {
	pub requirement: R,
	pub priority: f32,
	pub origin: Origin,
	/// The statement this one refines. A child is capped by its parent's priority and dropped
	/// with it.
	pub parent: Option<StatementId>,
	pub scope: Scope,
	pub status: Status,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Unknown<U> {
	pub kind: U,
	pub priority: f32,
	pub scope: Scope,
	/// Every group needs at least one of its unknowns resolved.
	pub prerequisites: Vec<Vec<UnknownId>>,
}

/// A problem: given statements (normally pending) and the unknowns to resolve.
pub struct Problem<R, U> {
	pub statements: Vec<Statement<R>>,
	pub unknowns: Vec<Unknown<U>>,
}

/// The state of a resolution: the store, the unknowns, and the log.
#[derive(Clone, Debug, PartialEq)]
pub struct State<R, U> {
	pub statements: Vec<Statement<R>>,
	pub unknowns: Vec<Unknown<U>>,
	pub resolved: BTreeSet<UnknownId>,
	/// Dropped statements, in the order they were dropped.
	pub drops: Vec<StatementId>,
	pub log: Vec<LogEntry>,
}

/// What a solver works from.
pub struct Task<'a, R, U> {
	pub id: UnknownId,
	pub unknown: &'a Unknown<U>,
	/// The unknown's relevant requirements.
	pub relevant: &'a [StatementId],
	pub state: &'a State<R, U>,
}

/// One entry of the solver table.
pub struct Solver<R, U, V, C> {
	pub name: &'static str,
	pub applies: fn(&Task<R, U>) -> bool,
	pub solve: fn(&Task<R, U>, &mut C) -> Result<V, String>,
}

/// What conversion adds. New statements' origin and status are set by the system (decided,
/// active). New unknowns get ids in order from `state.unknowns.len()`.
pub struct Outcome<R, U> {
	pub statements: Vec<Statement<R>>,
	pub unknowns: Vec<Unknown<U>>,
	/// Pending statements that come into force.
	pub admitted: Vec<StatementId>,
	pub dropped: Vec<(StatementId, String)>,
}

impl<R, U> Default for Outcome<R, U> {
	fn default() -> Self {
		Self { statements: Vec::new(), unknowns: Vec::new(), admitted: Vec::new(), dropped: Vec::new() }
	}
}

/// The domain's side of a resolution.
pub struct Rules<R, U, V, C> {
	pub solvers: Vec<Solver<R, U, V, C>>,
	/// Whether a statement's kind matters to an unknown (scope and status are checked first).
	pub relevant: fn(&Unknown<U>, &Statement<R>) -> bool,
	pub convert: fn(UnknownId, &V, &State<R, U>, &mut C) -> Outcome<R, U>,
	pub describe: fn(&V) -> String,
	/// The most decisions a resolution may take.
	pub max_decisions: usize,
}

/// One resolved unknown.
#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
	pub unknown: UnknownId,
	pub solver: &'static str,
	pub own_priority: f32,
	/// Effective: inherited from the unknowns waiting on it.
	pub priority: f32,
	pub relevant: Vec<StatementId>,
	pub decision: String,
	pub added: Vec<StatementId>,
	pub posted: Vec<UnknownId>,
	pub admitted: Vec<StatementId>,
	/// Dropped by this decision, descendants included.
	pub dropped: Vec<StatementId>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Failure {
	/// No solver in the table applies.
	NoSolver { unknown: UnknownId },
	SolverFailed { unknown: UnknownId, solver: &'static str, reason: String },
	/// Unknowns remain but none is ready: their prerequisites can't be met.
	Stalled { unknowns: Vec<UnknownId> },
	/// The decision bound was reached with unknowns left.
	Bound { decisions: usize },
}

/// Resolve a problem.
pub fn resolve<R, U, V, C>(problem: Problem<R, U>, rules: &Rules<R, U, V, C>, context: &mut C) -> Result<State<R, U>, (Failure, State<R, U>)> {
	let mut state = State { statements: problem.statements, unknowns: problem.unknowns, resolved: BTreeSet::new(), drops: Vec::new(), log: Vec::new() };
	loop {
		let open: Vec<UnknownId> = (0..state.unknowns.len()).filter(|u| !state.resolved.contains(u)).collect();
		if open.is_empty() {
			return Ok(state);
		}
		if state.log.len() >= rules.max_decisions {
			let decisions = state.log.len();
			return Err((Failure::Bound { decisions }, state));
		}
		let effective = effective_priorities(&state);
		let Some(id) = open
			.iter()
			.copied()
			.filter(|u| is_ready(&state.unknowns[*u], &state.resolved))
			.max_by(|a, b| effective[a].total_cmp(&effective[b]).then(b.cmp(a)))
		else {
			return Err((Failure::Stalled { unknowns: open }, state));
		};
		let unknown = &state.unknowns[id];
		let relevant: Vec<StatementId> = (0..state.statements.len())
			.filter(|s| {
				let statement = &state.statements[*s];
				statement.status == Status::Active && overlaps(&statement.scope, &unknown.scope) && (rules.relevant)(unknown, statement)
			})
			.collect();
		let task = Task { id, unknown, relevant: &relevant, state: &state };
		let Some(solver) = rules.solvers.iter().find(|s| (s.applies)(&task)) else {
			return Err((Failure::NoSolver { unknown: id }, state));
		};
		let value = match (solver.solve)(&task, context) {
			Ok(value) => value,
			Err(reason) => return Err((Failure::SolverFailed { unknown: id, solver: solver.name, reason }, state)),
		};
		let outcome = (rules.convert)(id, &value, &state, context);
		let decision = state.log.len();
		let own_priority = state.unknowns[id].priority;
		let mut entry = LogEntry {
			unknown: id,
			solver: solver.name,
			own_priority,
			priority: effective[&id],
			relevant,
			decision: (rules.describe)(&value),
			added: Vec::new(),
			posted: Vec::new(),
			admitted: Vec::new(),
			dropped: Vec::new(),
		};
		for mut statement in outcome.statements {
			statement.origin = Origin::Decided(decision);
			statement.status = Status::Active;
			state.statements.push(statement);
			entry.added.push(state.statements.len() - 1);
		}
		for unknown in outcome.unknowns {
			state.unknowns.push(unknown);
			entry.posted.push(state.unknowns.len() - 1);
		}
		for admitted in outcome.admitted {
			if state.statements[admitted].status == Status::Pending {
				state.statements[admitted].status = Status::Active;
				entry.admitted.push(admitted);
			}
		}
		for (dropped, reason) in outcome.dropped {
			entry.dropped.extend(drop_statement(&mut state, dropped, reason));
		}
		state.resolved.insert(id);
		state.log.push(entry);
	}
}

/// Drop a statement and its descendants. Returns the statements newly dropped.
pub fn drop_statement<R, U>(state: &mut State<R, U>, id: StatementId, reason: String) -> Vec<StatementId> {
	let mut dropped = Vec::new();
	if matches!(state.statements[id].status, Status::Dropped(_)) {
		return dropped;
	}
	state.statements[id].status = Status::Dropped(reason);
	state.drops.push(id);
	dropped.push(id);
	for child in 0..state.statements.len() {
		if state.statements[child].parent == Some(id) {
			dropped.extend(drop_statement(state, child, format!("its parent [{id}] was dropped")));
		}
	}
	dropped
}

/// A statement's priority, capped by its ancestors'.
pub fn capped_priority<R>(statements: &[Statement<R>], id: StatementId) -> f32 {
	let mut priority = statements[id].priority;
	let mut current = statements[id].parent;
	let mut steps = 0;
	while let Some(parent) = current.filter(|p| *p < statements.len() && steps < statements.len()) {
		priority = priority.min(statements[parent].priority);
		current = statements[parent].parent;
		steps += 1;
	}
	priority
}

/// Whether a statement or any of its ancestors is in `set`.
pub fn descends_from_any<R>(statements: &[Statement<R>], id: StatementId, set: &BTreeSet<StatementId>) -> bool {
	let mut current = Some(id);
	let mut steps = 0;
	while let Some(s) = current.filter(|_| steps <= statements.len()) {
		if set.contains(&s) {
			return true;
		}
		current = statements[s].parent;
		steps += 1;
	}
	false
}

/// Scopes overlap when either is the world or they share a node.
pub fn overlaps(a: &Scope, b: &Scope) -> bool {
	match (a, b) {
		(Scope::World, _) | (_, Scope::World) => true,
		(Scope::Nodes(x), Scope::Nodes(y)) => x.iter().any(|n| y.contains(n)),
	}
}

fn is_ready<U>(unknown: &Unknown<U>, resolved: &BTreeSet<UnknownId>) -> bool {
	unknown.prerequisites.iter().all(|group| group.iter().any(|u| resolved.contains(u)))
}

/// Effective priorities of the open unknowns: each lends its priority to the unresolved
/// unknowns it waits on, transitively.
fn effective_priorities<R, U>(state: &State<R, U>) -> BTreeMap<UnknownId, f32> {
	let open: Vec<UnknownId> = (0..state.unknowns.len()).filter(|u| !state.resolved.contains(u)).collect();
	let mut effective: BTreeMap<UnknownId, f32> = open.iter().map(|u| (*u, state.unknowns[*u].priority)).collect();
	for _ in 0..=open.len() {
		let mut changed = false;
		for u in &open {
			let lend = effective[u];
			for group in state.unknowns[*u].prerequisites.iter().filter(|g| !g.iter().any(|p| state.resolved.contains(p))) {
				for prerequisite in group {
					if let Some(p) = effective.get_mut(prerequisite) {
						if *p < lend {
							*p = lend;
							changed = true;
						}
					}
				}
			}
		}
		if !changed {
			break;
		}
	}
	effective
}

#[cfg(test)]
mod tests;

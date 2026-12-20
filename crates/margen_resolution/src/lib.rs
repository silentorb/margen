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
//!   unknowns and drops.
//! - **Requirements enter** the store in priority order, a parent before its children, before
//!   each decision. Every requirement is meant to be fulfilled: one is dropped only when it
//!   conflicts with a higher-priority one already in force (the domain's `enter` rule says).
//!
//! The loop resolves the highest-priority ready unknown until none is left. Priority is
//! predefined and cascading: a statement is capped by its parent's priority, and an unknown waited
//! on by higher-priority unknowns inherits their priority, unless they don't lend it. Nothing is ever removed; a dropped
//! statement is marked, and its descendants with it. A decision bound turns a runaway into a
//! reported failure.
//!
//! Domain-neutral: nothing here knows about the domain's types.

mod log;

pub use log::{columns_key, decisions_markdown, key_markdown, solvers_key, statements_markdown};

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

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
	/// Added when another statement entered (its id).
	Entered(StatementId),
}

/// What a statement constrains, or what an unknown is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Scope {
	World,
	Nodes(Vec<NodeId>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
	/// Given, not yet entered: requirements enter in priority order.
	Waiting,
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
	/// Whether it lends its priority to the unknowns it waits on. One that only sums up what they
	/// decide can wait its turn instead, leaving them their own order.
	pub lends: bool,
}

/// A problem: given statements (normally waiting to enter) and the unknowns to resolve.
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
	/// Requirements as they entered, in order.
	pub entered: Vec<Entered>,
	pub log: Vec<LogEntry>,
}

/// Nothing given, nothing asked.
impl<R, U> Default for State<R, U> {
	fn default() -> Self {
		Self { statements: Vec::new(), unknowns: Vec::new(), resolved: BTreeSet::new(), drops: Vec::new(), entered: Vec::new(), log: Vec::new() }
	}
}

/// One requirement entering the store.
#[derive(Clone, Debug, PartialEq)]
pub struct Entered {
	pub statement: StatementId,
	/// Its priority, capped by its parent's.
	pub priority: f32,
	pub added: Vec<StatementId>,
	pub posted: Vec<UnknownId>,
	/// The conflict that dropped it, if any.
	pub conflict: Option<String>,
	/// Dropped by the conflict, descendants included.
	pub dropped: Vec<StatementId>,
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
	/// What it decides and when it applies, for log keys.
	pub description: &'static str,
	pub applies: fn(&Task<R, U>) -> bool,
	pub solve: fn(&Task<R, U>, &mut C) -> Result<V, String>,
}

/// What conversion (or a requirement entering) adds. New statements' origin and status are set
/// by the system (decided or entered; active). New unknowns get ids in order from
/// `state.unknowns.len()`.
pub struct Outcome<R, U> {
	pub statements: Vec<Statement<R>>,
	pub unknowns: Vec<Unknown<U>>,
	/// Open unknowns that must now also wait: each with one more prerequisite group, which may
	/// name unknowns posted by this same outcome.
	pub waits: Vec<(UnknownId, Vec<UnknownId>)>,
	pub dropped: Vec<(StatementId, String)>,
}

impl<R, U> Default for Outcome<R, U> {
	fn default() -> Self {
		Self { statements: Vec::new(), unknowns: Vec::new(), waits: Vec::new(), dropped: Vec::new() }
	}
}

/// The domain's side of a resolution.
pub struct Rules<R, U, V, C> {
	pub solvers: Vec<Solver<R, U, V, C>>,
	/// Whether a statement's kind matters to an unknown (scope and status are checked first).
	pub relevant: fn(&Unknown<U>, &Statement<R>) -> bool,
	pub convert: fn(UnknownId, &V, &State<R, U>, &mut C) -> Outcome<R, U>,
	/// A waiting requirement enters: it comes into force, perhaps adding statements and posting
	/// unknowns, or (exceptionally) a conflict with what is already in force drops it.
	pub enter: fn(StatementId, &State<R, U>, &mut C) -> Result<Outcome<R, U>, Conflict>,
	pub describe: fn(&V) -> String,
	/// The most decisions a resolution may take.
	pub max_decisions: usize,
}

/// Why a requirement can't be fulfilled beside those already in force.
pub type Conflict = String;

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
	/// A decision made an unknown wait that was already resolved.
	LateWait { unknown: UnknownId },
	/// The decision bound was reached with unknowns left.
	Bound { decisions: usize },
}

/// Resolve a problem.
pub fn resolve<R, U, V, C>(problem: Problem<R, U>, rules: &Rules<R, U, V, C>, context: &mut C) -> Result<State<R, U>, (Failure, State<R, U>)> {
	let mut state = State { statements: problem.statements, unknowns: problem.unknowns, ..State::default() };
	// Only given requirements wait (whatever is added later is active), so entering once is enough.
	enter_waiting(&mut state, rules, context);
	let mut agenda = Agenda::default();
	let mut scopes = ScopeIndex::default();
	loop {
		agenda.update(&state);
		scopes.update(&state.statements);
		if agenda.open.is_empty() {
			return Ok(state);
		}
		if state.log.len() >= rules.max_decisions {
			let decisions = state.log.len();
			return Err((Failure::Bound { decisions }, state));
		}
		let Some(id) = agenda.next() else {
			return Err((Failure::Stalled { unknowns: agenda.open }, state));
		};
		let unknown = &state.unknowns[id];
		let relevant: Vec<StatementId> = scopes
			.overlapping(&unknown.scope)
			.into_iter()
			.filter(|s| {
				let statement = &state.statements[*s];
				statement.status == Status::Active && (rules.relevant)(unknown, statement)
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
		if let Some((late, _)) = outcome.waits.iter().find(|(u, _)| *u == id || state.resolved.contains(u)) {
			return Err((Failure::LateWait { unknown: *late }, state));
		}
		let decision = state.log.len();
		let own_priority = state.unknowns[id].priority;
		let mut entry = LogEntry {
			unknown: id,
			solver: solver.name,
			own_priority,
			priority: agenda.effective[id],
			relevant,
			decision: (rules.describe)(&value),
			added: Vec::new(),
			posted: Vec::new(),
			dropped: Vec::new(),
		};
		(entry.added, entry.posted, entry.dropped) = apply(&mut state, outcome, Origin::Decided(decision));
		state.resolved.insert(id);
		agenda.resolve(id, &state.unknowns);
		state.log.push(entry);
	}
}

/// The open unknowns, which of them are ready, and their effective priorities, kept up to date
/// decision by decision instead of being worked out again from the whole state.
#[derive(Default)]
struct Agenda {
	/// Unresolved unknowns, by id.
	open: Vec<UnknownId>,
	/// How many prerequisite groups each unknown still waits on.
	unmet: Vec<usize>,
	/// Whether each prerequisite group of each unknown is met.
	met: Vec<Vec<bool>>,
	/// The prerequisite groups each unknown is in, as (the unknown waiting, its group).
	waiting: BTreeMap<UnknownId, Vec<(UnknownId, usize)>>,
	/// Effective priority of each unknown (kept as it was once resolved).
	effective: Vec<f32>,
	stale: bool,
}

impl Agenda {
	/// Take in unknowns posted and prerequisites added since the last update, and refresh
	/// priorities if they may have changed.
	fn update<R, U>(&mut self, state: &State<R, U>) {
		for id in self.open.clone() {
			self.take_groups(id, state);
		}
		for id in self.unmet.len()..state.unknowns.len() {
			self.unmet.push(0);
			self.met.push(Vec::new());
			self.take_groups(id, state);
			self.effective.push(state.unknowns[id].priority);
			self.open.push(id);
			self.stale = true;
		}
		if self.stale {
			self.refresh_priorities(&state.unknowns);
			self.stale = false;
		}
	}

	/// Take in the prerequisite groups of `id` not seen yet.
	fn take_groups<R, U>(&mut self, id: UnknownId, state: &State<R, U>) {
		for (g, group) in state.unknowns[id].prerequisites.iter().enumerate().skip(self.met[id].len()) {
			let met = group.iter().any(|u| state.resolved.contains(u));
			if !met {
				for prerequisite in group {
					self.waiting.entry(*prerequisite).or_default().push((id, g));
				}
				self.unmet[id] += 1;
			}
			self.met[id].push(met);
			self.stale = true;
		}
	}

	/// The ready unknown with the highest effective priority; ties go to the lowest id.
	fn next(&self) -> Option<UnknownId> {
		self.open
			.iter()
			.copied()
			.filter(|u| self.unmet[*u] == 0)
			.max_by(|a, b| self.effective[*a].total_cmp(&self.effective[*b]).then(b.cmp(a)))
	}

	/// `id` was decided. It was ready, so it lent its priority to nothing; others' priorities only
	/// change when it meets a group with alternatives, which then stop inheriting from that group.
	fn resolve<U>(&mut self, id: UnknownId, unknowns: &[Unknown<U>]) {
		self.open.retain(|u| *u != id);
		for (waiter, group) in self.waiting.remove(&id).unwrap_or_default() {
			if !std::mem::replace(&mut self.met[waiter][group], true) {
				self.unmet[waiter] -= 1;
				self.stale |= unknowns[waiter].prerequisites[group].len() > 1;
			}
		}
	}

	/// Effective priorities of the open unknowns: each that lends gives its priority to the
	/// unresolved unknowns it waits on, transitively.
	fn refresh_priorities<U>(&mut self, unknowns: &[Unknown<U>]) {
		for u in &self.open {
			self.effective[*u] = unknowns[*u].priority;
		}
		for _ in 0..=self.open.len() {
			let mut changed = false;
			for u in self.open.iter().filter(|u| unknowns[**u].lends) {
				let lend = self.effective[*u];
				for (group, _) in unknowns[*u].prerequisites.iter().zip(&self.met[*u]).filter(|(_, met)| !**met) {
					for prerequisite in group {
						// An unmet group has no resolved unknown, but it may name one not posted yet.
						if let Some(p) = self.effective.get_mut(*prerequisite) {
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
	}
}

/// Statements by what their scope covers, so an unknown finds its own without reading the store.
#[derive(Default)]
struct ScopeIndex {
	indexed: usize,
	world: Vec<StatementId>,
	by_node: BTreeMap<NodeId, Vec<StatementId>>,
}

impl ScopeIndex {
	/// Take in statements added since the last update.
	fn update<R>(&mut self, statements: &[Statement<R>]) {
		for (id, statement) in statements.iter().enumerate().skip(self.indexed) {
			match &statement.scope {
				Scope::World => self.world.push(id),
				Scope::Nodes(nodes) => {
					for node in nodes {
						self.by_node.entry(*node).or_default().push(id);
					}
				}
			}
		}
		self.indexed = statements.len();
	}

	/// Every statement whose scope [`overlaps`] `scope`, in store order.
	fn overlapping(&self, scope: &Scope) -> Vec<StatementId> {
		let Scope::Nodes(nodes) = scope else {
			return (0..self.indexed).collect();
		};
		let mut out = self.world.clone();
		out.extend(nodes.iter().filter_map(|n| self.by_node.get(n)).flatten());
		out.sort_unstable();
		out.dedup();
		out
	}
}

/// A waiting requirement whose turn it is: highest capped priority first, ties to the lower id.
#[derive(PartialEq)]
struct Turn {
	priority: f32,
	statement: StatementId,
}

impl Eq for Turn {}

impl Ord for Turn {
	fn cmp(&self, other: &Self) -> Ordering {
		self.priority.total_cmp(&other.priority).then(other.statement.cmp(&self.statement))
	}
}

impl PartialOrd for Turn {
	fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
		Some(self.cmp(other))
	}
}

/// Every waiting requirement enters, highest capped priority first, a parent before its
/// children (ties to the lower id). A child of a dropped parent was dropped with it.
fn enter_waiting<R, U, V, C>(state: &mut State<R, U>, rules: &Rules<R, U, V, C>, context: &mut C) {
	let turn = |statements: &[Statement<R>], statement| Turn { priority: capped_priority(statements, statement), statement };
	let mut turns = BinaryHeap::new();
	let mut children: BTreeMap<StatementId, Vec<StatementId>> = BTreeMap::new();
	for s in (0..state.statements.len()).filter(|s| state.statements[*s].status == Status::Waiting) {
		match state.statements[s].parent.filter(|p| state.statements[*p].status == Status::Waiting) {
			Some(parent) => children.entry(parent).or_default().push(s),
			None => turns.push(turn(&state.statements, s)),
		}
	}
	while let Some(Turn { priority, statement: s }) = turns.pop() {
		if state.statements[s].status != Status::Waiting {
			continue;
		}
		let mut entered = Entered { statement: s, priority, added: Vec::new(), posted: Vec::new(), conflict: None, dropped: Vec::new() };
		match (rules.enter)(s, state, context) {
			Ok(outcome) => {
				state.statements[s].status = Status::Active;
				(entered.added, entered.posted, entered.dropped) = apply(state, outcome, Origin::Entered(s));
			}
			Err(conflict) => {
				entered.dropped = drop_statement(state, s, conflict.clone());
				entered.conflict = Some(conflict);
			}
		}
		state.entered.push(entered);
		for child in children.remove(&s).unwrap_or_default() {
			turns.push(turn(&state.statements, child));
		}
	}
}

/// Add an outcome's statements (active, with `origin`) and unknowns, and make its drops.
/// Returns the statements added, the unknowns posted and the statements dropped.
fn apply<R, U>(state: &mut State<R, U>, outcome: Outcome<R, U>, origin: Origin) -> (Vec<StatementId>, Vec<UnknownId>, Vec<StatementId>) {
	let (mut added, mut posted, mut dropped) = (Vec::new(), Vec::new(), Vec::new());
	for mut statement in outcome.statements {
		statement.origin = origin;
		statement.status = Status::Active;
		state.statements.push(statement);
		added.push(state.statements.len() - 1);
	}
	for unknown in outcome.unknowns {
		state.unknowns.push(unknown);
		posted.push(state.unknowns.len() - 1);
	}
	for (id, group) in outcome.waits {
		state.unknowns[id].prerequisites.push(group);
	}
	for (id, reason) in outcome.dropped {
		dropped.extend(drop_statement(state, id, reason));
	}
	(added, posted, dropped)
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

#[cfg(test)]
mod tests;

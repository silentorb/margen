//! The resolution system on a toy domain: statements and unknowns are labels, and decisions are
//! the solver's name.

use super::*;

type R = &'static str;
type U = &'static str;

fn statement(requirement: R, priority: f32, parent: Option<StatementId>, scope: Scope) -> Statement<R> {
	Statement { requirement, priority, origin: Origin::Given(0), parent, scope, status: Status::Active }
}

fn unknown(kind: U, priority: f32, prerequisites: Vec<Vec<UnknownId>>) -> Unknown<U> {
	Unknown { kind, priority, scope: Scope::World, prerequisites, lends: true }
}

fn solver(name: &'static str, applies: fn(&Task<R, U>) -> bool) -> Solver<R, U, String, ()> {
	Solver { name, description: "", applies, solve: |task, _| Ok(task.unknown.kind.to_string()) }
}

fn rules(solvers: Vec<Solver<R, U, String, ()>>, convert: fn(UnknownId, &String, &State<R, U>, &mut ()) -> Outcome<R, U>) -> Rules<R, U, String, ()> {
	Rules { solvers, relevant: |_, _| true, convert, enter: in_force_unless_bad, describe: |v| v.clone(), max_decisions: 100 }
}

/// A requirement is in force unless its label starts with "bad", which conflicts.
fn in_force_unless_bad(s: StatementId, state: &State<R, U>, _: &mut ()) -> Result<Outcome<R, U>, Conflict> {
	if state.statements[s].requirement.starts_with("bad") {
		Err("conflicts".into())
	} else {
		Ok(Outcome::default())
	}
}

fn waiting(requirement: R, priority: f32, parent: Option<StatementId>) -> Statement<R> {
	Statement { status: Status::Waiting, ..statement(requirement, priority, parent, Scope::World) }
}

fn entry_order(state: &State<R, U>) -> Vec<R> {
	state.entered.iter().map(|e| state.statements[e.statement].requirement).collect()
}

fn nothing(_: UnknownId, _: &String, _: &State<R, U>, _: &mut ()) -> Outcome<R, U> {
	Outcome::default()
}

fn order(state: &State<R, U>) -> Vec<U> {
	state.log.iter().map(|e| state.unknowns[e.unknown].kind).collect()
}

#[test]
fn a_needed_prerequisite_inherits_priority() {
	let problem = Problem { statements: Vec::new(), unknowns: vec![unknown("low", 0.2, vec![]), unknown("high", 0.9, vec![vec![0]]), unknown("middle", 0.5, vec![])] };
	let state = resolve(problem, &rules(vec![solver("any", |_| true)], nothing), &mut ()).unwrap();
	assert_eq!(order(&state), vec!["low", "high", "middle"]);
	assert_eq!(state.log[0].priority, 0.9);
	assert_eq!(state.log[0].own_priority, 0.2);
}

#[test]
fn an_alternative_stops_inheriting_once_its_group_is_met() {
	// "high" needs either alternative. Both inherit 0.9 until the first is decided; the other then
	// falls back to its own priority, behind "middle".
	let unknowns = vec![unknown("first", 0.2, vec![]), unknown("second", 0.1, vec![]), unknown("high", 0.9, vec![vec![0, 1]]), unknown("middle", 0.5, vec![])];
	let state = resolve(Problem { statements: Vec::new(), unknowns }, &rules(vec![solver("any", |_| true)], nothing), &mut ()).unwrap();
	assert_eq!(order(&state), vec!["first", "high", "middle", "second"]);
	assert_eq!(state.log[0].priority, 0.9);
	assert_eq!(state.log[3].priority, 0.1);
}

#[test]
fn a_child_is_capped_and_dropped_with_its_parent() {
	let statements = vec![statement("parent", 0.4, None, Scope::World), statement("child", 0.9, Some(0), Scope::World), statement("grandchild", 1.0, Some(1), Scope::World)];
	assert_eq!(capped_priority(&statements, 2), 0.4);
	let convert = |_: UnknownId, _: &String, _: &State<R, U>, _: &mut ()| Outcome { dropped: vec![(0, "no".into())], ..Outcome::default() };
	let state = resolve(Problem { statements, unknowns: vec![unknown("drop", 1.0, vec![])] }, &rules(vec![solver("any", |_| true)], convert), &mut ()).unwrap();
	assert_eq!(state.drops, vec![0, 1, 2]);
	assert_eq!(state.log[0].dropped, vec![0, 1, 2]);
	assert_eq!(state.statements[2].status, Status::Dropped("its parent [1] was dropped".into()));
}

#[test]
fn the_first_applicable_solver_wins() {
	let problem = Problem { statements: Vec::new(), unknowns: vec![unknown("x", 1.0, vec![])] };
	let solvers = vec![solver("never", |_| false), solver("first", |_| true), solver("second", |_| true)];
	let state = resolve(problem, &rules(solvers, nothing), &mut ()).unwrap();
	assert_eq!(state.log[0].solver, "first");
}

#[test]
fn relevance_follows_scope_and_status() {
	let mut dropped = statement("dropped", 1.0, None, Scope::World);
	dropped.status = Status::Dropped("conflict".into());
	let statements = vec![
		statement("world", 1.0, None, Scope::World),
		statement("mine", 1.0, None, Scope::Nodes(vec![1, 2])),
		statement("theirs", 1.0, None, Scope::Nodes(vec![3])),
		dropped,
	];
	let unknowns = vec![Unknown { kind: "local", priority: 1.0, scope: Scope::Nodes(vec![2]), prerequisites: vec![], lends: true }];
	let state = resolve(Problem { statements, unknowns }, &rules(vec![solver("any", |_| true)], nothing), &mut ()).unwrap();
	assert_eq!(state.log[0].relevant, vec![0, 1]);
}

#[test]
fn conversion_adds_statements_and_unknowns() {
	let convert = |id: UnknownId, _: &String, _: &State<R, U>, _: &mut ()| {
		if id == 0 {
			Outcome { statements: vec![statement("known", 1.0, None, Scope::World)], unknowns: vec![unknown("next", 0.5, vec![vec![0]])], ..Outcome::default() }
		} else {
			Outcome::default()
		}
	};
	let given = waiting("given", 1.0, None);
	let state = resolve(Problem { statements: vec![given], unknowns: vec![unknown("first", 1.0, vec![])] }, &rules(vec![solver("any", |_| true)], convert), &mut ()).unwrap();
	assert_eq!(order(&state), vec!["first", "next"]);
	assert_eq!(state.statements[0].status, Status::Active);
	assert_eq!(state.statements[1].origin, Origin::Decided(0));
	assert_eq!(state.log[0].added, vec![1]);
	assert_eq!(state.log[0].posted, vec![1]);
}

#[test]
fn failures_are_reported() {
	let problem = || Problem { statements: Vec::new(), unknowns: vec![unknown("x", 1.0, vec![])] };
	let (failure, _) = resolve(problem(), &rules(vec![solver("never", |_| false)], nothing), &mut ()).unwrap_err();
	assert_eq!(failure, Failure::NoSolver { unknown: 0 });
	// A conversion that always posts another unknown hits the bound.
	let forever = |_: UnknownId, _: &String, _: &State<R, U>, _: &mut ()| Outcome { unknowns: vec![unknown("again", 1.0, vec![])], ..Outcome::default() };
	let (failure, _) = resolve(problem(), &rules(vec![solver("any", |_| true)], forever), &mut ()).unwrap_err();
	assert_eq!(failure, Failure::Bound { decisions: 100 });
	let stalled = Problem { statements: Vec::new(), unknowns: vec![unknown("a", 1.0, vec![vec![1]]), unknown("b", 1.0, vec![vec![0]])] };
	let (failure, _) = resolve(stalled, &rules(vec![solver("any", |_| true)], nothing), &mut ()).unwrap_err();
	assert_eq!(failure, Failure::Stalled { unknowns: vec![0, 1] });
}

#[test]
fn requirements_enter_by_priority_parent_first() {
	// The child outranks its parent on its own and is listed first, but is capped by it and
	// enters after it.
	let statements = vec![waiting("child", 1.0, Some(2)), waiting("low", 0.2, None), waiting("parent", 0.5, None), waiting("high", 0.9, None)];
	let state = resolve(Problem { statements, unknowns: vec![] }, &rules(vec![], nothing), &mut ()).unwrap();
	assert_eq!(entry_order(&state), vec!["high", "parent", "child", "low"]);
	assert_eq!(state.entered[2].priority, 0.5);
	assert!(state.statements.iter().all(|s| s.status == Status::Active));
}

#[test]
fn a_conflict_drops_with_descendants_and_is_recorded() {
	let statements = vec![waiting("bad parent", 1.0, None), waiting("child", 1.0, Some(0)), waiting("fine", 0.5, None)];
	let state = resolve(Problem { statements, unknowns: vec![] }, &rules(vec![], nothing), &mut ()).unwrap();
	assert_eq!(entry_order(&state), vec!["bad parent", "fine"], "a dropped parent's child never enters");
	assert_eq!(state.entered[0].conflict.as_deref(), Some("conflicts"));
	assert_eq!(state.entered[0].dropped, vec![0, 1]);
	assert_eq!(state.statements[1].status, Status::Dropped("its parent [0] was dropped".into()));
	assert_eq!(state.statements[2].status, Status::Active);
}

#[test]
fn entering_adds_and_posts() {
	let enter = |_: StatementId, _: &State<R, U>, _: &mut ()| Ok(Outcome { statements: vec![statement("localized", 1.0, Some(0), Scope::World)], unknowns: vec![unknown("question", 1.0, vec![])], ..Outcome::default() });
	let rules = Rules { enter, ..rules(vec![solver("any", |_| true)], nothing) };
	let state = resolve(Problem { statements: vec![waiting("given", 1.0, None)], unknowns: vec![] }, &rules, &mut ()).unwrap();
	assert_eq!(state.statements[1].origin, Origin::Entered(0));
	assert_eq!(state.entered[0].added, vec![1]);
	assert_eq!(state.entered[0].posted, vec![0]);
	assert_eq!(order(&state), vec!["question"]);
}

#[test]
fn an_unknown_that_does_not_lend_waits_its_turn() {
	let patient = Unknown { lends: false, ..unknown("patient", 0.9, vec![vec![0]]) };
	let unknowns = vec![unknown("low", 0.2, vec![]), patient, unknown("middle", 0.5, vec![])];
	let state = resolve(Problem { statements: Vec::new(), unknowns }, &rules(vec![solver("any", |_| true)], nothing), &mut ()).unwrap();
	assert_eq!(order(&state), vec!["middle", "low", "patient"]);
	assert_eq!(state.log[1].priority, 0.2);
}

#[test]
fn a_decision_can_make_an_open_unknown_wait_longer() {
	// "sum" waits on "part", which turns out to have a part of its own, behind "other".
	let convert = |id: UnknownId, _: &String, state: &State<R, U>, _: &mut ()| {
		if state.unknowns[id].kind == "part" {
			let inner = state.unknowns.len();
			Outcome { unknowns: vec![unknown("inner", 0.1, vec![])], waits: vec![(1, vec![inner]), (1, vec![2])], ..Outcome::default() }
		} else {
			Outcome::default()
		}
	};
	let sum = Unknown { lends: false, ..unknown("sum", 0.9, vec![vec![0]]) };
	let unknowns = vec![unknown("part", 0.8, vec![]), sum, unknown("other", 1.0, vec![])];
	let state = resolve(Problem { statements: Vec::new(), unknowns }, &rules(vec![solver("any", |_| true)], convert), &mut ()).unwrap();
	// "other" is already decided when "sum" is made to wait on it, so that wait is met at once.
	assert_eq!(order(&state), vec!["other", "part", "inner", "sum"]);
}

#[test]
fn making_a_resolved_unknown_wait_is_a_failure() {
	let convert = |id: UnknownId, _: &String, _: &State<R, U>, _: &mut ()| Outcome { waits: vec![(0, vec![id])], ..Outcome::default() };
	let unknowns = vec![unknown("x", 1.0, vec![])];
	let (failure, _) = resolve(Problem { statements: Vec::new(), unknowns }, &rules(vec![solver("any", |_| true)], convert), &mut ()).unwrap_err();
	assert_eq!(failure, Failure::LateWait { unknown: 0 });
}

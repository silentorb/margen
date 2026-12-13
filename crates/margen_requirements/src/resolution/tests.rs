//! The resolution system on a toy domain: statements and unknowns are labels, and decisions are
//! the solver's name.

use super::*;

type R = &'static str;
type U = &'static str;

fn statement(requirement: R, priority: f32, parent: Option<StatementId>, scope: Scope) -> Statement<R> {
	Statement { requirement, priority, origin: Origin::Given(0), parent, scope, status: Status::Active }
}

fn unknown(kind: U, priority: f32, prerequisites: Vec<Vec<UnknownId>>) -> Unknown<U> {
	Unknown { kind, priority, scope: Scope::World, prerequisites }
}

fn solver(name: &'static str, applies: fn(&Task<R, U>) -> bool) -> Solver<R, U, String, ()> {
	Solver { name, applies, solve: |task, _| Ok(task.unknown.kind.to_string()) }
}

fn rules(solvers: Vec<Solver<R, U, String, ()>>, convert: fn(UnknownId, &String, &State<R, U>, &mut ()) -> Outcome<R, U>) -> Rules<R, U, String, ()> {
	Rules { solvers, relevant: |_, _| true, convert, describe: |v| v.clone(), max_decisions: 100 }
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
	let mut pending = statement("pending", 1.0, None, Scope::World);
	pending.status = Status::Pending;
	let statements = vec![
		statement("world", 1.0, None, Scope::World),
		statement("mine", 1.0, None, Scope::Nodes(vec![1, 2])),
		statement("theirs", 1.0, None, Scope::Nodes(vec![3])),
		pending,
	];
	let unknowns = vec![Unknown { kind: "local", priority: 1.0, scope: Scope::Nodes(vec![2]), prerequisites: vec![] }];
	let state = resolve(Problem { statements, unknowns }, &rules(vec![solver("any", |_| true)], nothing), &mut ()).unwrap();
	assert_eq!(state.log[0].relevant, vec![0, 1]);
}

#[test]
fn conversion_adds_statements_and_unknowns() {
	let convert = |id: UnknownId, _: &String, _: &State<R, U>, _: &mut ()| {
		if id == 0 {
			Outcome { statements: vec![statement("known", 1.0, None, Scope::World)], unknowns: vec![unknown("next", 0.5, vec![vec![0]])], admitted: vec![0], dropped: vec![] }
		} else {
			Outcome::default()
		}
	};
	let mut given = statement("given", 1.0, None, Scope::World);
	given.status = Status::Pending;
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

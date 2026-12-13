//! Decision logs as Markdown: the decisions table, its keys, and (unused by the prototype for
//! now) the statements table.

use std::fmt::Write;

use super::{LogEntry, Origin, Scope, Solver, Statement, StatementId, Status, Unknown};

/// The decisions in order, one row each. Statements appear only as given requirements (`[i]`,
/// the input's numbering) and counts of decided ones; unknowns as their descriptions.
pub fn decisions_markdown<R, U>(statements: &[Statement<R>], unknowns: &[Unknown<U>], log: &[LogEntry], describe_unknown: impl Fn(&U) -> String) -> String {
	let mut out = String::new();
	let _ = writeln!(out, "| # | unknown | solver | priority | relevant | decision | added | posted | dropped |");
	let _ = writeln!(out, "|---|---|---|---|---|---|---|---|---|");
	for (n, entry) in log.iter().enumerate() {
		let priority = if (entry.priority - entry.own_priority).abs() < 1e-6 { format!("{}", entry.priority) } else { format!("{} → {}", entry.own_priority, entry.priority) };
		let posted: Vec<String> = entry.posted.iter().map(|u| describe_unknown(&unknowns[*u].kind)).collect();
		let added = if entry.added.is_empty() { String::new() } else { entry.added.len().to_string() };
		let _ = writeln!(
			out,
			"| {n} | {} | {} | {priority} | {} | {} | {added} | {} | {} |",
			cell(&describe_unknown(&unknowns[entry.unknown].kind)),
			entry.solver,
			references(statements, &entry.relevant),
			cell(&entry.decision),
			cell(&first(&posted, 4)),
			references(statements, &entry.dropped),
		);
	}
	out
}

/// What each column of the decisions table means.
pub fn columns_key() -> Vec<(String, String)> {
	[
		("#", "The order decisions were made in. Each decision resolves one unknown."),
		("unknown", "The question the decision answers. Once every question is answered, the world is generated."),
		("solver", "The solver that made the decision: the first in the solver table that applies to the unknown and its relevant requirements."),
		("priority", "The unknown's priority (0 to 1). `a → b` means its own priority was a, and it went at b, the highest priority among the unknowns waiting on it. The highest-priority unknown that is ready goes next."),
		("relevant", "The requirements in force that the solver was given: `[i]` is your requirement i, listed at the top; `+n decided` counts requirements decided earlier in the run (such as a room's chosen disc or the gap an approach needs)."),
		("decision", "What the solver decided, in short."),
		("added", "How many requirements the decision added to the store (facts are requirements narrowed to exact values)."),
		("posted", "New unknowns the decision opened, to be decided later."),
		("dropped", "Requirements dropped by a conflict the decision met (exceptional: placement drops one only when a room has no position otherwise), with any that refine them: `[i]` is your requirement i; `+n decided` counts decided ones."),
	]
	.into_iter()
	.map(|(a, b)| (format!("`{a}`"), b.to_string()))
	.collect()
}

/// Every solver in a table, in preference order, with what it does.
pub fn solvers_key<R, U, V, C>(solvers: &[Solver<R, U, V, C>]) -> Vec<(String, String)> {
	solvers.iter().map(|s| (format!("`{}`", s.name), s.description.to_string())).collect()
}

/// A two-column key table.
pub fn key_markdown(term: &str, entries: &[(String, String)]) -> String {
	let mut out = format!("| {term} | Description |\n|---|---|\n");
	for (a, b) in entries {
		let _ = writeln!(out, "| {} | {} |", cell(a), cell(b));
	}
	out
}

/// Every statement, one row each.
pub fn statements_markdown<R>(statements: &[Statement<R>], describe_statement: impl Fn(&R) -> String) -> String {
	let mut out = String::new();
	let _ = writeln!(out, "| id | statement | priority | origin | scope | status |");
	let _ = writeln!(out, "|---|---|---|---|---|---|");
	for (id, s) in statements.iter().enumerate() {
		let origin = match s.origin {
			Origin::Given(i) => format!("given [{i}]"),
			Origin::Decided(d) => format!("decision {d}"),
			Origin::Entered(e) => format!("entered with {e}"),
		};
		let parent = s.parent.map(|p| format!(", refines {p}")).unwrap_or_default();
		let status = match &s.status {
			Status::Waiting => "waiting".to_string(),
			Status::Active => "active".to_string(),
			Status::Dropped(reason) => format!("dropped: {reason}"),
		};
		let _ = writeln!(out, "| {id} | {}{parent} | {} | {origin} | {} | {} |", cell(&describe_statement(&s.requirement)), s.priority, scope(&s.scope), cell(&status));
	}
	out
}

/// Given statements as `[i]`, then a count of decided ones.
fn references<R>(statements: &[Statement<R>], ids: &[StatementId]) -> String {
	let mut parts: Vec<String> = Vec::new();
	let mut decided = 0;
	for id in ids {
		match statements[*id].origin {
			Origin::Given(i) => parts.push(format!("[{i}]")),
			Origin::Decided(_) | Origin::Entered(_) => decided += 1,
		}
	}
	if decided > 0 {
		parts.push(format!("+{decided} decided"));
	}
	parts.join(" ")
}

/// Up to `n` items, then how many more.
fn first(items: &[String], n: usize) -> String {
	if items.len() <= n {
		items.join(", ")
	} else {
		format!("{}, +{} more", items[..n].join(", "), items.len() - n)
	}
}

fn scope(scope: &Scope) -> String {
	match scope {
		Scope::World => "world".to_string(),
		Scope::Nodes(nodes) => format!("nodes {}", nodes.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ")),
	}
}

fn cell(text: &str) -> String {
	text.replace('|', "\\|")
}

//! Decision logs as Markdown tables.

use std::fmt::Write;

use super::{LogEntry, Origin, Scope, Statement, Status, Unknown};

/// The statements and the decisions of a resolution as two Markdown tables.
pub fn log_markdown<R, U>(statements: &[Statement<R>], unknowns: &[Unknown<U>], log: &[LogEntry], describe_statement: impl Fn(&R) -> String, describe_unknown: impl Fn(&U) -> String) -> String {
	let mut out = String::new();
	let _ = writeln!(out, "**Statements**\n");
	let _ = writeln!(out, "| id | statement | priority | origin | scope | status |");
	let _ = writeln!(out, "|---|---|---|---|---|---|");
	for (id, s) in statements.iter().enumerate() {
		let origin = match s.origin {
			Origin::Given(i) => format!("given [{i}]"),
			Origin::Decided(d) => format!("decision {d}"),
		};
		let parent = s.parent.map(|p| format!(", refines {p}")).unwrap_or_default();
		let status = match &s.status {
			Status::Pending => "pending".to_string(),
			Status::Active => "active".to_string(),
			Status::Dropped(reason) => format!("dropped: {reason}"),
		};
		let _ = writeln!(out, "| {id} | {}{parent} | {} | {origin} | {} | {} |", cell(&describe_statement(&s.requirement)), s.priority, scope(&s.scope), cell(&status));
	}
	let _ = writeln!(out, "\n**Decisions**\n");
	let _ = writeln!(out, "| # | unknown | solver | priority | relevant | decision | added | posted | admitted | dropped |");
	let _ = writeln!(out, "|---|---|---|---|---|---|---|---|---|---|");
	for (n, entry) in log.iter().enumerate() {
		let priority = if (entry.priority - entry.own_priority).abs() < 1e-6 { format!("{}", entry.priority) } else { format!("{} → {}", entry.own_priority, entry.priority) };
		let _ = writeln!(
			out,
			"| {n} | {} | {} | {priority} | {} | {} | {} | {} | {} | {} |",
			cell(&format!("u{} {}", entry.unknown, describe_unknown(&unknowns[entry.unknown].kind))),
			entry.solver,
			ids(&entry.relevant),
			cell(&entry.decision),
			ids(&entry.added),
			ids(&entry.posted),
			ids(&entry.admitted),
			ids(&entry.dropped),
		);
	}
	out
}

fn scope(scope: &Scope) -> String {
	match scope {
		Scope::World => "world".to_string(),
		Scope::Nodes(nodes) => format!("nodes {}", nodes.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ")),
	}
}

/// Up to eight ids, then a count.
fn ids(ids: &[usize]) -> String {
	match ids.len() {
		0 => String::new(),
		n if n <= 8 => ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", "),
		n => format!("{}, … ({n})", ids[..6].iter().map(|i| i.to_string()).collect::<Vec<_>>().join(", ")),
	}
}

fn cell(text: &str) -> String {
	text.replace('|', "\\|")
}

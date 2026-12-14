//! Subdivision: RSP's graph subdivision as decisions. A level's form pool decides every node's
//! pattern (RSP's `allocate_split_forms`), and each node's split is RSP's `split_graph_node`
//! run on that level's graph, rebuilt from the store. Splits are decided in priority order.

use margen_rsp::RspNodeId;
use margen_rsp_generation::{allocate_split_forms, split_graph_node};

use super::{Context, Decision, MargenTask};
use crate::hierarchy::{depth, levels};
use crate::statements::{nodes, Known, StatementKind};
use crate::unknowns::UnknownKind;

pub fn applies_forms(task: &MargenTask) -> bool {
	matches!(task.unknown.kind, UnknownKind::Forms(_))
}

pub fn applies_split(task: &MargenTask) -> bool {
	matches!(task.unknown.kind, UnknownKind::Split(_))
}

/// Every node of the level, in id order, takes a form from the level's pool.
pub fn solve_forms(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let UnknownKind::Forms(level) = task.unknown.kind else { unreachable!() };
	let parents: Vec<usize> = nodes(&task.state.statements).into_iter().filter(|n| n.level == level).map(|n| n.id.0 as usize).collect();
	let forms = allocate_split_forms(parents.len(), &mut context.dice, context.config.loop_weight);
	Ok(Decision::Forms { level, forms: parents.into_iter().zip(forms).collect() })
}

/// The node's split: RSP's pattern for its form, oriented to its exits in its level's graph.
pub fn solve_split(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let UnknownKind::Split(parent) = task.unknown.kind else { unreachable!() };
	let statements = &task.state.statements;
	let all = nodes(statements);
	let node = all.iter().find(|n| n.id.0 as usize == parent).ok_or("no such node")?;
	let form = statements
		.iter()
		.find_map(|s| match &s.requirement {
			StatementKind::Known(Known::Forms { forms, .. }) => forms.iter().find(|(n, _)| *n == parent).map(|(_, f)| *f),
			_ => None,
		})
		.ok_or("no form for the node")?;
	let index = depth(statements) - node.level as usize;
	let levels = levels(statements, index);
	let graph = &levels.get(index).ok_or("the level above isn't split yet")?.graph;
	let mut next_id = all.len() as u32;
	let split = split_graph_node(graph, RspNodeId(parent as u32), form, &mut next_id, &mut context.dice, &context.config.subdivision);
	Ok(Decision::Split { parent, split })
}

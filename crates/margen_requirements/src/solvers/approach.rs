//! An approach's arrival angle and winding side, picked by the seed within the approach's range.

use super::{Context, Decision, MargenTask};
use crate::model::{pair, RequirementKind};
use crate::statements::StatementKind;
use crate::unknowns::UnknownKind;

pub fn applies(task: &MargenTask) -> bool {
	matches!(task.unknown.kind, UnknownKind::Approach(_))
}

pub fn solve(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let UnknownKind::Approach(connection) = task.unknown.kind else { unreachable!() };
	let statements = &task.state.statements;
	for s in task.relevant {
		let (StatementKind::Requirement(RequirementKind::Approach { min_angle, max_angle }), Some(parent)) = (&statements[*s].requirement, statements[*s].parent) else {
			continue;
		};
		let StatementKind::Requirement(RequirementKind::Connected(a, b)) = statements[parent].requirement else { continue };
		if pair(a, b) != connection {
			continue;
		}
		let angle = min_angle + (max_angle - min_angle) * context.dice.get_float(1.0) as f64;
		let side = if context.dice.get_int(1) == 0 { 1.0 } else { -1.0 };
		return Ok(Decision::Approach { connection, to: b, angle, side });
	}
	Err("no approach requirement for this connection".into())
}

//! An atom's region: its power-diagram cell among every site, clipped to the world outline.

use super::{Context, Decision, MargenTask};
use crate::model::Site;
use crate::power::cell;
use crate::statements::{sites, Known, StatementKind};
use crate::unknowns::UnknownKind;

pub fn applies(task: &MargenTask) -> bool {
	matches!(task.unknown.kind, UnknownKind::Region(_))
}

pub fn solve(task: &MargenTask, _: &mut Context) -> Result<Decision, String> {
	let UnknownKind::Region(node) = task.unknown.kind else { unreachable!() };
	let outline = task
		.state
		.statements
		.iter()
		.find_map(|s| match &s.requirement {
			StatementKind::Known(Known::Outline(outline)) => Some(outline.clone()),
			_ => None,
		})
		.ok_or("no outline yet")?;
	let sites = sites(&task.state.statements);
	let index = sites.keys().position(|n| *n == node).ok_or("the node has no site")?;
	let all: Vec<Site> = sites.values().copied().collect();
	Ok(Decision::Region { node, region: cell(&outline, &all, index) })
}

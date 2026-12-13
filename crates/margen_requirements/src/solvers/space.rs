//! Space: the world outline around every disc, and space atoms filling the rest (provisional
//! Poisson fill, inventoried in `docs/fallbacks.md`).

use super::{Context, Decision, MargenTask};
use crate::atoms::fill_space;
use crate::model::Site;
use crate::power::world_outline;
use crate::statements::{doors, sites};
use crate::unknowns::UnknownKind;

pub fn applies(task: &MargenTask) -> bool {
	task.unknown.kind == UnknownKind::Space
}

pub fn solve(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let sites = sites(&task.state.statements);
	let discs: Vec<Site> = sites.values().copied().collect();
	let outline = world_outline(&discs, context.config.world_margin);
	let doors: Vec<(Site, _, _)> = doors(&task.state.statements).into_iter().map(|(nodes, start, end)| (sites[&nodes.0], start, end)).collect();
	let points = fill_space(&outline, &discs, &doors, context.config, &mut context.dice);
	Ok(Decision::Space { outline, points })
}

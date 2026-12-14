//! Space: the world outline around every node (RSP's `world_outline`), and space atoms filling
//! the rest (provisional Poisson fill, inventoried in `docs/fallbacks.md`).

use margen_rsp_generation::world_outline;

use super::{Context, Decision, MargenTask};
use crate::atoms::fill_space;
use crate::hierarchy::final_nodes;
use crate::statements::{atom_index, atom_sites, doors, layout};
use crate::unknowns::UnknownKind;

pub fn applies(task: &MargenTask) -> bool {
	task.unknown.kind == UnknownKind::Space
}

pub fn solve(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let statements = &task.state.statements;
	let (history, placement, _) = layout(statements, context.config.min_distance);
	let outline = world_outline(&history, &placement, context.config.world_margin);
	let sites = atom_sites(statements);
	let finals = final_nodes(statements);
	let doors: Vec<_> = doors(statements).into_iter().map(|(atoms, start, end)| (sites[atom_index(atoms.0, &finals)], start, end)).collect();
	let points = fill_space(&outline, &sites, &doors, context.config, &mut context.dice);
	Ok(Decision::Space { outline, points })
}

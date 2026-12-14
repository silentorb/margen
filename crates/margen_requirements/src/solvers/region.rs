//! An atom's region: its Voronoi cell among every site, clipped to the world outline (RSP's
//! `atom_cell`).

use margen_rsp_generation::atom_cell;

use super::{Context, Decision, MargenTask};
use crate::statements::{atom_sites, Known, StatementKind};
use crate::unknowns::UnknownKind;

pub fn applies(task: &MargenTask) -> bool {
	matches!(task.unknown.kind, UnknownKind::Region(_))
}

pub fn solve(task: &MargenTask, _: &mut Context) -> Result<Decision, String> {
	let UnknownKind::Region(atom) = task.unknown.kind else { unreachable!() };
	let outline = task
		.state
		.statements
		.iter()
		.find_map(|s| match &s.requirement {
			StatementKind::Known(Known::Outline(outline)) => Some(outline.clone()),
			_ => None,
		})
		.ok_or("no outline yet")?;
	let sites = atom_sites(&task.state.statements);
	if atom >= sites.len() {
		return Err("no such atom".into());
	}
	let (region, sources) = atom_cell(&outline, &sites, atom);
	Ok(Decision::Region { atom, region, sources })
}

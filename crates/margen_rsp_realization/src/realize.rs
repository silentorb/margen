//! Realization of the final level: room features through their modules, forms through
//! their articulations, into one scene description.

use margen_rsp::{length_point, region_contains, RspNodeId, RspPoint, RspRegion};
use margen_rsp_generation::{RspClaimOwner, RspGraphHistory, RspJunctions, RspPlacement};
use std::collections::BTreeMap;

use crate::articulation::RspArticulationPool;
use crate::features::{feature_dice, room_features, within_room, RspModulePool};
use crate::mesh::{is_closed, RspChunkOwner, RspPoint3, RspScene};
use crate::model::{RspArticulation, RspArticulationConfig, RspFormOwner};

/// Realization that can't produce a valid scene: a reported failure naming who failed.
#[derive(Clone, Debug, PartialEq)]
pub enum RspRealizationError {
	/// No module in the pool accepts the room.
	NoModule(RspClaimOwner),
	/// A module couldn't realize its room.
	ModuleFailed { module: &'static str, room: RspClaimOwner, reason: String },
	/// A module built outside its room's contract.
	OutsideContract { module: &'static str, room: RspClaimOwner },
	/// A form's articulation isn't in the pool.
	MissingArticulation { form: usize, articulation: &'static str },
}

/// A scene that breaks an invariant (see [`validate_scene`]).
#[derive(Clone, Debug, PartialEq)]
pub enum RspSceneCheckError {
	/// A chunk's indices run past the mesh, or a triangle is incomplete.
	BadChunk(usize),
	/// An owner's mesh leaves its contract (room) or its form.
	OutsideOwner(RspChunkOwner),
	/// An owner's mesh isn't a closed surface.
	NotClosed(RspChunkOwner),
	/// A room or form has no mesh.
	Missing(RspChunkOwner),
	/// The spawn is missing, or isn't on a floor.
	BadSpawn,
}

fn extent(art: &RspArticulation) -> f64 {
	art.floors
		.iter()
		.flat_map(|f| f.region.points.iter())
		.map(|p| p.x.abs().max(p.y.abs()))
		.fold(1.0, f64::max)
}

/// The start room: on the Start–End design, the final-level descendant of design node 0
/// nearest that node's position; otherwise the lowest-id room. Its floor's centroid is the
/// spawn.
fn spawn_point(history: &RspGraphHistory, placement: &RspPlacement, art: &RspArticulation) -> Option<RspPoint3> {
	let last = history.graphs.last()?;
	let mut ancestors: BTreeMap<RspNodeId, Option<RspNodeId>> = BTreeMap::new();
	for graph in &history.graphs {
		for node in graph.nodes.values() {
			ancestors.insert(node.id, node.parent);
		}
	}
	let start = RspNodeId(0);
	let descends = |mut id: RspNodeId| loop {
		if id == start {
			return true;
		}
		match ancestors.get(&id).copied().flatten() {
			Some(parent) => id = parent,
			None => return false,
		}
	};
	// A room's largest floor (atoms give a room one floor per atom).
	let mut floors: BTreeMap<RspNodeId, &RspRegion> = BTreeMap::new();
	for f in &art.floors {
		if let RspClaimOwner::Node(id) = f.claim {
			let entry = floors.entry(id).or_insert(&f.region);
			if margen_rsp::region_area(&f.region) > margen_rsp::region_area(entry) {
				*entry = &f.region;
			}
		}
	}
	let target = placement.positions.get(&start).copied();
	let room = last
		.nodes
		.keys()
		.copied()
		.filter(|id| floors.contains_key(id) && descends(*id))
		.min_by(|a, b| match (target, placement.positions.get(a), placement.positions.get(b)) {
			(Some(t), Some(pa), Some(pb)) => length_point(*pa - t).total_cmp(&length_point(*pb - t)).then(a.cmp(b)),
			_ => a.cmp(b),
		})
		.or_else(|| floors.keys().next().copied())?;
	let points = &floors[&room].points;
	let sum = points.iter().fold(RspPoint::new(0.0, 0.0), |s, p| s + *p);
	let c = sum * (1.0 / points.len() as f64);
	Some(RspPoint3::new(c.x, c.y, 0.0))
}

/// Realize the final level: every room through the first module in `modules` that accepts it
/// (seeded from its feature path, its output checked against its contract), then every form
/// through the articulation that built it, then the player spawn.
#[allow(clippy::too_many_arguments)]
pub fn realize_scene(
	history: &RspGraphHistory,
	placement: &RspPlacement,
	junctions: &RspJunctions,
	art: &RspArticulation,
	seed: i32,
	config: &RspArticulationConfig,
	articulations: &RspArticulationPool,
	modules: &RspModulePool,
) -> Result<RspScene, RspRealizationError> {
	let tolerance = 1e-7 * extent(art);
	let mut scene = RspScene::default();
	for room in room_features(art, junctions, config) {
		let module = modules.room_for(&room).ok_or(RspRealizationError::NoModule(room.claim))?;
		let mut dice = feature_dice(seed, &room.path);
		let parts = (module.realize)(&room, &mut dice).map_err(|reason| RspRealizationError::ModuleFailed {
			module: module.name,
			room: room.claim,
			reason,
		})?;
		if !within_room(&room, &parts, tolerance) {
			return Err(RspRealizationError::OutsideContract {
				module: module.name,
				room: room.claim,
			});
		}
		for part in &parts {
			scene.append(RspChunkOwner::Room(room.claim), part);
		}
	}
	for (index, form) in art.forms.iter().enumerate() {
		let (name, mesh) = match form.owner {
			RspFormOwner::Junction(j) => {
				let choice = art.choices[j];
				(choice.articulation, articulations.segment(choice.case, choice.articulation).map(|a| a.mesh))
			}
			RspFormOwner::Corner(c) => {
				let name = art.corners[c].articulation;
				(name, articulations.corner(name).map(|a| a.mesh))
			}
		};
		let mesh = mesh.ok_or(RspRealizationError::MissingArticulation { form: index, articulation: name })?;
		for part in mesh(form) {
			scene.append(RspChunkOwner::Form(index), &part);
		}
	}
	scene.spawn = spawn_point(history, placement, art);
	Ok(scene)
}

/// Independent check of a scene:
/// - every chunk's indices are in range and whole triangles;
/// - every room's mesh stays in its contract (floor region, from the slab's bottom to the
///   ceiling slab's top) and every form's mesh in its footprint and height range;
/// - every room and form has a mesh, and each one's mesh is a closed surface;
/// - the spawn lies on a floor.
pub fn validate_scene(
	art: &RspArticulation,
	scene: &RspScene,
	config: &RspArticulationConfig,
) -> Result<(), RspSceneCheckError> {
	let tolerance = 1e-6 * extent(art);
	let mut by_owner: BTreeMap<RspChunkOwner, Vec<usize>> = BTreeMap::new();
	for (i, chunk) in scene.chunks.iter().enumerate() {
		if chunk.index_count % 3 != 0
			|| chunk.index_begin + chunk.index_count > scene.indices.len()
			|| scene.indices[chunk.index_begin..chunk.index_begin + chunk.index_count]
				.iter()
				.any(|i| *i as usize >= scene.positions.len())
		{
			return Err(RspSceneCheckError::BadChunk(i));
		}
		by_owner.entry(chunk.owner).or_default().push(i);
	}
	// A room's floors: one, or (atoms) one per atom.
	let mut floors: BTreeMap<RspClaimOwner, Vec<&RspRegion>> = BTreeMap::new();
	for f in &art.floors {
		floors.entry(f.claim).or_default().push(&f.region);
	}
	let owners = floors
		.keys()
		.map(|c| RspChunkOwner::Room(*c))
		.chain((0..art.forms.len()).map(RspChunkOwner::Form));
	for owner in owners {
		let Some(chunks) = by_owner.get(&owner) else {
			return Err(RspSceneCheckError::Missing(owner));
		};
		let (regions, z0, z1) = match owner {
			RspChunkOwner::Room(c) => (floors[&c].clone(), -config.floor_thickness, config.ceiling_height + config.floor_thickness),
			RspChunkOwner::Form(f) => (vec![&art.forms[f].footprint], art.forms[f].z.0, art.forms[f].z.1),
		};
		let triangles: Vec<_> = chunks.iter().flat_map(|c| scene.triangles(&scene.chunks[*c])).collect();
		// Each triangle lies within one of its owner's regions.
		let inside = triangles.iter().all(|t| {
			t.iter().all(|p| p.z >= z0 - tolerance && p.z <= z1 + tolerance)
				&& regions.iter().any(|r| t.iter().all(|p| region_contains(r, RspPoint::new(p.x, p.y), -tolerance)))
		});
		if !inside {
			return Err(RspSceneCheckError::OutsideOwner(owner));
		}
		if !is_closed(&triangles, tolerance) {
			return Err(RspSceneCheckError::NotClosed(owner));
		}
	}
	if by_owner.len() != floors.len() + art.forms.len() {
		let stray = by_owner.keys().find(|o| match o {
			RspChunkOwner::Room(c) => !floors.contains_key(c),
			RspChunkOwner::Form(f) => *f >= art.forms.len(),
		});
		return Err(RspSceneCheckError::OutsideOwner(*stray.expect("a stray owner")));
	}
	let spawn = scene.spawn.ok_or(RspSceneCheckError::BadSpawn)?;
	let on_floor = spawn.z.abs() <= tolerance
		&& floors.values().flatten().any(|r| region_contains(r, RspPoint::new(spawn.x, spawn.y), tolerance));
	if !on_floor && !floors.is_empty() {
		return Err(RspSceneCheckError::BadSpawn);
	}
	Ok(())
}

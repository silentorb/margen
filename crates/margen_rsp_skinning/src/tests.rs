use std::collections::BTreeMap;

use margen_rsp::{RspLayer, RspNodeId, RspPoint, RspRoomRadius};
use margen_rsp_generation::{
	generate_skeletal_rsp, layout_rsp_metric_2d, validate_rsp_embedding, RspLayoutConfig,
};
use mythic_dice::Dice;
use mythic_math::Vector3;

use crate::*;

fn layout(seed: i32, depth: i32, loop_weight: f32) -> RspLayer {
	let mut dice = Dice::new(seed);
	let history = generate_skeletal_rsp(&mut dice, depth, loop_weight, RspRoomRadius::default());
	layout_rsp_metric_2d(history.final_layer(), &RspLayoutConfig::default()).layer
}

fn skin_with(seed: i32, depth: i32, loop_weight: f32, config: &RspSkinConfig) -> (RspFloorPlan, RspMesh) {
	skin_with_debug(seed, depth, loop_weight, config, &RspSkinDebug::default())
}

fn skin_with_debug(
	seed: i32,
	depth: i32,
	loop_weight: f32,
	config: &RspSkinConfig,
	debug: &RspSkinDebug,
) -> (RspFloorPlan, RspMesh) {
	skin_rsp_layer(&layout(seed, depth, loop_weight), config, debug)
		.unwrap_or_else(|e| panic!("seed {seed} depth {depth} weight {loop_weight}: {e:?}"))
}

fn skin(seed: i32, depth: i32, loop_weight: f32) -> (RspFloorPlan, RspMesh) {
	skin_with(seed, depth, loop_weight, &RspSkinConfig::default())
}

fn count_kind(plan: &RspFloorPlan, neck: bool) -> usize {
	plan.pieces
		.iter()
		.filter(|p| match p.kind {
			RspPieceKind::Neck { .. } => neck,
			RspPieceKind::Pathway { .. } => !neck,
			RspPieceKind::Room(_) => false,
		})
		.count()
}

type Triangle = [Vector3; 3];

/// Triangles of the mesh ranges whose surface passes `keep`.
fn triangles(mesh: &RspMesh, keep: impl Fn(RspSurface) -> bool) -> Vec<(Triangle, Vector3)> {
	mesh.pieces
		.iter()
		.filter(|p| keep(p.surface))
		.flat_map(|p| {
			let range = p.index_begin as usize..(p.index_begin + p.index_count) as usize;
			mesh.indices[range].chunks(3).map(|tri| {
				(
					[0, 1, 2].map(|k| mesh.positions[tri[k] as usize]),
					mesh.normals[tri[0] as usize],
				)
			})
		})
		.collect()
}

/// Every directed edge appears exactly once and its reverse exactly once: a closed,
/// consistently oriented surface.
fn assert_closed_manifold(tris: &[Triangle], label: &str) {
	assert!(!tris.is_empty(), "{label}: no triangles");
	let key = |p: Vector3| (p.x.to_bits(), p.y.to_bits(), p.z.to_bits());
	let mut directed: BTreeMap<_, u32> = BTreeMap::new();
	for tri in tris {
		for k in 0..3 {
			*directed
				.entry((key(tri[k]), key(tri[(k + 1) % 3])))
				.or_default() += 1;
		}
	}
	// Fan diagonals and polygon edges alike must pair up with their reverse.
	for ((a, b), count) in &directed {
		assert_eq!(*count, 1, "{label}: directed edge used {count} times");
		assert_eq!(
			directed.get(&(*b, *a)),
			Some(&1),
			"{label}: edge without its reverse"
		);
	}
}

/// The floor slabs form one closed solid, and the floor tops with the walls and ceilings
/// form one closed interior surface.
fn assert_closed_floor_and_interior(mesh: &RspMesh, label: &str) {
	let floor: Vec<Triangle> = triangles(mesh, |s| s == RspSurface::Floor)
		.into_iter()
		.map(|(t, _)| t)
		.collect();
	assert_closed_manifold(&floor, &format!("{label} (floor)"));
	// Floor tops are the only floor triangles facing +Z.
	let up = Vector3::new(0.0, 0.0, 1.0);
	let interior: Vec<Triangle> = triangles(mesh, |_| true)
		.into_iter()
		.filter(|(t, n)| *n == up || t.iter().any(|p| p.z > 0.0))
		.map(|(t, _)| t)
		.collect();
	assert_closed_manifold(&interior, &format!("{label} (interior)"));
}

#[test]
fn skins_are_overlap_free_and_closed_across_seeds() {
	let mut max_scale = 0.0f64;
	let mut rooms_total = 0usize;
	let mut rooms_at_rolled = 0usize;
	for depth in 1..=5 {
		// Layout relaxation dominates the cost in debug builds, so deep graphs get fewer seeds
		// (each still has hundreds of rooms) and the loop weight rotates across seeds.
		let seeds = if depth >= 5 { 15 } else { 60 };
		for seed in 0..seeds {
			let loop_weight = [0.0, 2.0 / 3.0, 1.0][seed as usize % 3];
			let label = format!("seed {seed} depth {depth} weight {loop_weight}");
			let (plan, mesh) = skin(seed, depth, loop_weight);
			assert_eq!(validate_floor_plan(&plan), Ok(()), "{label}");
			assert_eq!(validate_rsp_embedding(&plan.layer), Ok(()), "{label}");
			assert_eq!(plan.rooms.len(), plan.layer.graph.nodes.len(), "{label}");
			let absorbed: usize = plan
				.composites
				.iter()
				.map(|c| c.constraints.len())
				.sum::<usize>()
				- count_kind(&plan, true) / 2;
			assert_eq!(
				plan.pieces.len(),
				plan.rooms.len() + 2 * (plan.layer.graph.constraints.len() - absorbed),
				"{label}"
			);
			for room in &plan.rooms {
				rooms_total += 1;
				if room.radius >= plan.layer.radii[&room.node] {
					rooms_at_rolled += 1;
				}
			}
			assert_closed_floor_and_interior(&mesh, &label);
			max_scale = max_scale.max(plan.scale);
		}
	}
	assert!(max_scale < MAX_SKIN_SCALE);
	// The splits and layout make space for rolled radii; only rooms in cells too thin for
	// them shrink.
	let share = rooms_at_rolled as f64 / rooms_total as f64;
	assert!(share >= 0.8, "only {rooms_at_rolled} of {rooms_total} rooms reach their rolled radius");
}

#[test]
fn pathways_join_their_room_side_and_partner_door() {
	let (plan, _) = skin(3, 4, 2.0 / 3.0);
	let rooms: BTreeMap<RspNodeId, &RspFloorPiece> = plan
		.pieces
		.iter()
		.filter_map(|p| match p.kind {
			RspPieceKind::Room(node) => Some((node, p)),
			_ => None,
		})
		.collect();
	let edge = |piece: &RspFloorPiece, i: usize| {
		(piece.polygon[i], piece.polygon[(i + 1) % piece.polygon.len()])
	};
	for piece in &plan.pieces {
		let (RspPieceKind::Pathway { constraint, node } | RspPieceKind::Neck { constraint, node }) =
			piece.kind
		else {
			continue;
		};
		// Edge 0 is the room side, traversed in reverse.
		let (plus, minus) = edge(piece, 0);
		let room = rooms[&node];
		assert!(room.joins.iter().any(|j| edge(room, *j) == (minus, plus)));
		// Edge 2 is the door, shared reversed with the other half of the same pathway.
		let (a, b) = edge(piece, 2);
		let partner = plan.pieces.iter().find(|other| {
			matches!(other.kind,
				RspPieceKind::Pathway { constraint: c, node: n } | RspPieceKind::Neck { constraint: c, node: n }
				if c == constraint && n != node)
		});
		let partner = partner.expect("both halves exist");
		assert_eq!(edge(partner, 2), (b, a));
	}
}

#[test]
fn single_node_graph_is_one_regular_room() {
	let (plan, mesh) = skin(0, 0, 2.0 / 3.0);
	assert_eq!(plan.pieces.len(), 1);
	assert_eq!(plan.pieces[0].polygon.len(), 6);
	assert_closed_floor_and_interior(&mesh, "single room");
}

fn piece(kind: RspPieceKind, corners: &[(f64, f64)], joins: Vec<usize>) -> RspFloorPiece {
	RspFloorPiece {
		kind,
		polygon: corners.iter().map(|(x, y)| RspPoint::new(*x, *y)).collect(),
		joins,
		group: RspNodeId(0),
	}
}

fn plan_of(pieces: Vec<RspFloorPiece>) -> RspFloorPlan {
	RspFloorPlan {
		layer: RspLayer::default(),
		scale: 1.0,
		rooms: Vec::new(),
		pieces,
		composites: Vec::new(),
	}
}

#[test]
fn validator_accepts_joined_and_separate_pieces() {
	let path = RspPieceKind::Pathway {
		constraint: 0,
		node: RspNodeId(0),
	};
	let plan = plan_of(vec![
		// Room edge 1 (2,0)→(2,2) is joined to pathway edge 3 (2,2)→(2,0).
		piece(
			RspPieceKind::Room(RspNodeId(0)),
			&[(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)],
			vec![1],
		),
		piece(path, &[(2.0, 0.0), (5.0, 0.0), (5.0, 2.0), (2.0, 2.0)], vec![3]),
		piece(
			RspPieceKind::Room(RspNodeId(1)),
			&[(0.0, 3.0), (2.0, 3.0), (2.0, 5.0), (0.0, 5.0)],
			vec![],
		),
	]);
	assert_eq!(validate_floor_plan(&plan), Ok(()));
}

#[test]
fn validator_rejects_overlaps_and_bad_pieces() {
	let a = RspPieceKind::Room(RspNodeId(0));
	let b = RspPieceKind::Room(RspNodeId(1));
	let square = [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)];

	let overlapping = plan_of(vec![
		piece(a, &square, vec![]),
		piece(b, &[(1.0, 1.0), (3.0, 1.0), (3.0, 3.0), (1.0, 3.0)], vec![]),
	]);
	assert_eq!(
		validate_floor_plan(&overlapping),
		Err(RspFloorPlanError::Overlap(0, 1))
	);

	// Touching along an edge counts as an overlap unless that edge is a declared join.
	let touching = plan_of(vec![
		piece(a, &square, vec![]),
		piece(b, &[(2.0, 0.0), (4.0, 0.0), (4.0, 2.0), (2.0, 2.0)], vec![]),
	]);
	assert_eq!(
		validate_floor_plan(&touching),
		Err(RspFloorPlanError::Overlap(0, 1))
	);

	let unmatched = plan_of(vec![piece(a, &square, vec![2])]);
	assert_eq!(
		validate_floor_plan(&unmatched),
		Err(RspFloorPlanError::UnmatchedJoin { piece: 0, edge: 2 })
	);

	let clockwise = plan_of(vec![piece(
		a,
		&[(0.0, 0.0), (0.0, 2.0), (2.0, 2.0), (2.0, 0.0)],
		vec![],
	)]);
	assert_eq!(
		validate_floor_plan(&clockwise),
		Err(RspFloorPlanError::InvalidPiece(0))
	);
}

#[test]
fn too_wide_pathway_is_blocked_by_its_slot() {
	let layer = layout(5, 3, 2.0 / 3.0);
	let config = RspSkinConfig {
		pathway_width: 1.0e6,
		..RspSkinConfig::default()
	};
	let config = sanitize_config(&config);
	let links = vec![RspLink::Pathway; layer.graph.constraints.len()];
	let at_one = fit_floor_plan_at_scale(&layer, &config, &links, 1.0).expect("walls exist");
	assert!(matches!(at_one, Err(RspSkinBlocker::SlotTooShort { .. })));
}

#[test]
fn zero_threshold_never_merges() {
	let config = RspSkinConfig {
		composite_threshold: 0.0,
		..RspSkinConfig::default()
	};
	for seed in 0..10 {
		let (plan, _) = skin_with(seed, 3, 2.0 / 3.0, &config);
		assert!(plan.composites.is_empty(), "seed {seed}");
		assert_eq!(count_kind(&plan, true), 0, "seed {seed}");
		assert!(plan.pieces.iter().all(|p| match p.kind {
			RspPieceKind::Room(node) | RspPieceKind::Pathway { node, .. } => p.group == node,
			RspPieceKind::Neck { .. } => false,
		}));
	}
}

#[test]
fn huge_threshold_merges_everything_into_one_composite() {
	let config = RspSkinConfig {
		composite_threshold: 1.0e9,
		..RspSkinConfig::default()
	};
	for seed in 0..10 {
		let label = format!("seed {seed}");
		let (plan, mesh) = skin_with(seed, 3, 2.0 / 3.0, &config);
		assert_eq!(validate_floor_plan(&plan), Ok(()), "{label}");
		assert_eq!(validate_rsp_embedding(&plan.layer), Ok(()), "{label}");
		assert_closed_floor_and_interior(&mesh, &label);
		assert_eq!(count_kind(&plan, false), 0, "{label}: no plain pathways left");
		// RSP graphs are connected, so every room joins one composite named by its lowest id.
		assert_eq!(plan.composites.len(), 1, "{label}");
		let composite = &plan.composites[0];
		let lowest = *plan.layer.graph.nodes.keys().next().unwrap();
		assert_eq!(composite.id, lowest, "{label}");
		assert_eq!(composite.nodes.len(), plan.rooms.len(), "{label}");
		assert_eq!(composite.constraints.len(), plan.layer.graph.constraints.len(), "{label}");
		assert!(plan.pieces.iter().all(|p| p.group == lowest), "{label}");
		assert!(mesh.pieces.iter().all(|p| p.group == lowest), "{label}");
		// Each neck's door is exactly its width: ratio × the smaller rolled diameter.
		for piece in &plan.pieces {
			let RspPieceKind::Neck { constraint, .. } = piece.kind else {
				continue;
			};
			let c = plan.layer.graph.constraints[constraint];
			let smaller = plan.layer.radii[&c.subject].min(plan.layer.radii[&c.reference]);
			let expected = f64::from(config.pathway_width)
				.max(f64::from(config.composite_width_ratio) * 2.0 * smaller);
			let door = piece.polygon[3] - piece.polygon[2];
			let width = (door.x * door.x + door.y * door.y).sqrt();
			assert!((width - expected).abs() < 1e-6 * expected, "{label}: {width} vs {expected}");
		}
	}
}

#[test]
fn default_threshold_merges_close_rooms_only() {
	let config = RspSkinConfig::default();
	let mut with_composites = 0;
	for seed in 0..20 {
		let (plan, _) = skin_with(seed, 3, 2.0 / 3.0, &config);
		if !plan.composites.is_empty() {
			with_composites += 1;
		}
		assert!(count_kind(&plan, false) > 0, "seed {seed}: not everything merges by default");
		for composite in &plan.composites {
			assert!(2 * composite.nodes.len() <= plan.rooms.len(), "seed {seed}: runaway chain");
			for node in &composite.nodes {
				assert!(plan
					.pieces
					.iter()
					.any(|p| p.kind == RspPieceKind::Room(*node) && p.group == composite.id));
			}
		}
	}
	// Calibrated: 9 of these 20 maps merge at least one pair (40 of 440 rooms in all).
	assert!(with_composites >= 6, "only {with_composites} of 20 maps have a composite");
}

#[test]
fn missing_radius_is_an_error() {
	let mut layer = layout(1, 2, 2.0 / 3.0);
	layer.radii.clear();
	assert!(matches!(
		skin_rsp_layer(&layer, &RspSkinConfig::default(), &RspSkinDebug::default()),
		Err(RspSkinError::MissingRadius(_))
	));
}




#[test]
fn debug_switch_omits_walls_and_ceilings_only() {
	let config = RspSkinConfig::default();
	let off = RspSkinDebug {
		walls_and_ceilings: false,
	};
	for seed in 0..5 {
		let label = format!("seed {seed}");
		let (plan_on, mesh_on) = skin_with(seed, 3, 2.0 / 3.0, &config);
		let (plan_off, mesh_off) = skin_with_debug(seed, 3, 2.0 / 3.0, &config, &off);
		// Debug switches never change the floor plan.
		assert_eq!(plan_on, plan_off, "{label}");
		assert!(mesh_on.pieces.iter().any(|p| p.surface == RspSurface::Wall), "{label}");
		assert!(mesh_on.pieces.iter().any(|p| p.surface == RspSurface::Ceiling), "{label}");
		assert!(mesh_off.pieces.iter().all(|p| p.surface == RspSurface::Floor), "{label}");
		assert_eq!(mesh_off.pieces.len(), plan_off.pieces.len(), "{label}");
		assert_eq!(
			triangles(&mesh_on, |s| s == RspSurface::Floor),
			triangles(&mesh_off, |_| true),
			"{label}: same floors"
		);
	}
}

#[test]
fn walls_and_ceilings_reach_the_ceiling_height() {
	let config = RspSkinConfig {
		ceiling_height: 50.0,
		..RspSkinConfig::default()
	};
	let (_, mesh) = skin_with(3, 2, 2.0 / 3.0, &config);
	let top = |surface| {
		triangles(&mesh, |s| s == surface)
			.iter()
			.flat_map(|(t, _)| t.iter().map(|p| p.z))
			.fold(f32::NEG_INFINITY, f32::max)
	};
	assert_eq!(top(RspSurface::Wall), 50.0);
	assert_eq!(top(RspSurface::Ceiling), 50.0);
	assert_eq!(top(RspSurface::Floor), 0.0);
}

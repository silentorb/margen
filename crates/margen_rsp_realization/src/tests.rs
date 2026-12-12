use margen_rsp::RspPoint;
use margen_rsp_generation::{
	derive_atoms, derive_claims, derive_junctions, RspAtomConfig, single_node_design, start_end_design,
	apply_absolute_scale, generate_layout, RspAtomsError, RspClaims, RspDistanceConfig, RspGraphHistory, RspGraphSubdivisionConfig, RspJunctions,
	RspPlacement, DEFAULT_LOOP_WEIGHT,
};
use mythic_dice::Dice;

use crate::*;

fn p(x: f64, y: f64) -> RspPoint {
	RspPoint::new(x, y)
}

/// Sizes for unit tests drawn at gap 1: the defaults' proportions.
fn sizes() -> RspArticulationConfig {
	RspArticulationConfig {
		wall_thickness: 0.2,
		opening_width: 0.6,
		ceiling_height: 1.0,
		opening_height: 0.75,
		floor_thickness: 0.1,
	}
}

#[test]
fn a_connected_wall_opens_at_the_crossing() {
	let band = RspBand { thickness: 0.2, covered: false };
	let ctx = |at: f64| RspSegmentContext {
		case: RspJunctionCase::SpaceSpaceConnected,
		from: p(0.0, 0.0),
		to: p(4.0, 0.0),
		band,
		reach: [0.1, 0.1],
		ends: [0.1, 0.1],
		opening_at: Some(at),
		sizes: sizes(),
	};
	let result = baseline_wall(&ctx(2.0)).unwrap();
	let kinds: Vec<RspFormKind> = result.forms.iter().map(|f| f.0).collect();
	assert_eq!(kinds, vec![RspFormKind::Wall, RspFormKind::Lintel, RspFormKind::Threshold, RspFormKind::Wall]);
	assert_eq!(result.opening, Some((2.0, 0.6)));
	assert_eq!(result.forms[1].2, (0.75, 1.0));
	// The threshold floors the opening, under the lintel, through the floor slab.
	assert_eq!(result.forms[2].2, (-0.1, 0.0));
	assert_eq!(result.forms[2].1, result.forms[1].1);
	// Near an end, the opening slides inside the wall.
	let near = baseline_wall(&ctx(0.0)).unwrap();
	assert!((near.opening.unwrap().0 - 0.4).abs() < 1e-12);
	assert_eq!(near.forms.len(), 3, "no wall piece left of it");
	// A short wall narrows the opening to fit.
	let short = RspSegmentContext { to: p(0.5, 0.0), ..ctx(0.25) };
	assert!((baseline_wall(&short).unwrap().opening.unwrap().1 - 0.3).abs() < 1e-12);
	// No room at all is a reported failure.
	let none = RspSegmentContext { to: p(0.2, 0.0), ..ctx(0.1) };
	assert!(baseline_wall(&none).is_err());
}

#[test]
fn rigid_mismatch_gets_a_cover_form() {
	use RspAccept::*;
	assert_eq!(baseline_band(&[Any, Any], 0.2), RspBand { thickness: 0.2, covered: false });
	assert_eq!(baseline_band(&[Interval(0.1, 0.3), Value(0.25)], 0.2), RspBand { thickness: 0.25, covered: false });
	let band = baseline_band(&[Value(0.2), Value(0.3)], 0.2);
	assert_eq!(band, RspBand { thickness: 0.3, covered: true });
	let ctx = RspSegmentContext {
		case: RspJunctionCase::SpaceSpace,
		from: p(0.0, 0.0),
		to: p(2.0, 0.0),
		band,
		reach: [0.15, 0.15],
		ends: [0.15, 0.15],
		opening_at: None,
		sizes: sizes(),
	};
	let result = baseline_wall(&ctx).unwrap();
	assert_eq!(result.forms.len(), 1);
	assert_eq!(result.forms[0].0, RspFormKind::Cover);
}

#[test]
fn a_space_mass_wall_reaches_only_into_the_space() {
	let ctx = RspSegmentContext {
		case: RspJunctionCase::SpaceMass,
		from: p(0.0, 0.0),
		to: p(2.0, 0.0),
		band: RspBand { thickness: 0.2, covered: false },
		reach: [0.1, 0.0],
		ends: [0.1, 0.1],
		opening_at: None,
		sizes: sizes(),
	};
	let wall = &baseline_wall(&ctx).unwrap().forms[0].1;
	let ys: Vec<f64> = wall.points.iter().map(|q| q.y).collect();
	assert_eq!(ys.iter().cloned().fold(f64::INFINITY, f64::min), 0.0);
	assert!((ys.iter().cloned().fold(f64::NEG_INFINITY, f64::max) - 0.1).abs() < 1e-12);
}

#[test]
fn the_baseline_post_realizes_the_whole_rim() {
	let square = margen_rsp::RspRegion {
		points: vec![p(0.0, 0.0), p(0.1, 0.0), p(0.1, 0.1), p(0.0, 0.1)],
	};
	let ctx = RspCornerContext {
		points: vec![p(0.0, 0.0)],
		walls: Vec::new(),
		rim: vec![square.clone()],
		sizes: sizes(),
	};
	let result = baseline_post(&ctx).unwrap();
	assert_eq!(result.forms, vec![(RspFormKind::Post, square, (0.0, 1.0))]);
}

struct Run {
	history: RspGraphHistory,
	placement: RspPlacement,
	claims: RspClaims,
	junctions: RspJunctions,
}

/// The default gap with line-cut claims: 4 m between separated subtrees.
const GAP: f64 = 4.0;

/// The atom model's default gap: about two atoms between separated subtrees.
const ATOM_GAP: f64 = 10.0;

fn run(design: margen_rsp::RspGraph, seed: i32) -> Run {
	run_mode(design, seed, false).expect("atoms")
}

/// Maps the atom sweep may lose at depth 5, where atoms sometimes find no door-wide route for
/// a connection after yield's drops (`NoPassage`; margen task 0009). Any other failure, or
/// more of these, still fails the sweep.
const ACCEPTED_DEPTH_5_NO_PASSAGE: usize = 2;

/// The stages through junctions with line-cut claims, or with atoms.
fn run_mode(design: margen_rsp::RspGraph, seed: i32, atoms: bool) -> Result<Run, RspAtomsError> {
	let mut dice = Dice::new(seed);
	// Line-cut claims need strict directions; atoms let weak edges bend.
	let config = if atoms { RspDistanceConfig::default() } else { RspDistanceConfig::default().without_bending() };
	let layout = generate_layout(design, &mut dice, DEFAULT_LOOP_WEIGHT, &RspGraphSubdivisionConfig::default(), &config)
		.expect("layout");
	let (history, separations, relative) = (layout.history, layout.separations, layout.placement);
	let placement = apply_absolute_scale(&relative, if atoms { ATOM_GAP } else { GAP });
	let claims = if atoms {
		derive_atoms(&history, &placement, &RspAtomConfig::default(), &mut dice)?
	} else {
		derive_claims(&history, &separations, &placement)
	};
	let junctions = derive_junctions(&history, &claims);
	Ok(Run {
		history,
		placement,
		claims,
		junctions,
	})
}

fn articulate_run(r: &Run) -> Result<RspArticulation, RspArticulationError> {
	articulate(&r.history, &r.placement, &r.claims, &r.junctions, &RspArticulationConfig::default())
}

#[test]
fn start_and_end_get_one_opening_between_them() {
	let r = run(start_end_design(0), 3);
	let art = articulate_run(&r).unwrap();
	validate_articulation(&r.history, &r.placement, &r.claims, &r.junctions, &art, &RspArticulationConfig::default())
		.unwrap();
	assert_eq!(art.openings.len(), 1);
	assert_eq!(art.floors.len(), 2);
	assert!(art.choices.iter().all(|c| c.articulation == BASELINE));
	// The design line belongs to the root.
	assert!(art.choices.iter().all(|c| c.owner.is_none()));
}

#[test]
fn articulation_is_valid_across_seeds_designs_and_depths() {
	sweep(false, (0..=5).collect());
}

/// The same sweep on atoms; `ATOM_DEPTHS` (comma-separated) overrides the depths.
#[test]
fn articulation_on_atoms_is_valid_across_seeds_designs_and_depths() {
	let depths = std::env::var("ATOM_DEPTHS")
		.ok()
		.map(|s| s.split(',').filter_map(|d| d.parse().ok()).collect())
		.unwrap_or_else(|| (0..=5).collect());
	sweep(true, depths);
}

fn sweep(atoms: bool, depths: Vec<i32>) {
	let config = RspArticulationConfig::default();
	let (mut narrowest, mut longest_post, mut merged, mut maps) = (f64::INFINITY, 0.0f64, 0usize, 0usize);
	let mut failures = Vec::new();
	let mut accepted = Vec::new();
	let (mut widths, mut posts): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
	let (mut triangles, mut rooms): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
	for depth in depths {
		for seed in 0..50 {
			for design in [single_node_design(depth), start_end_design(depth)] {
				let r = match run_mode(design, seed, atoms) {
					Ok(r) => r,
					Err(e @ RspAtomsError::NoPassage { .. }) if depth == 5 => {
						accepted.push(format!("depth {depth} seed {seed}: {e:?}"));
						continue;
					}
					Err(e) => {
						failures.push(format!("depth {depth} seed {seed}: {e:?}"));
						continue;
					}
				};
				let art = match articulate_run(&r) {
					Ok(art) => art,
					Err(e) => {
						failures.push(format!("depth {depth} seed {seed}: {e:?}"));
						continue;
					}
				};
				if let Err(e) = validate_articulation(&r.history, &r.placement, &r.claims, &r.junctions, &art, &config) {
					failures.push(format!("depth {depth} seed {seed}: {e:?}"));
					continue;
				}
				assert_eq!(art, articulate_run(&r).unwrap(), "deterministic");
				let scene = match realize_scene(&r.history, &r.placement, &r.junctions, &art, seed, &config, &baseline_pool(), &baseline_modules()) {
					Ok(scene) => scene,
					Err(e) => {
						failures.push(format!("depth {depth} seed {seed} scene: {e:?}"));
						continue;
					}
				};
				if let Err(e) = validate_scene(&art, &scene, &config) {
					failures.push(format!("depth {depth} seed {seed} scene: {e:?}"));
					continue;
				}
				assert_eq!(
					scene,
					realize_scene(&r.history, &r.placement, &r.junctions, &art, seed, &config, &baseline_pool(), &baseline_modules()).unwrap(),
					"deterministic scene"
				);
				triangles.push(scene.indices.len() as f64 / 3.0);
				rooms.push(art.floors.len() as f64);
				maps += 1;
				widths.extend(art.openings.iter().map(|o| o.width));
				for form in art.forms.iter().filter(|f| f.kind == RspFormKind::Post) {
					let pts = &form.footprint.points;
					let size = pts.iter().flat_map(|a| pts.iter().map(move |b| margen_rsp::length_point(*a - *b))).fold(0.0, f64::max);
					posts.push(size);
				}
				narrowest = art.openings.iter().map(|o| o.width).fold(narrowest, f64::min);
				merged += art.corners.iter().filter(|c| c.points.len() > 1).count();
				for form in art.forms.iter().filter(|f| f.kind == RspFormKind::Post) {
					let pts = &form.footprint.points;
					for a in pts {
						for b in pts {
							longest_post = longest_post.max(margen_rsp::length_point(*a - *b));
						}
					}
				}
			}
		}
	}
	println!("{}", if atoms { "atoms" } else { "line-cut claims" });
	if maps == 0 {
		panic!("{} failures, first: {:#?}", failures.len(), &failures[..failures.len().min(8)]);
	}
	println!(
		"maps: {maps}; narrowest opening: {narrowest:.3} m; longest post piece: {longest_post:.3} m; merged corners: {merged}"
	);
	let quantiles = |v: &mut Vec<f64>| {
		v.sort_by(|a, b| a.total_cmp(b));
		let q = |f: f64| v[((v.len() - 1) as f64 * f) as usize];
		format!("min {:.3} p1 {:.3} p10 {:.3} median {:.3} p99 {:.3} max {:.3} (n {})", q(0.0), q(0.01), q(0.1), q(0.5), q(0.99), q(1.0), v.len())
	};
	println!("opening widths: {}", quantiles(&mut widths));
	println!("post piece sizes: {}", quantiles(&mut posts));
	println!("post pieces over 4 m: {}", posts.iter().filter(|s| **s > GAP).count());
	println!("triangles per map: {}", quantiles(&mut triangles));
	println!("rooms per map: {}", quantiles(&mut rooms));
	assert!(failures.is_empty(), "{} failures, first: {:#?}", failures.len(), &failures[..failures.len().min(8)]);
	println!("accepted depth-5 failures: {accepted:?}");
	assert!(accepted.len() <= ACCEPTED_DEPTH_5_NO_PASSAGE, "{accepted:#?}");
}

fn square_room() -> RspRoomFeature {
	RspRoomFeature {
		claim: margen_rsp_generation::RspClaimOwner::Node(margen_rsp::RspNodeId(3)),
		path: RspFeaturePath(vec![RSP_FEATURE_ROOM, 3]),
		floor: margen_rsp::RspRegion {
			points: vec![p(0.0, 0.0), p(2.0, 0.0), p(2.0, 2.0), p(0.0, 2.0)],
		},
		bottom: -0.1,
		ceiling: 1.0,
		top: 1.1,
		openings: Vec::new(),
	}
}

#[test]
fn the_baseline_room_is_a_floor_and_a_ceiling_inside_its_contract() {
	let room = square_room();
	let parts = baseline_room(&room, &mut Dice::new(0)).unwrap();
	assert_eq!(parts.iter().map(|p| p.surface).collect::<Vec<_>>(), vec![RspSurface::Floor, RspSurface::Ceiling]);
	assert!(parts.iter().all(|p| is_closed(&p.triangles, 1e-9)));
	assert!(within_room(&room, &parts, 1e-9));
	let top = parts[0].triangles.iter().flatten().map(|q| q.z).fold(f64::NEG_INFINITY, f64::max);
	assert_eq!(top, 0.0, "the floor's top is at 0");
	let low = parts[1].triangles.iter().flatten().map(|q| q.z).fold(f64::INFINITY, f64::min);
	assert_eq!(low, 1.0, "the ceiling's underside is at the ceiling height");
}

#[test]
fn a_module_building_outside_its_contract_is_reported() {
	let room = square_room();
	let mut parts = baseline_room(&room, &mut Dice::new(0)).unwrap();
	parts[0].triangles[0][0].x = 2.5;
	assert!(!within_room(&room, &parts, 1e-9));
	let high = vec![RspMeshPart {
		surface: RspSurface::Floor,
		triangles: prism(&room.floor, 0.0, 1.5),
	}];
	assert!(!within_room(&room, &high, 1e-9));
}

#[test]
fn modules_come_from_the_pool_in_order() {
	let picky = RspRoomModule {
		name: "picky",
		accepts: |f| f.openings.len() > 2,
		realize: |_, _| Err("unused".into()),
	};
	let mut pool = baseline_modules();
	pool.room.insert(0, picky);
	assert_eq!(pool.room_for(&square_room()).unwrap().name, BASELINE);
}

#[test]
fn dice_repeat_by_path_and_differ_between_paths() {
	let roll = |seed: i32, path: Vec<u32>| feature_dice(seed, &RspFeaturePath(path)).get_int(1_000_000);
	assert_eq!(roll(1, vec![1, 5]), roll(1, vec![1, 5]));
	assert_ne!(roll(1, vec![1, 5]), roll(1, vec![1, 6]));
	assert_ne!(roll(1, vec![1, 5]), roll(2, vec![1, 5]));
}

#[test]
fn a_lintel_over_its_threshold_is_not_an_overlap() {
	// One connected junction between two square rooms, checked end to end on a real map.
	let r = run(start_end_design(0), 0);
	let art = articulate_run(&r).unwrap();
	assert!(art.forms.iter().any(|f| f.kind == RspFormKind::Threshold));
	assert_eq!(validate_articulation(&r.history, &r.placement, &r.claims, &r.junctions, &art, &RspArticulationConfig::default()), Ok(()));
	let mut lifted = art.clone();
	for f in lifted.forms.iter_mut().filter(|f| f.kind == RspFormKind::Threshold) {
		f.z = (3.2, 3.6);
	}
	assert!(matches!(
		validate_articulation(&r.history, &r.placement, &r.claims, &r.junctions, &lifted, &RspArticulationConfig::default()),
		Err(RspArticulationCheckError::Overlap(..))
	));
}

#[test]
fn sizes_must_fit_the_gap() {
	let config = RspArticulationConfig::default();
	assert_eq!(config.check_fit(4.0), Ok(()));
	assert!(matches!(config.check_fit(0.8), Err(RspArticulationError::DoesNotFit { size: "wall_thickness", .. })));
	let high = RspArticulationConfig { opening_height: 4.0, ..config };
	assert!(matches!(high.check_fit(4.0), Err(RspArticulationError::DoesNotFit { size: "opening_height", .. })));
	let flat = RspArticulationConfig { floor_thickness: 0.0, ..config };
	assert!(matches!(flat.check_fit(4.0), Err(RspArticulationError::DoesNotFit { size: "floor_thickness", .. })));
	// Articulation reports it before doing anything.
	let r = run(start_end_design(1), 0);
	let thick = RspArticulationConfig { wall_thickness: GAP, ..config };
	assert!(matches!(
		articulate(&r.history, &r.placement, &r.claims, &r.junctions, &thick),
		Err(RspArticulationError::DoesNotFit { .. })
	));
}


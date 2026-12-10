use margen_rsp::RspPoint;
use margen_rsp_generation::{
	derive_claims, derive_junctions, derive_separations, resolve_distances, single_node_design, start_end_design,
	subdivide_graph_fully, RspClaims, RspDistanceConfig, RspGraphHistory, RspGraphSubdivisionConfig, RspJunctions,
	RspPlacement, DEFAULT_LOOP_WEIGHT,
};
use mythic_dice::Dice;

use crate::*;

fn p(x: f64, y: f64) -> RspPoint {
	RspPoint::new(x, y)
}

fn scale() -> RspArticulationScale {
	RspArticulationConfig::default().scaled(1.0)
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
		scale: scale(),
	};
	let result = baseline_wall(&ctx(2.0)).unwrap();
	let kinds: Vec<RspFormKind> = result.forms.iter().map(|f| f.0).collect();
	assert_eq!(kinds, vec![RspFormKind::Wall, RspFormKind::Lintel, RspFormKind::Wall]);
	assert_eq!(result.opening, Some((2.0, 0.6)));
	assert_eq!(result.forms[1].2, (0.75, 1.0));
	// Near an end, the opening slides inside the wall.
	let near = baseline_wall(&ctx(0.0)).unwrap();
	assert!((near.opening.unwrap().0 - 0.4).abs() < 1e-12);
	assert_eq!(near.forms.len(), 2, "no wall piece left of it");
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
		scale: scale(),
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
		scale: scale(),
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
		scale: scale(),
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

fn run(design: margen_rsp::RspGraph, seed: i32) -> Run {
	let mut dice = Dice::new(seed);
	let history = subdivide_graph_fully(design, &mut dice, DEFAULT_LOOP_WEIGHT, &RspGraphSubdivisionConfig::default());
	let separations = derive_separations(&history).expect("separations");
	let config = RspDistanceConfig::default();
	let placement = resolve_distances(&history, &separations, &config).expect("placement");
	let claims = derive_claims(&history, &separations, &placement, config.gap);
	let junctions = derive_junctions(&history, &claims);
	Run {
		history,
		placement,
		claims,
		junctions,
	}
}

fn articulate_run(r: &Run) -> Result<RspArticulation, RspArticulationError> {
	articulate(&r.history, &r.placement, &r.claims, &r.junctions, 1.0, &RspArticulationConfig::default())
}

#[test]
fn start_and_end_get_one_opening_between_them() {
	let r = run(start_end_design(0), 3);
	let art = articulate_run(&r).unwrap();
	validate_articulation(&r.history, &r.placement, &r.claims, &r.junctions, &art, 1.0, &RspArticulationConfig::default())
		.unwrap();
	assert_eq!(art.openings.len(), 1);
	assert_eq!(art.floors.len(), 2);
	assert!(art.choices.iter().all(|c| c.articulation == BASELINE));
	// The design line belongs to the root.
	assert!(art.choices.iter().all(|c| c.owner.is_none()));
}

#[test]
fn articulation_is_valid_across_seeds_designs_and_depths() {
	let config = RspArticulationConfig::default();
	let (mut narrowest, mut longest_post, mut merged, mut maps) = (f64::INFINITY, 0.0f64, 0usize, 0usize);
	let mut failures = Vec::new();
	let (mut widths, mut posts): (Vec<f64>, Vec<f64>) = (Vec::new(), Vec::new());
	for depth in 0..=5 {
		for seed in 0..50 {
			for design in [single_node_design(depth), start_end_design(depth)] {
				let r = run(design, seed);
				let art = match articulate_run(&r) {
					Ok(art) => art,
					Err(e) => {
						failures.push(format!("depth {depth} seed {seed}: {e:?}"));
						continue;
					}
				};
				if let Err(e) = validate_articulation(&r.history, &r.placement, &r.claims, &r.junctions, &art, 1.0, &config) {
					failures.push(format!("depth {depth} seed {seed}: {e:?}"));
					continue;
				}
				assert_eq!(art, articulate_run(&r).unwrap(), "deterministic");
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
	println!(
		"maps: {maps}; narrowest opening: {narrowest:.3} gap; longest post piece: {longest_post:.3} gap; merged corners: {merged}"
	);
	let quantiles = |v: &mut Vec<f64>| {
		v.sort_by(|a, b| a.total_cmp(b));
		let q = |f: f64| v[((v.len() - 1) as f64 * f) as usize];
		format!("min {:.3} p1 {:.3} p10 {:.3} median {:.3} p99 {:.3} max {:.3} (n {})", q(0.0), q(0.01), q(0.1), q(0.5), q(0.99), q(1.0), v.len())
	};
	println!("opening widths: {}", quantiles(&mut widths));
	println!("post piece sizes: {}", quantiles(&mut posts));
	println!("post pieces over 1 gap: {}", posts.iter().filter(|s| **s > 1.0).count());
	assert!(failures.is_empty(), "{} failures, first: {:#?}", failures.len(), &failures[..failures.len().min(8)]);
}

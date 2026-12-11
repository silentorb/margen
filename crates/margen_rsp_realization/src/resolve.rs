//! Declare and articulate the final level: bands, corners, floors, walls and openings.

use margen_rsp::{clip_half_plane_tagged, dot_point, length_point, RspNodeId, RspPoint, RspRegion};
use margen_rsp_generation::{
	level_tiling, RspClaimOwner, RspClaims, RspEdgeSource, RspGraphHistory, RspJunctionOwner, RspJunctions,
	RspPlacement,
};
use std::collections::{BTreeMap, BTreeSet};

use crate::articulation::{
	choose, choose_articulations, line_owner, node_levels, node_parents, RspArticulationPool, RspBand,
	RspCornerContext, RspCornerWall, RspJunctionCase, RspSegmentContext,
};
use crate::baseline::baseline_pool;
use crate::capability::RspAccept;
use crate::geometry::{crossing_along, left_normal, ring_area, ring_is_convex, simplify_ring};
use crate::model::{
	RspArticulation, RspArticulationConfig, RspArticulationError, RspCorner, RspFloor, RspForm, RspFormOwner,
	RspOpening,
};
use crate::roles::{declare_baseline, RspRole, RspSideDeclaration};

/// Articulate with the baseline declarations and pool.
pub fn articulate(
	history: &RspGraphHistory,
	placement: &RspPlacement,
	claims: &RspClaims,
	junctions: &RspJunctions,
	config: &RspArticulationConfig,
) -> Result<RspArticulation, RspArticulationError> {
	articulate_with(history, placement, claims, junctions, config, &declare_baseline(claims), &baseline_pool())
}

struct UnionFind(Vec<usize>);

impl UnionFind {
	fn find(&mut self, i: usize) -> usize {
		let mut root = i;
		while self.0[root] != root {
			root = self.0[root];
		}
		let mut node = i;
		while self.0[node] != root {
			let next = self.0[node];
			self.0[node] = root;
			node = next;
		}
		root
	}

	fn union(&mut self, a: usize, b: usize) {
		let (ra, rb) = (self.find(a), self.find(b));
		if ra != rb {
			self.0[ra.max(rb)] = ra.min(rb);
		}
	}
}

/// One space claim's floor and the strip around it (its rim).
struct Rim<'a> {
	claim: &'a margen_rsp_generation::RspClaim,
	/// Per claim edge: origin, unit direction (interior on the left) and inset.
	edges: Vec<(RspPoint, RspPoint, f64)>,
	floor: Vec<RspPoint>,
	/// Per floor edge: the claim edge it runs along.
	tags: Vec<usize>,
	/// Per claim edge: its floor edge, if the inset left one.
	floor_edge: Vec<Option<usize>>,
}

impl Rim<'_> {
	/// Position along claim edge `e`.
	fn along(&self, e: usize, p: RspPoint) -> f64 {
		let (origin, direction, _) = self.edges[e];
		dot_point(direction, p - origin)
	}

	/// The point at `s` along claim edge `e`, `depth` inside.
	fn at(&self, e: usize, s: f64, depth: f64) -> RspPoint {
		let (origin, direction, _) = self.edges[e];
		origin + direction * s + left_normal(direction) * depth
	}

	/// The rim's span along claim edge `e`: from the foot of its floor edge's start to the
	/// foot of its end.
	fn span(&self, e: usize) -> Option<(f64, f64)> {
		let k = self.floor_edge[e]?;
		let m = self.floor.len();
		Some((self.along(e, self.floor[k]), self.along(e, self.floor[(k + 1) % m])))
	}
}

/// Articulate with any declarations and pool: choose every level's articulations top-down,
/// then realize the final level.
///
/// Every space claim is its floor (inset to its bands' faces) plus a rim. Wall bodies take
/// the rim along their junctions, as far as the floor's edge reaches; whatever rim is left
/// (fans at floor corners, and the pieces between wall bodies) goes to the corner it touches.
/// Forms therefore partition the rims: nothing overlaps and the room-side shell is closed by
/// construction. A side that isn't space builds nothing.
#[allow(clippy::too_many_arguments)]
pub fn articulate_with(
	history: &RspGraphHistory,
	placement: &RspPlacement,
	claims: &RspClaims,
	junctions: &RspJunctions,
	config: &RspArticulationConfig,
	declarations: &BTreeMap<RspJunctionOwner, RspSideDeclaration>,
	pool: &RspArticulationPool,
) -> Result<RspArticulation, RspArticulationError> {
	config.check_fit(placement.gap)?;
	let sizes = *config;
	// Relative to the placement's scale, so results don't depend on the unit.
	let eps = 1e-9 * (placement.gap + sizes.wall_thickness);
	let mut out = RspArticulation {
		choices: choose_articulations(history, claims, junctions, declarations, pool),
		..Default::default()
	};
	let Some(final_level) = history.graphs.len().checked_sub(1) else {
		return Ok(out);
	};
	let fallback = RspSideDeclaration {
		role: RspRole::Mass,
		thickness: RspAccept::Any,
		supports: Vec::new(),
	};
	let declaration = |o: &RspJunctionOwner| declarations.get(o).unwrap_or(&fallback);
	let is_space = |o: &RspJunctionOwner| declaration(o).role == RspRole::Space;
	let position = |p: usize| junctions.points[p].position;
	let finals: Vec<usize> = (0..junctions.junctions.len())
		.filter(|j| junctions.junctions[*j].level == final_level)
		.collect();
	let length = |j: usize| {
		let ends = junctions.junctions[j].ends;
		length_point(position(ends[1]) - position(ends[0]))
	};

	// Bands of everything that realizes.
	let mut bands: BTreeMap<usize, RspBand> = BTreeMap::new();
	for &j in &finals {
		let choice = out.choices[j];
		if choice.case == RspJunctionCase::Empty {
			continue;
		}
		let articulation = pool.segment(choice.case, choice.articulation).ok_or_else(|| RspArticulationError::Failed {
			articulation: choice.articulation,
			owner: RspFormOwner::Junction(j),
			reason: "not in the pool".into(),
		})?;
		let accepts: Vec<RspAccept> =
			junctions.junctions[j].owners.iter().map(|o| declaration(o).thickness.clone()).collect();
		bands.insert(j, (articulation.band)(&accepts, sizes.wall_thickness));
	}

	// Each claim's final junctions and meeting points, and its inset per line.
	let mut claim_junctions: BTreeMap<RspClaimOwner, Vec<usize>> = BTreeMap::new();
	let mut claim_points: BTreeMap<RspClaimOwner, BTreeSet<usize>> = BTreeMap::new();
	let mut insets: BTreeMap<(RspClaimOwner, RspEdgeSource), f64> = BTreeMap::new();
	for &j in &finals {
		let junction = &junctions.junctions[j];
		for owner in junction.owners {
			if let RspJunctionOwner::Claim(c) = owner {
				claim_junctions.entry(c).or_default().push(j);
				claim_points.entry(c).or_default().extend(junction.ends);
				if let (Some(band), true) = (bands.get(&j), is_space(&owner)) {
					let inset = insets.entry((c, junction.source)).or_insert(0.0);
					*inset = inset.max(band.thickness * 0.5);
				}
			}
		}
	}
	let reach = |j: usize, owner: RspJunctionOwner| match owner {
		RspJunctionOwner::Claim(c) if is_space(&owner) => {
			insets.get(&(c, junctions.junctions[j].source)).copied().unwrap_or(0.0)
		}
		_ => 0.0,
	};

	// Floors and rims.
	let mut rims: Vec<Rim> = Vec::new();
	for claim in level_tiling(history, claims, final_level) {
		if !is_space(&RspJunctionOwner::Claim(claim.owner)) {
			continue;
		}
		let n = claim.region.points.len();
		let edges: Vec<(RspPoint, RspPoint, f64)> = (0..n)
			.map(|i| {
				let a = claim.region.points[i];
				let edge = claim.region.points[(i + 1) % n] - a;
				let inset = insets.get(&(claim.owner, claim.sources[i])).copied().unwrap_or(sizes.wall_thickness * 0.5);
				(a, edge * (1.0 / length_point(edge)), inset)
			})
			.collect();
		let mut floor = (claim.region.clone(), (0..n).collect::<Vec<usize>>());
		for (i, (a, direction, inset)) in edges.iter().enumerate() {
			let outward = RspPoint::new(direction.y, -direction.x);
			floor = clip_half_plane_tagged(&floor.0, &floor.1, outward, dot_point(outward, *a) - inset, i);
		}
		let (region, tags) = floor;
		if region.is_empty() {
			return Err(RspArticulationError::FloorVanished(claim.owner));
		}
		let mut floor_edge = vec![None; n];
		for (k, e) in tags.iter().enumerate() {
			floor_edge[*e] = Some(k);
		}
		out.floors.push(RspFloor {
			claim: claim.owner,
			region: region.clone(),
		});
		rims.push(Rim {
			claim,
			edges,
			floor: region.points,
			tags,
			floor_edge,
		});
	}

	// Where each wall body starts and ends: within the rim's span on every space side.
	let mut ends: BTreeMap<usize, [f64; 2]> = bands.keys().map(|j| (*j, [0.0, 0.0])).collect();
	for rim in &rims {
		for &j in claim_junctions.get(&rim.claim.owner).into_iter().flatten() {
			let Some(e) = rim.claim.sources.iter().position(|s| *s == junctions.junctions[j].source) else {
				continue;
			};
			let Some(end) = ends.get_mut(&j) else {
				continue;
			};
			let [p0, p1] = junctions.junctions[j].ends.map(position);
			let (t0, t1) = (rim.along(e, p0), rim.along(e, p1));
			match rim.span(e) {
				None => *end = [f64::INFINITY, f64::INFINITY],
				Some((r0, r1)) if t1 >= t0 => {
					end[0] = end[0].max(r0 - t0);
					end[1] = end[1].max(t1 - r1);
				}
				Some((r0, r1)) => {
					end[1] = end[1].max(r0 - t1);
					end[0] = end[0].max(t0 - r1);
				}
			}
		}
	}
	let walls: BTreeSet<usize> = ends
		.iter()
		.filter(|(j, [d0, d1])| length(**j) - d0 - d1 > eps)
		.map(|(j, _)| *j)
		.collect();

	// The rest of every rim goes to its corners. Meeting points around one floor corner form
	// one corner.
	let mut groups = UnionFind((0..junctions.points.len()).collect());
	let mut pieces: Vec<(usize, RspRegion)> = Vec::new();
	for rim in &rims {
		let n = rim.edges.len();
		let m = rim.floor.len();
		let points: Vec<usize> = claim_points.get(&rim.claim.owner).map(|s| s.iter().copied().collect()).unwrap_or_default();
		let nearest_point = |q: RspPoint| {
			points
				.iter()
				.copied()
				.min_by(|a, b| length_point(position(*a) - q).total_cmp(&length_point(position(*b) - q)))
		};
		// Fans: from each floor corner out to the claim's corner points between its two edges.
		for k in 0..m {
			let f = rim.floor[k];
			let (a, b) = (rim.tags[(k + m - 1) % m], rim.tags[k]);
			let mut ring = vec![f, rim.at(a, rim.along(a, f), 0.0)];
			let mut chain = Vec::new();
			let mut i = (a + 1) % n;
			loop {
				chain.push(rim.claim.region.points[i]);
				if i == b {
					break;
				}
				i = (i + 1) % n;
			}
			ring.extend(chain.iter().copied());
			ring.push(rim.at(b, rim.along(b, f), 0.0));
			let chain_points: Vec<usize> = chain.iter().filter_map(|q| nearest_point(*q)).collect();
			let Some(&first) = chain_points.first() else {
				continue;
			};
			for p in &chain_points {
				groups.union(first, *p);
			}
			let ring = simplify_ring(&ring, eps);
			if ring.len() < 3 || ring_area(&ring) <= eps * eps {
				continue;
			}
			if ring_is_convex(&ring, eps * eps) {
				pieces.push((first, RspRegion { points: ring }));
			} else {
				for w in 1..ring.len() - 1 {
					let triangle = vec![ring[0], ring[w], ring[w + 1]];
					if ring_area(&triangle) > eps * eps {
						pieces.push((first, RspRegion { points: triangle }));
					}
				}
			}
		}
		// Along each floor edge: the rim between wall bodies.
		for e in 0..n {
			let Some((r0, r1)) = rim.span(e) else {
				continue;
			};
			let on_edge: Vec<usize> = claim_junctions
				.get(&rim.claim.owner)
				.into_iter()
				.flatten()
				.copied()
				.filter(|j| junctions.junctions[*j].source == rim.claim.sources[e])
				.collect();
			let mut bodies: Vec<(f64, f64)> = on_edge
				.iter()
				.filter(|j| walls.contains(j))
				.map(|j| {
					let [p0, p1] = junctions.junctions[*j].ends.map(position);
					let (t0, t1) = (rim.along(e, p0), rim.along(e, p1));
					let [d0, d1] = ends[j];
					if t1 >= t0 { (t0 + d0, t1 - d1) } else { (t1 + d1, t0 - d0) }
				})
				.collect();
			bodies.sort_by(|x, y| x.0.total_cmp(&y.0));
			let mut free = Vec::new();
			let mut cursor = r0;
			for (b0, b1) in bodies {
				if b0 > cursor + eps {
					free.push((cursor, b0.min(r1)));
				}
				cursor = cursor.max(b1);
			}
			if r1 > cursor + eps {
				free.push((cursor, r1));
			}
			let ends_on_edge: Vec<usize> = on_edge.iter().flat_map(|j| junctions.junctions[*j].ends).collect();
			let depth = rim.edges[e].2;
			for (s0, s1) in free {
				if s1 - s0 <= eps {
					continue;
				}
				let middle = (s0 + s1) * 0.5;
				let Some(owner) = ends_on_edge
					.iter()
					.copied()
					.min_by(|a, b| (rim.along(e, position(*a)) - middle).abs().total_cmp(&(rim.along(e, position(*b)) - middle).abs()))
				else {
					continue;
				};
				let region = RspRegion {
					points: vec![rim.at(e, s0, 0.0), rim.at(e, s1, 0.0), rim.at(e, s1, depth), rim.at(e, s0, depth)],
				};
				pieces.push((owner, region));
			}
		}
	}

	// Corners, by their lowest meeting point.
	let mut members: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
	for p in finals.iter().flat_map(|j| junctions.junctions[*j].ends).collect::<BTreeSet<usize>>() {
		members.entry(groups.find(p)).or_default().push(p);
	}
	let mut rim_of: BTreeMap<usize, Vec<RspRegion>> = BTreeMap::new();
	for (p, region) in pieces {
		rim_of.entry(groups.find(p)).or_default().push(region);
	}
	let parents = node_parents(history);
	let levels = node_levels(history);
	for (root, rim) in rim_of {
		let points = members.get(&root).cloned().unwrap_or_else(|| vec![root]);
		let touching: Vec<usize> = finals
			.iter()
			.copied()
			.filter(|j| junctions.junctions[*j].ends.iter().any(|p| groups.find(*p) == root))
			.collect();
		// Owner: the finest split among the lines meeting here (T-corners go to the partition).
		let owner: Option<RspNodeId> = touching
			.iter()
			.map(|j| line_owner(claims, &parents, &levels, junctions.junctions[*j].source))
			.max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(&a.0)))
			.and_then(|(o, _)| o);
		let sides: BTreeSet<RspJunctionOwner> = touching.iter().flat_map(|j| junctions.junctions[*j].owners).collect();
		let side_refs: Vec<&RspSideDeclaration> = sides.iter().map(declaration).collect();
		let name = choose(pool.corner.iter().map(|a| a.name), &side_refs, None);
		let index = out.corners.len();
		let articulation = pool.corner(name).ok_or_else(|| RspArticulationError::Failed {
			articulation: name,
			owner: RspFormOwner::Corner(index),
			reason: "not in the pool".into(),
		})?;
		let corner_walls: Vec<(usize, usize)> = touching
			.iter()
			.filter(|j| walls.contains(j))
			.flat_map(|j| (0..2usize).map(move |e| (*j, e)))
			.filter(|(j, e)| groups.find(junctions.junctions[*j].ends[*e]) == root)
			.collect();
		let context = RspCornerContext {
			points: points.iter().map(|p| position(*p)).collect(),
			walls: corner_walls
				.iter()
				.map(|(j, e)| {
					let p = junctions.junctions[*j].ends;
					let (anchor, other) = (position(p[*e]), position(p[1 - *e]));
					RspCornerWall {
						anchor,
						direction: (other - anchor) * (1.0 / length_point(other - anchor)),
						end: ends[j][*e],
					}
				})
				.collect(),
			rim,
			sizes,
		};
		let result = (articulation.build)(&context).map_err(|reason| RspArticulationError::Failed {
			articulation: name,
			owner: RspFormOwner::Corner(index),
			reason,
		})?;
		out.forms.extend(result.forms.into_iter().map(|(kind, footprint, z)| RspForm {
			kind,
			owner: RspFormOwner::Corner(index),
			footprint,
			z,
		}));
		out.corners.push(RspCorner {
			points,
			owner,
			articulation: name,
			walls: corner_walls,
		});
	}

	// Segments: wall bodies, with openings on connections.
	let last = &history.graphs[final_level];
	for &j in &finals {
		let junction = &junctions.junctions[j];
		let choice = out.choices[j];
		if !walls.contains(&j) {
			if let Some(connection) = junction.connection {
				return Err(RspArticulationError::NoRoomForOpening { connection, junction: j });
			}
			continue;
		}
		let (from, to) = (position(junction.ends[0]), position(junction.ends[1]));
		let direction = (to - from) * (1.0 / length_point(to - from));
		let opening_at = junction.connection.map(|c| {
			let constraint = &last.constraints[c];
			let (a, b) = (placement.positions[&constraint.reference], placement.positions[&constraint.subject]);
			crossing_along(from, direction, a, b).unwrap_or_else(|| dot_point(direction, (a + b) * 0.5 - from))
		});
		let context = RspSegmentContext {
			case: choice.case,
			from,
			to,
			band: bands[&j],
			reach: junction.owners.map(|o| reach(j, o)),
			ends: ends[&j],
			opening_at,
			sizes,
		};
		let articulation = pool.segment(choice.case, choice.articulation).expect("checked with the bands");
		let result = (articulation.build)(&context).map_err(|reason| match junction.connection {
			Some(connection) if reason.contains("opening") => RspArticulationError::NoRoomForOpening { connection, junction: j },
			_ => RspArticulationError::Failed {
				articulation: choice.articulation,
				owner: RspFormOwner::Junction(j),
				reason,
			},
		})?;
		out.forms.extend(result.forms.into_iter().map(|(kind, footprint, z)| RspForm {
			kind,
			owner: RspFormOwner::Junction(j),
			footprint,
			z,
		}));
		if let (Some(connection), Some((center, width))) = (junction.connection, result.opening) {
			out.openings.push(RspOpening {
				junction: j,
				connection,
				center: from + direction * center,
				width,
				height: sizes.opening_height,
			});
		}
	}
	out.openings.sort_by_key(|o| o.connection);
	Ok(out)
}

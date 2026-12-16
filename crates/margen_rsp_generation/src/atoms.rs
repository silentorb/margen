//! Atoms (ownership's default approach, `docs/rsp-flow.md`; design in `docs/rsp-realization.md`, Convex
//! atoms, composite shapes).
//!
//! The world is divided into small convex **atoms** grown from the hierarchy, and every atom
//! belongs to exactly one owner:
//! - a **room** (a final node): a small cluster of atoms around its point;
//! - a **route** ([`RspClaimOwner::Route`]): a chain of atoms joining two connected rooms
//!   whose clusters don't share a wall wide enough for a door;
//! - **owned space**: everything else, owned by the split whose spacing stretched it open
//!   (the lowest common ancestor of the two nearest rooms, [`RspClaimOwner::Gap`]), or by the
//!   design between design nodes ([`RspClaimOwner::Design`]).
//!
//! Rooms are concave shapes made of convex parts. The output has the claims shape: one
//! [`RspClaim`] per atom (index = atom), each edge tagged with the pair of atoms it separates
//! ([`RspEdgeSource::Atom`]) or the world edge it lies on, so junctions are found from
//! provenance, as for line-cut claims. Every level's tiling maps the atoms' owners up the
//! hierarchy ([`crate::level_tiling`]).
//!
//! Small steps, all deterministic for a given dice:
//! 1. The world outline ([`world_outline`]).
//! 2. Room rings: each room seeds a few atoms around its point, one facing its first
//!    connection.
//! 3. Fill: Poisson-disk sampling outward from the rooms; the spacing grows with the height
//!    of the node owning each spot.
//! 4. Relaxation: a few Lloyd rounds.
//! 5. Passages: a shared wall wide enough for a door, or a route through unowned atoms that
//!    crosses only such walls.
//! 6. Owned space for the rest.

use margen_rsp::{
	clip_half_plane_tagged, dot_point, length_point, region_area, region_is_convex, RspNodeId, RspPoint,
	RspRegion,
};
use mythic_dice::Dice;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap, VecDeque};
use std::f64::consts::{PI, TAU};

use crate::claims::{world_outline, RspClaim, RspClaimOwner, RspClaims, RspEdgeSource};
use crate::distances::{distance_to_segment, RspPlacement};
use crate::graph_subdivision::RspGraphHistory;
use crate::separations::node_parents;

/// Atom sizes and counts, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspAtomConfig {
	/// Distance between neighbouring atoms near rooms.
	pub spacing: f64,
	/// How much coarser atoms get per level the owning node sits above the rooms' parents.
	pub coarsening: f64,
	/// Lloyd rounds after filling.
	pub relax_rounds: usize,
	/// Atoms per room: dead ends (one connection), rooms with two or three, and the rest.
	pub dead_end_atoms: usize,
	pub room_atoms: usize,
	pub hub_atoms: usize,
	/// Narrowest wall a door goes through: an opening plus the wall around it.
	pub door_span: f64,
}

impl Default for RspAtomConfig {
	fn default() -> Self {
		Self {
			spacing: 6.0,
			coarsening: 0.35,
			relax_rounds: 2,
			dead_end_atoms: 5,
			room_atoms: 3,
			hub_atoms: 4,
			door_span: 3.2,
		}
	}
}

/// A wall between two atoms: it lies on their bisector, `origin + direction · t`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspAtomEdge {
	/// The two atoms, ascending.
	pub atoms: [usize; 2],
	pub origin: RspPoint,
	pub direction: RspPoint,
}

/// How a final-graph connection is realized.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspPassage {
	/// Atom edges that carry its openings: one when the rooms share a wall, otherwise the
	/// route's two ends (the reference room's side first).
	pub doors: Vec<usize>,
	/// The route's atoms, from the reference room to the subject; empty when the rooms touch.
	pub route: Vec<usize>,
}

/// What atoms add to [`RspClaims`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspAtomLayout {
	/// Each atom's site (its point after relaxation), parallel to the claims.
	pub sites: Vec<RspPoint>,
	/// Every wall between two atoms, the index of [`RspEdgeSource::Atom`].
	pub edges: Vec<RspAtomEdge>,
	/// One per final-graph connection, by its index.
	pub passages: Vec<RspPassage>,
	/// The narrowest wall a door may use.
	pub door_span: f64,
}

/// Why atoms could not be made, or why they break an invariant (see [`validate_atoms`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RspAtomsError {
	/// The history has no final graph or no nodes.
	NoRooms,
	/// A final-graph connection has no route crossing only door-wide walls.
	NoPassage { connection: usize },
	/// A room has no atom, or its atoms don't touch each other.
	RoomSplit(RspNodeId),
	/// An atom is empty or not convex.
	NotConvex(usize),
	/// An atom edge has no matching edge on its other atom, or they differ.
	BadEdge(usize),
	/// The atoms don't cover the world exactly.
	NotTiled,
	/// An owner that doesn't fit the hierarchy.
	BadOwner(usize),
	/// A passage's doors or route don't join its two rooms.
	BadPassage(usize),
}

/// Parent of every node below the design. Added nodes' parents are the splits their edges cross.
fn parents(history: &RspGraphHistory) -> BTreeMap<RspNodeId, RspNodeId> {
	node_parents(history).into_iter().filter_map(|(id, parent)| Some((id, parent?))).collect()
}

/// `id`, its parent, …, its design node.
fn chain(parents: &BTreeMap<RspNodeId, RspNodeId>, id: RspNodeId) -> Vec<RspNodeId> {
	let mut out = vec![id];
	let mut x = id;
	while let Some(p) = parents.get(&x) {
		out.push(*p);
		x = *p;
	}
	out
}

/// Lowest common ancestor; `None` when they lie under different design nodes.
fn lca(parents: &BTreeMap<RspNodeId, RspNodeId>, a: RspNodeId, b: RspNodeId) -> Option<RspNodeId> {
	let ca = chain(parents, a);
	chain(parents, b).into_iter().find(|x| ca.contains(x))
}

/// The two rooms nearest to `p` (by their points), ties by index.
fn two_nearest(rooms: &[RspPoint], p: RspPoint) -> (usize, Option<usize>) {
	let mut best: (f64, usize) = (f64::INFINITY, 0);
	let mut second: Option<(f64, usize)> = None;
	for (i, r) in rooms.iter().enumerate() {
		let d = length_point(*r - p);
		if d < best.0 {
			second = (best.0.is_finite()).then_some(best);
			best = (d, i);
		} else if second.is_none_or(|s| d < s.0) {
			second = Some((d, i));
		}
	}
	(best.1, second.map(|s| s.1))
}

fn centroid(region: &RspRegion) -> Option<RspPoint> {
	let n = region.points.len();
	let (mut cx, mut cy, mut a2) = (0.0, 0.0, 0.0);
	for i in 0..n {
		let (p, q) = (region.points[i], region.points[(i + 1) % n]);
		let c = p.x * q.y - q.x * p.y;
		a2 += c;
		cx += (p.x + q.x) * c;
		cy += (p.y + q.y) * c;
	}
	(a2.abs() > 1e-12).then(|| RspPoint::new(cx / (3.0 * a2), cy / (3.0 * a2)))
}

/// Points bucketed in square cells, iterated in a fixed order.
struct Grid {
	size: f64,
	origin: RspPoint,
	cells: BTreeMap<(i64, i64), Vec<usize>>,
}

impl Grid {
	fn new(size: f64, origin: RspPoint) -> Self {
		Self {
			size,
			origin,
			cells: BTreeMap::new(),
		}
	}
	fn key(&self, p: RspPoint) -> (i64, i64) {
		(((p.x - self.origin.x) / self.size).floor() as i64, ((p.y - self.origin.y) / self.size).floor() as i64)
	}
	fn insert(&mut self, p: RspPoint, index: usize) {
		let key = self.key(p);
		self.cells.entry(key).or_default().push(index);
	}
	/// Indices in the ring of cells at Chebyshev distance `ring` around `p`'s cell.
	fn ring(&self, p: RspPoint, ring: i64) -> Vec<usize> {
		let (kx, ky) = self.key(p);
		let mut out = Vec::new();
		for dx in -ring..=ring {
			for dy in -ring..=ring {
				if dx.abs().max(dy.abs()) != ring {
					continue;
				}
				if let Some(list) = self.cells.get(&(kx + dx, ky + dy)) {
					out.extend(list.iter().copied());
				}
			}
		}
		out
	}
}

/// One Voronoi cell per site, clipped to the world. Edges are tagged with the world edge or
/// the neighbouring site (`Atom(neighbour)`, remapped to wall indices later).
fn voronoi(world: &RspRegion, sites: &[RspPoint], cell_size: f64) -> Vec<(RspRegion, Vec<RspEdgeSource>)> {
	let (min, max) = bounds(world);
	let mut grid = Grid::new(cell_size, min);
	for (i, p) in sites.iter().enumerate() {
		grid.insert(*p, i);
	}
	let max_ring = ((max.x - min.x).max(max.y - min.y) / cell_size).ceil() as i64 + 2;
	let world_tags: Vec<RspEdgeSource> = (0..world.points.len()).map(RspEdgeSource::World).collect();
	sites
		.iter()
		.enumerate()
		.map(|(i, site)| {
			let mut cell = (world.clone(), world_tags.clone());
			for ring in 0..=max_ring {
				// Every site beyond this ring is at least `ring · cell_size` away; it can only cut
				// the cell if that is under twice the cell's farthest vertex.
				let reach = cell.0.points.iter().map(|q| length_point(*q - *site)).fold(0.0, f64::max);
				if ring >= 2 && (ring - 1) as f64 * cell_size > 2.0 * reach {
					break;
				}
				let mut near = grid.ring(*site, ring);
				near.sort_unstable();
				for j in near {
					if j == i {
						continue;
					}
					let other = sites[j];
					let d = other - *site;
					let len = length_point(d);
					if len < 1e-12 {
						continue;
					}
					let normal = d * (1.0 / len);
					let offset = dot_point((*site + other) * 0.5, normal);
					cell = clip_half_plane_tagged(&cell.0, &cell.1, normal, offset, RspEdgeSource::Atom(j));
				}
			}
			cell
		})
		.collect()
}

/// One site's atom: its Voronoi cell among `sites`, clipped to `world`, with near-coincident
/// corners merged. Edges are tagged with the world edge or the neighbouring site
/// (`Atom(neighbour)`, until [`atom_walls`] remaps them to wall indices). For callers that decide
/// atoms one at a time; [`derive_atoms`] computes all cells at once.
pub fn atom_cell(world: &RspRegion, sites: &[RspPoint], i: usize) -> (RspRegion, Vec<RspEdgeSource>) {
	let mut cell = (world.clone(), (0..world.points.len()).map(RspEdgeSource::World).collect::<Vec<_>>());
	let site = sites[i];
	for (j, other) in sites.iter().enumerate() {
		if j == i || cell.0.is_empty() {
			continue;
		}
		let d = *other - site;
		let len = length_point(d);
		if len < 1e-12 {
			continue;
		}
		let normal = d * (1.0 / len);
		let offset = dot_point((site + *other) * 0.5, normal);
		cell = clip_half_plane_tagged(&cell.0, &cell.1, normal, offset, RspEdgeSource::Atom(j));
	}
	let (min, max) = bounds(world);
	let scale = (max.x - min.x).max(max.y - min.y).max(1.0);
	drop_tiny_edges(&mut cell, 1e-9 * scale);
	cell
}

/// The walls between atoms, one per neighbouring pair (ascending), each on the pair's bisector.
/// Retags every `RspEdgeSource::Atom(neighbour)` edge of `cells` with its wall's index, and
/// returns the walls with each wall's length (the shorter of its two sides).
pub fn atom_walls(cells: &mut [(RspRegion, Vec<RspEdgeSource>)], sites: &[RspPoint]) -> (Vec<RspAtomEdge>, BTreeMap<usize, f64>) {
	let mut edges: Vec<RspAtomEdge> = Vec::new();
	let mut by_pair: BTreeMap<(usize, usize), usize> = BTreeMap::new();
	let mut lengths: BTreeMap<usize, f64> = BTreeMap::new();
	for (i, (region, tags)) in cells.iter_mut().enumerate() {
		let m = region.points.len();
		for (e, tag) in tags.iter_mut().enumerate() {
			let RspEdgeSource::Atom(j) = *tag else {
				continue;
			};
			let pair = (i.min(j), i.max(j));
			let index = *by_pair.entry(pair).or_insert_with(|| {
				let (a, b) = (sites[pair.0], sites[pair.1]);
				let d = b - a;
				let normal = d * (1.0 / length_point(d));
				edges.push(RspAtomEdge {
					atoms: [pair.0, pair.1],
					origin: (a + b) * 0.5,
					direction: RspPoint::new(-normal.y, normal.x),
				});
				edges.len() - 1
			});
			*tag = RspEdgeSource::Atom(index);
			let length = length_point(region.points[(e + 1) % m] - region.points[e]);
			let entry = lengths.entry(index).or_insert(f64::INFINITY);
			*entry = entry.min(length);
		}
	}
	(edges, lengths)
}

fn bounds(region: &RspRegion) -> (RspPoint, RspPoint) {
	let mut min = RspPoint::new(f64::INFINITY, f64::INFINITY);
	let mut max = RspPoint::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
	for p in &region.points {
		min = RspPoint::new(min.x.min(p.x), min.y.min(p.y));
		max = RspPoint::new(max.x.max(p.x), max.y.max(p.y));
	}
	(min, max)
}

/// Merge the endpoints of edges shorter than `tolerance` (rounding noise where several walls
/// nearly meet in one point).
fn drop_tiny_edges(cell: &mut (RspRegion, Vec<RspEdgeSource>), tolerance: f64) {
	loop {
		let n = cell.0.points.len();
		if n <= 3 {
			return;
		}
		let Some(i) = (0..n).find(|i| length_point(cell.0.points[(i + 1) % n] - cell.0.points[*i]) < tolerance) else {
			return;
		};
		let j = (i + 1) % n;
		let middle = (cell.0.points[i] + cell.0.points[j]) * 0.5;
		cell.0.points[i] = middle;
		// Point `j` goes, and so does edge `i` (from `i` to `j`); edge `j` now starts at `i`.
		let tag_j = cell.1[j];
		cell.0.points.remove(j);
		cell.1.remove(j);
		let i = if j == 0 { i - 1 } else { i };
		cell.1[i] = tag_j;
	}
}

/// Ownership (atoms): divide the world into atoms owned by the hierarchy. Reads the final graph's
/// nodes (rooms) and connections, and the placement in metres.
pub fn derive_atoms(
	history: &RspGraphHistory,
	placement: &RspPlacement,
	config: &RspAtomConfig,
	dice: &mut Dice,
) -> Result<RspClaims, RspAtomsError> {
	let last = history.graphs.last().ok_or(RspAtomsError::NoRooms)?;
	let ids: Vec<RspNodeId> = last.nodes.keys().copied().collect();
	if ids.is_empty() {
		return Err(RspAtomsError::NoRooms);
	}
	let n = ids.len();
	let index: BTreeMap<RspNodeId, usize> = ids.iter().enumerate().map(|(i, id)| (*id, i)).collect();
	let parents = parents(history);
	let final_level = history.graphs.len() - 1;
	let rooms: Vec<RspPoint> = ids.iter().map(|id| placement.positions[id]).collect();
	let world = world_outline(history, placement, placement.gap / 2.0);
	let (min, max) = bounds(&world);
	let scale = (max.x - min.x).max(max.y - min.y).max(1.0);

	// Owned space: the split whose spacing put the two nearest rooms apart.
	let space_owner = |p: RspPoint| -> RspClaimOwner {
		match two_nearest(&rooms, p) {
			(a, Some(b)) => match lca(&parents, ids[a], ids[b]) {
				Some(split) => RspClaimOwner::Gap { split },
				None => RspClaimOwner::Design,
			},
			(_, None) => RspClaimOwner::Design,
		}
	};
	// Levels above the rooms' parents.
	let height = |owner: RspClaimOwner| -> usize {
		match owner {
			RspClaimOwner::Gap { split } => final_level.saturating_sub(chain(&parents, split).len()),
			_ => final_level,
		}
	};
	let radius_at = |p: RspPoint| config.spacing * (1.0 + config.coarsening * height(space_owner(p)) as f64);
	let max_radius = config.spacing * (1.0 + config.coarsening * final_level as f64);

	// Room rings.
	let degree: Vec<usize> = (0..n)
		.map(|i| last.constraints.iter().filter(|c| c.reference == ids[i] || c.subject == ids[i]).count())
		.collect();
	let mut sites: Vec<RspPoint> = Vec::new();
	let mut radius: Vec<f64> = Vec::new();
	let mut owners: Vec<Option<RspClaimOwner>> = Vec::new();
	for i in 0..n {
		let want = match degree[i] {
			1 => config.dead_end_atoms,
			2 | 3 => config.room_atoms,
			_ => config.hub_atoms,
		}
		.max(1);
		// One atom faces the room's first connection, so close connected rooms share a wide
		// wall; a room without connections turns at random.
		let random_turn = dice.get_float(TAU as f32) as f64;
		let turn = last
			.constraints
			.iter()
			.find_map(|c| match (c.reference == ids[i], c.subject == ids[i]) {
				(true, _) => Some(c.subject),
				(_, true) => Some(c.reference),
				_ => None,
			})
			.map(|other| {
				let d = placement.positions[&other] - rooms[i];
				d.y.atan2(d.x)
			})
			.unwrap_or(random_turn);
		let ring = if want == 1 { 0.0 } else { 0.5 * config.spacing / (PI / want as f64).sin() * 0.95 };
		for k in 0..want {
			let t = turn + TAU * k as f64 / want as f64;
			sites.push(rooms[i] + RspPoint::new(ring * t.cos(), ring * t.sin()));
			radius.push(config.spacing);
			owners.push(Some(RspClaimOwner::Node(ids[i])));
		}
	}

	// Fill outward (Bridson): a candidate is kept when it is at least the mean of its own and
	// each neighbour's spacing from every atom so far.
	let world_depth = |p: RspPoint| margen_rsp::region_depth(&world, p);
	let grid_size = config.spacing / 2f64.sqrt();
	let mut grid = Grid::new(grid_size, min);
	for (k, p) in sites.iter().enumerate() {
		grid.insert(*p, k);
	}
	let reach = (max_radius / grid_size).ceil() as i64 + 1;
	let mut active: Vec<usize> = (0..sites.len()).collect();
	while !active.is_empty() {
		let pick = (dice.get_int(active.len() as i32 - 1).max(0) as usize).min(active.len() - 1);
		let a = active[pick];
		let mut placed = false;
		for _ in 0..24 {
			let t = dice.get_float(TAU as f32) as f64;
			let d = radius[a] * (1.0 + dice.get_float(1.0) as f64);
			let candidate = sites[a] + RspPoint::new(d * t.cos(), d * t.sin());
			if world_depth(candidate) < 0.3 * config.spacing {
				continue;
			}
			let r = radius_at(candidate);
			let clear = (0..=reach).all(|ring| {
				grid.ring(candidate, ring)
					.into_iter()
					.all(|j| length_point(sites[j] - candidate) >= 0.5 * (r + radius[j]))
			});
			if !clear {
				continue;
			}
			let k = sites.len();
			sites.push(candidate);
			radius.push(r);
			owners.push(None);
			grid.insert(candidate, k);
			active.push(k);
			placed = true;
			break;
		}
		if !placed {
			active.swap_remove(pick);
		}
	}

	// Relaxation.
	let cell_size = 2.0 * max_radius;
	for _ in 0..config.relax_rounds {
		let cells = voronoi(&world, &sites, cell_size);
		for (site, cell) in sites.iter_mut().zip(&cells) {
			if let Some(c) = centroid(&cell.0) {
				*site = c;
			}
		}
	}
	let mut cells = voronoi(&world, &sites, cell_size);
	let tolerance = 1e-9 * scale;
	for cell in &mut cells {
		drop_tiny_edges(cell, tolerance);
	}

	// Walls between atoms, by pair.
	let (edges, lengths) = atom_walls(&mut cells, &sites);
	let wall = |e: usize| lengths.get(&e).copied().unwrap_or(0.0);
	let mut neighbours: Vec<Vec<(usize, usize)>> = vec![Vec::new(); sites.len()];
	for (e, edge) in edges.iter().enumerate() {
		neighbours[edge.atoms[0]].push((edge.atoms[1], e));
		neighbours[edge.atoms[1]].push((edge.atoms[0], e));
	}

	// Passages.
	let room_of = |owner: Option<RspClaimOwner>| match owner {
		Some(RspClaimOwner::Node(id)) => index.get(&id).copied(),
		_ => None,
	};
	let mut passages = Vec::with_capacity(last.constraints.len());
	for (k, c) in last.constraints.iter().enumerate() {
		let (a, b) = (index[&c.reference], index[&c.subject]);
		// A shared wall wide enough: the widest, then the lowest index.
		let shared = edges
			.iter()
			.enumerate()
			.filter(|(e, edge)| {
				let rooms = edge.atoms.map(|x| room_of(owners[x]));
				wall(*e) >= config.door_span && (rooms == [Some(a), Some(b)] || rooms == [Some(b), Some(a)])
			})
			.max_by(|(e, _), (f, _)| wall(*e).total_cmp(&wall(*f)).then(f.cmp(e)))
			.map(|(e, _)| e);
		if let Some(e) = shared {
			passages.push(RspPassage {
				doors: vec![e],
				route: Vec::new(),
			});
			continue;
		}
		// A route through unowned atoms, crossing only door-wide walls, near the straight line.
		let (pa, pb) = (rooms[a], rooms[b]);
		let mut best = vec![f64::INFINITY; sites.len()];
		let mut previous: Vec<Option<(usize, usize)>> = vec![None; sites.len()];
		let mut heap = BinaryHeap::new();
		for x in 0..sites.len() {
			if room_of(owners[x]) == Some(a) {
				best[x] = 0.0;
				heap.push(Reverse((0u64, x)));
			}
		}
		let mut reached = None;
		while let Some(Reverse((bits, x))) = heap.pop() {
			let cost = f64::from_bits(bits);
			if cost > best[x] {
				continue;
			}
			if room_of(owners[x]) == Some(b) {
				reached = Some(x);
				break;
			}
			let at_start = room_of(owners[x]) == Some(a);
			for &(y, e) in &neighbours[x] {
				if wall(e) < config.door_span {
					continue;
				}
				let enterable = owners[y].is_none() || room_of(owners[y]) == Some(b);
				// Leaving the start room straight into the destination was ruled out above.
				if !enterable || (at_start && room_of(owners[y]) == Some(b)) {
					continue;
				}
				let step = length_point(sites[y] - sites[x]) + 2.0 * distance_to_segment(sites[y], pa, pb);
				let next = cost + step;
				if next < best[y] {
					best[y] = next;
					previous[y] = Some((x, e));
					heap.push(Reverse((next.to_bits(), y)));
				}
			}
		}
		let Some(end) = reached else {
			return Err(RspAtomsError::NoPassage { connection: k });
		};
		let mut route = Vec::new();
		let mut doors = Vec::new();
		let mut x = end;
		while let Some((p, e)) = previous[x] {
			if x == end || room_of(owners[p]) == Some(a) {
				doors.push(e);
			}
			if room_of(owners[x]) != Some(b) {
				route.push(x);
			}
			x = p;
		}
		route.reverse();
		doors.reverse();
		for x in &route {
			owners[*x] = Some(RspClaimOwner::Route { connection: k });
		}
		passages.push(RspPassage { doors, route });
	}

	// Owned space.
	let claims = cells
		.into_iter()
		.enumerate()
		.map(|(i, (region, sources))| RspClaim {
			owner: owners[i].unwrap_or_else(|| space_owner(sites[i])),
			region,
			sources,
		})
		.collect();
	let out = RspClaims {
		world,
		lines: Vec::new(),
		claims,
		atoms: Some(RspAtomLayout {
			sites,
			edges,
			passages,
			door_span: config.door_span,
		}),
	};
	for id in &ids {
		if !room_connected(&out, *id) {
			return Err(RspAtomsError::RoomSplit(*id));
		}
	}
	Ok(out)
}

/// Length of each atom wall, as the shorter of its two sides.
pub fn atom_wall_lengths(claims: &RspClaims) -> BTreeMap<usize, f64> {
	let mut out: BTreeMap<usize, f64> = BTreeMap::new();
	for claim in &claims.claims {
		let m = claim.region.points.len();
		for (e, source) in claim.sources.iter().enumerate() {
			if let RspEdgeSource::Atom(index) = source {
				let length = length_point(claim.region.points[(e + 1) % m] - claim.region.points[e]);
				let entry = out.entry(*index).or_insert(f64::INFINITY);
				*entry = entry.min(length);
			}
		}
	}
	out
}

/// Atoms of `owner` form one piece, joined through walls.
fn owner_connected(claims: &RspClaims, owner: RspClaimOwner) -> bool {
	let Some(layout) = &claims.atoms else {
		return true;
	};
	let members: BTreeSet<usize> = (0..claims.claims.len()).filter(|i| claims.claims[*i].owner == owner).collect();
	let Some(&first) = members.iter().next() else {
		return false;
	};
	let mut seen = BTreeSet::from([first]);
	let mut queue = VecDeque::from([first]);
	while let Some(x) = queue.pop_front() {
		for edge in &layout.edges {
			let other = match edge.atoms {
				[p, q] if p == x => q,
				[p, q] if q == x => p,
				_ => continue,
			};
			if members.contains(&other) && seen.insert(other) {
				queue.push_back(other);
			}
		}
	}
	seen.len() == members.len()
}

fn room_connected(claims: &RspClaims, id: RspNodeId) -> bool {
	owner_connected(claims, RspClaimOwner::Node(id))
}

/// Independent check of atoms:
/// - every atom is convex, and every wall appears on both its atoms with the same length;
/// - the atoms cover the world (areas add up; with matching walls, that is a tiling);
/// - every final node owns atoms that form one piece; gaps are owned by splits, routes by
///   connections;
/// - every passage's doors are at least the door span, and join its rooms, through its route
///   when it has one.
pub fn validate_atoms(history: &RspGraphHistory, claims: &RspClaims) -> Result<(), RspAtomsError> {
	let Some(layout) = &claims.atoms else {
		return Ok(());
	};
	let last = history.graphs.last().ok_or(RspAtomsError::NoRooms)?;
	let (min, max) = bounds(&claims.world);
	let scale = (max.x - min.x).max(max.y - min.y).max(1.0);
	let tolerance = 1e-7 * scale;
	if claims.claims.len() != layout.sites.len() {
		return Err(RspAtomsError::NotTiled);
	}
	let mut sides: BTreeMap<usize, Vec<(usize, f64)>> = BTreeMap::new();
	let mut area = 0.0;
	for (i, claim) in claims.claims.iter().enumerate() {
		if claim.region.is_empty() || !region_is_convex(&claim.region, 1e-9) || claim.sources.len() != claim.region.points.len() {
			return Err(RspAtomsError::NotConvex(i));
		}
		area += region_area(&claim.region);
		let m = claim.region.points.len();
		for (e, source) in claim.sources.iter().enumerate() {
			let (p, q) = (claim.region.points[e], claim.region.points[(e + 1) % m]);
			match source {
				RspEdgeSource::Atom(index) => {
					let Some(edge) = layout.edges.get(*index) else {
						return Err(RspAtomsError::BadEdge(*index));
					};
					if !edge.atoms.contains(&i) {
						return Err(RspAtomsError::BadEdge(*index));
					}
					let off = |x: RspPoint| margen_rsp::cross_point(edge.direction, x - edge.origin).abs();
					if off(p) > tolerance || off(q) > tolerance {
						return Err(RspAtomsError::BadEdge(*index));
					}
					sides.entry(*index).or_default().push((i, length_point(q - p)));
				}
				RspEdgeSource::World(_) => {}
				RspEdgeSource::Separation(_) => return Err(RspAtomsError::BadEdge(usize::MAX)),
			}
		}
	}
	for (index, list) in &sides {
		let edge = layout.edges[*index];
		let total = |atom: usize| list.iter().filter(|(a, _)| *a == atom).map(|(_, l)| l).sum::<f64>();
		if (total(edge.atoms[0]) - total(edge.atoms[1])).abs() > tolerance * 16.0 {
			return Err(RspAtomsError::BadEdge(*index));
		}
	}
	if (area - region_area(&claims.world)).abs() > 1e-9 * region_area(&claims.world).max(1.0) * 1e3 {
		return Err(RspAtomsError::NotTiled);
	}

	let parents = parents(history);
	let split_nodes: BTreeSet<RspNodeId> = history.splits.iter().flat_map(|pass| pass.keys().copied()).collect();
	for (i, claim) in claims.claims.iter().enumerate() {
		let ok = match claim.owner {
			RspClaimOwner::Node(id) => last.nodes.contains_key(&id),
			RspClaimOwner::Gap { split } => split_nodes.contains(&split),
			RspClaimOwner::Route { connection } => connection < last.constraints.len(),
			RspClaimOwner::Design => true,
		};
		if !ok {
			return Err(RspAtomsError::BadOwner(i));
		}
	}
	for id in last.nodes.keys() {
		if !room_connected(claims, *id) {
			return Err(RspAtomsError::RoomSplit(*id));
		}
	}

	let walls = atom_wall_lengths(claims);
	if layout.passages.len() != last.constraints.len() {
		return Err(RspAtomsError::BadPassage(layout.passages.len()));
	}
	for (k, (passage, c)) in layout.passages.iter().zip(&last.constraints).enumerate() {
		let bad = Err(RspAtomsError::BadPassage(k));
		let owner_of = |atom: usize| claims.claims[atom].owner;
		let (a, b) = (RspClaimOwner::Node(c.reference), RspClaimOwner::Node(c.subject));
		let route = RspClaimOwner::Route { connection: k };
		if passage.doors.iter().any(|e| walls.get(e).copied().unwrap_or(0.0) < layout.door_span - tolerance) {
			return bad;
		}
		let joins = |e: usize, x: RspClaimOwner, y: RspClaimOwner| {
			let pair = layout.edges[e].atoms.map(owner_of);
			pair == [x, y] || pair == [y, x]
		};
		if passage.route.is_empty() {
			if passage.doors.len() != 1 || !joins(passage.doors[0], a, b) {
				return bad;
			}
		} else {
			if passage.doors.len() != 2 || !joins(passage.doors[0], a, route) || !joins(passage.doors[1], route, b) {
				return bad;
			}
			let members = (0..claims.claims.len()).filter(|i| owner_of(*i) == route).count();
			if members != passage.route.len() || passage.route.iter().any(|x| owner_of(*x) != route) || !owner_connected(claims, route) {
				return bad;
			}
		}
	}
	let _ = parents;
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		apply_absolute_scale, generate_layout, single_node_design, start_end_design, RspDistanceConfig,
		RspGraphSubdivisionConfig, DEFAULT_LOOP_WEIGHT,
	};

	fn run(design: margen_rsp::RspGraph, seed: i32) -> (RspGraphHistory, Result<RspClaims, RspAtomsError>) {
		let mut dice = Dice::new(seed);
		let layout = generate_layout(
			design,
			&mut dice,
			DEFAULT_LOOP_WEIGHT,
			&RspGraphSubdivisionConfig::default(),
			&RspDistanceConfig::default(),
		)
		.expect("layout");
		let history = layout.history;
		let placement = apply_absolute_scale(&layout.placement, 10.0);
		let atoms = derive_atoms(&history, &placement, &RspAtomConfig::default(), &mut dice);
		(history, atoms)
	}

	#[test]
	fn atoms_are_deterministic() {
		let (_, a) = run(start_end_design(3), 7);
		let (_, b) = run(start_end_design(3), 7);
		assert_eq!(a.unwrap(), b.unwrap());
	}

	#[test]
	fn single_room_owns_its_ring_and_the_design_the_rest() {
		let (history, atoms) = run(single_node_design(0), 1);
		let atoms = atoms.unwrap();
		validate_atoms(&history, &atoms).unwrap();
		assert!(atoms.claims.iter().any(|c| matches!(c.owner, RspClaimOwner::Node(_))));
		assert!(atoms.claims.iter().all(|c| matches!(c.owner, RspClaimOwner::Node(_) | RspClaimOwner::Design)));
	}

	#[test]
	fn sweep_atoms_validate() {
		let depths: Vec<usize> = std::env::var("ATOM_DEPTHS")
			.ok()
			.map(|s| s.split(',').filter_map(|d| d.parse().ok()).collect())
			.unwrap_or_else(|| (0..=4).collect());
		let mut failures = Vec::new();
		for depth in depths {
			for seed in 0..50 {
				for design in [single_node_design(depth as i32), start_end_design(depth as i32)] {
					let (history, atoms) = run(design, seed);
					match atoms.and_then(|a| validate_atoms(&history, &a).map(|()| a)) {
						Ok(a) => {
							let junctions = crate::derive_junctions(&history, &a);
							if let Err(e) = crate::validate_junctions(&history, &a, &junctions) {
								failures.push((depth, seed, format!("{e:?}")));
							}
						}
						Err(e) => failures.push((depth, seed, format!("{e:?}"))),
					}
				}
			}
		}
		assert!(failures.is_empty(), "{} failures: {:?}", failures.len(), &failures[..failures.len().min(20)]);
	}

	/// Measurements for the docs: `cargo test --release -p margen_rsp_generation report_atoms -- --ignored --nocapture`.
	#[test]
	#[ignore]
	fn report_atoms() {
		for depth in [3, 4, 5] {
			let (mut rooms, mut routes, mut space, mut total) = (0.0, 0.0, 0.0, 0.0);
			let (mut neighbours, mut corners, mut ratios, mut route_lengths, mut atoms) =
				(Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
			let (mut direct, mut routed) = (0usize, 0usize);
			for seed in 0..25 {
				for design in [single_node_design(depth), start_end_design(depth)] {
					let (_, claims) = run(design, seed);
					// Failures are counted by the sweeps; measure the maps that exist.
					let Ok(claims) = claims else { continue };
					let layout = claims.atoms.as_ref().unwrap();
					atoms.push(claims.claims.len() as f64);
					let mut count = vec![0usize; claims.claims.len()];
					for edge in &layout.edges {
						count[edge.atoms[0]] += 1;
						count[edge.atoms[1]] += 1;
					}
					for (i, claim) in claims.claims.iter().enumerate() {
						let area = region_area(&claim.region);
						total += area;
						match claim.owner {
							RspClaimOwner::Node(_) => rooms += area,
							RspClaimOwner::Route { .. } => routes += area,
							_ => space += area,
						}
						neighbours.push(count[i] as f64);
						let pts = &claim.region.points;
						let m = pts.len();
						for v in 0..m {
							let (a, b) = (pts[(v + m - 1) % m] - pts[v], pts[(v + 1) % m] - pts[v]);
							let cos = dot_point(a, b) / (length_point(a) * length_point(b)).max(1e-12);
							corners.push(cos.clamp(-1.0, 1.0).acos().to_degrees());
						}
						// Proportions: length over width, across the narrowest direction among its edges.
						let mut best = (f64::INFINITY, 1.0);
						for e in 0..m {
							let d = pts[(e + 1) % m] - pts[e];
							let u = d * (1.0 / length_point(d).max(1e-12));
							let normal = RspPoint::new(-u.y, u.x);
							let width = pts.iter().map(|p| dot_point(*p - pts[e], normal).abs()).fold(0.0, f64::max);
							let along: Vec<f64> = pts.iter().map(|p| dot_point(*p, u)).collect();
							let length = along.iter().cloned().fold(f64::NEG_INFINITY, f64::max)
								- along.iter().cloned().fold(f64::INFINITY, f64::min);
							if width < best.0 {
								best = (width, length / width.max(1e-12));
							}
						}
						ratios.push(best.1);
					}
					for passage in &layout.passages {
						if passage.route.is_empty() {
							direct += 1;
						} else {
							routed += 1;
							route_lengths.push(passage.route.len() as f64);
						}
					}
				}
			}
			let q = |v: &mut Vec<f64>, f: f64| {
				v.sort_by(|a, b| a.total_cmp(b));
				if v.is_empty() { f64::NAN } else { v[((v.len() - 1) as f64 * f) as usize] }
			};
			let share = |v: &Vec<f64>, pred: &dyn Fn(f64) -> bool| 100.0 * v.iter().filter(|x| pred(**x)).count() as f64 / v.len().max(1) as f64;
			println!(
				"depth {depth}: atoms per map median {:.0}; rooms {:.0}% routes {:.0}% owned space {:.0}%",
				q(&mut atoms, 0.5),
				100.0 * rooms / total,
				100.0 * routes / total,
				100.0 * space / total
			);
			println!(
				"  neighbours p10 {:.0} p50 {:.0} p90 {:.0}; corners under 60° {:.2}%, under 90° {:.1}%; over 2:1 {:.2}%",
				q(&mut neighbours, 0.1),
				q(&mut neighbours, 0.5),
				q(&mut neighbours, 0.9),
				share(&corners, &|a| a < 60.0),
				share(&corners, &|a| a < 90.0),
				share(&ratios, &|r| r > 2.0)
			);
			println!(
				"  connections: {direct} through a shared wall, {routed} through a route (atoms: median {:.0}, p90 {:.0}, max {:.0})",
				q(&mut route_lengths, 0.5),
				q(&mut route_lengths, 0.9),
				q(&mut route_lengths, 1.0)
			);
		}
	}

	/// Density with and without priority and turns, for `docs/rsp.md`. Area per room counts only
	/// subdivision's rooms, so added nodes don't flatter it. World sizes are per design (single,
	/// start–end), since the two differ too much for one median:
	/// `cargo test --release -p margen_rsp_generation report_density -- --ignored --nocapture`.
	#[test]
	#[ignore]
	fn report_density() {
		use crate::graph_subdivision::wrap_angle;
		for depth in [3, 4, 5] {
			for (off_route, turns) in [(1.0f32, false), (0.6, false), (1.0, true), (0.6, true)] {
				let distance = RspDistanceConfig { turns, ..RspDistanceConfig::default() };
				let (mut per_room, mut owned, mut rooms) = (Vec::new(), Vec::new(), 0usize);
				let (mut worlds, mut added, mut longest) = ([Vec::new(), Vec::new()], 0usize, 0.0f64);
				let (mut worst, mut failures, mut maps) = (0.0f64, 0usize, 0usize);
				for seed in 0..50 {
					for (kind, design) in [single_node_design(depth), start_end_design(depth)].into_iter().enumerate() {
						maps += 1;
						let mut dice = Dice::new(seed);
						let subdivision = RspGraphSubdivisionConfig {
							off_route_priority: off_route,
							..RspGraphSubdivisionConfig::default()
						};
						let layout =
							generate_layout(design, &mut dice, DEFAULT_LOOP_WEIGHT, &subdivision, &distance)
								.expect("layout");
						let last = layout.history.graphs.last().unwrap();
						let made = layout.history.splits.last().unwrap().values().map(|s| s.children.len()).sum::<usize>();
						for c in &last.constraints {
							let d = layout.placement.positions[&c.subject] - layout.placement.positions[&c.reference];
							longest = longest.max(length_point(d));
							worst = worst.max(wrap_angle(d.y.atan2(d.x) - f64::from(c.angle)).abs().to_degrees());
						}
						let placement = apply_absolute_scale(&layout.placement, 10.0);
						let Ok(claims) = derive_atoms(&layout.history, &placement, &RspAtomConfig::default(), &mut dice) else {
							failures += 1;
							continue;
						};
						let (mut total, mut space) = (0.0, 0.0);
						for claim in &claims.claims {
							let area = region_area(&claim.region);
							total += area;
							if !matches!(claim.owner, RspClaimOwner::Node(_) | RspClaimOwner::Route { .. }) {
								space += area;
							}
						}
						per_room.push(total / made as f64);
						worlds[kind].push(total);
						added += last.nodes.len() - made;
						owned.push(100.0 * space / total);
						rooms += made;
					}
				}
				let median = |v: &mut Vec<f64>| {
					v.sort_by(f64::total_cmp);
					if v.is_empty() { f64::NAN } else { v[v.len() / 2] }
				};
				println!(
					"depth {depth} off-route {off_route} turns {turns}: m2/room {:.0} unowned {:.0}% world {:.0} / {:.0} rooms {:.1} added {:.1} longest {:.0} m worst bend {worst:.0} failures {failures}/{maps}",
					median(&mut per_room),
					median(&mut owned),
					median(&mut worlds[0]),
					median(&mut worlds[1]),
					rooms as f64 / (maps - failures) as f64,
					added as f64 / (maps - failures) as f64,
					10.0 * longest,
				);
			}
		}
	}
}

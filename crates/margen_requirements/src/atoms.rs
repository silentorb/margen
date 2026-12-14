//! Atoms: passages planned as locked door edges, the door-fit check, and the space fill. Atoms are
//! plain Voronoi cells of their sites (RSP's `atom_cell`): a node's atom is the cell of its
//! position.

use margen_rsp::{length_point, region_depth, RspPoint, RspRegion};
use margen_rsp_generation::atom_cell;
use mythic_dice::Dice;

use crate::model::{RequirementsConfig, RoomId};
use crate::route::{route_of, Route};
use crate::statements::View;

/// Which site a planned door belongs to: a room, a waypoint of the route, or the i-th corridor
/// atom of leg `leg`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SiteRef {
	Room(RoomId),
	Waypoint(usize),
	Corridor(usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlannedDoor {
	pub owners: (SiteRef, SiteRef),
	pub start: RspPoint,
	pub end: RspPoint,
}

/// A connection's passage, decided from its route alone: its waypoints, and per leg (room or
/// waypoint to the next) either a direct door, when the leg is short, or corridor atoms along it
/// with a door at every joint. Doors run from the first room to the
/// second.
#[derive(Clone, Debug, PartialEq)]
pub struct PassagePlan {
	pub rooms: (RoomId, RoomId),
	pub waypoints: Vec<RspPoint>,
	/// Corridor atom sites per leg (empty: a direct door).
	pub legs: Vec<Vec<RspPoint>>,
	pub doors: Vec<PlannedDoor>,
}

pub fn passage_plan(route: &Route, point_a: RspPoint, point_b: RspPoint, config: &RequirementsConfig) -> PassagePlan {
	let (a, b) = route.rooms;
	let mut stops: Vec<(SiteRef, RspPoint)> = vec![(SiteRef::Room(a), point_a)];
	stops.extend(route.waypoints.iter().enumerate().map(|(i, w)| (SiteRef::Waypoint(i), *w)));
	stops.push((SiteRef::Room(b), point_b));
	let mut legs = Vec::new();
	let mut doors = Vec::new();
	for (leg, pair) in stops.windows(2).enumerate() {
		let (corridor, leg_doors) = leg_plan(leg, pair[0], pair[1], config);
		legs.push(corridor);
		doors.extend(leg_doors);
	}
	PassagePlan { rooms: route.rooms, waypoints: route.waypoints.clone(), legs, doors }
}

/// One leg between two nodes. Corridor atoms keep the minimum distance from both nodes, as a
/// neighbouring node would, so each node's atom reaches about half the minimum distance toward
/// every leg it has, and its doors fit side by side. A leg shorter than twice the minimum
/// distance has no room for one: a direct door between its nodes. A longer leg has corridor
/// atoms from the minimum distance off one node to the minimum distance off the other, at most an
/// atom spacing apart. Doors lie on the bisector of every consecutive pair of sites.
fn leg_plan(leg: usize, (owner_a, a): (SiteRef, RspPoint), (owner_b, b): (SiteRef, RspPoint), config: &RequirementsConfig) -> (Vec<RspPoint>, Vec<PlannedDoor>) {
	let delta = b - a;
	let d = length_point(delta).max(1e-12);
	let unit = delta * (1.0 / d);
	let across = RspPoint::new(-unit.y, unit.x) * (config.door_span / 2.0);
	let stretch = d - 2.0 * config.min_distance;
	let corridor: Vec<RspPoint> = if stretch < -1e-9 {
		Vec::new()
	} else if stretch < 1e-9 {
		vec![a + unit * (0.5 * d)]
	} else {
		let intervals = (stretch / config.atom_spacing).ceil() as usize;
		let step = stretch / intervals as f64;
		(0..=intervals).map(|i| a + unit * (config.min_distance + step * i as f64)).collect()
	};
	let mut sites: Vec<(SiteRef, RspPoint)> = vec![(owner_a, a)];
	sites.extend(corridor.iter().enumerate().map(|(i, p)| (SiteRef::Corridor(leg, i), *p)));
	sites.push((owner_b, b));
	let doors = sites
		.windows(2)
		.map(|w| {
			let at = (w[0].1 + w[1].1) * 0.5;
			PlannedDoor { owners: (w[0].0, w[1].0), start: at - across, end: at + across }
		})
		.collect();
	(corridor, doors)
}

/// Whether `other` would cut a locked door edge `(start, end)` of the atom with site `owner`:
/// it would be nearer to either end than the owner is. Distance to a point is convex along the
/// edge, and the owner's cell is where it is nearest, so the two ends decide it.
pub fn cuts_segment(other: RspPoint, owner: RspPoint, start: RspPoint, end: RspPoint) -> bool {
	let tolerance = 1e-9 * (1.0 + length_point(start).max(length_point(end)));
	length_point(start - other) < length_point(start - owner) - tolerance || length_point(end - other) < length_point(end - owner) - tolerance
}

/// Whether the passages of these rooms can all be realized: no site (room, waypoint or corridor
/// atom) cuts another's locked door edge, so every door stays on the wall between its two atoms.
/// The one congruency check atoms add: doors must fit.
pub fn realization_fits(rooms: &[(RoomId, RspPoint)], view: &View, config: &RequirementsConfig) -> bool {
	let point = |id: RoomId| rooms.iter().find(|(r, _)| *r == id).map(|(_, p)| *p);
	let mut sites: Vec<RspPoint> = rooms.iter().map(|(_, p)| *p).collect();
	let room_index = |id: RoomId| rooms.iter().position(|(r, _)| *r == id).unwrap();
	let mut doors: Vec<(usize, usize, RspPoint, RspPoint)> = Vec::new();
	for (a, b) in view.connections.keys() {
		let (Some(point_a), Some(point_b)) = (point(*a), point(*b)) else {
			continue;
		};
		let plan = passage_plan(&route_of(*a, point_a, *b, point_b, view, config), point_a, point_b, config);
		let waypoint_base = sites.len();
		sites.extend(plan.waypoints.iter().copied());
		let mut leg_base = Vec::new();
		for corridor in &plan.legs {
			leg_base.push(sites.len());
			sites.extend(corridor.iter().copied());
		}
		let index = |site: SiteRef| match site {
			SiteRef::Room(r) => room_index(r),
			SiteRef::Waypoint(i) => waypoint_base + i,
			SiteRef::Corridor(leg, i) => leg_base[leg] + i,
		};
		for door in &plan.doors {
			doors.push((index(door.owners.0), index(door.owners.1), door.start, door.end));
		}
	}
	doors.iter().all(|(p, q, start, end)| sites.iter().enumerate().all(|(s, site)| s == *p || s == *q || !cuts_segment(*site, sites[*p], *start, *end)))
}

/// Space sites (Bridson Poisson fill at `atom_spacing`, then Lloyd rounds). A space site keeps
/// a spacing off every other site and never cuts a locked door edge; a Lloyd move that would
/// break that is not taken. Provisional (inventoried in `docs/fallbacks.md`).
pub fn fill_space(world: &RspRegion, sites: &[RspPoint], doors: &[(RspPoint, RspPoint, RspPoint)], config: &RequirementsConfig, dice: &mut Dice) -> Vec<RspPoint> {
	let spacing = config.atom_spacing;
	let clear = |p: RspPoint, depth: f64| {
		region_depth(world, p) >= depth
			&& sites.iter().all(|s| length_point(p - *s) >= spacing)
			&& doors.iter().all(|(owner, start, end)| !cuts_segment(p, *owner, *start, *end))
	};
	let mut sources: Vec<RspPoint> = sites.to_vec();
	let mut points: Vec<RspPoint> = Vec::new();
	let mut active: Vec<usize> = (0..sources.len()).collect();
	while !active.is_empty() {
		let pick = (dice.get_int(active.len() as i32 - 1).max(0) as usize).min(active.len() - 1);
		let center = sources[active[pick]];
		let mut placed = false;
		for _ in 0..24 {
			let angle = dice.get_float(std::f32::consts::TAU) as f64;
			let distance = spacing * (1.0 + dice.get_float(1.0) as f64);
			let candidate = center + RspPoint::new(angle.cos(), angle.sin()) * distance;
			if clear(candidate, 0.3 * spacing) && points.iter().all(|p| length_point(*p - candidate) >= spacing) {
				points.push(candidate);
				sources.push(candidate);
				active.push(sources.len() - 1);
				placed = true;
				break;
			}
		}
		if !placed {
			active.swap_remove(pick);
		}
	}
	for _ in 0..config.relax_rounds {
		for k in 0..points.len() {
			let all: Vec<RspPoint> = sites.iter().chain(points.iter()).copied().collect();
			if let Some(c) = centroid(&atom_cell(world, &all, sites.len() + k).0) {
				let others_clear = points.iter().enumerate().all(|(j, p)| j == k || length_point(*p - c) >= 0.5 * spacing);
				if clear(c, 0.0) && others_clear {
					points[k] = c;
				}
			}
		}
	}
	points
}

pub fn centroid(region: &RspRegion) -> Option<RspPoint> {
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

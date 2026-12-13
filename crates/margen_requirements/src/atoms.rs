//! Atoms: passages planned as locked door edges, the door-fit check, and the space fill.

use margen_rsp::{length_point, region_depth, RspPoint, RspRegion};
use mythic_dice::Dice;

use crate::statements::View;
use crate::model::{RequirementsConfig, Room, RoomId, Site};
use crate::route::{route_of, Route};
use crate::power::{cell, centroid, cuts_segment};

/// Which disc a planned door belongs to: a room, a waypoint of the route, or the i-th corridor
/// disc of leg `leg`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DiscRef {
	Room(RoomId),
	Waypoint(usize),
	Corridor(usize, usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlannedDoor {
	pub owners: (DiscRef, DiscRef),
	pub start: RspPoint,
	pub end: RspPoint,
}

/// A connection's passage, decided from its route alone: its waypoints, and per leg (room or
/// waypoint to the next) either a direct door, when the gap is under `pathway_min_gap`, or a
/// corridor of touching discs (one pathway atom each) with a door at every joint. Doors run from
/// the first room to the second.
#[derive(Clone, Debug, PartialEq)]
pub struct PassagePlan {
	pub rooms: (RoomId, RoomId),
	pub waypoints: Vec<Site>,
	/// Corridor discs per leg (empty: a direct door).
	pub legs: Vec<Vec<Site>>,
	pub doors: Vec<PlannedDoor>,
}

pub fn passage_plan(route: &Route, room_a: Room, room_b: Room, config: &RequirementsConfig) -> PassagePlan {
	let (a, b) = route.rooms;
	let mut stops: Vec<(DiscRef, Site)> = vec![(DiscRef::Room(a), Site { center: room_a.center, radius: room_a.radius })];
	stops.extend(route.waypoints.iter().enumerate().map(|(i, w)| (DiscRef::Waypoint(i), *w)));
	stops.push((DiscRef::Room(b), Site { center: room_b.center, radius: room_b.radius }));
	let mut legs = Vec::new();
	let mut doors = Vec::new();
	for (leg, pair) in stops.windows(2).enumerate() {
		let (corridor, leg_doors) = leg_plan(leg, pair[0], pair[1], config);
		legs.push(corridor);
		doors.extend(leg_doors);
	}
	PassagePlan { rooms: route.rooms, waypoints: route.waypoints.clone(), legs, doors }
}

/// One leg between two discs: a direct door on their dividing line when the gap is narrow, else
/// a corridor of touching discs with a door at every joint.
fn leg_plan(leg: usize, (owner_a, a): (DiscRef, Site), (owner_b, b): (DiscRef, Site), config: &RequirementsConfig) -> (Vec<Site>, Vec<PlannedDoor>) {
	let delta = b.center - a.center;
	let d = length_point(delta).max(1e-12);
	let unit = delta * (1.0 / d);
	let across = RspPoint::new(-unit.y, unit.x) * (config.door_span / 2.0);
	let door = |owners, at: RspPoint| PlannedDoor { owners, start: at - across, end: at + across };
	let gap = d - a.radius - b.radius;
	if gap < config.pathway_min_gap {
		// The discs' dividing line crosses the line between their centres here.
		let x = (d * d + a.radius * a.radius - b.radius * b.radius) / (2.0 * d);
		return (Vec::new(), vec![door((owner_a, owner_b), a.center + unit * x)]);
	}
	let count = ((gap / config.atom_spacing).ceil() as usize).max(1);
	let step = gap / count as f64;
	let edge = a.center + unit * a.radius;
	let corridor: Vec<Site> = (0..count).map(|i| Site { center: edge + unit * (step * (i as f64 + 0.5)), radius: step / 2.0 }).collect();
	let mut doors = vec![door((owner_a, DiscRef::Corridor(leg, 0)), edge)];
	for i in 1..count {
		doors.push(door((DiscRef::Corridor(leg, i - 1), DiscRef::Corridor(leg, i)), edge + unit * (step * i as f64)));
	}
	doors.push(door((DiscRef::Corridor(leg, count - 1), owner_b), edge + unit * gap));
	(corridor, doors)
}

/// Whether the passages of these rooms can all be realized: no two discs (rooms, waypoints and
/// corridor discs) overlap, so each stays inside its atom, and no disc cuts another's locked door
/// edge. The one congruency check atoms add: doors must fit.
pub fn realization_fits(rooms: &[(RoomId, Room)], view: &View, config: &RequirementsConfig) -> bool {
	let room = |id: RoomId| rooms.iter().find(|(r, _)| *r == id).map(|(_, room)| *room);
	let mut sites: Vec<Site> = rooms.iter().map(|(_, r)| Site { center: r.center, radius: r.radius }).collect();
	let room_index = |id: RoomId| rooms.iter().position(|(r, _)| *r == id).unwrap();
	let mut doors: Vec<(usize, usize, RspPoint, RspPoint)> = Vec::new();
	for (a, b) in view.connections.keys() {
		let (Some(room_a), Some(room_b)) = (room(*a), room(*b)) else {
			continue;
		};
		let plan = passage_plan(&route_of(*a, room_a, *b, room_b, view, config), room_a, room_b, config);
		let waypoint_base = sites.len();
		sites.extend(plan.waypoints.iter().copied());
		let mut leg_base = Vec::new();
		for corridor in &plan.legs {
			leg_base.push(sites.len());
			sites.extend(corridor.iter().copied());
		}
		let index = |disc: DiscRef| match disc {
			DiscRef::Room(r) => room_index(r),
			DiscRef::Waypoint(i) => waypoint_base + i,
			DiscRef::Corridor(leg, i) => leg_base[leg] + i,
		};
		for door in &plan.doors {
			doors.push((index(door.owners.0), index(door.owners.1), door.start, door.end));
		}
	}
	for i in 0..sites.len() {
		for j in i + 1..sites.len() {
			if length_point(sites[i].center - sites[j].center) < sites[i].radius + sites[j].radius - 1e-6 {
				return false;
			}
		}
	}
	doors.iter().all(|(p, q, start, end)| sites.iter().enumerate().all(|(s, site)| s == *p || s == *q || !cuts_segment(*site, sites[*p], *start, *end)))
}

/// Space sites (Bridson Poisson fill at `atom_spacing`, then Lloyd rounds). A space site keeps
/// half a spacing off every disc and never cuts a locked door edge; a Lloyd move that would break
/// that is not taken. Provisional (inventoried in `docs/fallbacks.md`).
pub fn fill_space(world: &RspRegion, discs: &[Site], doors: &[(Site, RspPoint, RspPoint)], config: &RequirementsConfig, dice: &mut Dice) -> Vec<RspPoint> {
	let spacing = config.atom_spacing;
	let clear = |p: RspPoint, depth: f64| {
		region_depth(world, p) >= depth
			&& discs.iter().all(|d| length_point(p - d.center) >= d.radius + 0.5 * spacing)
			&& doors.iter().all(|(owner, start, end)| !cuts_segment(Site { center: p, radius: 0.0 }, *owner, *start, *end))
	};
	// Sources: discs (from their edge outward) and space sites.
	let mut sources: Vec<(RspPoint, f64)> = discs.iter().map(|d| (d.center, d.radius + 0.5 * spacing)).collect();
	let mut points: Vec<RspPoint> = Vec::new();
	let mut active: Vec<usize> = (0..sources.len()).collect();
	while !active.is_empty() {
		let pick = (dice.get_int(active.len() as i32 - 1).max(0) as usize).min(active.len() - 1);
		let (center, inner) = sources[active[pick]];
		let mut placed = false;
		for _ in 0..24 {
			let angle = dice.get_float(std::f32::consts::TAU) as f64;
			let distance = inner + spacing * dice.get_float(1.0) as f64;
			let candidate = center + RspPoint::new(angle.cos(), angle.sin()) * distance;
			if clear(candidate, 0.3 * spacing) && points.iter().all(|p| length_point(*p - candidate) >= spacing) {
				points.push(candidate);
				sources.push((candidate, spacing));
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
		let sites: Vec<Site> = discs.iter().copied().chain(points.iter().map(|p| Site { center: *p, radius: 0.0 })).collect();
		for (k, point) in points.iter_mut().enumerate() {
			if let Some(c) = centroid(&cell(world, &sites, discs.len() + k)) {
				if clear(c, 0.0) {
					*point = c;
				}
			}
		}
	}
	points
}

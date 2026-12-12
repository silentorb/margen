//! Atoms: passages planned as locked door edges, the door-fit check, and the space fill.

use margen_rsp::{length_point, region_depth, RspPoint, RspRegion};
use mythic_dice::Dice;

use crate::model::{RequirementsConfig, Room, RoomId, Site};
use crate::power::{cell, centroid, cuts_segment};

/// Which disc a planned door belongs to: a room, or the n-th disc of the passage's corridor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DiscRef {
	Room(RoomId),
	Corridor(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlannedDoor {
	pub owners: (DiscRef, DiscRef),
	pub start: RspPoint,
	pub end: RspPoint,
}

/// A connection's passage, decided from its two rooms alone: a direct door when the gap is under
/// `pathway_min_gap`, else a corridor of touching discs (one pathway atom each) with a door at
/// every joint.
#[derive(Clone, Debug, PartialEq)]
pub struct PassagePlan {
	pub rooms: (RoomId, RoomId),
	pub corridor: Vec<Site>,
	pub doors: Vec<PlannedDoor>,
}

pub fn passage_plan(a: RoomId, room_a: Room, b: RoomId, room_b: Room, config: &RequirementsConfig) -> PassagePlan {
	let delta = room_b.center - room_a.center;
	let d = length_point(delta).max(1e-12);
	let unit = delta * (1.0 / d);
	let across = RspPoint::new(-unit.y, unit.x) * (config.door_span / 2.0);
	let door = |owners, at: RspPoint| PlannedDoor { owners, start: at - across, end: at + across };
	let gap = d - room_a.radius - room_b.radius;
	if gap < config.pathway_min_gap {
		// The rooms' dividing line crosses the line between their centres here.
		let x = (d * d + room_a.radius * room_a.radius - room_b.radius * room_b.radius) / (2.0 * d);
		return PassagePlan { rooms: (a, b), corridor: Vec::new(), doors: vec![door((DiscRef::Room(a), DiscRef::Room(b)), room_a.center + unit * x)] };
	}
	let count = ((gap / config.atom_spacing).ceil() as usize).max(1);
	let step = gap / count as f64;
	let edge = room_a.center + unit * room_a.radius;
	let corridor: Vec<Site> = (0..count).map(|i| Site { center: edge + unit * (step * (i as f64 + 0.5)), radius: step / 2.0 }).collect();
	let mut doors = vec![door((DiscRef::Room(a), DiscRef::Corridor(0)), edge)];
	for i in 1..count {
		doors.push(door((DiscRef::Corridor(i - 1), DiscRef::Corridor(i)), edge + unit * (step * i as f64)));
	}
	doors.push(door((DiscRef::Corridor(count - 1), DiscRef::Room(b)), edge + unit * gap));
	PassagePlan { rooms: (a, b), corridor, doors }
}

/// Whether the passages of these rooms can all be realized: no two discs (rooms and corridor
/// discs) overlap, so each stays inside its atom, and no disc cuts another's locked door edge.
/// The one congruency check atoms add: doors must fit.
pub fn realization_fits(rooms: &[(RoomId, Room)], connections: &[(RoomId, RoomId)], config: &RequirementsConfig) -> bool {
	let room = |id: RoomId| rooms.iter().find(|(r, _)| *r == id).map(|(_, room)| *room);
	let mut sites: Vec<Site> = rooms.iter().map(|(_, r)| Site { center: r.center, radius: r.radius }).collect();
	let room_index = |id: RoomId| rooms.iter().position(|(r, _)| *r == id).unwrap();
	let mut doors: Vec<(usize, usize, RspPoint, RspPoint)> = Vec::new();
	for (a, b) in connections {
		let (Some(room_a), Some(room_b)) = (room(*a), room(*b)) else {
			continue;
		};
		let plan = passage_plan(*a, room_a, *b, room_b, config);
		let base = sites.len();
		sites.extend(plan.corridor.iter().copied());
		let index = |disc: DiscRef| match disc {
			DiscRef::Room(r) => room_index(r),
			DiscRef::Corridor(i) => base + i,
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

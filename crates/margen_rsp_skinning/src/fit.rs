//! Fit room and pathway footprints into a scaled RSP partition with margins.
//!
//! At a fixed scale the construction is deterministic and either yields every footprint
//! or names the first margin requirement it cannot meet ([`RspSkinBlocker`]). Every
//! requirement is eventually met as the scale grows (`docs/rsp-skinning.md`), so
//! [`fit_floor_plan`] doubles the scale until one fits, then bisects toward the smallest
//! fitting scale. Only scales whose construction succeeded are ever returned.

use std::collections::BTreeMap;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

use margen_rsp::{
	cross_point, dot_point, inscribed_circle, length_point, RspCell, RspLayer, RspNodeId, RspPoint,
};

use crate::walls::{
	insert_boundary_vertex, shared_wall, slot_interval, snap_to_vertex, wall_param, wall_point,
};
use crate::{
	RspComposite, RspFloorPiece, RspFloorPlan, RspLink, RspPieceKind, RspRoom, RspSkinBlocker,
	RspSkinConfig, RspSkinError, MAX_SKIN_SCALE,
};

/// Bisection steps after the doubling search has bracketed the smallest fitting scale.
const BISECTION_STEPS: u32 = 8;

/// Relative tolerance (fraction of the layout diagonal) for on-wall tests.
const RELATIVE_EPS: f64 = 1e-9;

/// Smallest scale `s ≥ 1` (up to bisection precision) at which every footprint fits, with
/// close rooms merged into composites.
///
/// Node points are first moved to the centres of their cells' largest inscribed circles
/// ([`center_rooms`]), which gives every room the most space its cell allows.
///
/// Composites take two fits. The first gives every constraint a plain pathway. Each cell
/// pair whose room circles are then at most `composite_threshold` apart is merged
/// ([`composite_links`]), and the layer is fitted again with those pathways widened into
/// necks. The second fit can only need a larger scale, so merged pairs may end up a little
/// farther apart than the threshold; they stay merged.
pub fn fit_floor_plan(
	layer: &RspLayer,
	config: &RspSkinConfig,
) -> Result<RspFloorPlan, RspSkinError> {
	let centered = center_rooms(layer)?;
	let plain = vec![RspLink::Pathway; layer.graph.constraints.len()];
	let first = fit_floor_plan_with(&centered, config, &plain)?;
	let links = composite_links(&first, config);
	if links == plain {
		return Ok(first);
	}
	fit_floor_plan_with(&centered, config, &links)
}

/// How each constraint is realised when the rooms of `plan` are measured against
/// `config.composite_threshold`.
///
/// For every merged cell pair the lowest constraint becomes a [`RspLink::Neck`] of width
/// `max(pathway_width, composite_width_ratio · 2·min(r_a, r_b))` (rolled radii); any other
/// constraint between the same pair is [`RspLink::Absorbed`] by it.
pub fn composite_links(plan: &RspFloorPlan, config: &RspSkinConfig) -> Vec<RspLink> {
	let constraints = &plan.layer.graph.constraints;
	let mut links = vec![RspLink::Pathway; constraints.len()];
	let threshold = f64::from(config.composite_threshold);
	if !(threshold > 0.0) {
		return links;
	}
	let rooms: BTreeMap<RspNodeId, &RspRoom> = plan.rooms.iter().map(|r| (r.node, r)).collect();
	let ratio = f64::from(config.composite_width_ratio);
	let width = f64::from(config.pathway_width);
	let mut seen: BTreeMap<(RspNodeId, RspNodeId), usize> = BTreeMap::new();
	for (index, c) in constraints.iter().enumerate() {
		let key = (c.subject.min(c.reference), c.subject.max(c.reference));
		if let Some(neck) = seen.get(&key) {
			if matches!(links[*neck], RspLink::Neck { .. }) {
				links[index] = RspLink::Absorbed;
			}
			continue;
		}
		seen.insert(key, index);
		let (Some(a), Some(b)) = (rooms.get(&key.0), rooms.get(&key.1)) else {
			continue;
		};
		let gap = length_point(a.center - b.center) - a.radius - b.radius;
		if gap <= threshold {
			let rolled = |node: RspNodeId| plan.layer.radii.get(&node).copied().unwrap_or(0.0);
			let smaller = rolled(key.0).min(rolled(key.1));
			links[index] = RspLink::Neck {
				width: width.max(ratio * 2.0 * smaller),
			};
		}
	}
	links
}

/// [`fit_floor_plan`] for fixed `links` on an already centred layer: the smallest fitting
/// scale `s ≥ 1`.
pub fn fit_floor_plan_with(
	layer: &RspLayer,
	config: &RspSkinConfig,
	links: &[RspLink],
) -> Result<RspFloorPlan, RspSkinError> {
	let fit = |scale: f64| fit_floor_plan_at_scale(layer, config, links, scale);
	let mut blocker = match fit(1.0)? {
		Ok(plan) => return Ok(plan),
		Err(blocker) => blocker,
	};
	let mut low = 1.0;
	let mut high = 2.0;
	let mut best = loop {
		if high > MAX_SKIN_SCALE {
			return Err(RspSkinError::ScaleLimit { blocker });
		}
		match fit(high)? {
			Ok(plan) => break plan,
			Err(next) => {
				blocker = next;
				low = high;
				high *= 2.0;
			}
		}
	};
	for _ in 0..BISECTION_STEPS {
		let mid = 0.5 * (low + high);
		match fit(mid)? {
			Ok(plan) => {
				best = plan;
				high = mid;
			}
			Err(_) => low = mid,
		}
	}
	Ok(best)
}

/// Move every node point to the centre of the largest circle inscribed in its cell.
///
/// That centre is strictly inside the convex cell (its radius is positive), so the
/// partition invariants still hold and the edge drawings stay overlap-free.
pub fn center_rooms(layer: &RspLayer) -> Result<RspLayer, RspSkinError> {
	let mut centered = layer.clone();
	for (id, cell) in &layer.partition.cells {
		let point = centered
			.partition
			.points
			.get_mut(id)
			.ok_or(RspSkinError::MissingGeometry(*id))?;
		if let Some((center, _)) = inscribed_circle(cell) {
			*point = center;
		}
	}
	Ok(centered)
}

/// One door: the middle `width` of a constraint's slot on its shared wall.
#[derive(Clone, Copy)]
struct Door {
	center: RspPoint,
	ends: [RspPoint; 2],
	width: f64,
}

/// A pathway (or neck) leaving a room, seen from the room centre.
struct Exit {
	constraint: usize,
	door: Door,
	neck: bool,
	/// Direction of the door centre.
	theta: f64,
	/// Angular extent of the door (`lo ≤ theta ≤ hi`, unwrapped around `theta`).
	lo: f64,
	hi: f64,
}

/// Build footprints at `scale`. The outer error is scale-independent; the inner one names
/// the margin that fails at this scale.
///
/// `links` (parallel to the constraints) says how each constraint is realised; its widths
/// are in layout units like the config. Room radii come from `layer.radii` and, unlike the
/// partition, are not scaled.
pub fn fit_floor_plan_at_scale(
	layer: &RspLayer,
	config: &RspSkinConfig,
	links: &[RspLink],
	scale: f64,
) -> Result<Result<RspFloorPlan, RspSkinBlocker>, RspSkinError> {
	assert_eq!(links.len(), layer.graph.constraints.len(), "one link per constraint");
	for id in layer.graph.nodes.keys() {
		if !layer.partition.cells.contains_key(id) || !layer.partition.points.contains_key(id) {
			return Err(RspSkinError::MissingGeometry(*id));
		}
		if !layer.radii.contains_key(id) {
			return Err(RspSkinError::MissingRadius(*id));
		}
	}
	let mut scaled = scale_layer(layer, scale);
	let eps = tolerance(&scaled);
	let gap = f64::from(config.gap);
	let widths: Vec<Option<f64>> = links
		.iter()
		.map(|link| link.width(config.pathway_width))
		.collect();

	let doors = match place_doors(&scaled, &widths, gap)? {
		Ok(doors) => doors,
		Err(blocker) => return Ok(Err(blocker)),
	};
	let mut doors = doors;
	for (index, door) in doors.iter_mut().enumerate() {
		let Some(door) = door else {
			continue;
		};
		let constraint = scaled.graph.constraints[index];
		let cells = &scaled.partition.cells;
		door.center = snap_to_vertex(
			[&cells[&constraint.subject], &cells[&constraint.reference]],
			door.center,
			eps,
		);
		for node in [constraint.subject, constraint.reference] {
			let cell = scaled
				.partition
				.cells
				.get_mut(&node)
				.expect("cell presence checked above");
			if !insert_boundary_vertex(cell, door.center, eps) {
				return Err(RspSkinError::NoSharedWall { constraint: index });
			}
		}
		scaled.partition.doorways[index] = door.center;
	}

	let mut exits: BTreeMap<RspNodeId, Vec<Exit>> =
		scaled.graph.nodes.keys().map(|id| (*id, Vec::new())).collect();
	for (index, constraint) in scaled.graph.constraints.iter().enumerate() {
		let Some(door) = doors[index] else {
			continue;
		};
		let neck = matches!(links[index], RspLink::Neck { .. });
		for node in [constraint.subject, constraint.reference] {
			let center = scaled.partition.points[&node];
			exits
				.get_mut(&node)
				.expect("every constraint endpoint is a node")
				.push(exit_from(center, index, door, neck));
		}
	}

	let mut rooms = Vec::new();
	let mut pieces = Vec::new();
	for (node, mut node_exits) in exits {
		let center = scaled.partition.points[&node];
		let cell = &scaled.partition.cells[&node];
		let rolled = scaled.radii[&node];
		node_exits.sort_by(|a, b| a.theta.total_cmp(&b.theta).then(a.constraint.cmp(&b.constraint)));
		match fit_room(node, center, cell, rolled, &node_exits, config) {
			Ok((room, room_piece, pathway_pieces)) => {
				rooms.push(room);
				pieces.push(room_piece);
				pieces.extend(pathway_pieces);
			}
			Err(blocker) => return Ok(Err(blocker)),
		}
	}

	let composites = assign_groups(&scaled, links, &mut pieces);
	Ok(Ok(RspFloorPlan {
		layer: scaled,
		scale,
		rooms,
		pieces,
		composites,
	}))
}

/// Union the endpoints of every neck, set each piece's `group` to the composite of the
/// room it belongs to (lowest node id), and list the composites of two or more rooms.
fn assign_groups(
	layer: &RspLayer,
	links: &[RspLink],
	pieces: &mut [RspFloorPiece],
) -> Vec<RspComposite> {
	let mut parent: BTreeMap<RspNodeId, RspNodeId> =
		layer.graph.nodes.keys().map(|id| (*id, *id)).collect();
	fn find(parent: &mut BTreeMap<RspNodeId, RspNodeId>, id: RspNodeId) -> RspNodeId {
		let mut root = id;
		while parent[&root] != root {
			root = parent[&root];
		}
		let mut walk = id;
		while parent[&walk] != root {
			let next = parent[&walk];
			parent.insert(walk, root);
			walk = next;
		}
		root
	}
	for (c, link) in layer.graph.constraints.iter().zip(links) {
		if matches!(link, RspLink::Neck { .. }) {
			let a = find(&mut parent, c.subject);
			let b = find(&mut parent, c.reference);
			// The lowest id is the root, so it names the composite.
			parent.insert(a.max(b), a.min(b));
		}
	}
	let mut composites: BTreeMap<RspNodeId, RspComposite> = BTreeMap::new();
	for id in layer.graph.nodes.keys().copied().collect::<Vec<_>>() {
		let root = find(&mut parent, id);
		composites
			.entry(root)
			.or_insert_with(|| RspComposite {
				id: root,
				nodes: Vec::new(),
				constraints: Vec::new(),
			})
			.nodes
			.push(id);
	}
	for (index, (c, link)) in layer.graph.constraints.iter().zip(links).enumerate() {
		if !matches!(link, RspLink::Pathway) {
			let root = find(&mut parent, c.subject);
			composites
				.get_mut(&root)
				.expect("every root is listed")
				.constraints
				.push(index);
		}
	}
	for piece in pieces.iter_mut() {
		let node = match piece.kind {
			RspPieceKind::Room(node) => node,
			RspPieceKind::Pathway { node, .. } | RspPieceKind::Neck { node, .. } => node,
		};
		piece.group = find(&mut parent, node);
	}
	composites
		.into_values()
		.filter(|composite| composite.nodes.len() > 1)
		.collect()
}

/// Door for every realised constraint (`widths[i]` is `None` when absorbed): shared walls
/// split into equal slots per cell pair, each door the middle `widths[i]` of its slot.
fn place_doors(
	layer: &RspLayer,
	widths: &[Option<f64>],
	gap: f64,
) -> Result<Result<Vec<Option<Door>>, RspSkinBlocker>, RspSkinError> {
	let constraints = &layer.graph.constraints;
	let mut pairs: BTreeMap<(RspNodeId, RspNodeId), Vec<usize>> = BTreeMap::new();
	for (index, c) in constraints.iter().enumerate() {
		if widths[index].is_none() {
			continue;
		}
		let key = (c.subject.min(c.reference), c.subject.max(c.reference));
		pairs.entry(key).or_default().push(index);
	}

	let mut doors: Vec<Option<Door>> = vec![None; constraints.len()];
	for ((a, b), mut members) in pairs {
		let first = members[0];
		let wall = shared_wall(
			&layer.partition.cells[&a],
			&layer.partition.cells[&b],
			layer.partition.doorways[first],
		)
		.ok_or(RspSkinError::NoSharedWall { constraint: first })?;
		members.sort_by(|x, y| {
			let tx = wall_param(&wall, layer.partition.doorways[*x]);
			let ty = wall_param(&wall, layer.partition.doorways[*y]);
			tx.total_cmp(&ty).then(x.cmp(y))
		});
		for (rank, index) in members.iter().enumerate() {
			let width = widths[*index].expect("only realised constraints get slots");
			let (start, end) = slot_interval(&wall, rank, members.len());
			if end - start < width + 2.0 * gap {
				return Ok(Err(RspSkinBlocker::SlotTooShort { constraint: *index }));
			}
			let mid = 0.5 * (start + end);
			doors[*index] = Some(Door {
				width,
				center: wall_point(&wall, mid),
				ends: [
					wall_point(&wall, mid - 0.5 * width),
					wall_point(&wall, mid + 0.5 * width),
				],
			});
		}
	}
	Ok(Ok(doors))
}

fn exit_from(center: RspPoint, constraint: usize, door: Door, neck: bool) -> Exit {
	let theta = direction_angle(door.center - center);
	let offsets = door
		.ends
		.map(|end| wrap_to_pi(direction_angle(end - center) - theta));
	Exit {
		constraint,
		door,
		neck,
		theta,
		lo: theta + offsets[0].min(offsets[1]),
		hi: theta + offsets[0].max(offsets[1]),
	}
}

/// Room circle, room polygon and the half-pathways leaving it, or the failing margin.
///
/// The radius is the rolled radius, grown where the exits need a larger circle for their
/// sides and shrunk where the cell cannot hold it with `gap` to spare:
/// `R = max(R_req, min(rolled, d − gap))`. Only `R_req` itself must fit the cell.
fn fit_room(
	node: RspNodeId,
	center: RspPoint,
	cell: &RspCell,
	rolled: f64,
	exits: &[Exit],
	config: &RspSkinConfig,
) -> Result<(RspRoom, RspFloorPiece, Vec<RspFloorPiece>), RspSkinBlocker> {
	let gap = f64::from(config.gap);
	let angular_gap = f64::from(config.angular_gap);
	let step = TAU / f64::from(config.target_sides.max(3));

	let sectors = exit_sectors(exits, angular_gap).ok_or(RspSkinBlocker::DoorsTooClose { node })?;

	// Smallest radius whose side of width `w_e` fits every exit's sector; a side of width
	// `w` needs a circle of radius above `w / 2`.
	let required = exits
		.iter()
		.zip(&sectors)
		.map(|(exit, (lo, hi))| 0.5 * exit.door.width / (0.5 * (hi - lo)).min(FRAC_PI_2).sin())
		.fold(0.51 * f64::from(config.pathway_width), f64::max);
	let available = boundary_distance(cell, center) - gap;
	let radius = required.max(rolled.min(available));
	if radius > available {
		return Err(RspSkinBlocker::RoomTooLarge { node });
	}

	let mut faces = Vec::with_capacity(exits.len());
	for (exit, (lo, hi)) in exits.iter().zip(&sectors) {
		let half_angle = (0.5 * exit.door.width / radius).asin();
		let phi = if lo + half_angle <= hi - half_angle {
			exit.theta.clamp(lo + half_angle, hi - half_angle)
		} else {
			0.5 * (lo + hi)
		};
		let normal = unit(phi);
		let apothem = radius * half_angle.cos();
		for end in exit.door.ends {
			if dot_point(end - center, normal) < apothem + gap {
				return Err(RspSkinBlocker::DoorBehindFace {
					node,
					constraint: exit.constraint,
				});
			}
		}
		let wedge = (phi + half_angle).max(exit.hi) - (phi - half_angle).min(exit.lo);
		if wedge >= PI {
			return Err(RspSkinBlocker::WedgeTooWide {
				node,
				constraint: exit.constraint,
			});
		}
		faces.push(Face { phi, half_angle });
	}

	let room = RspRoom {
		node,
		center,
		radius,
	};
	let (room_piece, face_points) = room_polygon(&room, &faces, step);
	let mut pathways = Vec::with_capacity(exits.len());
	for (exit, [minus, plus]) in exits.iter().zip(face_points) {
		let polygon = pathway_quad(plus, minus, exit.door.ends).ok_or(
			RspSkinBlocker::DoorBehindFace {
				node,
				constraint: exit.constraint,
			},
		)?;
		let constraint = exit.constraint;
		pathways.push(RspFloorPiece {
			kind: if exit.neck {
				RspPieceKind::Neck { constraint, node }
			} else {
				RspPieceKind::Pathway { constraint, node }
			},
			polygon,
			joins: vec![0, 2],
			group: node,
		});
	}
	Ok((room, room_piece, pathways))
}

/// A room side: the chord `phi ± half_angle` of the room circle.
#[derive(Clone, Copy, Debug)]
struct Face {
	phi: f64,
	half_angle: f64,
}

/// Angular sector `(lo, hi)` reserved for each exit (sorted by `theta`): the circle is cut
/// at the middle of every gap between consecutive doors, and `angular_gap / 2` is kept
/// free on each side of a cut. `None` when two doors are closer than `angular_gap`.
fn exit_sectors(exits: &[Exit], angular_gap: f64) -> Option<Vec<(f64, f64)>> {
	let n = exits.len();
	if n == 1 {
		let theta = exits[0].theta;
		return Some(vec![(theta - PI + 0.5 * angular_gap, theta + PI - 0.5 * angular_gap)]);
	}
	// cuts[i] lies between exit i and exit i + 1 (the last one wraps past 2π).
	let mut cuts = Vec::with_capacity(n);
	for i in 0..n {
		let start = exits[i].hi;
		let end = if i + 1 < n {
			exits[i + 1].lo
		} else {
			exits[0].lo + TAU
		};
		if end - start < angular_gap {
			return None;
		}
		cuts.push(0.5 * (start + end));
	}
	Some(
		(0..n)
			.map(|i| {
				let before = if i == 0 { cuts[n - 1] - TAU } else { cuts[i - 1] };
				(before + 0.5 * angular_gap, cuts[i] - 0.5 * angular_gap)
			})
			.collect(),
	)
}

/// Room outline on its circle: every face is the chord `phi ± half_angle` (exactly as wide
/// as its door, perpendicular to `phi`), and arc points fill the gaps at most `step`
/// apart. Returns the piece and each face's `[minus, plus]` endpoints.
fn room_polygon(
	room: &RspRoom,
	faces: &[Face],
	step: f64,
) -> (RspFloorPiece, Vec<[RspPoint; 2]>) {
	let on_circle = |angle: f64| room.center + unit(angle) * room.radius;
	let mut polygon = Vec::new();
	let mut joins = Vec::with_capacity(faces.len());
	let mut face_points = Vec::with_capacity(faces.len());
	if faces.is_empty() {
		let sides = (TAU / step).round() as usize;
		polygon.extend((0..sides).map(|k| on_circle(TAU * k as f64 / sides as f64)));
	}
	for (i, face) in faces.iter().enumerate() {
		let (phi, half_angle) = (face.phi, face.half_angle);
		let minus = on_circle(phi - half_angle);
		let plus = on_circle(phi + half_angle);
		joins.push(polygon.len());
		polygon.push(minus);
		polygon.push(plus);
		face_points.push([minus, plus]);

		let gap_start = phi + half_angle;
		let gap_end = if i + 1 < faces.len() {
			faces[i + 1].phi - faces[i + 1].half_angle
		} else {
			faces[0].phi - faces[0].half_angle + TAU
		};
		let span = gap_end - gap_start;
		let fill = ((span / step).ceil() as usize).saturating_sub(1);
		for k in 1..=fill {
			polygon.push(on_circle(gap_start + span * k as f64 / (fill + 1) as f64));
		}
	}
	(
		RspFloorPiece {
			kind: RspPieceKind::Room(room.node),
			polygon,
			joins,
			group: room.node,
		},
		face_points,
	)
}

/// Convex quad `plus → minus → door end → door end` (counter-clockwise), or `None` if the
/// four points are not in convex position.
fn pathway_quad(plus: RspPoint, minus: RspPoint, ends: [RspPoint; 2]) -> Option<Vec<RspPoint>> {
	for [first, second] in [[ends[0], ends[1]], [ends[1], ends[0]]] {
		let quad = vec![plus, minus, first, second];
		let convex = (0..4).all(|i| {
			let a = quad[i];
			let b = quad[(i + 1) % 4];
			let c = quad[(i + 2) % 4];
			cross_point(b - a, c - b) > 0.0
		});
		if convex {
			return Some(quad);
		}
	}
	None
}

/// Distance from an interior point to the nearest edge line of a convex cell.
fn boundary_distance(cell: &RspCell, p: RspPoint) -> f64 {
	let n = cell.vertices.len();
	let mut best = f64::INFINITY;
	for i in 0..n {
		let a = cell.vertices[i];
		let b = cell.vertices[(i + 1) % n];
		let edge = b - a;
		let len = length_point(edge);
		if len > 0.0 {
			best = best.min(cross_point(edge, p - a) / len);
		}
	}
	best
}

fn scale_layer(layer: &RspLayer, factor: f64) -> RspLayer {
	let mut scaled = layer.clone();
	for cell in scaled.partition.cells.values_mut() {
		for v in &mut cell.vertices {
			*v = *v * factor;
		}
	}
	for p in scaled.partition.points.values_mut() {
		*p = *p * factor;
	}
	for d in &mut scaled.partition.doorways {
		*d = *d * factor;
	}
	scaled
}

fn tolerance(layer: &RspLayer) -> f64 {
	let mut min = RspPoint::new(f64::INFINITY, f64::INFINITY);
	let mut max = RspPoint::new(f64::NEG_INFINITY, f64::NEG_INFINITY);
	for v in layer.partition.cells.values().flat_map(|c| &c.vertices) {
		min = RspPoint::new(min.x.min(v.x), min.y.min(v.y));
		max = RspPoint::new(max.x.max(v.x), max.y.max(v.y));
	}
	RELATIVE_EPS * length_point(max - min).max(1.0)
}

fn unit(angle: f64) -> RspPoint {
	RspPoint::new(angle.cos(), angle.sin())
}

fn direction_angle(v: RspPoint) -> f64 {
	v.y.atan2(v.x)
}

fn wrap_to_pi(angle: f64) -> f64 {
	let mut a = angle % TAU;
	if a > PI {
		a -= TAU;
	} else if a < -PI {
		a += TAU;
	}
	a
}

#[cfg(test)]
mod tests {
	use super::*;

	fn exit_at(theta: f64, half: f64) -> Exit {
		Exit {
			constraint: 0,
			door: Door {
				center: unit(theta),
				ends: [unit(theta - half), unit(theta + half)],
				width: 2.0 * half.sin(),
			},
			neck: false,
			theta,
			lo: theta - half,
			hi: theta + half,
		}
	}

	#[test]
	fn sectors_cut_mid_gap_and_keep_the_angular_gap() {
		let exits = [exit_at(0.0, 0.1), exit_at(1.0, 0.1)];
		let sectors = exit_sectors(&exits, 0.02).expect("fits");
		assert!((sectors[0].1 - (0.5 - 0.01)).abs() < 1e-12);
		assert!((sectors[1].0 - (0.5 + 0.01)).abs() < 1e-12);
		// Wrap-around cut sits opposite, halfway through the long gap.
		let wrap_cut = 0.5 * (1.1 + (TAU - 0.1));
		assert!((sectors[1].1 - (wrap_cut - 0.01)).abs() < 1e-12);
		assert!((sectors[0].0 - (wrap_cut - TAU + 0.01)).abs() < 1e-12);
	}

	#[test]
	fn overlapping_doors_have_no_sectors() {
		let exits = [exit_at(0.0, 0.1), exit_at(0.15, 0.1)];
		assert!(exit_sectors(&exits, 0.02).is_none());
	}

	#[test]
	fn narrow_sector_forces_a_larger_room() {
		let config = RspSkinConfig::default();
		let cell = RspCell {
			vertices: vec![
				RspPoint::new(-1000.0, -1000.0),
				RspPoint::new(1000.0, -1000.0),
				RspPoint::new(1000.0, 1000.0),
				RspPoint::new(-1000.0, 1000.0),
			],
		};
		let center = RspPoint::default();
		let far = |theta: f64| {
			let door_center = unit(theta) * 900.0;
			let along = unit(theta + FRAC_PI_2) * 12.0;
			exit_from(
				center,
				0,
				Door {
					center: door_center,
					ends: [door_center - along, door_center + along],
					width: 24.0,
				},
				false,
			)
		};
		let rolled = 30.0;
		let wide = [far(0.0), far(PI)];
		let (wide_room, _, _) =
			fit_room(RspNodeId(0), center, &cell, rolled, &wide, &config).expect("fits");
		// The middle exit's sector is squeezed by both neighbours.
		let narrow = [far(0.0), far(0.3), far(0.6)];
		let (narrow_room, _, _) =
			fit_room(RspNodeId(0), center, &cell, rolled, &narrow, &config).expect("fits");
		assert_eq!(wide_room.radius, rolled);
		assert!(narrow_room.radius > wide_room.radius);
		// A rolled radius the cell cannot hold shrinks to what the cell allows.
		let (big, _, _) = fit_room(RspNodeId(0), center, &cell, 5000.0, &[], &config).expect("fits");
		assert_eq!(big.radius, 1000.0 - f64::from(config.gap));
	}

	#[test]
	fn faces_take_their_own_door_width() {
		let room = RspRoom {
			node: RspNodeId(1),
			center: RspPoint::default(),
			radius: 30.0,
		};
		let widths = [24.0, 45.0];
		let faces: Vec<Face> = [0.5, 3.0]
			.iter()
			.zip(widths)
			.map(|(phi, w)| Face {
				phi: *phi,
				half_angle: (0.5 * w / room.radius).asin(),
			})
			.collect();
		let (_, points) = room_polygon(&room, &faces, TAU / 6.0);
		for ([minus, plus], w) in points.iter().zip(widths) {
			assert!((length_point(*plus - *minus) - w).abs() < 1e-9);
		}
	}

	#[test]
	fn faces_are_pathway_wide_and_perpendicular() {
		let room = RspRoom {
			node: RspNodeId(3),
			center: RspPoint::new(5.0, -2.0),
			radius: 20.0,
		};
		let width = 24.0;
		let half = (0.5 * width / room.radius).asin();
		let phis = [0.3, 2.0, 4.0];
		let faces: Vec<Face> = phis.iter().map(|phi| Face { phi: *phi, half_angle: half }).collect();
		let (piece, points) = room_polygon(&room, &faces, TAU / 6.0);
		for (phi, [minus, plus]) in phis.iter().zip(&points) {
			let chord = *plus - *minus;
			assert!((length_point(chord) - width).abs() < 1e-9);
			assert!(dot_point(chord, unit(*phi)).abs() < 1e-9);
		}
		for join in &piece.joins {
			let a = piece.polygon[*join];
			assert!(points.iter().any(|[minus, _]| *minus == a));
		}
	}

	#[test]
	fn isolated_room_is_a_regular_polygon() {
		let room = RspRoom {
			node: RspNodeId(0),
			center: RspPoint::default(),
			radius: 10.0,
		};
		let (piece, _) = room_polygon(&room, &[], TAU / 6.0);
		assert_eq!(piece.polygon.len(), 6);
		assert!(piece.joins.is_empty());
	}

	#[test]
	fn crowded_room_has_no_vertex_cap() {
		let room = RspRoom {
			node: RspNodeId(0),
			center: RspPoint::default(),
			radius: 100.0,
		};
		let half_angle = (12.0f64 / 100.0).asin();
		let faces: Vec<Face> = (0..7)
			.map(|k| Face {
				phi: TAU * k as f64 / 7.0,
				half_angle,
			})
			.collect();
		let (piece, _) = room_polygon(&room, &faces, TAU / 6.0);
		assert!(piece.polygon.len() > 8);
		assert_eq!(piece.joins.len(), 7);
	}

	#[test]
	fn pathway_quad_orders_door_ends() {
		let plus = RspPoint::new(1.0, 1.0);
		let minus = RspPoint::new(1.0, -1.0);
		for ends in [
			[RspPoint::new(5.0, -1.0), RspPoint::new(5.0, 1.0)],
			[RspPoint::new(5.0, 1.0), RspPoint::new(5.0, -1.0)],
		] {
			let quad = pathway_quad(plus, minus, ends).expect("convex");
			assert_eq!(quad[2], RspPoint::new(5.0, -1.0));
			assert_eq!(quad[3], RspPoint::new(5.0, 1.0));
		}
		// Door collinear with the face: not a quad.
		let collinear = [RspPoint::new(1.0, 3.0), RspPoint::new(1.0, 5.0)];
		assert!(pathway_quad(plus, minus, collinear).is_none());
	}
}

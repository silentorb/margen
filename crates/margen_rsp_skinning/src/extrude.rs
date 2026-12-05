//! Per-piece skinners: footprints → triangles.
//!
//! [`assign_skinners`] is the delegation seam: it picks a skinner for every floor piece.
//! Today every piece becomes a flat slab, enclosed by walls and a ceiling unless
//! [`RspSkinDebug`] turns them off; region- or biome-specific skinners are added as new
//! [`RspPieceSkinner`] variants and chosen here.

use margen_rsp::RspPoint;
use mythic_math::Vector3;

use crate::{
	RspFloorPiece, RspFloorPlan, RspMesh, RspMeshPiece, RspSkinConfig, RspSkinDebug, RspSurface,
};

/// How one floor piece is turned into geometry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RspPieceSkinner {
	/// Prism with its top at z = 0 and bottom at z = −`thickness`. Side walls are emitted
	/// only on edges that are not joins, so adjoining slabs form one closed surface.
	///
	/// `enclosure: Some(height)` adds an inward-facing shell: a wall from z = 0 to
	/// `height` on every edge that is not a join, and a downward-facing ceiling at `height`.
	/// With the slab tops, the shells of adjoining pieces form one closed interior surface.
	Slab {
		thickness: f64,
		enclosure: Option<f64>,
	},
}

/// One skinner per piece of `plan` (parallel to `plan.pieces`). This is the only place
/// `debug` is read.
pub fn assign_skinners(
	plan: &RspFloorPlan,
	config: &RspSkinConfig,
	debug: &RspSkinDebug,
) -> Vec<RspPieceSkinner> {
	let thickness = f64::from(config.floor_thickness);
	let enclosure = debug
		.walls_and_ceilings
		.then_some(f64::from(config.ceiling_height));
	plan.pieces
		.iter()
		.map(|_| RspPieceSkinner::Slab {
			thickness,
			enclosure,
		})
		.collect()
}

/// Skin every piece with its assigned skinner into one mesh.
pub fn skin_floor_plan(plan: &RspFloorPlan, skinners: &[RspPieceSkinner]) -> RspMesh {
	assert_eq!(
		plan.pieces.len(),
		skinners.len(),
		"one skinner per floor piece"
	);
	let mut mesh = RspMesh::default();
	for (piece, skinner) in plan.pieces.iter().zip(skinners) {
		extrude_piece(&mut mesh, piece, *skinner);
	}
	mesh
}

/// Append `piece` to `mesh` using `skinner`: one [`RspMeshPiece`] per non-empty surface,
/// floor first.
pub fn extrude_piece(mesh: &mut RspMesh, piece: &RspFloorPiece, skinner: RspPieceSkinner) {
	match skinner {
		RspPieceSkinner::Slab {
			thickness,
			enclosure,
		} => {
			emit_surface(mesh, piece, RspSurface::Floor, |mesh| {
				extrude_slab(mesh, piece, thickness)
			});
			if let Some(height) = enclosure {
				emit_surface(mesh, piece, RspSurface::Wall, |mesh| {
					extrude_walls(mesh, piece, height)
				});
				emit_surface(mesh, piece, RspSurface::Ceiling, |mesh| {
					extrude_ceiling(mesh, piece, height)
				});
			}
		}
	}
}

/// Run `build` and record the triangles it appended as one mesh piece (skipped when empty).
fn emit_surface(
	mesh: &mut RspMesh,
	piece: &RspFloorPiece,
	surface: RspSurface,
	build: impl FnOnce(&mut RspMesh),
) {
	let index_begin = mesh.indices.len() as u32;
	build(mesh);
	let index_count = mesh.indices.len() as u32 - index_begin;
	if index_count > 0 {
		mesh.pieces.push(RspMeshPiece {
			kind: piece.kind,
			surface,
			group: piece.group,
			index_begin,
			index_count,
		});
	}
}

fn extrude_slab(mesh: &mut RspMesh, piece: &RspFloorPiece, thickness: f64) {
	let polygon = &piece.polygon;
	let top = |p: RspPoint| vertex(p, 0.0);
	let bottom = |p: RspPoint| vertex(p, -thickness);

	// Top (+Z) is counter-clockwise from above; bottom reverses it.
	let top_ring: Vec<Vector3> = polygon.iter().map(|p| top(*p)).collect();
	push_fan(mesh, &top_ring, Vector3::new(0.0, 0.0, 1.0));
	let bottom_ring: Vec<Vector3> = polygon.iter().rev().map(|p| bottom(*p)).collect();
	push_fan(mesh, &bottom_ring, Vector3::new(0.0, 0.0, -1.0));

	for (a, b, outward) in open_edges(piece) {
		push_fan(mesh, &[top(a), bottom(a), bottom(b), top(b)], outward);
	}
}

/// Inward-facing walls from the floor top up to `height` on every open edge.
fn extrude_walls(mesh: &mut RspMesh, piece: &RspFloorPiece, height: f64) {
	let floor = |p: RspPoint| vertex(p, 0.0);
	let ceiling = |p: RspPoint| vertex(p, height);
	for (a, b, outward) in open_edges(piece) {
		let inward = Vector3::new(-outward.x, -outward.y, 0.0);
		push_fan(mesh, &[ceiling(b), floor(b), floor(a), ceiling(a)], inward);
	}
}

/// Downward-facing ceiling over the footprint at `height`.
fn extrude_ceiling(mesh: &mut RspMesh, piece: &RspFloorPiece, height: f64) {
	let ring: Vec<Vector3> = piece.polygon.iter().rev().map(|p| vertex(*p, height)).collect();
	push_fan(mesh, &ring, Vector3::new(0.0, 0.0, -1.0));
}

/// Edges `a → b` of `piece` that are not joins, with their outward unit normal.
fn open_edges(piece: &RspFloorPiece) -> impl Iterator<Item = (RspPoint, RspPoint, Vector3)> + '_ {
	let polygon = &piece.polygon;
	let n = polygon.len();
	(0..n).filter(|i| !piece.joins.contains(i)).map(move |i| {
		let a = polygon[i];
		let b = polygon[(i + 1) % n];
		let edge = b - a;
		let len = (edge.x * edge.x + edge.y * edge.y).sqrt();
		// Interior is on the left of a counter-clockwise edge, so outward is its right.
		let outward = Vector3::new((edge.y / len) as f32, (-edge.x / len) as f32, 0.0);
		(a, b, outward)
	})
}

/// Convex polygon (counter-clockwise seen from where `normal` points) as a triangle fan.
fn push_fan(mesh: &mut RspMesh, ring: &[Vector3], normal: Vector3) {
	let base = mesh.positions.len() as u32;
	mesh.positions.extend_from_slice(ring);
	mesh.normals.extend(std::iter::repeat(normal).take(ring.len()));
	for k in 1..ring.len() as u32 - 1 {
		mesh.indices.extend_from_slice(&[base, base + k, base + k + 1]);
	}
}

fn vertex(p: RspPoint, z: f64) -> Vector3 {
	Vector3::new(p.x as f32, p.y as f32, z as f32)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::RspPieceKind;
	use margen_rsp::RspNodeId;

	fn pentagon() -> RspFloorPiece {
		RspFloorPiece {
			kind: RspPieceKind::Room(RspNodeId(0)),
			polygon: vec![
				RspPoint::new(0.0, 0.0),
				RspPoint::new(2.0, 0.0),
				RspPoint::new(3.0, 1.0),
				RspPoint::new(1.0, 2.0),
				RspPoint::new(-1.0, 1.0),
			],
			joins: vec![1, 3],
			group: RspNodeId(0),
		}
	}

	fn assert_triangles_face_their_normals(mesh: &RspMesh) {
		for tri in mesh.indices.chunks(3) {
			let [a, b, c] = [0, 1, 2].map(|k| mesh.positions[tri[k] as usize]);
			let u = [b.x - a.x, b.y - a.y, b.z - a.z];
			let v = [c.x - a.x, c.y - a.y, c.z - a.z];
			let cross = [
				u[1] * v[2] - u[2] * v[1],
				u[2] * v[0] - u[0] * v[2],
				u[0] * v[1] - u[1] * v[0],
			];
			let n = mesh.normals[tri[0] as usize];
			assert!(cross[0] * n.x + cross[1] * n.y + cross[2] * n.z > 0.0);
		}
	}

	#[test]
	fn slab_triangle_count_matches_its_open_edges() {
		let piece = pentagon();
		let mut mesh = RspMesh::default();
		let skinner = RspPieceSkinner::Slab {
			thickness: 0.5,
			enclosure: None,
		};
		extrude_piece(&mut mesh, &piece, skinner);
		// Two caps of (n − 2) triangles plus two per non-join side.
		let n = piece.polygon.len();
		let expected = 2 * (n - 2) + 2 * (n - piece.joins.len());
		assert_eq!(mesh.indices.len(), expected * 3);
		assert_eq!(mesh.pieces.len(), 1);
		assert_eq!(mesh.pieces[0].surface, RspSurface::Floor);
		assert_eq!(mesh.pieces[0].index_count as usize, expected * 3);
	}

	#[test]
	fn enclosure_adds_walls_on_open_edges_and_a_ceiling() {
		let piece = pentagon();
		let mut mesh = RspMesh::default();
		let skinner = RspPieceSkinner::Slab {
			thickness: 0.5,
			enclosure: Some(3.0),
		};
		extrude_piece(&mut mesh, &piece, skinner);
		let n = piece.polygon.len();
		let open = n - piece.joins.len();
		let surfaces: Vec<_> = mesh
			.pieces
			.iter()
			.map(|p| (p.surface, p.index_count as usize / 3))
			.collect();
		assert_eq!(
			surfaces,
			vec![
				(RspSurface::Floor, 2 * (n - 2) + 2 * open),
				(RspSurface::Wall, 2 * open),
				(RspSurface::Ceiling, n - 2),
			]
		);
		// Ranges are contiguous and cover the whole index buffer.
		let mut next = 0;
		for p in &mesh.pieces {
			assert_eq!(p.index_begin, next);
			next += p.index_count;
		}
		assert_eq!(next as usize, mesh.indices.len());
	}

	#[test]
	fn slab_and_enclosure_triangles_face_their_normals() {
		let piece = RspFloorPiece {
			kind: RspPieceKind::Room(RspNodeId(0)),
			polygon: vec![
				RspPoint::new(0.0, 0.0),
				RspPoint::new(1.0, 0.0),
				RspPoint::new(1.0, 1.0),
				RspPoint::new(0.0, 1.0),
			],
			joins: vec![],
			group: RspNodeId(0),
		};
		let mut mesh = RspMesh::default();
		let skinner = RspPieceSkinner::Slab {
			thickness: 1.0,
			enclosure: Some(2.0),
		};
		extrude_piece(&mut mesh, &piece, skinner);
		assert_triangles_face_their_normals(&mesh);
	}

	#[test]
	fn walls_face_into_the_footprint() {
		let piece = RspFloorPiece {
			kind: RspPieceKind::Room(RspNodeId(0)),
			polygon: vec![
				RspPoint::new(0.0, 0.0),
				RspPoint::new(1.0, 0.0),
				RspPoint::new(1.0, 1.0),
				RspPoint::new(0.0, 1.0),
			],
			joins: vec![],
			group: RspNodeId(0),
		};
		let mut mesh = RspMesh::default();
		let skinner = RspPieceSkinner::Slab {
			thickness: 1.0,
			enclosure: Some(2.0),
		};
		extrude_piece(&mut mesh, &piece, skinner);
		let walls = mesh
			.pieces
			.iter()
			.find(|p| p.surface == RspSurface::Wall)
			.expect("walls");
		let range = walls.index_begin as usize..(walls.index_begin + walls.index_count) as usize;
		for &index in &mesh.indices[range] {
			let p = mesh.positions[index as usize];
			let n = mesh.normals[index as usize];
			// From a wall point, stepping along its normal moves toward the centre.
			let to_centre = [0.5 - p.x, 0.5 - p.y];
			assert!(to_centre[0] * n.x + to_centre[1] * n.y > 0.0);
		}
	}
}

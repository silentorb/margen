//! Meshes and the scene description: triangles grouped into chunks by owner and surface.

use margen_rsp::RspRegion;
use margen_rsp_generation::RspClaimOwner;

use crate::model::RspFormKind;

/// A point in margen XYZ (Z up).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RspPoint3 {
	pub x: f64,
	pub y: f64,
	pub z: f64,
}

impl RspPoint3 {
	pub fn new(x: f64, y: f64, z: f64) -> Self {
		Self { x, y, z }
	}

	fn sub(self, o: Self) -> Self {
		Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
	}

	fn cross(self, o: Self) -> Self {
		Self::new(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
	}

	fn length(self) -> f64 {
		(self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
	}
}

/// A triangle, counter-clockwise seen from outside.
pub type RspTriangle = [RspPoint3; 3];

/// What a piece of mesh is.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RspSurface {
	Floor,
	Ceiling,
	Wall,
	Post,
	Lintel,
	Threshold,
	Cover,
}

impl RspSurface {
	/// The surface a form's kind meshes as.
	pub fn of_form(kind: RspFormKind) -> Self {
		match kind {
			RspFormKind::Wall => Self::Wall,
			RspFormKind::Post => Self::Post,
			RspFormKind::Lintel => Self::Lintel,
			RspFormKind::Cover => Self::Cover,
			RspFormKind::Threshold => Self::Threshold,
		}
	}
}

/// Triangles of one surface, as a module or articulation emits them.
#[derive(Clone, Debug, PartialEq)]
pub struct RspMeshPart {
	pub surface: RspSurface,
	pub triangles: Vec<RspTriangle>,
}

/// A closed convex solid: `footprint` (convex, counter-clockwise) from `z0` up to `z1`, with
/// outward counter-clockwise triangles (caps as fans).
pub fn prism(footprint: &RspRegion, z0: f64, z1: f64) -> Vec<RspTriangle> {
	let ring = &footprint.points;
	let n = ring.len();
	let at = |i: usize, z: f64| RspPoint3::new(ring[i % n].x, ring[i % n].y, z);
	let mut out = Vec::with_capacity(4 * n);
	if n < 3 || z1 <= z0 {
		return out;
	}
	for i in 1..n - 1 {
		out.push([at(0, z1), at(i, z1), at(i + 1, z1)]);
		out.push([at(0, z0), at(i + 1, z0), at(i, z0)]);
	}
	for i in 0..n {
		let (a0, b0, a1, b1) = (at(i, z0), at(i + 1, z0), at(i, z1), at(i + 1, z1));
		out.push([a0, b0, b1]);
		out.push([a0, b1, a1]);
	}
	out
}

/// Whose a chunk is.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum RspChunkOwner {
	/// A room feature, by its claim.
	Room(RspClaimOwner),
	/// A form, by index into `RspArticulation::forms`.
	Form(usize),
}

/// One owner's triangles of one surface: `indices[index_begin .. + index_count]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RspChunk {
	pub owner: RspChunkOwner,
	pub surface: RspSurface,
	pub index_begin: usize,
	pub index_count: usize,
}

/// The scene description: a flat-shaded triangle mesh (margen XYZ, counter-clockwise
/// outward), its chunks, and placements (for now only the player spawn).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RspScene {
	pub positions: Vec<RspPoint3>,
	pub normals: Vec<RspPoint3>,
	pub indices: Vec<u32>,
	pub chunks: Vec<RspChunk>,
	/// On the start room's floor.
	pub spawn: Option<RspPoint3>,
}

impl RspScene {
	/// Append `part` as one chunk of `owner`. Degenerate triangles are dropped.
	pub fn append(&mut self, owner: RspChunkOwner, part: &RspMeshPart) {
		let index_begin = self.indices.len();
		for triangle in &part.triangles {
			let normal = triangle[1].sub(triangle[0]).cross(triangle[2].sub(triangle[0]));
			let length = normal.length();
			if length <= 0.0 {
				continue;
			}
			let normal = RspPoint3::new(normal.x / length, normal.y / length, normal.z / length);
			for p in triangle {
				self.indices.push(self.positions.len() as u32);
				self.positions.push(*p);
				self.normals.push(normal);
			}
		}
		if self.indices.len() > index_begin {
			self.chunks.push(RspChunk {
				owner,
				surface: part.surface,
				index_begin,
				index_count: self.indices.len() - index_begin,
			});
		}
	}

	/// A chunk's triangles.
	pub fn triangles(&self, chunk: &RspChunk) -> impl Iterator<Item = RspTriangle> + '_ {
		self.indices[chunk.index_begin..chunk.index_begin + chunk.index_count]
			.chunks(3)
			.map(|t| [0, 1, 2].map(|k| self.positions[t[k] as usize]))
	}
}

/// Whether `triangles` form a closed surface: every directed edge is matched by its reverse.
/// Points are compared after rounding to `quantum`.
pub fn is_closed(triangles: &[RspTriangle], quantum: f64) -> bool {
	use std::collections::BTreeMap;
	let key = |p: RspPoint3| [p.x, p.y, p.z].map(|v| (v / quantum).round() as i64);
	let mut edges: BTreeMap<([i64; 3], [i64; 3]), i64> = BTreeMap::new();
	for t in triangles {
		for k in 0..3 {
			let (a, b) = (key(t[k]), key(t[(k + 1) % 3]));
			if a == b {
				continue;
			}
			if a < b {
				*edges.entry((a, b)).or_default() += 1;
			} else {
				*edges.entry((b, a)).or_default() -= 1;
			}
		}
	}
	edges.values().all(|v| *v == 0)
}

#[cfg(test)]
mod tests {
	use super::*;
	use margen_rsp::RspPoint;

	fn square() -> RspRegion {
		RspRegion {
			points: vec![RspPoint::new(0.0, 0.0), RspPoint::new(1.0, 0.0), RspPoint::new(1.0, 1.0), RspPoint::new(0.0, 1.0)],
		}
	}

	#[test]
	fn a_prism_is_closed_with_outward_faces() {
		let triangles = prism(&square(), -0.1, 0.5);
		assert_eq!(triangles.len(), 12);
		assert!(is_closed(&triangles, 1e-9));
		let mut scene = RspScene::default();
		scene.append(RspChunkOwner::Form(0), &RspMeshPart { surface: RspSurface::Wall, triangles });
		let center = RspPoint3::new(0.5, 0.5, 0.2);
		for (i, n) in scene.normals.iter().enumerate() {
			let p = scene.positions[i];
			let out = (p.x - center.x) * n.x + (p.y - center.y) * n.y + (p.z - center.z) * n.z;
			assert!(out > 0.0, "normal {i} points inward");
		}
		assert_eq!(scene.chunks.len(), 1);
		assert_eq!(scene.chunks[0].index_count, 36);
	}

	#[test]
	fn an_open_surface_is_detected() {
		let mut triangles = prism(&square(), 0.0, 1.0);
		triangles.pop();
		assert!(!is_closed(&triangles, 1e-9));
	}
}

//! SVG drawings for looking at the prototype's worlds.

use std::fmt::Write;

use margen_rsp_generation::RspClaimOwner;

use crate::model::{describe, GenerationError, Requirement, World};

const CELL: f64 = 200.0;
const COLUMNS: usize = 6;
const HEADER_LINE: f64 = 16.0;

/// A grid of worlds (one per seed) at one shared scale, with the requirements as a caption.
pub fn ladder_svg(title: &str, lines: &[String], requirements: &[Requirement], worlds: &[(i32, Result<World, GenerationError>)]) -> String {
	let mut caption = vec![title.to_string()];
	caption.extend(lines.iter().cloned());
	caption.extend(requirements.iter().enumerate().map(|(i, r)| format!("[{i}] {}", describe(r))));
	if requirements.is_empty() {
		caption.push("(no definition requirements)".into());
	}
	let header = HEADER_LINE * (caption.len() as f64 + 1.0);
	let rows = worlds.len().div_ceil(COLUMNS);
	let width = CELL * COLUMNS as f64;
	let height = header + CELL * rows as f64;
	let extent = worlds
		.iter()
		.filter_map(|(_, w)| w.as_ref().ok())
		.flat_map(|w| {
			let (cx, cy) = world_center(w);
			w.claims.world.points.iter().map(move |p| (p.x - cx).abs().max((p.y - cy).abs()))
		})
		.fold(1.0, f64::max);
	let scale = (CELL * 0.47) / extent;
	let mut svg = String::new();
	let _ = writeln!(svg, r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" font-family="sans-serif" font-size="12">"#);
	let _ = writeln!(svg, r#"<rect width="100%" height="100%" fill="white"/>"#);
	for (i, line) in caption.iter().enumerate() {
		let weight = if i == 0 { "bold" } else { "normal" };
		let _ = writeln!(svg, r#"<text x="8" y="{}" font-weight="{weight}">{}</text>"#, HEADER_LINE * (i as f64 + 1.0), escape(line));
	}
	let bar = 10.0 * scale;
	let _ = writeln!(svg, r#"<line x1="{}" y1="{}" x2="{}" y2="{}" stroke="black" stroke-width="2"/><text x="{}" y="{}" text-anchor="end">10 m</text>"#, width - 8.0 - bar, HEADER_LINE, width - 8.0, HEADER_LINE, width - 12.0 - bar, HEADER_LINE + 4.0);
	for (index, (seed, result)) in worlds.iter().enumerate() {
		let ox = CELL * (index % COLUMNS) as f64;
		let oy = header + CELL * (index / COLUMNS) as f64;
		let _ = writeln!(svg, r##"<rect x="{ox}" y="{oy}" width="{CELL}" height="{CELL}" fill="none" stroke="#ddd"/>"##);
		match result {
			Ok(world) => {
				let (cx, cy) = world_center(world);
				let map = |x: f64, y: f64| (ox + CELL / 2.0 + (x - cx) * scale, oy + CELL / 2.0 - (y - cy) * scale);
				let polygon = |region: &margen_rsp::RspRegion| region.points.iter().map(|p| { let (x, y) = map(p.x, p.y); format!("{x:.1},{y:.1}") }).collect::<Vec<_>>().join(" ");
				// Base: the atoms, coloured by owner; leaves tinted by their design room.
				let deep = world.history.graphs.len() > 1;
				for claim in &world.claims.claims {
					let fill = match claim.owner {
						RspClaimOwner::Node(id) if world.leaves.contains(&id) && deep => DESIGN_TINTS[world.design_room(id) % DESIGN_TINTS.len()],
						RspClaimOwner::Node(id) if id.0 == 0 => "#b9cde3",
						RspClaimOwner::Node(id) if world.leaves.contains(&id) => "#d4e1ef",
						RspClaimOwner::Node(_) => "#e8c27a",
						RspClaimOwner::Route { .. } => "#f4d3b5",
						_ => "#f2f2f0",
					};
					let _ = writeln!(svg, r##"<polygon points="{}" fill="{fill}" stroke="#9aa" stroke-width="0.7"/>"##, polygon(&claim.region));
				}
				let _ = writeln!(svg, r##"<polygon points="{}" fill="none" stroke="#555" stroke-width="1.2"/>"##, polygon(&world.claims.world));
				for door in &world.doors {
					let (x1, y1) = map(door.start.x, door.start.y);
					let (x2, y2) = map(door.end.x, door.end.y);
					let _ = writeln!(svg, r##"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="#7a2e0e" stroke-width="3"/>"##);
				}
				// Overlay: the graph. Every leg is a constraint between two nodes.
				for constraint in &world.graph().constraints {
					let (p, q) = (world.position(constraint.reference), world.position(constraint.subject));
					let ((x1, y1), (x2, y2)) = (map(p.x, p.y), map(q.x, q.y));
					let _ = writeln!(svg, r##"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="#223" stroke-width="1" stroke-dasharray="3 2"/>"##);
				}
				// With a depth: the design edges, between the design rooms (at their leaves' mean).
				if deep {
					for constraint in &world.levels[0].constraints {
						let (p, q) = (world.position(constraint.reference), world.position(constraint.subject));
						let ((x1, y1), (x2, y2)) = (map(p.x, p.y), map(q.x, q.y));
						let _ = writeln!(svg, r##"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="#1a55a0" stroke-width="2.5" stroke-opacity="0.45"/>"##);
					}
					for room in 0..world.rooms {
						let point = world.room(room);
						let (x, y) = map(point.x, point.y);
						let _ = writeln!(svg, r##"<text x="{x:.1}" y="{y:.1}" fill="#1a55a0" font-weight="bold">{room}</text>"##);
					}
				}
				let finals = &world.graph().nodes;
				for (id, point) in world.placement.positions.iter().filter(|(id, _)| finals.contains_key(id)) {
					let (x, y) = map(point.x, point.y);
					if world.leaves.contains(id) {
						let _ = writeln!(svg, r##"<circle cx="{x:.1}" cy="{y:.1}" r="2.5" fill="#223"/><text x="{:.1}" y="{:.1}">{}</text>"##, x + 3.0, y - 3.0, id.0);
					} else {
						let _ = writeln!(svg, r##"<circle cx="{x:.1}" cy="{y:.1}" r="1.8" fill="#7a5a10"/>"##);
					}
				}
				let note = if world.dropped.is_empty() {
					String::new()
				} else {
					format!(" · dropped {}", world.dropped.iter().map(|d| format!("[{}]", d.requirement)).collect::<Vec<_>>().join(" "))
				};
				let _ = writeln!(svg, r##"<text x="{}" y="{}" fill="#666">seed {seed}{}</text>"##, ox + 6.0, oy + 14.0, escape(&note));
			}
			Err(error) => {
				let _ = writeln!(svg, r##"<text x="{}" y="{}" fill="#b00">seed {seed}: {}</text>"##, ox + 6.0, oy + 14.0, escape(&format!("{error:?}")));
			}
		}
	}
	svg.push_str("</svg>\n");
	svg
}

/// The ladder as a tree: each step under its parent, with the design goal it adds, linking to
/// its drawing and its decision log; then the conflict scenarios.
pub fn index_svg(steps: &[(usize, String, String)], conflicts: &[String]) -> String {
	let lines = steps.len() + conflicts.len() + 4;
	let height = HEADER_LINE * 1.4 * lines as f64 + 16.0;
	let mut svg = String::new();
	let _ = writeln!(svg, r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="900" height="{height}" font-family="sans-serif" font-size="13">"#);
	let _ = writeln!(svg, r#"<rect width="100%" height="100%" fill="white"/>"#);
	let mut y = HEADER_LINE * 1.4;
	let _ = writeln!(svg, r#"<text x="8" y="{y}" font-weight="bold">Requirements ladder: each step adds one design goal to its parent</text>"#);
	for (depth, name, increment) in steps {
		y += HEADER_LINE * 1.4;
		let x = LOG_COLUMN + 24.0 * *depth as f64;
		let _ = writeln!(svg, r##"{}<a href="{name}.svg"><text x="{x}" y="{y}" fill="#1a55a0">{name}</text></a><text x="{}" y="{y}" fill="#444">{}</text>"##, log_link(name, y), x + 9.0 * name.len() as f64, escape(increment));
	}
	y += HEADER_LINE * 2.0;
	let _ = writeln!(svg, r#"<text x="8" y="{y}" font-weight="bold">Conflict scenarios</text>"#);
	for name in conflicts {
		y += HEADER_LINE * 1.4;
		let _ = writeln!(svg, r##"{}<a href="{name}.svg"><text x="{LOG_COLUMN}" y="{y}" fill="#1a55a0">{name}</text></a>"##, log_link(name, y));
	}
	svg.push_str("</svg>\n");
	svg
}

/// Leaf tints, one per design room.
const DESIGN_TINTS: [&str; 6] = ["#b9cde3", "#c9e3b9", "#e3c9e0", "#e3dcb9", "#b9e3df", "#d9c4b0"];

/// Where the index's names start, after the column of log links.
const LOG_COLUMN: f64 = 48.0;

/// A link to a step's or scenario's decision log, in the index's left column.
fn log_link(name: &str, y: f64) -> String {
	format!(r##"<a href="{name}.decisions.md"><text x="16" y="{y}" fill="#1a55a0">log</text></a>"##)
}

fn world_center(world: &World) -> (f64, f64) {
	let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
	for p in &world.claims.world.points {
		min_x = min_x.min(p.x);
		max_x = max_x.max(p.x);
		min_y = min_y.min(p.y);
		max_y = max_y.max(p.y);
	}
	((min_x + max_x) / 2.0, (min_y + max_y) / 2.0)
}

fn escape(text: &str) -> String {
	text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

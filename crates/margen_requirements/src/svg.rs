//! SVG drawings for looking at the prototype's worlds.

use std::fmt::Write;

use crate::model::{describe, GenerationError, Requirement, World};
use crate::placement::corridor;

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
			w.rooms.iter().map(move |r| (r.center.x - cx).abs().max((r.center.y - cy).abs()) + r.radius)
		})
		.fold(1.0, f64::max);
	let scale = (CELL * 0.45) / extent;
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
				for (a, b) in &world.connections {
					let (start, end) = corridor(world.rooms[*a], world.rooms[*b]);
					let (x1, y1) = map(start.x, start.y);
					let (x2, y2) = map(end.x, end.y);
					let _ = writeln!(svg, r##"<line x1="{x1:.1}" y1="{y1:.1}" x2="{x2:.1}" y2="{y2:.1}" stroke="#c0602a" stroke-width="3" stroke-linecap="round"/>"##);
					let _ = writeln!(svg, r##"<circle cx="{x1:.1}" cy="{y1:.1}" r="2.5" fill="#c0602a"/><circle cx="{x2:.1}" cy="{y2:.1}" r="2.5" fill="#c0602a"/>"##);
				}
				for (i, room) in world.rooms.iter().enumerate() {
					let (x, y) = map(room.center.x, room.center.y);
					let fill = if i == 0 { "#b9cde3" } else { "#dde6f0" };
					let _ = writeln!(svg, r##"<circle cx="{x:.1}" cy="{y:.1}" r="{:.1}" fill="{fill}" fill-opacity="0.85" stroke="#345" stroke-width="1.2"/>"##, room.radius * scale);
					let _ = writeln!(svg, r#"<text x="{x:.1}" y="{:.1}" text-anchor="middle">{i}</text>"#, y + 4.0);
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
/// its drawing; then the conflict scenarios.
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
		let x = 16.0 + 24.0 * *depth as f64;
		let _ = writeln!(svg, r##"<a href="{name}.svg"><text x="{x}" y="{y}" fill="#1a55a0">{name}</text></a><text x="{}" y="{y}" fill="#444">{}</text>"##, x + 9.0 * name.len() as f64, escape(increment));
	}
	y += HEADER_LINE * 2.0;
	let _ = writeln!(svg, r#"<text x="8" y="{y}" font-weight="bold">Conflict scenarios</text>"#);
	for name in conflicts {
		y += HEADER_LINE * 1.4;
		let _ = writeln!(svg, r##"<a href="{name}.svg"><text x="16" y="{y}" fill="#1a55a0">{name}</text></a>"##);
	}
	svg.push_str("</svg>\n");
	svg
}

fn world_center(world: &World) -> (f64, f64) {
	let (mut min_x, mut min_y, mut max_x, mut max_y) = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
	for r in &world.rooms {
		min_x = min_x.min(r.center.x - r.radius);
		max_x = max_x.max(r.center.x + r.radius);
		min_y = min_y.min(r.center.y - r.radius);
		max_y = max_y.max(r.center.y + r.radius);
	}
	((min_x + max_x) / 2.0, (min_y + max_y) / 2.0)
}

fn escape(text: &str) -> String {
	text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

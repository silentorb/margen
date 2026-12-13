//! Topology: the room set and the connections that join it. Rooms referred to by requirements
//! exist without a room count; there is always at least one room; and rooms not yet reachable
//! are joined into a tree by random connections.

use std::collections::BTreeSet;

use super::{Context, Decision, MargenTask};
use crate::model::{pair, RoomId};
use crate::statements::{view, View};
use crate::unknowns::UnknownKind;

pub fn applies(task: &MargenTask) -> bool {
	task.unknown.kind == UnknownKind::Topology
}

pub fn solve(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let mut view = view(&task.state.statements, &BTreeSet::new());
	view.rooms = view.rooms.max(1);
	let mut joined: BTreeSet<RoomId> = component(&view, 0);
	let mut defaults = Vec::new();
	while joined.len() < view.rooms {
		let outside = (0..view.rooms).find(|r| !joined.contains(r)).unwrap();
		let theirs: Vec<RoomId> = component(&view, outside).into_iter().collect();
		let ours: Vec<RoomId> = joined.iter().copied().collect();
		let a = context.dice.from_slice(&ours);
		let b = context.dice.from_slice(&theirs);
		view.connections.insert(pair(a, b), None);
		defaults.push(pair(a, b));
		joined.extend(theirs);
	}
	Ok(Decision::Topology { rooms: view.rooms, defaults })
}

fn component(view: &View, start: RoomId) -> BTreeSet<RoomId> {
	let mut seen = BTreeSet::from([start]);
	let mut stack = vec![start];
	while let Some(room) = stack.pop() {
		for (a, b) in view.connections.keys() {
			let other = if *a == room {
				*b
			} else if *b == room {
				*a
			} else {
				continue;
			};
			if seen.insert(other) {
				stack.push(other);
			}
		}
	}
	seen
}

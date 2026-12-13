//! Routes: a connection's waypoints, legs and door edges. The winding solver applies when the
//! connection has an approach; the straight solver otherwise. Both build on the shared route
//! geometry (`crate::route`) and passage plans (`crate::atoms`).

use std::collections::BTreeSet;

use super::{Context, Decision, MargenTask};
use crate::atoms::passage_plan;
use crate::model::{Room, RoomId};
use crate::route::{route_of, Route};
use crate::statements::{room_node, sites, view, Known, StatementKind};
use crate::unknowns::UnknownKind;

fn connection(task: &MargenTask) -> Option<(RoomId, RoomId)> {
	match task.unknown.kind {
		UnknownKind::Route(connection) => Some(connection),
		_ => None,
	}
}

fn rooms(task: &MargenTask, (a, b): (RoomId, RoomId)) -> (Room, Room) {
	let sites = sites(&task.state.statements);
	let room = |r: RoomId| {
		let site = sites[&room_node(r)];
		Room { center: site.center, radius: site.radius }
	};
	(room(a), room(b))
}

pub fn applies_winding(task: &MargenTask) -> bool {
	connection(task).is_some_and(|c| task.relevant.iter().any(|s| matches!(&task.state.statements[*s].requirement, StatementKind::Known(Known::Approach { connection, .. }) if *connection == c)))
}

pub fn applies_straight(task: &MargenTask) -> bool {
	connection(task).is_some()
}

pub fn solve_winding(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let (a, b) = connection(task).unwrap();
	let (room_a, room_b) = rooms(task, (a, b));
	let route = route_of(a, room_a, b, room_b, &view(&task.state.statements, &BTreeSet::new()), context.config);
	Ok(Decision::Route { plan: passage_plan(&route, room_a, room_b, context.config) })
}

pub fn solve_straight(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let rooms_ = connection(task).unwrap();
	let (room_a, room_b) = rooms(task, rooms_);
	Ok(Decision::Route { plan: passage_plan(&Route { rooms: rooms_, waypoints: Vec::new() }, room_a, room_b, context.config) })
}

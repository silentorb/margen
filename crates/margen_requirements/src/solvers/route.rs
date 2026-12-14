//! Routes: a connection's waypoint nodes, legs and door edges. The winding solver applies when
//! the connection has an approach; the straight solver otherwise. Both build on the shared route
//! geometry (`crate::route`) and passage plans (`crate::atoms`).

use std::collections::BTreeSet;

use margen_rsp::RspPoint;

use super::{Context, Decision, MargenTask};
use crate::atoms::passage_plan;
use crate::hierarchy::{carriers, depth, leaf_view};
use crate::model::{pair, RoomId};
use crate::route::{route_of, Route};
use crate::statements::{positions, room_node, Known, StatementKind};
use crate::unknowns::UnknownKind;

fn connection(task: &MargenTask) -> Option<(RoomId, RoomId)> {
	match task.unknown.kind {
		UnknownKind::Route(connection) => Some(connection),
		_ => None,
	}
}

fn rooms(task: &MargenTask, (a, b): (RoomId, RoomId)) -> (RspPoint, RspPoint) {
	let positions = positions(&task.state.statements);
	(positions[&room_node(a)], positions[&room_node(b)])
}

/// A leaf edge winds when the design connection it carries has a known approach (without a
/// depth, the edge is the design connection).
pub fn applies_winding(task: &MargenTask) -> bool {
	let Some(c) = connection(task) else { return false };
	let statements = &task.state.statements;
	let carried = if depth(statements) == 0 { Some(c) } else { carriers(statements).into_iter().find(|(_, leaves)| pair(leaves.0, leaves.1) == c).map(|(design, _)| design) };
	carried.is_some_and(|d| task.relevant.iter().any(|s| matches!(&statements[*s].requirement, StatementKind::Known(Known::Approach { connection, .. }) if *connection == d)))
}

pub fn applies_straight(task: &MargenTask) -> bool {
	connection(task).is_some()
}

pub fn solve_winding(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let (a, b) = connection(task).unwrap();
	let (point_a, point_b) = rooms(task, (a, b));
	let route = route_of(a, point_a, b, point_b, &leaf_view(&task.state.statements, &BTreeSet::new(), context.config), context.config);
	Ok(Decision::Route { plan: passage_plan(&route, point_a, point_b, context.config) })
}

pub fn solve_straight(task: &MargenTask, context: &mut Context) -> Result<Decision, String> {
	let rooms_ = connection(task).unwrap();
	let (point_a, point_b) = rooms(task, rooms_);
	Ok(Decision::Route { plan: passage_plan(&Route { rooms: rooms_, waypoints: Vec::new() }, point_a, point_b, context.config) })
}

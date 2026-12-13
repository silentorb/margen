//! Margen's solvers, one module per kind of unknown. The table in [`solver_table`] is the whole
//! integration, stated in one place: for each unknown, the first solver that applies decides it.
//! Solvers share domain functions (geometry, and requirements as their own checks), never each
//! other.

pub mod admission;
pub mod approach;
pub mod placement;
pub mod region;
pub mod route;
pub mod space;
pub mod topology;

use margen_rsp::{RspPoint, RspRegion};
use mythic_dice::Dice;

use crate::atoms::PassagePlan;
use crate::model::{RequirementsConfig, Room, RoomId};
use crate::resolution::{NodeId, Solver, StatementId, Task};
use crate::statements::StatementKind;
use crate::unknowns::UnknownKind;

/// What every solver may use besides the store: the settings and the seeded dice.
pub struct Context<'a> {
	pub config: &'a RequirementsConfig,
	pub dice: Dice,
}

pub type MargenTask<'a> = Task<'a, StatementKind, UnknownKind>;
pub type MargenSolver<'a> = Solver<StatementKind, UnknownKind, Decision, Context<'a>>;

/// A solver's decision, before conversion turns it into statements and unknowns.
#[derive(Clone, Debug, PartialEq)]
pub enum Decision {
	/// The requirement comes into force.
	Admit,
	/// The requirement conflicts with what is in force, and is dropped.
	Reject(String),
	/// Already dropped with its parent: nothing to decide.
	AlreadyDropped,
	Topology { rooms: usize, defaults: Vec<(RoomId, RoomId)> },
	Approach { connection: (RoomId, RoomId), to: RoomId, angle: f64, side: f64 },
	/// A room's disc, and the requirements placement had to drop to find it.
	Disc { room: RoomId, disc: Room, dropped: Vec<(StatementId, String)> },
	Route { plan: PassagePlan },
	Space { outline: RspRegion, points: Vec<RspPoint> },
	Region { node: NodeId, region: RspRegion },
}

/// The solver table. Order is preference: the first applicable solver wins.
pub fn solver_table<'a>() -> Vec<MargenSolver<'a>> {
	vec![
		Solver { name: "dropped-with-parent", applies: admission::applies_dropped, solve: |_, _| Ok(Decision::AlreadyDropped) },
		Solver { name: "count", applies: admission::applies_count, solve: admission::solve_count },
		Solver { name: "connection", applies: admission::applies_connection, solve: admission::solve_connection },
		Solver { name: "direction", applies: admission::applies_direction, solve: admission::solve_direction },
		Solver { name: "size", applies: admission::applies_size, solve: admission::solve_size },
		Solver { name: "distance", applies: admission::applies_distance, solve: admission::solve_distance },
		Solver { name: "approach", applies: admission::applies_approach, solve: admission::solve_approach },
		Solver { name: "tree-completion", applies: topology::applies, solve: topology::solve },
		Solver { name: "seeded-approach", applies: approach::applies, solve: approach::solve },
		Solver { name: "placement", applies: placement::applies, solve: placement::solve },
		Solver { name: "winding-route", applies: route::applies_winding, solve: route::solve_winding },
		Solver { name: "straight-route", applies: route::applies_straight, solve: route::solve_straight },
		Solver { name: "poisson-fill", applies: space::applies, solve: space::solve },
		Solver { name: "power-cell", applies: region::applies, solve: region::solve },
	]
}

pub fn describe_decision(decision: &Decision) -> String {
	match decision {
		Decision::Admit => "admit".into(),
		Decision::Reject(reason) => format!("drop: {reason}"),
		Decision::AlreadyDropped => "already dropped".into(),
		Decision::Topology { rooms, defaults } => format!("{}, {}", count(*rooms, "room"), count(defaults.len(), "default connection")),
		Decision::Approach { to, angle, side, .. } => format!("arrive at {to} at {:.0}°, winding {}", angle.to_degrees(), if *side > 0.0 { "ccw" } else { "cw" }),
		Decision::Disc { disc, dropped, .. } => {
			let mut text = format!("radius {:.1} at ({:.1}, {:.1})", disc.radius, disc.center.x, disc.center.y);
			if !dropped.is_empty() {
				text += &format!(", dropped {:?}", dropped.iter().map(|(s, _)| *s).collect::<Vec<_>>());
			}
			text
		}
		Decision::Route { plan } => {
			format!("{}, {}, {}", count(plan.waypoints.len(), "waypoint"), count(plan.legs.iter().map(Vec::len).sum::<usize>(), "pathway atom"), count(plan.doors.len(), "door edge"))
		}
		Decision::Space { outline, points } => format!("outline of {}, {}", count(outline.points.len(), "corner"), count(points.len(), "space atom")),
		Decision::Region { region, .. } => count(region.points.len(), "edge"),
	}
}

/// The statement an admission unknown is about.
pub fn admission_of(task: &MargenTask) -> Option<StatementId> {
	match task.unknown.kind {
		UnknownKind::Admission(s) => Some(s),
		_ => None,
	}
}

/// "1 room", "2 rooms".
fn count(n: usize, noun: &str) -> String {
	if n == 1 { format!("1 {noun}") } else { format!("{n} {noun}s") }
}

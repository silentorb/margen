//! Margen's solvers, one module per kind of unknown. The table in [`solver_table`] is the whole
//! integration, stated in one place: for each unknown, the first solver that applies decides it.
//! Solvers share domain functions (geometry, and requirements as their own checks), never each
//! other.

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
	Topology { rooms: usize, defaults: Vec<(RoomId, RoomId)> },
	Approach { connection: (RoomId, RoomId), to: RoomId, angle: f64, side: f64 },
	/// A room's disc, and the requirements placement had to drop to find it.
	Disc { room: RoomId, disc: Room, dropped: Vec<(StatementId, String)> },
	Route { plan: PassagePlan },
	Space { outline: RspRegion, points: Vec<RspPoint> },
	Region { node: NodeId, region: RspRegion },
}

/// The solver table: the solvers that answer generation's questions. Order is preference: the
/// first applicable solver wins.
pub fn solver_table<'a>() -> Vec<MargenSolver<'a>> {
	vec![
		Solver { name: "tree-completion", description: "Topology: settles the room count and adds random connections until every room is reachable.", applies: topology::applies, solve: topology::solve },
		Solver { name: "seeded-approach", description: "Approach: picks an arrival angle within the approach's range and a winding side, from the seed.", applies: approach::applies, solve: approach::solve },
		Solver { name: "placement", description: "Room disc: picks a radius in range and a position among candidates that keep every requirement in force and leave every passage room for its doors. With no candidate, drops the lowest-priority requirement constraining the room and tries again (provisional).", applies: placement::applies, solve: placement::solve },
		Solver { name: "winding-route", description: "Route of a connection with a known approach: winds through waypoints round the second room so the path arrives at the chosen angle.", applies: route::applies_winding, solve: route::solve_winding },
		Solver { name: "straight-route", description: "Route of any other connection: straight between the two rooms.", applies: route::applies_straight, solve: route::solve_straight },
		Solver { name: "poisson-fill", description: "Space: the world outline, and space atoms filled into what rooms and passages leave (provisional).", applies: space::applies, solve: space::solve },
		Solver { name: "power-cell", description: "Region: an atom's power-diagram cell, its polygon in the tiling.", applies: region::applies, solve: region::solve },
	]
}

pub fn describe_decision(decision: &Decision) -> String {
	match decision {
		Decision::Topology { rooms, defaults } => format!("{}, {}", count(*rooms, "room"), count(defaults.len(), "default connection")),
		Decision::Approach { to, angle, side, .. } => format!("arrive at {to} at {:.0}°, winding {}", angle.to_degrees(), if *side > 0.0 { "ccw" } else { "cw" }),
		Decision::Disc { disc, dropped, .. } => {
			let mut text = format!("radius {:.1} at ({:.1}, {:.1})", disc.radius, disc.center.x, disc.center.y);
			if !dropped.is_empty() {
				text += &format!(", after dropping {}", count(dropped.len(), "requirement"));
			}
			text
		}
		Decision::Route { plan } => {
			format!("{}, {}, {}", count(plan.waypoints.len(), "waypoint"), count(plan.legs.iter().map(Vec::len).sum::<usize>(), "corridor atom"), count(plan.doors.len(), "door edge"))
		}
		Decision::Space { outline, points } => format!("outline of {}, {}", count(outline.points.len(), "corner"), count(points.len(), "space atom")),
		Decision::Region { region, .. } => count(region.points.len(), "edge"),
	}
}

/// Every form the decision column takes, with its meaning.
pub fn decisions_key() -> Vec<(String, String)> {
	[
		("*n* rooms, *m* default connections", "The room count, and how many connections were added beyond those required so every room is reachable."),
		("arrive at *b* at *x*°, winding cw/ccw", "The angle the path enters room b at (0° straight, 90° from the side, 180° from behind), and which way it winds round b: clockwise or counter-clockwise."),
		("radius *r* at (*x*, *y*)", "The room's disc: its radius and centre in metres. \"after dropping n requirements\" means the room's requirements conflicted, leaving no position until placement dropped the lowest-priority ones (exceptional)."),
		("*w* waypoints, *c* corridor atoms, *d* door edges", "The route: its bends (waypoint discs), the corridor atoms of its legs with a gap, and the door edges along it from the first room to the second."),
		("outline of *n* corners, *s* space atoms", "The world's outline polygon, and the atoms filling the space between rooms and passages."),
		("*n* edges", "The atom's region: a polygon of n edges."),
	]
	.into_iter()
	.map(|(a, b)| (a.to_string(), b.to_string()))
	.collect()
}

/// "1 room", "2 rooms".
fn count(n: usize, noun: &str) -> String {
	if n == 1 { format!("1 {noun}") } else { format!("{n} {noun}s") }
}

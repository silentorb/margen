//! Margen's solvers, one module per kind of unknown. The table in [`solver_table`] is the whole
//! integration, stated in one place: for each unknown, the first solver that applies decides it.
//! Solvers share domain functions (geometry, and requirements as their own checks), never each
//! other.

pub mod approach;
pub mod forces;
pub mod region;
pub mod route;
pub mod space;
pub mod subdivision;
pub mod topology;

use margen_rsp::{RspPoint, RspRegion};
use mythic_dice::Dice;

use crate::atoms::PassagePlan;
use crate::model::{RequirementsConfig, RoomId};
use forces::Link;
use margen_resolution::{Solver, StatementId, Task};
use margen_rsp_generation::{RspEdgeSource, RspGraphSplit, RspSplitForm};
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
	Forms { level: i32, forms: Vec<(usize, RspSplitForm)> },
	Split { parent: usize, split: RspGraphSplit },
	/// A room's links to its placed neighbours, the position they give it, and the requirements
	/// the solver had to drop to find them.
	Links { room: RoomId, position: RspPoint, links: Vec<Link>, dropped: Vec<(StatementId, String)> },
	Route { plan: PassagePlan },
	Space { outline: RspRegion, points: Vec<RspPoint> },
	Region { atom: usize, region: RspRegion, sources: Vec<RspEdgeSource> },
}

/// The solver table: the solvers that answer generation's questions. Order is preference: the
/// first applicable solver wins.
pub fn solver_table<'a>() -> Vec<MargenSolver<'a>> {
	vec![
		Solver { name: "tree-completion", description: "Topology: settles the room count and adds random connections until every room is reachable.", applies: topology::applies, solve: topology::solve },
		Solver { name: "seeded-approach", description: "Approach: picks an arrival angle within the approach's range and a winding side, from the seed.", applies: approach::applies, solve: approach::solve },
		Solver { name: "form-pool", description: "Forms of a level: RSP's per-level form pool, binary, ternary open and ternary closed in proportions set by the loop weight, shuffled over the level's nodes.", applies: subdivision::applies_forms, solve: subdivision::solve_forms },
		Solver { name: "pattern-split", description: "Split of a node: RSP's split, its pattern oriented to the node's connections (jittered within its slack), each connection given to the nearest child, a ternary open side left out, and sibling edges along the pattern.", applies: subdivision::applies_split, solve: subdivision::solve_split },
		Solver { name: "forces", description: "Room links: the shortest distance to each placed neighbour that keeps every requirement in force and leaves every passage room for its doors, in a required direction or a seeded one among those reaching it (RSP's forces rule). With no candidate, drops the lowest-priority requirement constraining the room and tries again (provisional).", applies: forces::applies, solve: forces::solve },
		Solver { name: "winding-route", description: "Route of a connection with a known approach: winds through waypoint nodes round the second room so the path arrives at the chosen angle.", applies: route::applies_winding, solve: route::solve_winding },
		Solver { name: "straight-route", description: "Route of any other connection: straight between the two rooms.", applies: route::applies_straight, solve: route::solve_straight },
		Solver { name: "poisson-fill", description: "Space: the world outline (RSP's, around every node), and space atoms filled into what nodes and corridors leave (provisional).", applies: space::applies, solve: space::solve },
		Solver { name: "voronoi-cell", description: "Region: an atom's Voronoi cell among every site (RSP's atom cell), its polygon in the tiling.", applies: region::applies, solve: region::solve },
	]
}

pub fn describe_decision(decision: &Decision) -> String {
	match decision {
		Decision::Topology { rooms, defaults } => format!("{}, {}", count(*rooms, "room"), count(defaults.len(), "default connection")),
		Decision::Approach { to, angle, side, .. } => format!("arrive at {to} at {:.0}°, winding {}", angle.to_degrees(), if *side > 0.0 { "ccw" } else { "cw" }),
		Decision::Forms { forms, .. } => crate::statements::describe_forms(forms.iter().map(|(_, f)| *f)),
		Decision::Split { split, .. } => crate::statements::describe_split(split),
		Decision::Links { position, links, dropped, .. } => {
			let mut text = if links.is_empty() {
				format!("at ({:.1}, {:.1})", position.x, position.y)
			} else {
				links.iter().map(|l| format!("{:.1} m at {:.0}° from {}", l.distance, l.angle.to_degrees(), l.from)).collect::<Vec<_>>().join("; ")
			};
			if !dropped.is_empty() {
				text += &format!(", after dropping {}", count(dropped.len(), "requirement"));
			}
			text
		}
		Decision::Route { plan } => {
			format!("{}, {}, {}", count(plan.waypoints.len(), "waypoint node"), count(plan.legs.iter().map(Vec::len).sum::<usize>(), "corridor atom"), count(plan.doors.len(), "door edge"))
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
		("*n* binary, *m* ternary open, *k* ternary closed", "A level's form pool: how many of its nodes split into each pattern."),
		("*form* at *r*°, children *…*, exits → *…*", "A split: its pattern, turned to r°, its new child nodes, and the child each of the node's connections went to."),
		("at (*x*, *y*)", "The first room's position, in metres: it has no placed neighbour to link to."),
		("*d* m at *a*° from *n*", "A link: the room lies d metres from placed neighbour n, in direction a (0° east, 90° north). \"after dropping n requirements\" means the room's requirements conflicted, leaving no links until the solver dropped the lowest-priority ones (exceptional)."),
		("*w* waypoint nodes, *c* corridor atoms, *d* door edges", "The route: its bends (waypoint nodes), the corridor atoms of its longer legs, and the door edges along it from the first room to the second."),
		("outline of *n* corners, *s* space atoms", "The world's outline polygon, and the atoms filling the space between nodes and corridors."),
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

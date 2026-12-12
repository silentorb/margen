//! The decision queue: decisions are resolved highest priority first and locked; later
//! decisions only add facts.
//!
//! With one level of detail the queue has three phases: requirement decisions (by their
//! priority), the default patterns, then placements (by room priority, growing along
//! connections from the most important room).

use std::cmp::{Ordering, Reverse};
use std::collections::{BTreeSet, BinaryHeap};

use mythic_dice::Dice;

use crate::facts::{is_active, Facts};
use crate::model::{requirement_rooms, Decision, Dropped, GenerationError, LogEntry, Requirement, RequirementKind, RequirementsConfig, RoomId, World};
use crate::patterns::{apply, apply_defaults};
use crate::placement::{place_room, Placed};

#[derive(Clone, Copy, Debug, PartialEq)]
struct Priority(f32);

impl Eq for Priority {}

impl PartialOrd for Priority {
	fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
		Some(self.cmp(other))
	}
}

impl Ord for Priority {
	fn cmp(&self, other: &Self) -> Ordering {
		self.0.total_cmp(&other.0)
	}
}

/// Phase, then priority, then first queued first.
type Key = (u8, Priority, Reverse<u64>);

const PHASE_REQUIREMENTS: u8 = 2;
const PHASE_DEFAULTS: u8 = 1;
const PHASE_PLACEMENT: u8 = 0;

struct Queue {
	heap: BinaryHeap<(Key, Decision)>,
	sequence: u64,
}

fn push(queue: &mut Queue, phase: u8, priority: f32, decision: Decision) {
	queue.heap.push(((phase, Priority(priority), Reverse(queue.sequence)), decision));
	queue.sequence += 1;
}

/// Generate a world from a seed and requirements.
pub fn generate(seed: i32, requirements: &[Requirement], config: &RequirementsConfig) -> Result<World, GenerationError> {
	validate_input(requirements)?;
	let mut dice = Dice::new(seed);
	let mut facts = Facts::default();
	let mut queue = Queue { heap: BinaryHeap::new(), sequence: 0 };
	let mut dropped: Vec<Dropped> = Vec::new();
	let mut log = Vec::new();
	let mut placed: Placed = Vec::new();
	for (index, requirement) in requirements.iter().enumerate() {
		push(&mut queue, PHASE_REQUIREMENTS, requirement.priority, Decision::Requirement(index));
	}
	push(&mut queue, PHASE_DEFAULTS, 0.0, Decision::Defaults);
	while let Some((_, decision)) = queue.heap.pop() {
		match decision {
			Decision::Requirement(index) => {
				let outcome = match apply(index, &requirements[index], &facts, config) {
					Ok(next) => {
						facts = next;
						"committed".to_string()
					}
					Err(reason) => {
						facts.dropped.insert(index);
						dropped.push(Dropped { requirement: index, reason: reason.clone() });
						format!("dropped: {reason}")
					}
				};
				log.push(LogEntry { decision: Decision::Requirement(index), outcome });
			}
			Decision::Defaults => {
				let (next, added) = apply_defaults(&facts, &mut dice);
				facts = next;
				log.push(LogEntry { decision: Decision::Defaults, outcome: format!("{} rooms, {added} default connections", facts.rooms) });
				let first = (0..facts.rooms).max_by(|a, b| room_priority(*a, &facts, requirements).total_cmp(&room_priority(*b, &facts, requirements)).then(b.cmp(a))).unwrap();
				push(&mut queue, PHASE_PLACEMENT, room_priority(first, &facts, requirements), Decision::Place(first));
			}
			Decision::Place(room) => {
				if placed.iter().any(|(id, _)| *id == room) {
					continue;
				}
				let (placed_room, newly_dropped) = place_room(room, &placed, &mut facts, requirements, config, &mut dice)?;
				let outcome = format!("radius {:.1} at ({:.1}, {:.1}){}", placed_room.radius, placed_room.center.x, placed_room.center.y, if newly_dropped.is_empty() { String::new() } else { format!(", dropped {:?}", newly_dropped.iter().map(|d| d.requirement).collect::<Vec<_>>()) });
				dropped.extend(newly_dropped);
				placed.push((room, placed_room));
				log.push(LogEntry { decision: Decision::Place(room), outcome });
				let neighbours: BTreeSet<RoomId> = facts.connections.keys().filter_map(|(a, b)| if *a == room { Some(*b) } else if *b == room { Some(*a) } else { None }).collect();
				for neighbour in neighbours {
					if !placed.iter().any(|(id, _)| *id == neighbour) {
						push(&mut queue, PHASE_PLACEMENT, room_priority(neighbour, &facts, requirements), Decision::Place(neighbour));
					}
				}
			}
		}
	}
	placed.sort_by_key(|(id, _)| *id);
	Ok(World {
		rooms: placed.into_iter().map(|(_, room)| room).collect(),
		connections: facts.connections.keys().copied().collect(),
		dropped,
		log,
	})
}

/// A room's priority: the highest of the active requirements that refer to it (0 if none).
fn room_priority(room: RoomId, facts: &Facts, requirements: &[Requirement]) -> f32 {
	requirements
		.iter()
		.enumerate()
		.filter(|(index, requirement)| is_active(facts, *index) && requirement_rooms(&requirement.kind).contains(&room))
		.map(|(_, requirement)| requirement.priority)
		.fold(0.0, f32::max)
}

/// Malformed input is an error, not a conflict.
fn validate_input(requirements: &[Requirement]) -> Result<(), GenerationError> {
	use std::f64::consts::PI;
	for (index, requirement) in requirements.iter().enumerate() {
		let invalid = |reason: &str| Err(GenerationError::InvalidRequirement { requirement: index, reason: reason.to_string() });
		if !(0.0..=1.0).contains(&requirement.priority) {
			return invalid("priority must be in [0, 1]");
		}
		match &requirement.kind {
			RequirementKind::RoomCount(_) => {}
			RequirementKind::Connected(a, b) if a == b => return invalid("a room can't connect to itself"),
			RequirementKind::Connected(..) => {}
			RequirementKind::Chain(rooms) | RequirementKind::Loop(rooms) => {
				let minimum = if matches!(requirement.kind, RequirementKind::Loop(_)) { 3 } else { 2 };
				let unique: BTreeSet<_> = rooms.iter().collect();
				if rooms.len() < minimum || unique.len() != rooms.len() {
					return invalid("needs enough distinct rooms");
				}
			}
			RequirementKind::Direction { from, to, tolerance, .. } => {
				if from == to || !(0.0..PI).contains(tolerance) {
					return invalid("needs two rooms and a tolerance in [0, π)");
				}
			}
			RequirementKind::SizeRange { min, max, .. } => {
				if min > max {
					return invalid("min above max");
				}
			}
			RequirementKind::DistanceRange { a, b, min, max } => {
				if a == b || min > max {
					return invalid("needs two rooms and min ≤ max");
				}
			}
		}
	}
	Ok(())
}

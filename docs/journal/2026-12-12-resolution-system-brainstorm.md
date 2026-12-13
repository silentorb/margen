*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-12.*

# The resolution system

This follows the [nesting brainstorm](2026-12-12-requirements-nesting-brainstorm.md) and reshapes the [requirements prototype](../requirements-prototype.md)'s decision queue.

## The idea

You saw that the priority and decision system could grow into a general system of its own, the **resolution system**, which resolves a problem made of **requirements** and **unknowns**.

- A configurable set of **solvers** takes the requirements, the unknowns and the output state (the knowns) and outputs **decisions**. A separate operation converts decisions into new knowns and unknowns.
- **Knowns are requirements.** All commitments are a form of requirement, and the whole process is one of gradual definition.
- Margen leverages the system. Once this direction is out of the prototype stage, the system could have its own crate.
- **Decision-log tables** beside the drawings, to see how the flow plays out.
- Each solver is aware of its relevant requirements, both the current ones and, conceptually, those requirement types. Solvers don't need to be aware of other solvers.

## The forces

This is a more practical take on an idea you had many years ago: a world generation system of **forces**, each taking turns modifying the world. Every major aspect of world generation had a force championing that concern and applying it.

The problem was **integration**. Forces conflicted with each other, and it was easy to fall into infinite loops of one force undoing the previous force's changes.

The new idea differs in three ways:
- **Requirements and solvers are kept separate,** where forces mixed the two.
- **There is no backing up.** Decisions are locked and only add.
- **The integration is narrower.**

Integrating heterogeneous solvers is still one of the biggest challenges, but you think it may be manageable. Solver integration has to be implemented one way or another, modularly or hard-coded. Part of the key is that each unknown has a type and relevant requirements, and a solver is selected from the unknown and its requirements. As unknowns are solved, new **localized requirements** may be added: parts of the world may have requirements the rest of the world doesn't.

## Priority: a watch item

Some hierarchical priority makes sense: if a building is high priority, its rooms probably are too. But to some degree, priority should be dictated by what is immediately solvable. A high-priority unknown may have a lower-priority unknown as a practical prerequisite. Priority may need to be more dynamic.

For now it stays predefined and cascading, and this is a possible issue to watch. Inherited priority already covers declared prerequisites: an unknown waited on by higher-priority unknowns goes at their priority.

## Decisions

- **One store.** Given requirements and decided knowns are statements in one add-only store, each with an origin (given, or the decision that made it), a scope and an optional parent.
- **Solvers replace patterns** in the prototype's terms. In your words: "Patterns are a useful concept but difficult to apply. Solvers lose a little of the conceptual richness that patterns convey but solvers are much more practical."
- **Logs in Markdown,** for the first few seeds (0–3) of each ladder step and conflict scenario.
- **The system lives in the prototype crate for now,** with no margen types, and gets its own crate later.

## Built

- [resolution.md](../resolution.md) describes the general system: vocabulary, the loop, the invariants and the watch items.
- [requirements-prototype.md](../requirements-prototype.md#resolution) has margen's unknowns and solver table.
- [Task 0012](../../tasks/0012-resolution-system.md) tracks it.

## Requirements enter; conflicts are the exception (2026-12-13)

Reading the first decision logs, you found admission getting too much attention. The prototype had modeled "is this requirement admitted or dropped?" as an unknown, with a solver per requirement family.

- **Canonical unknowns are generation's questions:** the ones that, once answered, mean generation is finished (minus possible post-processing passes). Whether a requirement needs to be dropped is not a goal generation pursues. It happens along the way.
- **The system doesn't vet requirements.** By default every requirement is fulfilled, and the system tries its best to fulfil them all. Dropping one is exceptional behaviour.

So requirements now **enter** the store in priority order, a parent before its children, and are in force by default. A **conflict** with a higher-priority or essential requirement drops one, with whatever refines it. Admission is gone from the code, the docs and the logs. The unknowns are only the questions: topology, approaches, discs, routes, space and regions. The worlds are unchanged.

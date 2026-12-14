# The resolution system

The resolution system resolves a **problem**: a set of **requirements** and **unknowns**. Every requirement is meant to be fulfilled; the unknowns are the questions generation answers, and once all are answered the world is generated. A configured table of **solvers** takes each unknown in turn, with its relevant requirements and what is already known, and returns a **decision**. A separate **conversion** turns each decision into new knowns and unknowns. The whole process is gradual definition: every known is a requirement narrowed further, down to an exact value.

It is its own crate, `margen_resolution`, with no margen types, so other layers can use it. The [requirements prototype](requirements-prototype.md) is its first domain. RSP's features are being ported into the prototype as decisions before the flow goes back to RSP ([journal](journal/2026-12-14-rsp-into-the-prototype-brainstorm.md)). See the [brainstorm](journal/2026-12-12-resolution-system-brainstorm.md) and [task 0012](../tasks/0012-resolution-system.md).

## Vocabulary

- **Statement:** one entry in the store. It is a requirement, given as input or decided. Each statement has:
  - a priority;
  - an **origin**: given (input *i*), decided (by decision *n* of the log), or entered (added when requirement *s* entered);
  - an optional **parent**, the statement it refines;
  - a **scope**: the whole world, or the nodes it constrains;
  - a **status**: waiting (given, not yet entered), active (in force), or dropped with a reason.
- **Known:** a decided statement. Knowns and requirements share one store, because every commitment is a form of requirement.
- **Entering:** given requirements enter the store in priority order and come into force. A requirement entering may add requirements and post unknowns (the domain's `enter` rule says which).
- **Conflict:** the exception. A requirement that can't be fulfilled beside those already in force (higher priority, so entered earlier) or an essential requirement is dropped with the reason, along with everything refining it. The system never vets requirements: it tries to fulfil them all.
- **Unknown:** a question generation answers. It has a domain type, a priority, a scope, and prerequisites: groups of other unknowns, each group met once any one of its unknowns is resolved.
- **Relevant requirements** of an unknown: the statements in force (not dropped) whose scope overlaps the unknown's and whose type the domain says the unknown cares about. A localized requirement is one whose scope is a few nodes, so only unknowns there see it.
- **Solver:** an entry in the table, with a name, `applies(task)` and `solve(task, context) -> decision`. The task is the unknown, its relevant requirements and read access to the whole state. A solver knows the requirement types it handles. It never knows about other solvers.
- **Decision:** a solver's output, a domain value. It changes nothing by itself.
- **Conversion:** the domain operation that turns a decision into an **outcome**: new statements, new unknowns and dropped statements.

## The loop

`resolve(problem, rules, context)` repeats until no unknown is open:
0. **Enter** every waiting requirement: highest capped priority first, a parent before its children. Today only given requirements wait, so they all enter before the first question; a requirement that arrived waiting later would enter before the next decision.
1. **Pick** the highest-priority **ready** unknown (every prerequisite group met). Ties go to the earlier unknown.
2. **Select** the first solver in the table that applies. Table order is preference.
3. **Solve**, then **convert**, then apply the outcome to the store and **log** it.

**Priority is predefined and cascading:**
- a statement's priority is capped by its ancestors' (a child never outranks its parent);
- an unknown waited on by higher-priority unknowns inherits the highest of their priorities, so a lower-priority unknown that a higher-priority one needs goes first.

**Invariants:**
- **Add-only:** statements and unknowns are never removed or changed, except a statement's status. Dropping a statement drops its descendants with it ("its parent [p] was dropped"). There is no backing up.
- **Solvers are independent:** they share domain functions (geometry, and requirements as their own checks), never each other. The solver table is where integration is stated, in one place.
- **Unknowns are only questions:** whether a requirement holds is not an unknown. A conflict is the exceptional case, handled as requirements enter (and by solvers' own fallbacks, such as the links solver's).
- **Bounded:** a run stops after `max_decisions`, so a conversion that keeps posting unknowns can't loop forever.
- **Failure is reported state:** no applicable solver, a solver that fails, a stall (open unknowns but none ready) and the bound all end the run with a `Failure` and the state so far, never a panic or a hang.

## The log

Each requirement's entry is recorded on its own: its priority, any conflict and what it dropped, and what it added and posted.

Each decision logs:
- the unknown, the solver, and its own and effective priority;
- the relevant requirements it saw;
- a summary of the decision;
- what conversion added, posted and dropped.

Each solver also carries a one-line description. `decisions_markdown` writes the decisions as a Markdown table, naming given requirements by their input number and counting decided ones. `columns_key` and `solvers_key` (built from the solver table) give key tables, and the domain adds keys for its unknown and decision terms. `statements_markdown` writes the whole store, for when the details matter. The prototype writes one file per ladder step and conflict scenario, beside its drawings.

## Watch items

- **Dynamic priority.** Priority is predefined now. Some of it may need to come from what is immediately solvable: a high-priority unknown may depend in practice on a lower-priority one. Inherited priority covers the declared prerequisites. Watch for cases it misses.
- **One domain so far.** The seams (relevance, conversion, the solver table) are shaped by one domain. A second user may reshape them. One limit already seen: `applies` sees only the task, so whatever a solver needs to decide whether it applies has to be in the store.

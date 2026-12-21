---
id: 12
title: Resolve worlds through a general resolution system of independent solvers
status: done
area: requirements-prototype
created: 2026-12-12
related:
  - docs/resolution.md
  - docs/requirements-prototype.md
  - docs/journal/2026-12-12-resolution-system-brainstorm.md
---

## Goal

A general **resolution system**: a problem of requirements and unknowns, decided by a configured table of independent solvers, with decisions converted into new knowns and unknowns in one add-only store. The requirements prototype is its first domain.

## Context

The prototype's decision queue hard-wired its decision kinds, the code resolving them and its state together. The resolution system separates them, keeps requirements apart from solvers (where the old forces system mixed them), and states solver integration in one table ([brainstorm](../docs/journal/2026-12-12-resolution-system-brainstorm.md)).

## Constraints

- No backing up: statements are only added, and drops are recorded.
- Solvers share domain functions, never each other.
- The generic module has no margen types, so it can become its own crate.
- Constructive steps; trial and error only as inventoried provisional methods ([distilled-creativity.md](../docs/distilled-creativity.md), [fallbacks.md](../docs/fallbacks.md)).

## Open questions

- **Dynamic priority:** should priority partly come from what is immediately solvable, beyond inheritance through declared prerequisites?
- **The separate crate:** when the direction leaves the prototype stage.
- **A second domain:** whether its needs reshape the seams (relevance, conversion, the solver table).

## Done when

- The prototype runs on the system with its ladder and conflict scenarios unchanged in outcome, and writes decision logs beside its drawings. Then the open questions move to their own tasks.

## Notes

- 2026-12-12: built. `resolution/` holds the generic engine and its Markdown log; margen's statements, unknowns, solvers and conversion replace the queue, facts and patterns. Every ladder step and conflict scenario keeps its outcome, and `<name>.decisions.md` is written for seeds 0–3.
- 2026-12-13: decision logs reworked for a general sense of the flow (one seed, keys to every column and term). Admission unknowns removed: requirements enter in priority order and are in force by default, and only a conflict drops one ([journal](../docs/journal/2026-12-12-resolution-system-brainstorm.md#requirements-enter-conflicts-are-the-exception-2026-12-13)). Worlds unchanged per seed.
- 2026-12-21: **closed.** The system is its own crate (`margen_resolution`), and its one domain is now RSP's layout, which has several kinds of unknowns (arrangement, splits, spacings) and conflicts as requirements enter ([task 0014](0014-rsp-layout-on-the-decision-system.md)). Dynamic priority stays a watch item in [resolution.md](../docs/resolution.md#watch-items).

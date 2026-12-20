# Agent notes — margen

## Project

Engine-agnostic **Rust** world generation library with a **C ABI** for hosts. No Godot or Unreal APIs in this tree.

The workspace is **many small crates**. Unreal **modules** map to Cargo **crates** (not Rust modules). Catch-all UE modules (e.g. MythicSimulation) are split further into focused crates. There is **no** umbrella `mythic` or `margen` crate.

| Area | Crates | Role |
|------|--------|------|
| **Generation** | `margen_generation`, `margen_generation_graphing`, `margen_generation_structure`, `margen_generation_graphing_analysis`, `margen_generation_population`, `margen_generation_surfacing` | UE Generation* modules, one crate each (DAG enforced by Cargo). |
| **RSP (experimental)** | `margen_rsp`, `margen_rsp_generation`, `margen_rsp_realization` | Relative Space Partitioning model, generators and realization: articulation, modules and the scene (parallel to hex pipeline). See [`docs/rsp.md`](docs/rsp.md). |
| **Resolution** | `margen_resolution` | The general resolution system: requirements and prioritized unknowns, decided by a table of independent solvers into one add-only store, with decision logs. No margen types. Used by RSP's layout and the requirements prototype. See [`docs/resolution.md`](docs/resolution.md). |
| **Requirements (prototype)** | `margen_requirements` | Worlds of nodes on RSP's own graph, placement and atom claims, from a seed and prioritized requirements, decided by solvers through the resolution system (`margen_resolution`), verified by a traceable ladder of design steps. Outside the RSP flow and the C ABI. Kept as a reference: RSP's layout is moving onto the resolution system itself ([task 0014](tasks/0014-rsp-layout-on-the-decision-system.md)). See [`docs/requirements-prototype.md`](docs/requirements-prototype.md) and [`docs/resolution.md`](docs/resolution.md). |
| **C ABI** | `margen_ffi` | `cdylib` / `staticlib`; header [`include/margen.h`](include/margen.h). |

**Mythic** utilities (`mythic_math`, `mythic_dice`, `mythic_distribution`, …) live in the sibling repo **mythic-rs** (`../mythic-rs`), a suite of engine-agnostic game libraries. margen takes Cargo path dependencies on them through the root `[workspace.dependencies]`, and crates use `{ workspace = true }`. General-purpose utilities belong there, not here.

Godot integration: sibling repo **margen-godot** (GDExtension calling the C ABI). Game-specific generation glue for Marloth belongs in the **marloth** Godot repo (likely C#) when needed—not here early.

## Layout

| Path | Purpose |
|------|---------|
| [`crates/margen_generation*/`](crates/) | Generation pipeline crates |
| [`crates/margen_rsp*`](crates/) | Experimental RSP model + generation |
| [`crates/margen_ffi/`](crates/margen_ffi/) | C ABI |
| [`include/margen.h`](include/margen.h) | Hand-written C header |
| [`docs/`](docs/) | Design / port docs |
| [`tasks/`](tasks/) | Task files, one per task; see [`tasks/README.md`](tasks/README.md) |

## Conventions

- **Rust style:** Follow [docs/rust-style.md](docs/rust-style.md) — plain data, free functions, flat pipeline steps.
- **Crate policy:** Unreal module ≡ at least one Cargo crate. Prefer more focused crates over catch-alls. **Forbidden:** collapsing multiple UE modules into one crate, or inventing umbrella/facade crates (`margen`).
- **Line endings:** Unix (LF). See [`.gitattributes`](.gitattributes) and [`.editorconfig`](.editorconfig).
- Prefer a **late engine boundary**: generation outputs datasets; engines convert later via the C ABI.
- **Abstract to concrete:** each generation stage stays as abstract as it can and concrete concerns enter as late as possible; earlier stages are never shaped by later stages' needs; later steps realize earlier intent and never clean it up; break the transition into many small, almost primitive steps; call out where a step introduces a concrete concept. See [docs/abstract-to-concrete.md](docs/abstract-to-concrete.md).
- **Coordinates:** Rust and the C ABI use **right-handed Z-up** (+X right, +Y north/forward, +Z up). See [docs/coordinates.md](docs/coordinates.md). Hosts convert at the boundary.
- **Tasks:** check [`tasks/`](tasks/) for open work related to your change; follow [`tasks/README.md`](tasks/README.md) when adding or updating tasks.
- Dice lives in **`mythic_dice`** (mythic-rs); generation crates must not own RNG utilities.
- **Distilled creativity:** margen doesn't invent; prefer constructive, correct-by-construction steps over generate-and-test (rejection sampling, retry loops, backtracking, stochastic optimisation); variety comes from adding patterns. See [docs/distilled-creativity.md](docs/distilled-creativity.md).
- **Flexible settings:** numeric settings change what worlds are like, never whether they work. Minimize tolerance thresholds and avoid narrow ranges; needing to measure or tune a value until things work is a warning sign of a brittle design, so raise it as a design problem. See [docs/flexible-settings.md](docs/flexible-settings.md).
- **Randomness:** use sparingly. Build a deterministic result first and layer bounded variation on top; consider deterministic noise; call out any use of randomness as a core driver in the feature's doc. See [docs/randomness.md](docs/randomness.md).
- **Friction:** If an Unreal construct would force awkward Rust, redesign with existing margen types—or stop and report (see rust-style). Do not copy UE patterns just to stay close to the reference source.

## Unreal reference policy

Unreal `Source/` / `Plugins/` are a **behavioral / feature reference**, not a template to mirror line-by-line.

- Preserve **player-visible and pipeline outcomes** for the feature being ported.
- **Implementation may differ**: types, control flow, intermediate maps, and folder layout inside a crate need not match Unreal.
- Prefer **existing margen types and APIs**; design clean flat steps for this stack. Do not reintroduce UE-only patterns (UObject graphs, `TFixedAllocator` bags, compressed `FIntVector` keys, dead branches) unless they earn their keep.
- **Crate mapping:** Unreal module → at least one Cargo crate. Internal modules need **not** mirror UE folders 1:1. No umbrella/facade crates.
- Coordinates always adapt into RH Z-up (`rh-z-up-coordinates`).

## Logic improvement classes

**Improvement classes** gate intentional **outcome** divergences from Unreal reference behavior (bug fixes / deliberate product changes)—not stylistic redesigns. New classes must be proposed and approved once; then document them here so later matching fixes do not need re-approval.

| Class | Meaning |
|-------|---------|
| `partial-branch-bug` | One control-flow branch implements the intended effect; a sibling branch silently skips it. Fix the incomplete branch. |
| `empty-input-sentinel` | Do not plant fake sentinel elements for empty inputs; keep consumers empty-safe (no-op / early return / explicit min-size contract) so the pipeline still runs. |
| `incorrect-traversal-endpoint` | Traversal advances the wrong node/edge endpoint. Fix the walk; add a test when practical. |
| `rh-z-up-coordinates` | Canonical space is right-handed Z-up (+Y north), not Unreal left-handed / south-positive hex tables. Adapt ports into this basis; see [docs/coordinates.md](docs/coordinates.md). |

## Reference (Unreal port source)

In the marloth workspace:

- `unreal-marloth` → Unreal `Source/` (Generation*, Modeling, …)
- `unreal-marloth-plugins` → Unreal `Plugins/` (Mythic, MythicTesting, …)

Historical C++ near-copy: git branch **`archive/cpp-port`** (superseded policy; do not use as the style target).

## Build

Requires the sibling **mythic-rs** checkout at `../mythic-rs`.

```bash
cargo test
cargo build -p margen_ffi --release
```

## Docs

- [docs/rust-style.md](docs/rust-style.md) — living Rust style
- [docs/overview.md](docs/overview.md) — margen goals, port roadmap
- [docs/coordinates.md](docs/coordinates.md) — right-handed Z-up contract and host maps
- [docs/surfacing.md](docs/surfacing.md) — face IR through `RenderFace`
- [docs/population.md](docs/population.md) — placeables and actor placements
- [docs/rsp-realization.md](docs/rsp-realization.md) — design direction (baseline built) for RSP after layout: owned convex atoms, feature modules, junctions with baseline and consensus alternatives
- mythic-rs [docs/overview.md](../mythic-rs/docs/overview.md) — Mythic crates and UE plugin scope
- [docs/cpp-style.md](docs/cpp-style.md) — archived C++ pointer

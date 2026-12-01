# Mythic

**Mythic** is a general-purpose utility layer—not world generation. The name continues a long habit of calling engine utility layers “Mythic” across homemade engines and Unreal plugins.

In Unreal, the **Mythic** plugin contained multiple modules (`MythicSimulation`, `Resourceful`, `MythicClient`, …). In this repository those become **separate Cargo crates** when ported—never one catch-all `mythic` package. **MythicSimulation** itself was already too broad; its ported surface is split by concern.

## Unreal sources

Workspace folder **`unreal-marloth-plugins`** → host `/mnt/e/dev/games/marloth/Plugins`:

| Plugin | Modules |
|--------|---------|
| Mythic | MythicSimulation, MythicClient, Resourceful, ResourcefulClient, ResourcefulEditor |
| MythicTesting | MythicTesting |

Generation depended primarily on **MythicSimulation** (`Dice`, math, distribution helpers).

## Ported crates (Rust)

| Crate | Contents |
|-------|----------|
| `mythic_math` | `Vector2i`, `Vector3i`, `Vector2`, `Vector3` (f32) |
| `mythic_dice` | `Dice`, `get_static_dice`, `psuedorandom` (`StdRng`; not bit-identical to C++ `std::mt19937`) |
| `mythic_distribution` | `shuffle_vec`, `select_many_ordered` (depends on `mythic_dice`) |
| `mythic_resourceful` | Resourceful: a `StatRegistry` built from caller data, with attributes (unbounded) and resources clamped to `[0, max]`, where max is an attribute or absent. Each owner has a `StatBlock`. Modifiers combine as a pure fold, `(base + Σ add) × (1 + Σ percent / 100)`. Also `modify_resource`/`set_resource` returning `ResourceChange`, and atomic `can_pay`/`pay`. All values are `f64`, and NaN/∞ are rejected. No serde, no game stat names. Consumed by Marloth's `marloth_sim` as a Cargo path dependency. |

Inline/fixed SmallVector containers from the C++ port are **not** reimplemented; callers use `Vec` / arrays unless size semantics prove load-bearing.

## Not ported yet (future crates when needed)

| Future crate | UE source | Notes |
|--------------|-----------|-------|
| `mythic_client` | MythicClient | UI-bound → often stays in engine hosts |
| `mythic_dotenv` | DotEnv | Engine-agnostic candidate |
| — | ActorBounds, raycasting, meshes, gizmos, editor | Stay in engine integrators |

Do **not** create a `mythic` or `mythic_simulation` facade crate.

### `mythic_resourceful` port notes

Unreal's Resourceful stored an `int32` base and percentage per attribute, mutated them in place, and broadcast `changed` delegates (`FAttribute`, `UIntValue`). The port differs on purpose:

- **`f64` everywhere.** Integer fixed-point and the accumulators that worked around it are not ported. Rates such as regen apply `rate × dt` directly.
- **Derived, not mutated.** The effective values are recomputed from base values plus the owner's modifier list (`refresh`). Removing a modifier is just removing it from the list and refreshing; there's no paired "undo" arithmetic to keep in sync.
- **Returned changes instead of delegates.** Resource operations return `ResourceChange { previous, current }`.
- **Resources clamp at 0** as well as at max. Unreal clamped only at max, with max 0 meaning unbounded; here "no max" means unbounded.
- Not ported because nothing consumes them yet: `UResourceDefinition` visualization (UI), weight, conversions, and transfers between containers.

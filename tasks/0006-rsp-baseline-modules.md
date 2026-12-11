---
id: 6
title: Build the RSP baseline modules and scene output
status: done
area: rsp-realization
created: 2026-12-10
related:
  - docs/rsp-realization.md
  - docs/rsp.md
  - tasks/0005-rsp-junction-baseline.md
---

## Goal

Realize rooms inside their floor contracts with baseline modules, mesh the articulation's forms, and output a scene description hosts can load and walk through (build step 3 in [rsp-realization.md](../docs/rsp-realization.md#open-questions-and-next-steps)).

## Context

Articulation ([task 0005](0005-rsp-junction-baseline.md)) gives forms and contracts but no geometry. The design asks for features realized by modules from pools, dice per feature path, checked contracts, and a scene description (chunks, instances, metadata) rather than one mesh.

## Constraints

- [Compose, don't extend](../../mythic-godot/docs/design.md): modules are functions in pools.
- [Randomness](../docs/randomness.md): bounded variation, seeded per feature path.
- Late engine boundary: margen outputs data; hosts own assets and rendering.

## Done when

- Room features are realized by pooled modules, with contract checks and path dice.
- Every opening has a threshold; forms are meshed by their articulations.
- The scene is validated over the property sweep and exposed over the C ABI.
- Both games load it in `rsp_world_debug` with collision and a player spawn.

## Notes

- 2026-12-10: Decided: the playable 3D scene now; the module mechanism real but minimal; the threshold belongs to the junction's articulation; 4 m per gap as a Godot-side `unit_scale` until absolute scale.
- 2026-12-10: Built ([rsp.md](../docs/rsp.md#baseline-modules-and-scene)). All 600 maps are valid. Rooms per map: median 14, max 311. Triangles per map: median 2 916, max 63 888, hidden faces included.
- The previous flow's skinning (crate, doc and Godot node) was removed. Its ideas that still applied (closed solids, extrusion, closed-mesh checks) are in the new scene.
- Open: how the block-out reads at human scale (acute-corner wedges, thick posts at sliver gaps, rooms about 1 gap across), to judge on the first walk; hidden-face culling.

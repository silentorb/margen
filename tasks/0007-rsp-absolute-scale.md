---
id: 7
title: Build RSP absolute scale
status: done
area: rsp-layout
created: 2026-12-11
related:
  - docs/rsp-flow.md
  - docs/rsp.md
---

## Goal

Turn the relative layout into metres at one point in the flow (absolute scale), instead of passing a scale through every stage or having the host scale the result afterwards.

## Context

Before absolute scale, every stage after distance resolution took `gap` as a parameter and every realization size was a multiple of it (the "cell size passed everywhere" pattern of the previous margen, in small form), and hosts multiplied the mesh by a `unit_scale`. Fixed-size elements (prefabs, headroom, stairs) could not be expressed.

## Done when

- Graph subdivision through distance resolution stay relative; absolute scale multiplies the placement by the gap in metres.
- Later stages read the gap from the placement and take no scale parameter.
- Realization sizes are metres, with a fit check against the gap.
- Hosts get metres; `unit_scale` is gone.

## Notes

- 2026-12-11: Decided: the existing `gap` input becomes metres (default 4); `MargenRspWorldMesh.unit_scale` is removed.
- 2026-12-11: Built ([rsp.md](../docs/rsp.md#absolute-scale)). Distance resolution is linear in the gap, and the sweep reproduces the old results exactly at 4 m once articulation's epsilon is made relative to the gap. Open: which sizes should be fixed and which follow the gap, decided with the first fixed-size element.

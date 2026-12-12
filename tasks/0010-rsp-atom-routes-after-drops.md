---
id: 10
title: Find a door-wide route for every connection after yield's drops
status: open
area: rsp-layout
created: 2026-12-12
related:
  - docs/rsp.md
  - tasks/0009-rsp-priority.md
---

## Goal

Atoms always realize every connection: a shared door-wide wall or a route through free atoms, on every map yield produces.

## Context

With priority and yield ([task 0009](0009-rsp-priority.md)), about 2 in 100 depth-5 maps fail in atoms with `NoPassage`: once drops pack the rooms tighter, a connection whose rooms don't share a door-wide wall finds no route through atoms that are still free (earlier routes may have claimed them). Depths 0–4 have no failures. The realization sweep accepts up to 2 such failures at depth 5 (`ACCEPTED_DEPTH_5_NO_PASSAGE`) until this is done.

## Open questions

- Is it route order (earlier routes taking the free atoms a later one needs), too little free space, or walls narrower than a door between the free atoms?
- Should the cause be fixed in atoms (routing all connections together, or reserving space for routes), or upstream (yield keeping room for the routes it would cut)?

## Done when

- The sweeps pass at depths 0–5 with no accepted failures, and `ACCEPTED_DEPTH_5_NO_PASSAGE` is gone.

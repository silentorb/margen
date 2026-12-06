*Written by Claude (AI agent) at the user's request: a review of the RSP layout process against the margen guidelines, done on 2026-12-06.*

# RSP layout against the guidelines

The guideline docs ([abstract-to-concrete.md](../abstract-to-concrete.md), [distilled-creativity.md](../distilled-creativity.md), [randomness.md](../randomness.md)) had just been written. This review tested them by comparing them with the current RSP layout process, to the letter and in spirit. The point was as much to judge the docs as the code. Scope: subdivision and metric layout (`margen_rsp`, `margen_rsp_generation`). Skinning comes in only where it uses layout output.

## The process as it stands

1. A unit square seeds one node.
2. Each pass shuffles a per-level form pool. It cuts every parent through its centroid at a random angle or rotation. In the final pass only, it rolls room radii and weights the cuts by them.
3. Each edge goes to the child that owns its doorway. Every constraint angle is recomputed from the new centroids.
4. Metric layout:
   - scales the partition to spring lengths built from the radii;
   - relaxes the points for 250 iterations (angle bands, springs, repulsion);
   - clamps each point into 80% of its cell;
   - scales up again if nodes ended up too close.
5. Skinning then throws the relaxed points away and puts every room at the centre of its cell's incircle.

## What follows the guidelines

- **Correct by construction:** the partition invariants and the overlap-free proof. The validator is an independent check, not a filter that throws output away.
- **Order first, then chaos:** form pools have deterministic proportions with random arrangement.
- **Abstract stages stay readable:** `RspHistory` keeps every coarse layer.
- **Scale-free subdivision:** geometry has no absolute scale during subdivision, apart from the radii.
- **Numeric solves:** area-matching bisection is a numeric solve with a known target, not generate-and-test.
- **Known debt is visible:** `rsp.md` already called out the random cuts, the Ternary Open drop and the radii.

## What the docs had not called out

These are now noted in [rsp.md](../rsp.md):

1. **Relaxation is downstream cleanup.** The metric layout relaxes points because centroids of randomly cut cells fit their constraints poorly. The 80% clamp and the clearance scale-up then correct the relaxation in turn.
2. **Relaxation is optimisation, not construction.** It runs a fixed iteration count with no guarantee, and `max_angle_residual` exists because it can fall short.
3. **The metric layout introduces absolute scale** (`preferred_edge_length`, `min_separation`), not only through the radii.
4. **A presentation concern shapes layout.** `min_separation` is sized so the preview's node markers don't overlap.
5. **Lower frequencies drift.** Inherited edge angles are recomputed from child centroids, and nothing keeps them near the parent's direction.
6. **Geometry is the source of truth, not the graph.** Constraints are read back from random geometry, so the abstract graph never states an intent for geometry to realize. This is the root of [task 0002](../../tasks/0002-rsp-neighbour-constraints-shape-cells.md).
7. **Form assignment ignores context.** The pools' proportions are ordered, but which parent gets which form is a shuffle. A sliver can get a ternary split.

Other observations, not callouts:

- The final pass behaves differently from earlier ones because of radii.
- Nothing bounds cell aspect ratio, so slivers occur. This is [task 0001](../../tasks/0001-rsp-clean-elegant-layouts.md)'s open question.
- `subdivide_rsp_pass` and `layout_rsp_metric_2d` each bundle several concerns, so they are far from "almost primitive".
- `RspLayer::radii` puts a concrete field on the abstract model type.
- Skinning's scale search (double, then bisect) and its composite refit are generate-and-test patterns, in a module already marked as an experiment.

## How well the docs worked

The checklists map directly onto the code. "Does it correct or reshape earlier output?" alone flags relaxation, clamping and clearance. The callout convention kept the known debt visible. Every gap above could be found with the existing guidelines; they were simply never recorded.

Open threads for the guidelines themselves:

- **Callouts lag new guidelines.** Nothing asks for feature docs to be re-audited when a guideline is added. `rsp.md` had been checked for randomness and radii, but not for intentional steps or distilled creativity.
- **Deterministic optimisation.** distilled-creativity names *stochastic* optimisation. It doesn't say whether deterministic iterative relaxation counts. A line separating a well-posed numeric solve from open-ended optimisation without a guarantee would settle it.
- **The frequency principle is a metaphor.** RSP needs an operational form, for example a bound on how far an inherited edge's direction may drift from its parent's.
- **Source of truth.** Nothing says whether an abstract stage's relations or its geometry carry intent.
- **Presentation and debug shaping generation.** Skinning's debug switches follow a "never changes the floor plan" rule, but only locally. No guideline says it in general.
- **"Sound" for low fidelity** has no measure yet. Task 0001 already holds this question.

*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-12.*

# Passages by construction

This session built priority ([task 0009](../../tasks/0009-rsp-priority.md)) and then started on the depth-5 passage failures it left ([task 0010](../../tasks/0010-rsp-passages-by-construction.md)). No product code came out of the passage work. It led to a step back from the shape of the whole flow ([decision queue](2026-12-12-rsp-decision-queue-brainstorm.md)), and task 0010 is paused until that direction is settled.

## Tuning abandoned

About 2 in 100 depth-5 atom maps fail with `NoPassage`: a connection gets neither a shared wall at least a door span (3.2 m) wide nor a route through free atoms. In both failures the rooms were neighbours sharing only walls of 2.4–2.8 m, and the only other way between them went through other rooms.

Changing how room rings seed was tried and abandoned. Failed depth-5 maps, of 100:

| Ring seeding | Failed maps |
|---|---|
| One atom faces the room's first connection (committed) | 2 |
| An atom faces every connection | 8 |
| The ring faces the nearest connected room | 7 |

Small seeding changes swing the result both ways: passages succeed by luck. You pointed out that this was resolving constraints by getting settings just right. Settings should mostly be flexible; some thresholds are needed for congruency, but this was past that.

**The structural problem:** a door-wide passage for every connection is a requirement, yet nothing builds it.
- Layout packs rooms as tightly as the requirements it models allow, and nothing reserves room for passages.
- Atoms seed rooms, fill randomly, relax, and only then search for each passage, one connection at a time.
- The door span, atom spacing and gap work together only statistically.

Task 0010 was reworded around building passages by construction.

## What the layout already guarantees

Measured over depths 3–5, with and without priority (about 50 000 connections):
- **No two connections cross.** The straight lines between connected rooms are planar.
- **Every connection has a clear corridor:** no other room's point comes within 0.87 gaps of the line between two connected rooms. The minimum is identical everywhere, which suggests a property of the patterns (a ternary split's third child sits cos 30° ≈ 0.87 gaps from the opposite side). It isn't proved.

So the corridor for a straight passage exists in the layout, and atoms lose it: room rings reach 5–8 m from their points, and the fill places walls wherever it falls.

## Reserve, then fill

A model proposed for passages:
1. Reserve shapes for the requirements first: each room's area, and a corridor at least a door span wide along each connection.
2. Build the atoms inside each reserved shape with walls known by construction (a corridor as a chain of atoms with door-wide walls across it; a single wall when the rooms are close).
3. Fill the rest as now; nothing random can block a passage.

One congruency relation would be checked up front, like `DoesNotFit`: a room's extent plus half a door span must fit within the corridor clearance the layout guarantees. With today's numbers it is tight (about 8 m against 8.7 m at a 10 m gap).

## Open questions

Left open when the session moved on to the flow:
- Does a passage become an owner of its own (later carrying space allocation's connection kinds)?
- Is it a stage of its own between absolute scale and ownership? (Under the decision queue, it would be a kind of decision instead.)
- Do rooms get reserved shapes too?
- Does the 0.87-gap clearance become a stated, validated layout guarantee?

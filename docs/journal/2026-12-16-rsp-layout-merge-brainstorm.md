*Written by Claude (AI agent) at the user's request, summarizing a working session on 2026-12-16.*

# Merging RSP's layout stages one at a time

This follows [porting RSP into the prototype](2026-12-14-rsp-into-the-prototype-brainstorm.md), and reverses it.

## Back to porting the prototype into RSP

The first plan to merge the prototype's decision system into RSP seemed too heavy and hard to break up. Going the other way, porting RSP into the prototype so that the port back would be more seamless, was turning into busy work. The next step planned there, RSP's forces rule over the hierarchy, also wasn't what you wanted: it read as separate passes, where the decision system's point is to mix different kinds of unknowns.

You now have a clearer idea of how to break the port apart:
1. Use the general decision system in **one** layout-related stage. At first that means a system built for mixed problems working on problems of one kind.
2. Then merge the other layout-related stages into that one, systematically, until there is a single layout stage.

## Distance resolution first

The agent proposed starting with distance resolution, since separations feed it and it's where the graph becomes positions. It keeps its closed-form method as the only solver, so worlds come out identical. The failed attempt had changed the method and the machinery together.

## Yield stays out

The agent's roadmap had added nodes replacing yield as one of the merges. You want yield kept out of the merge. You would like to potentially drop that phase, and if it stays, mixing adding and removing nodes in the decision loop could result in infinite loops. So layout only ever adds nodes, and whether yield survives is settled on its own, before added nodes.

## Still open

Distances are decided bottom-up, each after everything under it, so priority has no effect yet. Once graph subdivision joins, a distance has to be decidable before its subtree exists, or the merged stage would be separate passes again. Nobody has a tested answer yet ([task 0014](../../tasks/0014-rsp-layout-on-the-decision-system.md#open-questions)).

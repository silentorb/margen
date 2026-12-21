# Ideas

Things RSP could do, collected so they aren't lost. **None of them is planned, and they are in no order.** A task is written for one only when the user chooses it.

- **Shapes by role.** Sizing in layout is built as **reach** ([rsp.md](../docs/rsp.md#reach)): rooms keep today's sizes as short arms, and designs can ask for more. Patterns could give the rooms they make a shape by their role, such as a deep dead end or a long narrow room on a route, as reach.
- **Dead ends.** Ending dead ends in larger rooms, as a weak requirement rather than a rule.
- **Winding paths.** Approach angles: a connection that arrives from the side or behind, winding round its room. The prototype had them (margen commit `61c907e`).
- **Minimum distances.** Rooms required to lie at least some distance apart. The prototype had them.
- **Long connections.** Added nodes along connections that stretch far, with a fixed limit on how many.
- **Leftover space.** Added nodes in space no room uses (79% of a depth-5 world is unowned), with a fixed limit on how many.
- **Turn angles.** The zigzags of turning connections are sharper than ideal; accepted for now.
- **Uneven loops.** Loops in a design are regular polygons. Uneven ones would need sides of different lengths.
- **Grids and hubs.** Loop arrangements that aren't one convex shape, such as a 3×3 grid or a room joined to every room of a ring, lose connections until they are. Each could be one more kind of shape with a fixed layout.
- **Directions without a connection.** "The castle lies north of the village" without a path between them.
- **Writing designs from a game.** Hosts choose among sample designs for now.
- **Room and connection kinds** ([task 0003](0003-rsp-modular-space-between-nodes.md)).

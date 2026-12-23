# Flexible settings

How margen uses numeric settings and thresholds. This is a design requirement for every generation feature, experimental ones included.

## The rule

**World generation settings are flexible, not values that must be just right or the system breaks.** Changing one changes what worlds are like (denser, more winding, more loops), not whether they work.

Some practical tolerance thresholds will always be needed. Minimize the need for them, and above all avoid narrow tolerance ranges: a threshold that stays should work over a wide range of values.

## Needing to measure is a warning sign

When a design relies on measurements to find a value that works, or to show that failures are rare enough, the design or its algorithm is probably too brittle. Stop and look for where the flow should build the result instead: decide it earlier, reserve it, or calculate it from what is already known ([abstract-to-concrete.md](abstract-to-concrete.md#intentional-steps-never-fix-upstream-problems-downstream)).

Measuring is still useful for:
- comparing what worlds are like, such as their size or density, between designs that both work;
- checking by test that something built to hold does hold;
- finding problems and their causes.

It never replaces a reason why something works.

For RSP, [rsp-reasoning.md](rsp-reasoning.md) lists every guarantee with the kind of reason it has today, and which features make reasons hard to give.

## Thresholds that are fine

- **Congruency:** sizes that must fit together, such as a door and its wall. State the relation, check it up front and report a violation, as `RspArticulationConfig::check_fit` does.
- **Numeric:** guards against rounding error, far below any size that matters.
- **Taste:** preferences such as how far a connection may bend, as long as every reasonable value gives a sound world.

## Checklist for a new setting or threshold

1. Can it be removed, or calculated from other values?
2. Does every value in a wide, stated range give a sound world?
3. Is there a reason it works, other than having been measured?
4. If it is a congruency relation, is it checked up front?

If the answer to 2 or 3 is no, raise it as a design problem before adjusting the number.

# Functional safety (FMEDA)

<!-- help
menu/tools/Analysis/Functional safety (FMEDA)…
dialog/fmeda
-->

For a device that must be safe, such as a brake control, a standard asks what happens when a part fails. An FMEDA
answers that for every part: how often it fails, in which ways, and what each way does to safety.

Electura does this for ISO 26262 (vehicles) and IEC 61508 (other equipment). It calculates the metrics and shows
whether your target is reached.

> Electura is not a qualified tool, and the failure rates that come with it are from public handbooks of 1995 and
> 1998. Before anyone claims that something is safe, an expert has to review the result.

## How to do it

Choose **Tools ▸ Functional safety (FMEDA)…** and the standard at the top.

1. **Goals**: add what may never happen, or must always work, with its target (ASIL or SIL) from your own hazard or
   risk analysis.
2. **Conditions**: say where the device is used and for how long. This changes the rates from the handbook.
3. **Parts**: press **Fill in** to give every part a failure rate and failure modes. Open a part to see them.
4. For every failure, choose what it does for each goal. Electura suggests some; accept them or choose yourself.
5. **Mechanisms**: add what notices or controls failures, such as a watchdog, and how much of them it covers. Then
   say at each failure which mechanism controls it.
6. Look at the left: the metrics, whether the target is reached, and which failures are in the way.

As long as something is open, the result counts as incomplete.

**Save the report…** gives a workbook with formulas, or a table.

## Use your own failure rates

Under **Parts ▸ More… ▸ Load a table of failure rates…** you can load a CSV file. What its columns mean is under
**Conditions**. Tables such as SN 29500 may not be passed on, so Electura does not have them.

## What is still open

### Goals and conditions

<!-- help
finding/fmeda/no-goals
finding/fmeda/no-target
finding/fmeda/architecture
finding/fmeda/mission
-->

* **There is no goal yet**, or **a goal has no target of this standard.** Fill it in under **Goals**.
* **The channels or common causes of a function are not valid.** The factors β have to be between 0 and 100 %.
* **The times must be positive numbers.** See **Conditions**.

### Parts without numbers

<!-- help
finding/fmeda/no-entry
finding/fmeda/no-rate
finding/fmeda/no-modes
finding/fmeda/shares
finding/fmeda/handbook-rates
-->

* **A part is not in the table yet.** Press **Fill in**.
* **A part has no failure rate or no failure modes.** The handbook does not know this kind. Choose another **Kind**,
  or enter the numbers of the manufacturer.
* **The shares of the failure modes do not add up to 100 %.** Correct them.
* **Failure rates are from a handbook of 1995.** Replace the largest first; they matter most.

### Parts that changed

<!-- help
finding/fmeda/part-changed
finding/fmeda/part-gone
-->

* **A part has another value, part number or footprint than before.** Check that kind, rate and failures still fit,
  and press **They still fit**.
* **An entry belongs to a part that is gone.** Remove it under **More…**.

### Failures that are not judged

<!-- help
finding/fmeda/not-judged
finding/fmeda/not-accepted
finding/fmeda/nothing-related
finding/fmeda/all-safe
-->

* **Failures are not judged for a goal.** Choose what each one does.
* **Suggestions are not accepted yet.** Look at each, then accept or change it. The assistant and outside agents can
  only suggest as well.
* **No failure at all counts for a goal.** That is not likely. Look again at what you marked as *Not related*.
* **A part cannot harm a goal, but makes its metrics look better.** If it has nothing to do with the goal, mark it as
  *Not related*.

### Mechanisms that do not add up

<!-- help
finding/fmeda/mechanism-coverage
finding/fmeda/mechanism-gone
-->

* **A mechanism does not say how much it covers.** Enter a percentage, and be ready to justify it.
* **A failure relies on a mechanism that is gone.** Choose another one.

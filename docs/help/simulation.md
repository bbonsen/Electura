# Simulate the circuit

See what the circuit does before you make a board. You need no knowledge of SPICE, and no board yet.

<!-- help
menu/tools/Simulation/Simulate the circuit…
panel/simulation
-->

1. Choose **Tools ▸ Simulate the circuit**.
2. Press **Place a source** and click on the wire where the supply comes in.
3. Press **Place a probe** and click on the wire you want to look at.
4. Choose what you want to know, and press **Run**.

To try it, open the example with **File ▸ Open the example (555 blinker)**. Its source and probes are there already: press **Run**, and see the LED blink.

What you set up is kept in the project, and **Undo** works on it.

## What do you want to know?

* **Where it settles** gives all voltages once nothing changes any more. They show on the sheet.
* **Over time** shows the signals as on an oscilloscope. **Length** says how long. **At switch-on** begins with the
  power off and the capacitors empty.
* **With other values** lets one source or part go through a range. Which resistor gives the right voltage?
* **At each frequency** shows how much of a small signal gets through. Use it for filters and amplifiers.

Under **More settings** you find the temperature, and which net is ground.

## Sources

<!-- help
tool/schematic/sim-source
-->

A source is what the circuit gets from outside: its supply, or a signal. Click on the wire or pin that gets the
voltage. On a net called +5V it gives 5 V by itself.

Click on the source to change it. It can be steady, a sine, a square wave, one step, or go by points you enter. The
minus side is at ground, unless you choose another net. The box in front of its name switches it off for a while.

To move a source, drag it to another wire. `Del` takes it away.

## Probes

<!-- help
tool/schematic/sim-probe
-->

A probe is where you look. Click on a wire for its voltage. Click on the probe to measure **against** another net, or
the **current** into the pin it sits on.

A probe you place after a run shows its signal at once. Move it and take it away as you do a source.

## The graph

<!-- help
panel/sim-graph
-->

* Click to place cursor A, and hold `Shift` for cursor B. The table gives both values and the difference; over time
  also the frequency that belongs to it.
* Drag to zoom in. Double-click to see all of it.
* **Add a signal** shows a net without a probe.
* **Save as CSV** writes the signals in the graph to a table.

The voltages on the sheet can follow the cursor: switch them on under **Result**.

## Models of the parts

A part is calculated by its model. Resistors, capacitors and inductors count as their value. Diodes, transistors,
amplifiers and other common parts have a typical model, which is of no maker. It shows how the circuit works, not the
exact figures of your part.

For exact figures, load the model of the maker:

1. Get the SPICE model of the part from the web site of its maker.
2. Open **Models of the parts** and click on the part.
3. Press **Load a model of its maker** and choose the file.
4. Check which pin is which, if Electura asks.

Electura cannot calculate every model. Those of chip makers for their own transistors (BSIM), encrypted ones and
digital parts are not possible.

## Findings of the simulation

### It needs something first

<!-- help
finding/simulation/sim-empty
finding/simulation/sim-no-ground
finding/simulation/sim-no-source
finding/simulation/sim-no-supply
finding/simulation/sim-source
finding/simulation/sim-source-conflict
finding/simulation/sim-probe
finding/simulation/sim-settings
-->

* **There is nothing to calculate.** Draw the circuit first.
* **There is no ground.** Every voltage is measured against one net. Place a GND symbol, or choose a net under
  **More settings**.
* **Nothing drives the circuit**, or **nothing supplies a net**. Place a source on it.
* **Something is wrong with a source.** Its pin is gone, or a value is missing. Click on the source to see it.
* **Two sources both fix the voltage between the same nets.** Take one away, or give one a **Resistance**.
* **A probe sits on a pin that is gone.** Place it again.
* **A setting of the run cannot be right.** The message says which one.

### Parts and models

<!-- help
finding/simulation/sim-no-model
finding/simulation/sim-model-partly
finding/simulation/sim-circuit
-->

* **A part has no model**, so it is left out as if it were not there. What hangs on it is then not right. Choose a
  typical model, or load the one of its maker. A part that does not matter here can be set to **Leave it out**.
* **A model is used only in part.** The message names what Electura does not calculate.
* **A model or value cannot be read.** The message names the part and what is wrong.

### The run

<!-- help
finding/simulation/sim-no-solution
finding/simulation/sim-from-off
finding/simulation/sim-long
-->

* **No solution was found.** The message names the net or part where it got stuck. Often a value is wrong by a factor
  of a thousand, such as 1 M for 1 m. A circuit that oscillates never settles: look at it over time.
* **The run begins with the power switched on**, because the circuit has no state in which it rests. That is normal
  for an oscillator.
* **The run takes long.** It lasts many periods of the fastest source. A shorter one shows the same.

## Other simulators

Under **For other simulators** you save the same circuit as a SPICE netlist.

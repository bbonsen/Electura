//! Logic: 74xx and 4000-series gates (drawn as gate shapes, one unit per gate plus a supply
//! unit), flip-flops, and box symbols for the larger functions.

use crate::builder::*;
use crate::ics_analog::{supply_unit, supply_unit_named};
use electura_core::{Fill, PinType, Symbol};

const CAT: &str = "Logic";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Gate {
    And,
    Nand,
    Or,
    Nor,
    Xor,
    /// NAND with Schmitt-trigger inputs.
    NandSchmitt,
}

impl Gate {
    fn inverted(self) -> bool {
        matches!(self, Gate::Nand | Gate::Nor | Gate::NandSchmitt)
    }
    fn or_shaped(self) -> bool {
        matches!(self, Gate::Or | Gate::Nor | Gate::Xor)
    }
    fn label(self) -> &'static str {
        match self {
            Gate::And => "AND",
            Gate::Nand => "NAND",
            Gate::Or => "OR",
            Gate::Nor => "NOR",
            Gate::Xor => "XOR",
            Gate::NandSchmitt => "Schmitt-trigger NAND",
        }
    }
    fn words(self) -> &'static str {
        match self {
            Gate::And => "and",
            Gate::Nand => "nand",
            Gate::Or => "or",
            Gate::Nor => "nor",
            Gate::Xor => "xor exclusive or",
            Gate::NandSchmitt => "nand schmitt trigger",
        }
    }
}

/// Radius and centre of the concave back of an OR gate through (-20, -20) and (-20, 20).
const OR_BACK_R: f64 = 42.5;
const OR_BACK_CX: f64 = -57.5;
/// How far the extra back line of an XOR sits behind the body.
const XOR_OFFSET: f64 = 3.81;

fn or_back_angle() -> f64 {
    (20.0 / OR_BACK_R).asin().to_degrees()
}

/// x of the OR back curve at height `y`.
fn or_back_x(y: f64) -> f64 {
    OR_BACK_CX + (OR_BACK_R * OR_BACK_R - y * y).sqrt()
}

fn hysteresis(s: Sym, x: f64, y: f64) -> Sym {
    s.line(&[(x - 5.0, y + 2.5), (x + 1.5, y + 2.5), (x + 1.5, y - 2.5), (x + 5.0, y - 2.5)])
        .line(&[(x - 1.5, y + 2.5), (x - 1.5, y - 2.5), (x + 1.5, y - 2.5)])
}

/// Body of a two-input gate between x = -20 and x = 20; returns the x where an input pin at
/// height +-10 meets the body.
fn gate_body(s: Sym, gate: Gate) -> (Sym, f64) {
    if gate.or_shaped() {
        let a = or_back_angle();
        let mut pts = arc_pts(-20.0, 30.0, 50.0, -90.0, -36.87, 14);
        pts.extend(arc_pts(-20.0, -30.0, 50.0, 36.87, 90.0, 14));
        pts.extend(arc_pts(OR_BACK_CX, 0.0, OR_BACK_R, a, -a, 12));
        let s = s.poly(&pts, Fill::Body);
        if gate == Gate::Xor {
            let back = arc_pts(OR_BACK_CX - XOR_OFFSET, 0.0, OR_BACK_R, -a, a, 12);
            (s.line(&back), or_back_x(10.0) - XOR_OFFSET)
        } else {
            (s, or_back_x(10.0))
        }
    } else {
        let mut pts = vec![(-20.0, -20.0)];
        pts.extend(arc_pts(0.0, 0.0, 20.0, -90.0, 90.0, 24));
        pts.push((-20.0, 20.0));
        let s = s.poly(&pts, Fill::Body);
        (if gate == Gate::NandSchmitt { hysteresis(s, -6.0, 0.0) } else { s }, -20.0)
    }
}

/// One two-input gate in the current unit.
fn gate_unit(s: Sym, gate: Gate, a: &str, b: &str, y: &str) -> Sym {
    let (s, x_in) = gate_body(s, gate);
    let s = s
        .pin_l(a, "A", -30.0, -10.0, Right, x_in + 30.0, IN)
        .pin_l(b, "B", -30.0, 10.0, Right, x_in + 30.0, IN)
        .pin(y, "Y", 30.0, 0.0, Left, OUT);
    if gate.inverted() {
        s.inv()
    } else {
        s
    }
}

/// Quad two-input gate IC; `gates` are (A, B, Y) pad numbers.
fn quad_gate(name: &str, gate: Gate, family: &str, gates: [[&str; 3]; 4], vcc: (&str, &str), gnd: (&str, &str)) -> Symbol {
    let mut s = Sym::new(
        name,
        "U",
        CAT,
        &format!("Quad 2-input {} gate", gate.label()),
        &format!("logic gate {} quad 2-input {family} {}", gate.words(), name.to_lowercase()),
    )
    .value(name)
    .hide_names()
    .units(5);
    for (i, [a, b, y]) in gates.iter().enumerate() {
        s = gate_unit(s.unit(i as u32 + 1), gate, a, b, y);
    }
    supply_unit(s.unit(5), vcc, gnd).done()
}

/// Triangle of a buffer/inverter in the current unit with input and output pins.
fn buffer_unit(s: Sym, input: &str, output: &str, inverted: bool, schmitt: bool, out: PinType) -> Sym {
    let s = s
        .poly(&[(-20.0, -20.0), (-20.0, 20.0), (20.0, 0.0)], Fill::Body)
        .pin(input, "A", -30.0, 0.0, Right, IN)
        .pin(output, "Y", 30.0, 0.0, Left, out);
    let s = if inverted { s.inv() } else { s };
    if schmitt {
        hysteresis(s, -9.0, 0.0)
    } else {
        s
    }
}

fn hex_inverter(name: &str, schmitt: bool, family: &str, vcc: (&str, &str), gnd: (&str, &str)) -> Symbol {
    let pins = [["1", "2"], ["3", "4"], ["5", "6"], ["9", "8"], ["11", "10"], ["13", "12"]];
    let mut s = Sym::new(
        name,
        "U",
        CAT,
        if schmitt { "Hex inverter with Schmitt-trigger inputs" } else { "Hex inverter" },
        &format!(
            "logic gate inverter not hex {family} {}{}",
            name.to_lowercase(),
            if schmitt { " schmitt trigger" } else { "" }
        ),
    )
    .value(name)
    .hide_names()
    .units(7);
    for (i, [a, y]) in pins.iter().enumerate() {
        s = buffer_unit(s.unit(i as u32 + 1), a, y, true, schmitt, OUT);
    }
    supply_unit(s.unit(7), vcc, gnd).done()
}

/// Quad tri-state buffer (74x125 / 74x126); units are (enable, A, Y).
fn quad_tristate(name: &str, enable_low: bool) -> Symbol {
    let pins = [["1", "2", "3"], ["4", "5", "6"], ["10", "9", "8"], ["13", "12", "11"]];
    let mut s = Sym::new(
        name,
        "U",
        CAT,
        if enable_low {
            "Quad buffer with tri-state outputs, active-low enables"
        } else {
            "Quad buffer with tri-state outputs, active-high enables"
        },
        &format!("logic buffer tri-state bus driver quad 74hc 74xx {}", name.to_lowercase()),
    )
    .value(name)
    .hide_names()
    .units(5);
    for (i, [oe, a, y]) in pins.iter().enumerate() {
        s = buffer_unit(s.unit(i as u32 + 1), a, y, false, false, TRI).pin(oe, "OE", 0.0, -20.0, Down, IN);
        if enable_low {
            s = s.inv();
        }
    }
    supply_unit(s.unit(5), ("14", "VCC"), ("7", "GND")).done()
}

/// Quad analog switch (4066): units are (A, B, control).
fn quad_switch(name: &str, description: &str, keywords: &str, vcc: (&str, &str), gnd: (&str, &str)) -> Symbol {
    let pins = [["1", "2", "13"], ["4", "3", "5"], ["8", "9", "6"], ["11", "10", "12"]];
    let mut s = Sym::new(name, "U", CAT, description, keywords).value(name).hide_names().units(5);
    for (i, [a, b, ctrl]) in pins.iter().enumerate() {
        s = s
            .unit(i as u32 + 1)
            .rect(-20.0, -10.0, 40.0, 20.0, Fill::Body)
            .pin(a, "A", -30.0, 0.0, Right, PAS)
            .pin(b, "B", 30.0, 0.0, Left, PAS)
            .pin(ctrl, "C", 0.0, -20.0, Down, IN)
            .line(&[(-20.0, 0.0), (-9.0, 0.0)])
            .line(&[(9.0, 0.0), (20.0, 0.0)])
            .circle(-7.5, 0.0, 1.5, Fill::None)
            .circle(7.5, 0.0, 1.5, Fill::None)
            .line(&[(-6.2, -0.8), (6.5, -6.0)])
            .line(&[(0.0, -10.0), (0.0, -3.5)]);
    }
    supply_unit(s.unit(5), vcc, gnd).done()
}

/// Dual D flip-flop; `ffs` are (D, CLK, Q, ~Q, set, reset) pad numbers.
#[allow(clippy::too_many_arguments)]
fn dual_dff(
    name: &str,
    description: &str,
    keywords: &str,
    ffs: [[&str; 6]; 2],
    active_low: bool,
    vcc: (&str, &str),
    gnd: (&str, &str),
) -> Symbol {
    let mut s = Sym::new(name, "U", CAT, description, keywords).value(name).units(3);
    let (set, reset) = if active_low { ("~S", "~R") } else { ("S", "R") };
    for (i, [d, clk, q, nq, st, rst]) in ffs.iter().enumerate() {
        s = s
            .unit(i as u32 + 1)
            .rect(-20.0, -20.0, 40.0, 40.0, Fill::Body)
            .pin(d, "D", -30.0, -10.0, Right, IN)
            .pin(clk, "C", -30.0, 10.0, Right, IN)
            .clk()
            .pin(q, "Q", 30.0, -10.0, Left, OUT)
            .pin(nq, "~Q", 30.0, 10.0, Left, OUT)
            .pin(st, set, 0.0, -30.0, Down, IN)
            .pin(rst, reset, 0.0, 30.0, Up, IN);
    }
    supply_unit_named(s.unit(3), vcc, gnd).done()
}

/// Single gate in a five-pin package (74x1Gxx) with its supply pins on the gate.
fn single_gate(name: &str, description: &str, keywords: &str, kind: SingleGate) -> Symbol {
    let s = Sym::new(name, "U", CAT, description, keywords).value(name).hide_names().fp("Package_TO_SOT_SMD:SOT-23-5");
    let s = match kind {
        SingleGate::Two(gate) => {
            let top = if gate.or_shaped() { 30.0 - (2500.0f64 - 400.0).sqrt() } else { -20.0 };
            gate_unit(s, gate, "1", "2", "4")
                .pin_l("5", "VCC", 0.0, -30.0, Down, top + 30.0, PWR)
                .pin_l("3", "GND", 0.0, 30.0, Up, top + 30.0, PWR)
        }
        SingleGate::Buffer { inverted, schmitt, out } => buffer_unit(s, "2", "4", inverted, schmitt, out)
            .pin("5", "VCC", 0.0, -20.0, Down, PWR)
            .pin("3", "GND", 0.0, 20.0, Up, PWR)
            .pin("1", "NC", -10.0, 20.0, Up, NC)
            .hidden(),
        SingleGate::TriState { enable_low } => single_enable(buffer_unit(s, "2", "4", false, false, TRI).pin("1", "OE", 0.0, -20.0, Down, IN), enable_low)
            .pin_l("5", "VCC", 10.0, -20.0, Down, 15.0, PWR)
            .pin("3", "GND", 0.0, 20.0, Up, PWR),
    };
    s.done()
}

enum SingleGate {
    Two(Gate),
    Buffer { inverted: bool, schmitt: bool, out: PinType },
    TriState { enable_low: bool },
}

fn single_enable(s: Sym, enable_low: bool) -> Sym {
    if enable_low {
        s.inv()
    } else {
        s
    }
}

/// Six buffers or inverters that do not fit [`hex_inverter`]: open-collector outputs, or other pads.
fn hex_buffer(name: &str, description: &str, family: &str, pins: [[&str; 2]; 6], inverted: bool, out: PinType, supply: [(&str, &str); 2]) -> Symbol {
    let mut s = Sym::new(
        name,
        "U",
        CAT,
        description,
        &format!("logic gate {} hex {family} {}", if inverted { "inverter not" } else { "buffer" }, name.to_lowercase()),
    )
    .value(name)
    .hide_names()
    .units(7);
    for (i, [a, y]) in pins.into_iter().enumerate() {
        s = buffer_unit(s.unit(i as u32 + 1), a, y, inverted, false, out);
    }
    supply_unit(s.unit(7), supply[0], supply[1]).done()
}

/// Three gates with three inputs; `gates` are (A, B, C, Y) pad numbers.
fn triple_gate(name: &str, gate: Gate, family: &str, gates: [[&str; 4]; 3]) -> Symbol {
    let mut s = Sym::new(
        name,
        "U",
        CAT,
        &format!("Triple 3-input {} gate", gate.label()),
        &format!("logic gate {} triple 3-input {family} {}", gate.words(), name.to_lowercase()),
    )
    .value(name)
    .hide_names()
    .units(4);
    for (i, [a, b, c, y]) in gates.into_iter().enumerate() {
        // The middle input meets the curved back of an OR deeper than the outer two do.
        let middle = if gate.or_shaped() { or_back_x(0.0) } else { -20.0 };
        let (body, x_in) = gate_body(s.unit(i as u32 + 1), gate);
        s = body
            .pin_l(a, "A", -30.0, -10.0, Right, x_in + 30.0, IN)
            .pin_l(b, "B", -30.0, 0.0, Right, middle + 30.0, IN)
            .pin_l(c, "C", -30.0, 10.0, Right, x_in + 30.0, IN)
            .pin(y, "Y", 30.0, 0.0, Left, OUT);
        if gate.inverted() {
            s = s.inv();
        }
    }
    supply_unit(s.unit(4), ("14", "VCC"), ("7", "GND")).done()
}

/// Two buffers or inverters in a SOT-23-6 (74x2Gxx).
fn dual_buffer(name: &str, description: &str, keywords: &str, inverted: bool, schmitt: bool, out: PinType) -> Symbol {
    let mut s = Sym::new(name, "U", CAT, &format!("{description}, SOT-23-6"), &format!("logic gate dual little 74lvc 74ahc 74hc sot-23-6 {keywords}"))
        .value(name)
        .hide_names()
        .fp("Package_TO_SOT_SMD:SOT-23-6")
        .units(3);
    for (i, [a, y]) in [["1", "6"], ["3", "4"]].into_iter().enumerate() {
        s = buffer_unit(s.unit(i as u32 + 1), a, y, inverted, schmitt, out);
    }
    supply_unit(s.unit(3), ("5", "VCC"), ("2", "GND")).done()
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = Vec::new();
    let hc = ("14", "VCC");
    let hc_gnd = ("7", "GND");
    let cd = ("14", "VDD");
    let cd_gnd = ("7", "VSS");

    // ---- 74HC gates ---------------------------------------------------------------------------
    // 74x00/08/32/86 share one layout; the 74x02 has its outputs on pins 1, 4, 10 and 13.
    let std74 = [["1", "2", "3"], ["4", "5", "6"], ["9", "10", "8"], ["12", "13", "11"]];
    let nor74 = [["2", "3", "1"], ["5", "6", "4"], ["8", "9", "10"], ["11", "12", "13"]];
    v.push(quad_gate("74HC00", Gate::Nand, "74hc 74xx 7400", std74, hc, hc_gnd));
    v.push(quad_gate("74HC02", Gate::Nor, "74hc 74xx 7402", nor74, hc, hc_gnd));
    v.push(hex_inverter("74HC04", false, "74hc 74xx 7404", hc, hc_gnd));
    v.push(quad_gate("74HC08", Gate::And, "74hc 74xx 7408", std74, hc, hc_gnd));
    v.push(hex_inverter("74HC14", true, "74hc 74xx 7414", hc, hc_gnd));
    v.push(quad_gate("74HC32", Gate::Or, "74hc 74xx 7432", std74, hc, hc_gnd));
    v.push(quad_gate("74HC86", Gate::Xor, "74hc 74xx 7486", std74, hc, hc_gnd));
    v.push(quad_tristate("74HC125", true));
    v.push(quad_tristate("74HC126", false));
    v.push(dual_dff(
        "74HC74",
        "Dual D flip-flop, positive-edge triggered, with active-low set and reset",
        "logic flip-flop d latch dual 74hc 74xx 7474",
        [["2", "3", "5", "6", "4", "1"], ["12", "11", "9", "8", "10", "13"]],
        true,
        hc,
        hc_gnd,
    ));

    // ---- 4000-series gates --------------------------------------------------------------------
    let cd4000 = [["1", "2", "3"], ["5", "6", "4"], ["8", "9", "10"], ["12", "13", "11"]];
    v.push(quad_gate("CD4001", Gate::Nor, "cmos 4000 4001", cd4000, cd, cd_gnd));
    v.push(quad_gate("CD4011", Gate::Nand, "cmos 4000 4011", cd4000, cd, cd_gnd));
    v.push(quad_gate("CD4070", Gate::Xor, "cmos 4000 4070", cd4000, cd, cd_gnd));
    v.push(quad_gate("CD4071", Gate::Or, "cmos 4000 4071", cd4000, cd, cd_gnd));
    v.push(quad_gate("CD4081", Gate::And, "cmos 4000 4081", cd4000, cd, cd_gnd));
    v.push(quad_gate("CD4093", Gate::NandSchmitt, "cmos 4000 4093", cd4000, cd, cd_gnd));
    v.push(hex_inverter("CD4069", false, "cmos 4000 4069", cd, cd_gnd));
    v.push(dual_dff(
        "CD4013",
        "Dual D flip-flop, positive-edge triggered, with active-high set and reset",
        "logic flip-flop d latch dual cmos 4000 4013",
        [["5", "3", "1", "2", "6", "4"], ["9", "11", "13", "12", "8", "10"]],
        false,
        cd,
        cd_gnd,
    ));
    v.push(quad_switch(
        "CD4066",
        "Quad bilateral analog switch",
        "analog switch bilateral quad cmos 4000 4066 transmission gate",
        cd,
        cd_gnd,
    ));

    // ---- single gates -------------------------------------------------------------------------
    let lvc = "logic gate single little 74lvc 74ahc 74hc sot-23-5";
    v.push(single_gate("74LVC1G00", "Single 2-input NAND gate, SOT-23-5", &format!("{lvc} nand 1g00"), SingleGate::Two(Gate::Nand)));
    v.push(single_gate("74LVC1G08", "Single 2-input AND gate, SOT-23-5", &format!("{lvc} and 1g08"), SingleGate::Two(Gate::And)));
    v.push(single_gate("74LVC1G32", "Single 2-input OR gate, SOT-23-5", &format!("{lvc} or 1g32"), SingleGate::Two(Gate::Or)));
    v.push(single_gate("74LVC1G86", "Single 2-input XOR gate, SOT-23-5", &format!("{lvc} xor 1g86"), SingleGate::Two(Gate::Xor)));
    v.push(single_gate("74LVC1G04", "Single inverter, SOT-23-5", &format!("{lvc} inverter not 1g04"), SingleGate::Buffer { inverted: true, schmitt: false, out: OUT }));
    v.push(single_gate(
        "74LVC1G14",
        "Single Schmitt-trigger inverter, SOT-23-5",
        &format!("{lvc} inverter not schmitt trigger 1g14"),
        SingleGate::Buffer { inverted: true, schmitt: true, out: OUT },
    ));
    v.push(single_gate(
        "74LVC1G125",
        "Single buffer with tri-state output and active-low enable, SOT-23-5",
        &format!("{lvc} buffer tri-state 1g125"),
        SingleGate::TriState { enable_low: true },
    ));

    v.push(single_gate("74LVC1G02", "Single 2-input NOR gate, SOT-23-5", &format!("{lvc} nor 1g02"), SingleGate::Two(Gate::Nor)));
    v.push(single_gate(
        "74LVC1G126",
        "Single buffer with tri-state output and active-high enable, SOT-23-5",
        &format!("{lvc} buffer tri-state 1g126"),
        SingleGate::TriState { enable_low: false },
    ));
    for (name, description, keywords, inverted, schmitt, out) in [
        ("74LVC1G06", "Single inverter with open-drain output, SOT-23-5", "inverter not open-drain level 1g06", true, false, OC),
        ("74LVC1G07", "Single buffer with open-drain output, SOT-23-5", "buffer open-drain level 1g07", false, false, OC),
        ("74LVC1G17", "Single buffer with Schmitt-trigger input, SOT-23-5", "buffer schmitt trigger 1g17", false, true, OUT),
        ("74LVC1G34", "Single buffer, SOT-23-5", "buffer 1g34", false, false, OUT),
    ] {
        v.push(single_gate(name, description, &format!("{lvc} {keywords}"), SingleGate::Buffer { inverted, schmitt, out }));
    }
    v.push(dual_buffer("74LVC2G04", "Dual inverter", "inverter not 2g04", true, false, OUT));
    v.push(dual_buffer("74LVC2G07", "Dual buffer with open-drain outputs", "buffer open-drain level 2g07", false, false, OC));
    v.push(dual_buffer("74LVC2G14", "Dual Schmitt-trigger inverter", "inverter not schmitt trigger 2g14", true, true, OUT));
    v.push(dual_buffer("74LVC2G17", "Dual buffer with Schmitt-trigger inputs", "buffer schmitt trigger 2g17", false, true, OUT));
    v.push(dual_buffer("74LVC2G34", "Dual buffer", "buffer 2g34", false, false, OUT));

    // ---- more gates in 14 and 16 pads ---------------------------------------------------------
    let three = [["1", "2", "13", "12"], ["3", "4", "5", "6"], ["9", "10", "11", "8"]];
    v.push(triple_gate("74HC10", Gate::Nand, "74hc 74xx 7410", three));
    v.push(triple_gate("74HC11", Gate::And, "74hc 74xx 7411", three));
    v.push(triple_gate("74HC27", Gate::Nor, "74hc 74xx 7427", three));
    v.push(quad_gate("74HC132", Gate::NandSchmitt, "74hc 74xx 74132", std74, hc, hc_gnd));
    v.push(hex_inverter("CD40106", true, "cmos 4000 40106 4584", cd, cd_gnd));
    let hex74 = [["1", "2"], ["3", "4"], ["5", "6"], ["9", "8"], ["11", "10"], ["13", "12"]];
    v.push(hex_buffer("74LS06", "Hex inverter with open-collector outputs 30 V", "74ls 74xx 7406 open-collector", hex74, true, OC, [hc, hc_gnd]));
    v.push(hex_buffer("74LS07", "Hex buffer with open-collector outputs 30 V", "74ls 74xx 7407 open-collector", hex74, false, OC, [hc, hc_gnd]));
    // The supply is on pin 1, so that the part may run from less than its inputs get.
    let hex40 = [["3", "2"], ["5", "4"], ["7", "6"], ["9", "10"], ["11", "12"], ["14", "15"]];
    let low = [("1", "VCC"), ("8", "GND")];
    v.push(hex_buffer("CD4049", "Hex inverting buffer and level shifter down", "cmos 4000 4049 level shifter", hex40, true, OUT, low));
    v.push(hex_buffer("CD4050", "Hex buffer and level shifter down", "cmos 4000 4050 74hc4050 level shifter", hex40, false, OUT, low));

    // ---- larger functions ---------------------------------------------------------------------
    v.extend(build(
        CAT,
        &[
            Part(
                "74HC138",
                "3-to-8 line decoder/demultiplexer, active-low outputs",
                "logic decoder demultiplexer 3-to-8 74hc 74xx 74138",
                "",
                "L 1:A0:i 2:A1:i 3:A2:i - 4:~E1:i 5:~E2:i 6:E3:i | \
                 R 15:~Y0:o 14:~Y1:o 13:~Y2:o 12:~Y3:o 11:~Y4:o 10:~Y5:o 9:~Y6:o 7:~Y7:o | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC161",
                "4-bit synchronous binary counter with asynchronous reset",
                "logic counter binary synchronous 4-bit 74hc 74xx 74161",
                "",
                "L 3:D0:i 4:D1:i 5:D2:i 6:D3:i - 2:CP:i^ 7:CEP:i 10:CET:i 9:~PE:i 1:~MR:i | \
                 R 14:Q0:o 13:Q1:o 12:Q2:o 11:Q3:o - 15:TC:o | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC164",
                "8-bit serial-in parallel-out shift register",
                "logic shift register serial parallel sipo 8-bit 74hc 74xx 74164",
                "",
                "L 1:DSA:i 2:DSB:i - 8:CP:i^ 9:~MR:i | \
                 R 3:Q0:o 4:Q1:o 5:Q2:o 6:Q3:o 10:Q4:o 11:Q5:o 12:Q6:o 13:Q7:o | T 14:VCC:w | B 7:GND:w",
            ),
            Part(
                "74HC165",
                "8-bit parallel-in serial-out shift register",
                "logic shift register parallel serial piso 8-bit 74hc 74xx 74165 input expander",
                "",
                "L 11:D0:i 12:D1:i 13:D2:i 14:D3:i 3:D4:i 4:D5:i 5:D6:i 6:D7:i - 10:DS:i 1:~PL:i 2:CP:i^ 15:~CE:i | \
                 R 9:Q7:o 7:~Q7:o | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC244",
                "Octal buffer/line driver with tri-state outputs",
                "logic buffer line driver octal tri-state 74hc 74xx 74244",
                "",
                "L 2:1A0:i 4:1A1:i 6:1A2:i 8:1A3:i 1:~1OE:i - 17:2A0:i 15:2A1:i 13:2A2:i 11:2A3:i 19:~2OE:i | \
                 R 18:1Y0:t 16:1Y1:t 14:1Y2:t 12:1Y3:t - - 3:2Y0:t 5:2Y1:t 7:2Y2:t 9:2Y3:t | T 20:VCC:w | B 10:GND:w",
            ),
            Part(
                "74HC245",
                "Octal bus transceiver with tri-state outputs",
                "logic bus transceiver octal bidirectional level 74hc 74xx 74245",
                "",
                "L 2:A0:b 3:A1:b 4:A2:b 5:A3:b 6:A4:b 7:A5:b 8:A6:b 9:A7:b - 1:DIR:i 19:~OE:i | \
                 R 18:B0:b 17:B1:b 16:B2:b 15:B3:b 14:B4:b 13:B5:b 12:B6:b 11:B7:b | T 20:VCC:w | B 10:GND:w",
            ),
            Part(
                "74HC573",
                "Octal transparent latch with tri-state outputs",
                "logic latch octal transparent tri-state 74hc 74xx 74573",
                "",
                "L 2:D0:i 3:D1:i 4:D2:i 5:D3:i 6:D4:i 7:D5:i 8:D6:i 9:D7:i - 11:LE:i 1:~OE:i | \
                 R 19:Q0:t 18:Q1:t 17:Q2:t 16:Q3:t 15:Q4:t 14:Q5:t 13:Q6:t 12:Q7:t | T 20:VCC:w | B 10:GND:w",
            ),
            Part(
                "74HC595",
                "8-bit serial-in shift register with output latches and tri-state outputs",
                "logic shift register serial parallel latch 8-bit 74hc 74xx 74595 output expander",
                "",
                "L 14:SER:i 11:SRCLK:i^ 12:RCLK:i^ - 10:~SRCLR:i 13:~OE:i | \
                 R 15:QA:t 1:QB:t 2:QC:t 3:QD:t 4:QE:t 5:QF:t 6:QG:t 7:QH:t - 9:QH':o | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC4051",
                "8-channel analog multiplexer/demultiplexer",
                "analog multiplexer demultiplexer mux 8-channel 74hc 74xx 744051",
                "",
                "L 13:Y0:p 14:Y1:p 15:Y2:p 12:Y3:p 1:Y4:p 5:Y5:p 2:Y6:p 4:Y7:p | \
                 R 3:Z:p - 11:S0:i 10:S1:i 9:S2:i - 6:~E:i | T 16:VCC:w | B 8:GND:w 7:VEE:w",
            ),
            Part(
                "CD4051",
                "8-channel analog multiplexer/demultiplexer",
                "analog multiplexer demultiplexer mux 8-channel cmos 4000 4051",
                "",
                "L 13:X0:p 14:X1:p 15:X2:p 12:X3:p 1:X4:p 5:X5:p 2:X6:p 4:X7:p | \
                 R 3:X:p - 11:A:i 10:B:i 9:C:i - 6:INH:i | T 16:VDD:w | B 8:VSS:w 7:VEE:w",
            ),
            Part(
                "CD4017",
                "Decade counter with ten decoded outputs",
                "logic counter decade johnson divider cmos 4000 4017 led chaser",
                "",
                "L 14:CLK:i^ 13:INH:i 15:RESET:i | \
                 R 3:Q0:o 2:Q1:o 4:Q2:o 7:Q3:o 10:Q4:o 1:Q5:o 5:Q6:o 6:Q7:o 9:Q8:o 11:Q9:o - 12:COUT:o | \
                 T 16:VDD:w | B 8:VSS:w",
            ),
            Part(
                "CD4040",
                "12-stage ripple-carry binary counter",
                "logic counter binary ripple divider 12-bit cmos 4000 4040",
                "",
                "L 10:CLK:i^ 11:RESET:i | \
                 R 9:Q1:o 7:Q2:o 6:Q3:o 5:Q4:o 3:Q5:o 2:Q6:o 4:Q7:o 13:Q8:o 12:Q9:o 14:Q10:o 15:Q11:o 1:Q12:o | \
                 T 16:VDD:w | B 8:VSS:w",
            ),
            Part(
                "CD4060",
                "14-stage ripple-carry binary counter with oscillator (11 clock input, 10 and 9 oscillator resistor and capacitor outputs)",
                "logic counter binary ripple divider oscillator 14-bit cmos 4000 4060 timer",
                "",
                "L 11:CLK/RS:i^ 10:RTC:o 9:CTC:o - 12:RESET:i | \
                 R 7:Q4:o 5:Q5:o 4:Q6:o 6:Q7:o 14:Q8:o 13:Q9:o 15:Q10:o 1:Q12:o 2:Q13:o 3:Q14:o | \
                 T 16:VDD:w | B 8:VSS:w",
            ),
            Part(
                "TXB0104",
                "4-bit bidirectional voltage-level translator with auto direction sensing, 14-pin (TSSOP/SOIC)",
                "level shifter translator bidirectional txb0104 4-bit voltage",
                "",
                "L 2:A1:b 3:A2:b 4:A3:b 5:A4:b - 8:OE:i | R 13:B1:b 12:B2:b 11:B3:b 10:B4:b | \
                 T 1:VCCA:w 14:VCCB:w | B 7:GND:w | N 6 9",
            ),
            Part(
                "TXS0108E",
                "8-bit bidirectional voltage-level translator for open-drain and push-pull, TSSOP-20",
                "level shifter translator bidirectional txs0108e 8-bit voltage i2c",
                "Package_SO:TSSOP-20_4.4x6.5mm_P0.65mm",
                "L 1:A1:b 3:A2:b 4:A3:b 5:A4:b 6:A5:b 7:A6:b 8:A7:b 9:A8:b - 10:OE:i | \
                 R 20:B1:b 18:B2:b 17:B3:b 16:B4:b 15:B5:b 14:B6:b 13:B7:b 12:B8:b | \
                 T 2:VCCA:w 19:VCCB:w | B 11:GND:w",
            ),
        ],
    ));
    v
}

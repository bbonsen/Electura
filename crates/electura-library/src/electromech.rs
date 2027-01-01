//! Switches, relays, optocouplers, transducers and small miscellaneous parts.

use crate::builder::*;
use electura_core::{Fill, Symbol};

const SWITCHES: &str = "Switches";
const EM: &str = "Electromechanical";
const OPTO: &str = "Opto";
const MISC: &str = "Misc";

// ---------------------------------------------------------------------------------------------
// Switches
// ---------------------------------------------------------------------------------------------

/// Open contact circle.
fn contact(s: Sym, x: f64, y: f64) -> Sym {
    s.circle(x, y, 2.0, Fill::None)
}

/// Row of short dashes from (x1, y) to (x2, y): a mechanical link.
fn dashes(mut s: Sym, x1: f64, x2: f64, y: f64) -> Sym {
    let mut x = x1;
    while x + 2.0 <= x2 {
        s = s.line(&[(x, y), (x + 2.0, y)]);
        x += 4.0;
    }
    s
}

fn vdashes(mut s: Sym, x: f64, y1: f64, y2: f64) -> Sym {
    let mut y = y1;
    while y + 2.0 <= y2 {
        s = s.line(&[(x, y), (x, y + 2.0)]);
        y += 4.0;
    }
    s
}

/// One changeover contact set with its common on the left at (-20, y) and the throws on the
/// right at (20, y - 10) and (20, y + 10); the lever rests on the upper throw.
fn spdt_pole(s: Sym, y: f64, common: (&str, &str), upper: (&str, &str), lower: (&str, &str)) -> Sym {
    let s = s
        .pin(common.0, common.1, -20.0, y, Right, PAS)
        .pin(upper.0, upper.1, 20.0, y - 10.0, Left, PAS)
        .pin(lower.0, lower.1, 20.0, y + 10.0, Left, PAS);
    let s = contact(contact(contact(s, -8.0, y), 8.0, y - 10.0), 8.0, y + 10.0);
    s.line(&[(-6.2, y - 0.9), (6.6, y - 8.6)])
}

fn dip_switch(n: usize) -> Symbol {
    let top = -((n / 2) as f64) * PITCH;
    let mut s = Sym::new(
        &format!("SW_DIP_x{n:02}"),
        "SW",
        SWITCHES,
        &format!("DIP switch, {n} positions (switch i connects pin i and pin {}-i)", 2 * n + 1),
        "dip switch dil configuration address",
    )
    .value(&format!("SW_DIP_x{n:02}"))
    .hide_names()
    .rect(-10.0, top - 6.0, 20.0, (n as f64 - 1.0) * PITCH + 12.0, Fill::Body);
    for i in 0..n {
        let y = top + i as f64 * PITCH;
        s = s
            .pin(&(i + 1).to_string(), "", -20.0, y, Right, PAS)
            .pin(&(2 * n - i).to_string(), "", 20.0, y, Left, PAS)
            .line(&[(-10.0, y), (-6.5, y)])
            .line(&[(6.5, y), (10.0, y)])
            .circle(-5.0, y, 1.5, Fill::None)
            .circle(5.0, y, 1.5, Fill::None)
            .line(&[(-3.7, y - 0.7), (4.2, y - 3.6)]);
    }
    s.done()
}

fn switches() -> Vec<Symbol> {
    let mut v = Vec::new();
    v.push(
        contact(
            contact(
                Sym::new(
                    "SW_Push",
                    "SW",
                    SWITCHES,
                    "Push button, normally open",
                    "switch push button tactile momentary key reset tact",
                )
                .value("SW_Push")
                .hide_pins()
                .pin("1", "1", -20.0, 0.0, Right, PAS)
                .pin("2", "2", 20.0, 0.0, Left, PAS),
                -8.0,
                0.0,
            ),
            8.0,
            0.0,
        )
        .line(&[(-9.0, -5.0), (9.0, -5.0)])
        .line(&[(0.0, -5.0), (0.0, -11.0)])
        .done(),
    );
    v.push(
        contact(
            contact(
                Sym::new(
                    "SW_Push_4Pin",
                    "SW",
                    SWITCHES,
                    "Tactile push button with four pins: pins 1 and 2 are linked, pins 3 and 4 are linked, \
                     pressing connects 1/2 to 3/4. Check this against the numbering of your footprint",
                    "switch push button tactile momentary key reset tact 6mm four pin",
                )
                .value("SW_Push")
                .hide_names()
                .pin("1", "1", -20.0, -10.0, Right, PAS)
                .pin("2", "2", -20.0, 10.0, Right, PAS)
                .pin("3", "3", 20.0, -10.0, Left, PAS)
                .pin("4", "4", 20.0, 10.0, Left, PAS),
                -6.0,
                0.0,
            ),
            6.0,
            0.0,
        )
        .line(&[(-10.0, -10.0), (-10.0, 10.0)])
        .line(&[(10.0, -10.0), (10.0, 10.0)])
        .line(&[(-10.0, 0.0), (-8.0, 0.0)])
        .line(&[(8.0, 0.0), (10.0, 0.0)])
        .dot(-10.0, 0.0)
        .dot(10.0, 0.0)
        .line(&[(-7.0, -5.0), (7.0, -5.0)])
        .line(&[(0.0, -5.0), (0.0, -11.0)])
        .done(),
    );
    v.push(
        contact(
            contact(
                Sym::new("SW_SPST", "SW", SWITCHES, "Switch, single pole single throw", "switch spst toggle slide on off")
                    .value("SW_SPST")
                    .hide_pins()
                    .pin("1", "A", -20.0, 0.0, Right, PAS)
                    .pin("2", "B", 20.0, 0.0, Left, PAS),
                -8.0,
                0.0,
            ),
            8.0,
            0.0,
        )
        .line(&[(-6.2, -0.9), (7.0, -7.0)])
        .done(),
    );
    v.push(
        spdt_pole(
            Sym::new(
                "SW_SPDT",
                "SW",
                SWITCHES,
                "Switch, single pole double throw (2 common, 1 and 3 throws)",
                "switch spdt toggle slide changeover selector",
            )
            .value("SW_SPDT")
            .hide_names(),
            0.0,
            ("2", "COM"),
            ("1", "A"),
            ("3", "B"),
        )
        .done(),
    );
    v.push({
        let s = Sym::new(
            "SW_DPDT",
            "SW",
            SWITCHES,
            "Switch, double pole double throw (2 and 5 commons; 1, 3 and 4, 6 throws)",
            "switch dpdt toggle slide changeover selector double pole",
        )
        .value("SW_DPDT")
        .hide_names();
        let s = spdt_pole(s, -20.0, ("2", "COM1"), ("1", "A1"), ("3", "B1"));
        let s = spdt_pole(s, 20.0, ("5", "COM2"), ("4", "A2"), ("6", "B2"));
        vdashes(s, 0.0, -23.0, 15.0).done()
    });
    for n in [1, 2, 3, 4, 5, 6, 8, 10] {
        v.push(dip_switch(n));
    }
    v.push(
        Sym::new(
            "RotaryEncoder_Switch",
            "SW",
            SWITCHES,
            "Rotary encoder with push switch (A, B quadrature, C common, S1-S2 switch)",
            "rotary encoder switch knob quadrature ec11 incremental",
        )
        .value("RotaryEncoder")
        .rect(-10.0, -20.0, 20.0, 40.0, Fill::Body)
        .pin("A", "A", -20.0, -10.0, Right, PAS)
        .pin("C", "C", -20.0, 0.0, Right, PAS)
        .pin("B", "B", -20.0, 10.0, Right, PAS)
        .pin("S1", "S1", 20.0, -10.0, Left, PAS)
        .pin("S2", "S2", 20.0, 10.0, Left, PAS)
        .hide_names()
        .circle(-3.0, 0.0, 5.0, Fill::None)
        .line(&[(-3.0, 0.0), (0.5, -3.5)])
        .line(&[(10.0, -10.0), (6.0, -10.0), (6.0, -5.0)])
        .line(&[(10.0, 10.0), (6.0, 10.0), (6.0, 5.0)])
        .line(&[(6.0, 5.0), (3.5, -4.0)])
        .done(),
    );
    v.push(
        Sym::new(
            "RotaryEncoder",
            "SW",
            SWITCHES,
            "Rotary encoder (A, B quadrature, C common)",
            "rotary encoder knob quadrature ec11 incremental",
        )
        .value("RotaryEncoder")
        .rect(-10.0, -20.0, 20.0, 40.0, Fill::Body)
        .pin("A", "A", -20.0, -10.0, Right, PAS)
        .pin("C", "C", -20.0, 0.0, Right, PAS)
        .pin("B", "B", -20.0, 10.0, Right, PAS)
        .hide_names()
        .circle(0.0, 0.0, 6.0, Fill::None)
        .line(&[(0.0, 0.0), (4.2, -4.2)])
        .done(),
    );
    v.push(
        Sym::new("SW_Reed", "SW", SWITCHES, "Reed contact, closes near a magnet", "reed switch contact magnetic sensor door")
            .value("SW_Reed")
            .hide_pins()
            .pin("1", "A", -20.0, 0.0, Right, PAS)
            .pin("2", "B", 20.0, 0.0, Left, PAS)
            .rect(-10.0, -6.0, 20.0, 12.0, Fill::Body)
            .line(&[(-10.0, 0.0), (-6.0, 0.0), (3.0, -3.0)])
            .line(&[(10.0, 0.0), (-2.0, 0.0)])
            .done(),
    );
    v
}

// ---------------------------------------------------------------------------------------------
// Relays
// ---------------------------------------------------------------------------------------------

/// Relay with one coil and `poles` changeover contacts; each pole is (common, normally closed,
/// normally open) pad numbers.
fn relay(name: &str, description: &str, keywords: &str, coil: (&str, &str), poles: &[(&str, &str, &str)]) -> Sym {
    let n = poles.len() as f64;
    let shift = -10.0 * (n - 1.0);
    let x_coil = -20.0 + shift;
    let width = 30.0 * n + 30.0;
    let mut s = Sym::new(name, "K", EM, description, keywords)
        .value(name)
        .hide_names()
        .rect(x_coil - 10.0, -20.0, width, 40.0, Fill::Body)
        .pin(coil.0, "A1", x_coil, -30.0, Down, PAS)
        .pin(coil.1, "A2", x_coil, 30.0, Up, PAS)
        .rect(x_coil - 6.0, -6.0, 12.0, 12.0, Fill::None)
        .line(&[(x_coil - 6.0, 6.0), (x_coil + 6.0, -6.0)])
        .line(&[(x_coil, -20.0), (x_coil, -6.0)])
        .line(&[(x_coil, 6.0), (x_coil, 20.0)]);
    let mut last = x_coil + 6.0;
    for (i, (com, nc, no)) in poles.iter().enumerate() {
        let x = x_coil + 30.0 + 30.0 * i as f64;
        s = s
            .pin(com, "COM", x, -30.0, Down, PAS)
            .pin(nc, "NC", x - 10.0, 30.0, Up, PAS)
            .pin(no, "NO", x + 10.0, 30.0, Up, PAS)
            .line(&[(x, -20.0), (x, -10.0)])
            .line(&[(x, -10.0), (x - 7.5, 11.5)])
            .line(&[(x - 10.0, 20.0), (x - 10.0, 10.0), (x - 7.0, 10.0)])
            .line(&[(x + 10.0, 20.0), (x + 10.0, 10.0), (x + 7.0, 10.0)]);
        s = dashes(s, last + 1.0, x - 3.5, 0.0);
        last = x - 3.5;
    }
    s
}

fn relays() -> Vec<Symbol> {
    vec![
        relay(
            "Relay_SPDT",
            "Relay, one changeover contact (A1-A2 coil, 11 common, 12 normally closed, 14 normally open)",
            "relay spdt changeover coil form c",
            ("A1", "A2"),
            &[("11", "12", "14")],
        )
        .done(),
        relay(
            "Relay_DPDT",
            "Relay, two changeover contacts (A1-A2 coil; 11/21 common, 12/22 normally closed, 14/24 normally open)",
            "relay dpdt changeover coil double pole",
            ("A1", "A2"),
            &[("11", "12", "14"), ("21", "22", "24")],
        )
        .done(),
        relay(
            "SRD-05VDC-SL-C",
            "Songle/Sanyou SRD relay 5 V coil, SPDT 10 A (2-5 coil, 1 common, 4 normally closed, 3 normally open; \
             numbering of the KiCad SRD footprint)",
            "relay spdt songle sanyou srd sugar cube 5v 10a",
            ("2", "5"),
            &[("1", "4", "3")],
        )
        .fp("Relay_THT:Relay_SPDT_SANYOU_SRD_Series_Form_C")
        .done(),
        relay(
            "G5V-2",
            "Omron G5V-2 signal relay, DPDT 2 A (1-16 coil; 4/13 common, 6/11 normally closed, 8/9 normally open)",
            "relay dpdt omron g5v-2 signal dip",
            ("1", "16"),
            &[("4", "6", "8"), ("13", "11", "9")],
        )
        .fp("Relay_THT:Relay_DPDT_Omron_G5V-2")
        .done(),
        relay(
            "G5LE-1",
            "Omron G5LE power relay, SPDT 10 A (2-5 coil, 1 common, 4 normally closed, 3 normally open)",
            "relay spdt omron g5le g5le-1 power 10a pcb mains",
            ("2", "5"),
            &[("1", "4", "3")],
        )
        .fp("Relay_THT:Relay_SPDT_Omron-G5LE-1")
        .done(),
        relay(
            "G6K-2",
            "Omron G6K-2F signal relay, DPDT 1 A, surface mounted (A1-A2 coil; 11/21 common, 12/22 normally closed, 14/24 normally open)",
            "relay dpdt omron g6k g6k-2 g6k-2f signal small smd",
            ("A1", "A2"),
            &[("11", "12", "14"), ("21", "22", "24")],
        )
        .done(),
        relay(
            "G6S-2",
            "Omron G6S-2 signal relay, DPDT 2 A (1-12 coil; 4/9 common, 3/10 normally closed, 5/8 normally open)",
            "relay dpdt omron g6s g6s-2 signal telecom",
            ("1", "12"),
            &[("4", "3", "5"), ("9", "10", "8")],
        )
        .fp("Relay_THT:Relay_DPDT_Omron_G6S-2")
        .done(),
    ]
}

// ---------------------------------------------------------------------------------------------
// Optocouplers
// ---------------------------------------------------------------------------------------------

/// Body and input LED shared by the DIP optocouplers: anode top-left, cathode bottom-left.
fn opto_input(name: &str, description: &str, keywords: &str, anode: &str, cathode: &str) -> Sym {
    opto_led(Sym::new(name, "U", OPTO, description, keywords).value(name).hide_names(), anode, cathode)
}

/// The same for the current unit of a symbol, so that a package may hold several couplers.
fn opto_led(s: Sym, anode: &str, cathode: &str) -> Sym {
    s.rect(-20.0, -20.0, 40.0, 40.0, Fill::Body)
        .pin(anode, "A", -30.0, -10.0, Right, PAS)
        .pin(cathode, "K", -30.0, 10.0, Right, PAS)
        .line(&[(-20.0, -10.0), (-10.0, -10.0), (-10.0, -5.0)])
        .line(&[(-10.0, 5.0), (-10.0, 10.0), (-20.0, 10.0)])
        .diode(-10.0, 0.0, 90.0, DiodeKind::Plain)
        .light(-5.0, -2.5, 0.0)
}

/// Phototransistor output: collector top-right, emitter bottom-right.
fn opto_transistor(s: Sym, collector: &str, emitter: &str) -> Sym {
    s.pin(collector, "C", 30.0, -10.0, Left, PAS)
        .pin(emitter, "E", 30.0, 10.0, Left, PAS)
        .line(&[(9.0, -6.0), (9.0, 6.0)])
        .line(&[(9.0, -3.0), (15.0, -10.0), (20.0, -10.0)])
        .line(&[(9.0, 3.0), (15.0, 10.0), (20.0, 10.0)])
        .head(14.2, 9.07, 7f64.atan2(6.0).to_degrees(), 4.0)
}

/// Phototransistor with its base on pin 6, in the DIP-6 that the 4N35 and its family share.
fn opto_base(name: &str, description: &str, keywords: &str) -> Symbol {
    opto_transistor(opto_input(name, description, keywords, "1", "2"), "5", "4")
        .pin("6", "B", 10.0, -30.0, Down, PAS)
        .line(&[(10.0, -20.0), (10.0, -15.0), (4.5, -15.0), (4.5, 0.0), (9.0, 0.0)])
        .pin("3", "NC", -10.0, 30.0, Up, NC)
        .hidden()
        .fp("Package_DIP:DIP-6_W7.62mm")
        .done()
}

/// Triac driver output in a DIP-6.
fn opto_triac(name: &str, description: &str, keywords: &str) -> Symbol {
    opto_input(name, description, keywords, "1", "2")
        .pin("6", "MT", 30.0, -10.0, Left, PAS)
        .pin("4", "MT", 30.0, 10.0, Left, PAS)
        .pin("3", "NC", -10.0, 30.0, Up, NC)
        .hidden()
        .pin("5", "NC", 10.0, 30.0, Up, NC)
        .hidden()
        .line(&[(20.0, -10.0), (12.0, -10.0), (12.0, -6.0)])
        .line(&[(12.0, 6.0), (12.0, 10.0), (20.0, 10.0)])
        .line(&[(6.0, -6.0), (18.0, -6.0)])
        .line(&[(6.0, 6.0), (18.0, 6.0)])
        .poly(&[(6.5, -6.0), (11.5, -6.0), (9.0, 6.0)], Fill::None)
        .poly(&[(12.5, 6.0), (17.5, 6.0), (15.0, -6.0)], Fill::None)
        .fp("Package_DIP:DIP-6_W7.62mm")
        .done()
}

fn optos() -> Vec<Symbol> {
    let mut v = Vec::new();
    for (name, extra) in [
        ("PC817", "Sharp PC817"),
        ("LTV-817", "Lite-On LTV-817"),
        ("EL817", "Everlight EL817"),
        ("TLP785", "Toshiba TLP785"),
    ] {
        v.push(
            opto_transistor(
                opto_input(
                    name,
                    &format!("{extra} optocoupler, phototransistor output, DIP-4 (1 anode, 2 cathode, 3 emitter, 4 collector)"),
                    &format!("optocoupler optoisolator opto isolator phototransistor {}", name.to_lowercase()),
                    "1",
                    "2",
                ),
                "4",
                "3",
            )
            .fp("Package_DIP:DIP-4_W7.62mm")
            .done(),
        );
    }
    // Small outline versions of the same coupler.
    for (name, extra, footprint) in [
        ("TLP291", "Toshiba TLP291", "Package_SO:SOP-4_4.4x2.6mm_P1.27mm"),
        ("LTV-357T", "Lite-On LTV-357T", ""),
    ] {
        let s = opto_transistor(
            opto_input(
                name,
                &format!("{extra} optocoupler, phototransistor output, SOP-4 (1 anode, 2 cathode, 3 emitter, 4 collector)"),
                &format!("optocoupler optoisolator opto isolator phototransistor sop-4 smd {}", name.to_lowercase()),
                "1",
                "2",
            ),
            "4",
            "3",
        );
        v.push(if footprint.is_empty() { s.done() } else { s.fp(footprint).done() });
    }
    // Two and four couplers in one package, each a unit.
    for (name, units, package) in [("LTV-827", 2u32, "DIP-8"), ("LTV-847", 4, "DIP-16")] {
        let mut s = Sym::new(
            name,
            "U",
            OPTO,
            &format!("{units} optocouplers in one package, phototransistor outputs, {package}"),
            &format!("optocoupler optoisolator opto isolator phototransistor {} pc8{units}7 {}", name.to_lowercase(), package.to_lowercase()),
        )
        .value(name)
        .hide_names()
        .fp(&format!("Package_DIP:{package}_W7.62mm"))
        .units(units);
        for i in 0..units {
            let (left, right) = (2 * i + 1, 4 * units - 2 * i);
            s = opto_led(s.unit(i + 1), &left.to_string(), &(left + 1).to_string());
            s = opto_transistor(s, &right.to_string(), &(right - 1).to_string());
        }
        v.push(s.done());
    }
    for (name, extra) in [("4N35", "4n25"), ("4N25", "4n35 4n26"), ("CNY17", "cny17-1 cny17-3 4n35")] {
        v.push(opto_base(
            name,
            "Optocoupler with base connection, DIP-6 (1 anode, 2 cathode, 3 NC, 4 emitter, 5 collector, 6 base)",
            &format!("optocoupler optoisolator opto isolator phototransistor {} {extra}", name.to_lowercase()),
        ));
    }
    for (name, description, keywords) in [
        (
            "MOC3021",
            "Optocoupler, random-phase triac driver output 400 V, DIP-6 (1 anode, 2 cathode, 4 and 6 main terminals, 3 and 5 not connected)",
            "moc3021 moc3020 moc3023",
        ),
        (
            "MOC3023",
            "Optocoupler, random-phase triac driver output 400 V, 5 mA, DIP-6 (1 anode, 2 cathode, 4 and 6 main terminals, 3 and 5 not connected)",
            "moc3023 moc3021 moc3022 dimmer",
        ),
        (
            "MOC3041",
            "Optocoupler, zero-crossing triac driver output 400 V, 15 mA, DIP-6 (1 anode, 2 cathode, 4 and 6 main terminals, 3 and 5 not connected)",
            "moc3041 moc3042 moc3043 zero-crossing",
        ),
        (
            "MOC3063",
            "Optocoupler, zero-crossing triac driver output 600 V, 5 mA, DIP-6 (1 anode, 2 cathode, 4 and 6 main terminals, 3 and 5 not connected)",
            "moc3063 moc3061 moc3062 zero-crossing",
        ),
    ] {
        v.push(opto_triac(name, description, &format!("optocoupler optotriac triac driver opto isolator {keywords} mains")));
    }
    v
}

// ---------------------------------------------------------------------------------------------
// Transducers, sources and miscellaneous
// ---------------------------------------------------------------------------------------------

fn misc() -> Vec<Symbol> {
    let mut v = Vec::new();
    v.push(
        Sym::new("Buzzer", "BZ", EM, "Buzzer (1 positive, 2 negative)", "buzzer beeper piezo sounder magnetic alarm")
            .value("Buzzer")
            .hide_names()
            .pin("1", "+", -20.0, -10.0, Right, PAS)
            .pin("2", "-", -20.0, 10.0, Right, PAS)
            .poly(
                &{
                    let mut p = vec![(-10.0, -15.0)];
                    p.extend(arc_pts(-10.0, 0.0, 15.0, -90.0, 90.0, 18));
                    p
                },
                Fill::Body,
            )
            .plus(-15.0, -15.0, 2.0)
            .done(),
    );
    v.push(
        Sym::new("Speaker", "LS", EM, "Loudspeaker", "speaker loudspeaker audio sound driver")
            .value("Speaker")
            .hide_names()
            .pin("1", "1", -20.0, -10.0, Right, PAS)
            .pin("2", "2", -20.0, 10.0, Right, PAS)
            .rect(-10.0, -12.0, 6.0, 24.0, Fill::Body)
            .poly(&[(-4.0, -12.0), (8.0, -22.0), (8.0, 22.0), (-4.0, 12.0)], Fill::Body)
            .done(),
    );
    v.push(
        Sym::new(
            "Microphone",
            "MK",
            EM,
            "Electret microphone capsule (1 negative/ground, 2 positive)",
            "microphone mic electret condenser capsule audio",
        )
        .value("Microphone")
        .hide_names()
        .pin("2", "+", 0.0, -20.0, Down, PAS)
        .pin("1", "-", 0.0, 20.0, Up, PAS)
        .circle(0.0, 0.0, 10.0, Fill::Body)
        .line(&[(-10.0, -10.0), (-10.0, 10.0)])
        .plus(6.0, -14.0, 2.0)
        .done(),
    );
    v.push(
        Sym::new("Motor_DC", "M", EM, "DC motor (1 positive, 2 negative)", "motor dc brushed fan actuator")
            .value("Motor")
            .hide_names()
            .pin("1", "+", 0.0, -20.0, Down, PAS)
            .pin("2", "-", 0.0, 20.0, Up, PAS)
            .circle(0.0, 0.0, 10.0, Fill::Body)
            .line(&[(-5.0, 5.0), (-5.0, -5.0), (0.0, 2.0), (5.0, -5.0), (5.0, 5.0)])
            .plus(6.0, -14.0, 2.0)
            .done(),
    );
    v.push(
        Sym::new("Battery_Cell", "BT", "Power", "Single battery cell (1 positive, 2 negative)", "battery cell coin cr2032 aa aaa li-ion lipo 18650")
            .value("3V")
            .hide_pins()
            .pin("1", "+", 0.0, -20.0, Down, PAS)
            .pin("2", "-", 0.0, 20.0, Up, PAS)
            .line(&[(0.0, -10.0), (0.0, -2.0)])
            .line(&[(0.0, 3.5), (0.0, 10.0)])
            .line(&[(-9.0, -2.0), (9.0, -2.0)])
            .rect(-5.0, 1.5, 10.0, 2.0, Fill::Solid)
            .plus(-7.0, -7.0, 2.0)
            .done(),
    );
    v.push(
        Sym::new("Battery", "BT", "Power", "Multi-cell battery (1 positive, 2 negative)", "battery pack cells 9v supply")
            .value("9V")
            .hide_pins()
            .pin("1", "+", 0.0, -20.0, Down, PAS)
            .pin("2", "-", 0.0, 20.0, Up, PAS)
            .line(&[(0.0, -10.0), (0.0, -7.0)])
            .line(&[(0.0, 8.0), (0.0, 10.0)])
            .line(&[(-9.0, -7.0), (9.0, -7.0)])
            .rect(-5.0, -4.0, 10.0, 2.0, Fill::Solid)
            .line(&[(-9.0, 3.0), (9.0, 3.0)])
            .rect(-5.0, 6.0, 10.0, 2.0, Fill::Solid)
            .line(&[(0.0, -1.0), (0.0, 0.0)])
            .line(&[(0.0, 1.0), (0.0, 2.0)])
            .plus(-9.0, -12.0, 2.0)
            .done(),
    );
    v.push(
        Sym::new("Solar_Cell", "SC", "Power", "Solar cell (1 positive, 2 negative)", "solar cell photovoltaic pv panel")
            .value("Solar")
            .hide_pins()
            .pin("1", "+", 0.0, -20.0, Down, PAS)
            .pin("2", "-", 0.0, 20.0, Up, PAS)
            .line(&[(0.0, -10.0), (0.0, -2.0)])
            .line(&[(0.0, 3.5), (0.0, 10.0)])
            .line(&[(-9.0, -2.0), (9.0, -2.0)])
            .rect(-5.0, 1.5, 10.0, 2.0, Fill::Solid)
            .plus(-7.0, -7.0, 2.0)
            .light(-19.0, -13.0, 35.0)
            .done(),
    );
    v.push(
        Sym::new("Antenna", "AE", MISC, "Antenna", "antenna aerial rf wireless radio")
            .value("Antenna")
            .hide_pins()
            .pin("1", "A", 0.0, 10.0, Up, PAS)
            .line(&[(0.0, 0.0), (0.0, -14.0)])
            .line(&[(0.0, -4.0), (-8.0, -14.0)])
            .line(&[(0.0, -4.0), (8.0, -14.0)])
            .done(),
    );
    v.push(
        Sym::new("TestPoint", "TP", MISC, "Test point", "test point tp probe pad measurement")
            .value("TestPoint")
            .hide_pins()
            .pin_l("1", "1", 0.0, 0.0, Up, 6.0, PAS)
            .circle(0.0, -9.0, 3.0, Fill::None)
            .done(),
    );
    v.push(
        Sym::new("MountingHole", "H", MISC, "Mounting hole without electrical connection", "mounting hole screw m3 mechanical")
            .value("MountingHole")
            .circle(0.0, 0.0, 8.0, Fill::None)
            .circle(0.0, 0.0, 4.0, Fill::None)
            .done(),
    );
    v.push(
        Sym::new("MountingHole_Pad", "H", MISC, "Mounting hole with a connected pad", "mounting hole screw m3 mechanical pad ground chassis")
            .value("MountingHole")
            .hide_pins()
            .pin("1", "1", 0.0, 20.0, Up, PAS)
            .line(&[(0.0, 10.0), (0.0, 8.0)])
            .circle(0.0, 0.0, 8.0, Fill::None)
            .circle(0.0, 0.0, 4.0, Fill::None)
            .done(),
    );
    v.push(
        Sym::new("Fiducial", "FID", MISC, "Fiducial marker for pick-and-place alignment", "fiducial marker alignment assembly optical")
            .value("Fiducial")
            .circle(0.0, 0.0, 7.0, Fill::None)
            .circle(0.0, 0.0, 3.0, Fill::Solid)
            .done(),
    );

    // ---- jumpers -----------------------------------------------------------------------------
    let jumper2 = |name: &str, description: &str, bridged: bool| {
        let s = contact(
            contact(
                Sym::new(name, "JP", MISC, description, "jumper link bridge header shunt configuration")
                    .value(name)
                    .hide_pins()
                    .pin("1", "A", -20.0, 0.0, Right, PAS)
                    .pin("2", "B", 20.0, 0.0, Left, PAS),
                -8.0,
                0.0,
            ),
            8.0,
            0.0,
        );
        if bridged {
            s.arc(0.0, 6.0, 12.0, 222.0, 318.0).done()
        } else {
            s.arc(0.0, 2.0, 12.0, 222.0, 318.0).done()
        }
    };
    v.push(jumper2("Jumper_2_Open", "Jumper, two pins, normally open", false));
    v.push(jumper2("Jumper_2_Bridged", "Jumper, two pins, normally closed", true));
    v.push(
        contact(
            contact(
                contact(
                    Sym::new(
                        "Jumper_3",
                        "JP",
                        MISC,
                        "Jumper, three pins (2 is the common centre pin)",
                        "jumper link selector header shunt configuration three pin",
                    )
                    .value("Jumper_3")
                    .hide_names()
                    .pin("1", "A", -20.0, 0.0, Right, PAS)
                    .pin_l("2", "C", 0.0, 10.0, Up, 8.0, PAS)
                    .pin("3", "B", 20.0, 0.0, Left, PAS),
                    -8.0,
                    0.0,
                ),
                0.0,
                0.0,
            ),
            8.0,
            0.0,
        )
        .arc(-4.0, 4.0, 10.0, 222.0, 318.0)
        .done(),
    );
    let solder2 = |name: &str, description: &str, bridged: bool| {
        let s = Sym::new(name, "JP", MISC, description, "solder jumper bridge pad link configuration")
            .value(name)
            .hide_pins()
            .pin_l("1", "A", -10.0, 0.0, Right, 6.0, PAS)
            .pin_l("2", "B", 10.0, 0.0, Left, 6.0, PAS)
            .rect(-4.0, -4.0, 2.8, 8.0, Fill::Solid)
            .rect(1.2, -4.0, 2.8, 8.0, Fill::Solid);
        if bridged {
            s.rect(-1.0, -1.5, 2.0, 3.0, Fill::Solid).done()
        } else {
            s.done()
        }
    };
    v.push(solder2("SolderJumper_2_Open", "Solder jumper, two pads, open", false));
    v.push(solder2("SolderJumper_2_Bridged", "Solder jumper, two pads, bridged by a track", true));
    v.push(
        Sym::new(
            "SolderJumper_3_Open",
            "JP",
            MISC,
            "Solder jumper, three pads, open (2 is the common centre pad)",
            "solder jumper bridge pad link selector configuration three",
        )
        .value("SolderJumper_3_Open")
        .hide_names()
        .pin_l("1", "A", -10.0, 0.0, Right, 4.5, PAS)
        .pin_l("2", "C", 0.0, 10.0, Up, 6.0, PAS)
        .pin_l("3", "B", 10.0, 0.0, Left, 4.5, PAS)
        .rect(-5.6, -4.0, 2.4, 8.0, Fill::Solid)
        .rect(-1.2, -4.0, 2.4, 8.0, Fill::Solid)
        .rect(3.2, -4.0, 2.4, 8.0, Fill::Solid)
        .done(),
    );
    v
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = switches();
    v.extend(relays());
    v.extend(optos());
    v.extend(misc());
    v
}

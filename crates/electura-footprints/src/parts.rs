//! Single parts that belong to no family: connectors, electromechanical parts, sensors and relays
//! with a pad pattern of their own, each given as a list of pads. They were
//! not read from data sheets; sizes were corrected where the comparison with KiCad showed a difference.

use crate::draw::B;

/// A pad: number, centre, size and hole.
enum P {
    /// Surface-mount, rounded corners.
    S(&'static str, f64, f64, f64, f64),
    /// Surface-mount, round.
    C(&'static str, f64, f64, f64),
    /// Through-hole, round or oval.
    T(&'static str, f64, f64, f64, f64, f64),
    /// Through-hole, square: contact 1.
    Q(&'static str, f64, f64, f64, f64, f64),
    /// Through-hole with a slot: width and length of the hole.
    O(&'static str, f64, f64, f64, f64, f64, f64),
    /// Hole without copper: a peg or a screw.
    H(f64, f64, f64),
}
use P::*;

/// Name, description, body box `(x0, y0, x1, y1)`, pads, courtyard margin.
type Part = (&'static str, &'static str, (f64, f64, f64, f64), &'static [P], f64);

const PARTS: &[Part] = &[
    // ---- USB ----
    (
        "USB_Micro-B_Molex-105017-0001",
        "USB micro-B receptacle, SMD with through-hole shield (Molex 105017-0001)",
        (-3.75, -2.1, 3.75, 2.9),
        &[
            S("1", -1.3, -1.4625, 0.4, 1.35),
            S("2", -0.65, -1.4625, 0.4, 1.35),
            S("3", 0.0, -1.4625, 0.4, 1.35),
            S("4", 0.65, -1.4625, 0.4, 1.35),
            S("5", 1.3, -1.4625, 0.4, 1.35),
            S("SH", -2.9, 1.2375, 1.2, 1.9),
            S("SH", -1.0, 1.2375, 1.5, 1.9),
            S("SH", 1.0, 1.2375, 1.5, 1.9),
            S("SH", 2.9, 1.2375, 1.2, 1.9),
            O("SH", -3.5, 1.2375, 1.2, 1.9, 0.6, 1.3),
            O("SH", 3.5, 1.2375, 1.2, 1.9, 0.6, 1.3),
            T("SH", -2.5, -1.4625, 1.45, 1.45, 0.85),
            T("SH", 2.5, -1.4625, 1.45, 1.45, 0.85),
        ],
        0.5,
    ),
    (
        "USB_Mini-B_Lumberg_2486_01_Horizontal",
        "USB mini-B receptacle, SMD (Lumberg 2486 01)",
        (-3.85, -3.35, 3.85, 5.85),
        &[
            S("1", -1.6, -2.7, 0.5, 2.0),
            S("2", -0.8, -2.7, 0.5, 2.0),
            S("3", 0.0, -2.7, 0.5, 2.0),
            S("4", 0.8, -2.7, 0.5, 2.0),
            S("5", 1.6, -2.7, 0.5, 2.0),
            S("SH", -4.45, -2.6, 2.0, 1.7),
            S("SH", 4.45, -2.6, 2.0, 1.7),
            S("SH", -4.45, 2.85, 2.0, 1.7),
            S("SH", 4.45, 2.85, 2.0, 1.7),
            H(-2.2, 0.0, 1.0),
            H(2.2, 0.0, 1.0),
        ],
        0.5,
    ),
    (
        "USB_C_Receptacle_GCT_USB4105-xx-A_16P_TopMnt_Horizontal",
        "USB type C receptacle, USB 2.0, 16 pins, SMD with through-hole shield (GCT USB4105)",
        (-4.47, -3.675, 4.47, 3.675),
        &[
            S("A1", -3.2, -3.68, 0.6, 1.15),
            S("B12", -3.2, -3.68, 0.6, 1.15),
            S("A4", -2.4, -3.68, 0.6, 1.15),
            S("B9", -2.4, -3.68, 0.6, 1.15),
            S("B8", -1.75, -3.68, 0.3, 1.15),
            S("A5", -1.25, -3.68, 0.3, 1.15),
            S("B7", -0.75, -3.68, 0.3, 1.15),
            S("A6", -0.25, -3.68, 0.3, 1.15),
            S("A7", 0.25, -3.68, 0.3, 1.15),
            S("B6", 0.75, -3.68, 0.3, 1.15),
            S("A8", 1.25, -3.68, 0.3, 1.15),
            S("B5", 1.75, -3.68, 0.3, 1.15),
            S("B4", 2.4, -3.68, 0.6, 1.15),
            S("A9", 2.4, -3.68, 0.6, 1.15),
            S("B1", 3.2, -3.68, 0.6, 1.15),
            S("A12", 3.2, -3.68, 0.6, 1.15),
            O("SH", -4.32, -3.105, 1.0, 2.1, 0.6, 1.7),
            O("SH", 4.32, -3.105, 1.0, 2.1, 0.6, 1.7),
            O("SH", -4.32, 1.075, 1.0, 1.8, 0.6, 1.4),
            O("SH", 4.32, 1.075, 1.0, 1.8, 0.6, 1.4),
            H(-2.89, -2.605, 0.65),
            H(2.89, -2.605, 0.65),
        ],
        0.5,
    ),
    (
        "USB_C_Receptacle_GCT_USB4125-xx-x_6P_TopMnt_Horizontal",
        "USB type C receptacle for power only, 6 pins, SMD with through-hole shield (GCT USB4125)",
        (-4.5, -3.4, 4.5, 3.4),
        &[
            S("B12", -2.75, -3.08, 0.8, 1.2),
            S("A12", 2.75, -3.08, 0.8, 1.2),
            S("B9", -1.52, -3.08, 0.76, 1.2),
            S("A9", 1.52, -3.08, 0.76, 1.2),
            S("A5", -0.5, -3.08, 0.7, 1.2),
            S("B5", 0.5, -3.08, 0.7, 1.2),
            O("SH", -4.32, -3.0, 1.1, 1.7, 0.6, 1.2),
            O("SH", 4.32, -3.0, 1.1, 1.7, 0.6, 1.2),
            O("SH", -4.32, 0.8, 1.1, 1.7, 0.6, 1.2),
            O("SH", 4.32, 0.8, 1.1, 1.7, 0.6, 1.2),
        ],
        0.5,
    ),
    // ---- power, network and audio ----
    (
        "BarrelJack_Horizontal",
        "DC power jack, 5.5 mm barrel, angled, contact 3 opens with a plug",
        (-13.7, -4.5, 0.8, 4.5),
        &[
            // A slot runs along the longer side of its pad: upright in 1 and 2, across in 3.
            O("1", 0.0, 0.0, 3.45, 3.5, 1.0, 3.0),
            O("2", -6.0, 0.0, 3.0, 3.5, 1.0, 3.0),
            O("3", -3.0, 4.7, 3.5, 3.45, 1.0, 3.0),
        ],
        0.5,
    ),
    (
        "RJ45_Hanrun_HR911105A_Horizontal",
        "RJ45 jack with magnetics and two LEDs, 10/100 Mbit, angled (Hanrun HR911105A)",
        (-3.525, -4.05, 12.415, 17.25),
        &[
            Q("1", 0.0, 0.0, 1.5, 1.5, 0.9),
            T("2", 1.27, -2.54, 1.5, 1.5, 0.9),
            T("3", 2.54, 0.0, 1.5, 1.5, 0.9),
            T("4", 3.81, -2.54, 1.5, 1.5, 0.9),
            T("5", 5.08, 0.0, 1.5, 1.5, 0.9),
            T("6", 6.35, -2.54, 1.5, 1.5, 0.9),
            T("7", 7.62, 0.0, 1.5, 1.5, 0.9),
            T("8", 8.89, -2.54, 1.5, 1.5, 0.9),
            T("9", -2.18, 11.25, 1.5, 1.5, 1.02),
            T("10", 0.36, 11.25, 1.5, 1.5, 1.02),
            T("11", 8.53, 11.25, 1.5, 1.5, 1.02),
            T("12", 11.07, 11.25, 1.5, 1.5, 1.02),
            T("SH", -3.305, 3.3, 2.5, 2.5, 1.63),
            T("SH", 12.185, 3.3, 2.5, 2.5, 1.63),
            H(-1.27, 6.35, 3.25),
            H(10.16, 6.35, 3.25),
        ],
        0.5,
    ),
    // ---- coaxial ----
    (
        "SMA_Amphenol_132134_Vertical",
        "SMA jack, 50 ohm, straight, through-hole (Amphenol 132134)",
        (-3.5, -3.5, 3.5, 3.5),
        &[T("1", 0.0, 0.0, 2.05, 2.05, 1.5), T("2", -2.54, -2.54, 2.25, 2.25, 1.7), T("2", 2.54, -2.54, 2.25, 2.25, 1.7), T("2", -2.54, 2.54, 2.25, 2.25, 1.7), T("2", 2.54, 2.54, 2.25, 2.25, 1.7)],
        0.5,
    ),
    (
        "U.FL_Hirose_U.FL-R-SMT-1_Vertical",
        "U.FL coaxial receptacle for an antenna, SMD (Hirose U.FL-R-SMT-1)",
        (-1.3, -1.3, 1.3, 1.3),
        &[S("1", -1.525, 0.0, 1.05, 1.0), S("2", 0.0, -1.475, 2.2, 1.05), S("2", 0.0, 1.475, 2.2, 1.05)],
        0.5,
    ),
    // ---- debug connectors without a part on the board ----
    (
        "Tag-Connect_TC2030-IDC-FP_2x03_P1.27mm_Vertical",
        "Pads for a Tag-Connect TC2030 cable with legs, 6 contacts, no part on the board",
        (-3.5, -2.0, 3.5, 2.0),
        &[
            C("1", -1.27, 0.635, 0.7874),
            C("2", -1.27, -0.635, 0.7874),
            C("3", 0.0, 0.635, 0.7874),
            C("4", 0.0, -0.635, 0.7874),
            C("5", 1.27, 0.635, 0.7874),
            C("6", 1.27, -0.635, 0.7874),
            H(-2.54, 0.0, 0.9906),
            H(2.54, -1.016, 0.9906),
            H(2.54, 1.016, 0.9906),
            H(-2.54, -2.54, 2.3749),
            H(-2.54, 2.54, 2.3749),
            H(0.635, -2.54, 2.3749),
            H(0.635, 2.54, 2.3749),
        ],
        0.5,
    ),
    (
        "Tag-Connect_TC2030-IDC-NL_2x03_P1.27mm_Vertical",
        "Pads for a Tag-Connect TC2030-NL cable without legs, 6 contacts, no part on the board",
        (-3.5, -2.0, 3.5, 2.0),
        &[
            C("1", -1.27, 0.635, 0.7874),
            C("2", -1.27, -0.635, 0.7874),
            C("3", 0.0, 0.635, 0.7874),
            C("4", 0.0, -0.635, 0.7874),
            C("5", 1.27, 0.635, 0.7874),
            C("6", 1.27, -0.635, 0.7874),
            H(-2.54, 0.0, 0.9906),
            H(2.54, -1.016, 0.9906),
            H(2.54, 1.016, 0.9906),
        ],
        0.5,
    ),
    // ---- operated by hand ----
    (
        "RotaryEncoder_Alps_EC11E-Switch_Vertical_H20mm",
        "Rotary encoder with push switch, Alps EC11E, shaft 20 mm",
        (1.5, -3.4, 13.5, 8.4),
        &[
            Q("A", 0.0, 0.0, 2.0, 2.0, 1.0),
            T("C", 0.0, 2.5, 2.0, 2.0, 1.0),
            T("B", 0.0, 5.0, 2.0, 2.0, 1.0),
            T("S2", 14.5, 0.0, 2.0, 2.0, 1.0),
            T("S1", 14.5, 5.0, 2.0, 2.0, 1.0),
            O("MP", 7.5, -3.1, 3.2, 2.0, 1.5, 2.8),
            O("MP", 7.5, 8.1, 3.2, 2.0, 1.5, 2.8),
        ],
        0.5,
    ),
    (
        "Potentiometer_Bourns_3296W_Vertical",
        "Trimmer, 25 turns, screw on top, 9.5 x 4.8 mm (Bourns 3296W)",
        (-7.305, -2.41, 2.225, 2.42),
        &[T("1", 0.0, 0.0, 1.44, 1.44, 0.8), T("2", -2.54, 0.0, 1.44, 1.44, 0.8), T("3", -5.08, 0.0, 1.44, 1.44, 0.8)],
        0.25,
    ),
    // Seen from above with the pins towards you, 1 is on the left (Bourns PTV09 data sheet). KiCad's has it on the right.
    (
        "Potentiometer_Bourns_PTV09A-1_Single_Vertical",
        "Potentiometer, 9 mm, shaft up (Bourns PTV09A)",
        (1.0, -7.5, 13.0, 2.5),
        &[T("1", 0.0, -5.0, 1.8, 1.8, 1.0), T("2", 0.0, -2.5, 1.8, 1.8, 1.0), T("3", 0.0, 0.0, 1.8, 1.8, 1.0), T("MP", 7.0, 1.9, 4.4, 4.4, 2.2), T("MP", 7.0, -6.9, 4.4, 4.4, 2.2)],
        0.25,
    ),
    // ---- batteries, fuses, sound ----
    (
        "BatteryHolder_Keystone_3034_1x20mm",
        "Coin cell holder for a CR2032, SMD (Keystone 3034)",
        (-10.6, -8.0, 10.6, 8.0),
        &[S("1", -10.985, 0.0, 1.27, 5.08), S("1", 10.985, 0.0, 1.27, 5.08), C("2", 0.0, 0.0, 17.8)],
        0.25,
    ),
    (
        "BatteryHolder_Keystone_103_1x20mm",
        "Coin cell holder for a CR2032, through-hole (Keystone 103)",
        (-2.1, -7.75, 23.6, 7.75),
        &[Q("1", 0.0, 0.0, 3.0, 3.0, 1.5), T("2", 20.49, 0.0, 3.0, 3.0, 1.5)],
        0.25,
    ),
    (
        "Fuseholder_Cylinder-5x20mm_Schurter_0031_8201_Horizontal_Open",
        "Fuse holder for 5 x 20 mm, open (Schurter OGN 0031.8201)",
        (-1.0, -4.8, 23.5, 4.8),
        &[T("1", 0.0, 0.0, 3.0, 3.0, 1.3), T("2", 22.5, 0.0, 3.0, 3.0, 1.3), H(11.25, 0.0, 2.7)],
        0.25,
    ),
    (
        "Buzzer_12x9.5RM7.6",
        "Buzzer, round 12 mm, 9.5 mm high, pins 7.6 mm apart",
        (-2.2, -6.0, 9.8, 6.0),
        &[Q("1", 0.0, 0.0, 2.0, 2.0, 1.0), T("2", 7.6, 0.0, 2.0, 2.0, 1.0)],
        0.25,
    ),
    // ---- relays ----
    (
        "Relay_SPDT_Omron-G5LE-1",
        "Relay, SPDT, 10 A, Omron G5LE-1, 5 pins, 22.5 x 16.5 mm",
        (-8.25, -2.8, 8.25, 19.7),
        &[Q("1", 0.0, 0.0, 2.5, 2.5, 1.3), T("2", -6.0, 2.0, 2.5, 2.5, 1.3), T("3", -6.0, 14.2, 2.5, 2.5, 1.3), T("4", 6.0, 14.2, 2.5, 2.5, 1.3), T("5", 6.0, 2.0, 2.5, 2.5, 1.3)],
        0.25,
    ),
    (
        "Relay_DPDT_Omron_G6S-2",
        "Relay, DPDT, signal, Omron G6S-2, 8 pins, 15 x 7.5 mm",
        (-1.2, -1.2, 6.3, 13.8),
        &[
            Q("1", 0.0, 0.0, 2.0, 2.0, 1.0),
            T("3", 0.0, 5.08, 2.0, 2.0, 1.0),
            T("4", 0.0, 7.62, 2.0, 2.0, 1.0),
            T("5", 0.0, 10.16, 2.0, 2.0, 1.0),
            T("8", 5.08, 10.16, 2.0, 2.0, 1.0),
            T("9", 5.08, 7.62, 2.0, 2.0, 1.0),
            T("10", 5.08, 5.08, 2.0, 2.0, 1.0),
            T("12", 5.08, 0.0, 2.0, 2.0, 1.0),
        ],
        0.25,
    ),
    // ---- bridges ----
    (
        "Diode_Bridge_DIP-4_W7.62mm_P5.08mm",
        "Bridge rectifier, DIP-4 (DF, DB10), row spacing 7.62 mm, pitch 5.08 mm",
        (0.56, -1.65, 7.06, 6.73),
        &[Q("1", 0.0, 0.0, 1.6, 1.6, 0.8), T("2", 0.0, 5.08, 1.6, 1.6, 0.8), T("3", 7.62, 5.08, 1.6, 1.6, 0.8), T("4", 7.62, 0.0, 1.6, 1.6, 0.8)],
        0.25,
    ),
    (
        "Diode_Bridge_Round_D9.0mm",
        "Bridge rectifier, round 9 mm (WOM, B80C1500R), pins on a 5 mm square",
        (-1.96, -1.96, 7.04, 7.04),
        &[Q("1", 0.0, 0.0, 2.0, 2.0, 1.0), T("2", 0.0, 5.0, 2.0, 2.0, 1.0), T("3", 5.0, 5.0, 2.0, 2.0, 1.0), T("4", 5.0, 0.0, 2.0, 2.0, 1.0)],
        0.25,
    ),
    (
        "Diode_Bridge_Vishay_GBU",
        "Bridge rectifier, GBU, 4 pins in line, pitch 5.08 mm",
        (-3.53, -1.3, 18.77, 2.3),
        &[Q("1", 0.0, 0.0, 3.2, 3.2, 1.6), T("2", 5.08, 0.0, 3.2, 3.2, 1.6), T("3", 10.16, 0.0, 3.2, 3.2, 1.6), T("4", 15.24, 0.0, 3.2, 3.2, 1.6)],
        0.25,
    ),
    // ---- sensors ----
    (
        "Aosong_DHT11_5.5x12.0_P2.54mm",
        "Temperature and humidity sensor DHT11, 4 pins, standing",
        (-2.75, -2.25, 2.75, 9.9),
        &[Q("1", 0.0, 0.0, 1.5, 1.5, 0.8), T("2", 0.0, 2.54, 1.5, 1.5, 0.8), T("3", 0.0, 5.08, 1.5, 1.5, 0.8), T("4", 0.0, 7.62, 1.5, 1.5, 0.8)],
        0.25,
    ),
    // ---- headers with a key ----
    (
        "FanPinHeader_1x03_P2.54mm_Vertical",
        "Fan header, 3 pins, pitch 2.54 mm, with guide",
        (-1.27, -2.54, 6.35, 3.1),
        &[Q("1", 0.0, 0.0, 1.73, 2.03, 1.02), T("2", 2.54, 0.0, 1.73, 2.03, 1.02), T("3", 5.08, 0.0, 1.73, 2.03, 1.02)],
        0.5,
    ),
    (
        "NS-Tech_Grove_1x04_P2mm_Vertical",
        "Grove header, 4 pins, pitch 2.0 mm, straight",
        (-2.9, -2.1, 2.2, 8.1),
        &[Q("1", 0.0, 0.0, 1.52, 1.52, 0.76), T("2", 0.0, 2.0, 1.52, 1.52, 0.76), T("3", 0.0, 4.0, 1.52, 1.52, 0.76), T("4", 0.0, 6.0, 1.52, 1.52, 0.76)],
        0.5,
    ),
    // ---- switches ----
    (
        "SW_PUSH-12mm",
        "Tactile switch, 12 x 12 mm, through-hole, 4 pins (2 per contact)",
        (0.25, -3.5, 12.25, 8.5),
        &[T("1", 0.0, 0.0, 3.2, 1.9, 1.3), T("1", 12.5, 0.0, 3.2, 1.9, 1.3), T("2", 0.0, 5.0, 3.2, 1.9, 1.3), T("2", 12.5, 5.0, 3.2, 1.9, 1.3)],
        0.25,
    ),
    (
        "SW_SPDT_CK_JS102011SAQN",
        "Slide switch, SPDT, SMD (C&K JS102011SAQN)",
        (-4.5, -1.8, 4.5, 1.8),
        &[S("1", -2.5, -2.75, 1.2, 2.5), S("2", 0.0, -2.75, 1.2, 2.5), S("3", 2.5, -2.75, 1.2, 2.5), H(-3.4, 0.0, 0.9), H(3.4, 0.0, 0.9)],
        0.5,
    ),
    // ---- potentiometers ----
    (
        "Potentiometer_Bourns_3386P_Vertical",
        "Trimmer, one turn, 9.5 x 9.5 mm (Bourns 3386P)",
        (-4.77, -7.305, 4.76, 2.225),
        &[T("1", 0.0, 0.0, 1.44, 1.44, 0.8), T("2", 2.54, -2.54, 1.44, 1.44, 0.8), T("3", 0.0, -5.08, 1.44, 1.44, 0.8)],
        0.25,
    ),
    (
        "Potentiometer_Bourns_TC33X_Vertical",
        "Trimmer, one turn, SMD, 3 x 3.6 mm (Bourns TC33X)",
        (-1.8, -1.5, 1.8, 1.5),
        &[S("1", -1.8, -1.0, 1.2, 1.2), S("2", 1.45, 0.0, 1.5, 1.6), S("3", -1.8, 1.0, 1.2, 1.2)],
        0.25,
    ),
    // ---- batteries, buzzers, fuses ----
    (
        "Buzzer_15x7.5RM7.6",
        "Buzzer, round 15 mm, 7.5 mm high, pins 7.6 mm apart",
        (-3.7, -7.5, 11.3, 7.5),
        &[Q("1", 0.0, 0.0, 2.0, 2.0, 1.0), T("2", 7.6, 0.0, 2.0, 2.0, 1.0)],
        0.25,
    ),
    (
        "Buzzer_TDK_PS1240P02BT_D12.2mm_H6.5mm",
        "Piezo buzzer, round 12.2 mm, 6.5 mm high, pins 5 mm apart (TDK PS1240)",
        (-3.6, -6.1, 8.6, 6.1),
        &[T("1", 0.0, 0.0, 2.0, 2.0, 1.0), T("2", 5.0, 0.0, 2.0, 2.0, 1.0)],
        0.25,
    ),
    (
        "Fuseholder_TR5_Littelfuse_No560_No460",
        "Holder for a TR5 fuse (Littelfuse 560)",
        (-2.2, -4.75, 7.3, 4.75),
        &[T("1", 0.0, 0.0, 2.0, 2.0, 1.0), T("2", 5.08, 0.0, 2.0, 2.0, 1.0)],
        0.25,
    ),
    (
        "Fuse_Littelfuse-NANO2-451_453",
        "Fuse, SMD, 6.1 x 2.7 mm (Littelfuse NANO2 451/453)",
        (-3.05, -1.345, 3.05, 1.345),
        &[S("1", -2.455, 0.0, 1.96, 3.15), S("2", 2.455, 0.0, 1.96, 3.15)],
        0.25,
    ),
    // ---- relays ----
    (
        "Relay_SPDT_Finder_36.11",
        "Relay, SPDT, 10 A, Finder 36.11, 5 pins, 19 x 15.5 mm",
        (-1.75, -3.4, 13.75, 15.6),
        &[T("A1", 0.0, 0.0, 2.5, 2.5, 1.3), T("A2", 12.0, 0.0, 2.4, 2.4, 1.3), T("11", 6.0, -2.0, 2.4, 2.4, 1.3), T("14", 0.0, 12.2, 2.4, 2.4, 1.3), T("12", 12.0, 12.2, 2.4, 2.4, 1.3)],
        0.25,
    ),
    // Finder draws this one as seen from the copper side; from above the rows are the other way round. In KiCad they are not.
    (
        "Relay_DPDT_Finder_40.52",
        "Relay, DPDT, 8 A, Finder 40.52, 8 pins, 29 x 12.4 mm",
        (-3.0, -2.4, 26.0, 10.0),
        &[
            Q("A1", 0.0, 7.5, 2.8, 2.8, 1.5),
            T("A2", 0.0, 0.0, 2.8, 2.8, 1.5),
            T("12", 15.0, 7.5, 2.8, 2.8, 1.5),
            T("11", 20.0, 7.5, 2.8, 2.8, 1.5),
            T("14", 25.0, 7.5, 2.8, 2.8, 1.5),
            T("22", 15.0, 0.0, 2.8, 2.8, 1.5),
            T("21", 20.0, 0.0, 2.8, 2.8, 1.5),
            T("24", 25.0, 0.0, 2.8, 2.8, 1.5),
        ],
        0.25,
    ),
    // ---- sensors ----
    (
        "ST_VL53L0X",
        "Distance sensor VL53L0X, 12 pads, 4.4 x 2.4 mm",
        (-2.2, -1.2, 2.2, 1.2),
        &[
            S("1", -1.6, -0.8, 0.5, 0.5),
            S("2", -0.8, -0.8, 0.5, 0.5),
            S("3", 0.0, -0.8, 0.5, 0.5),
            S("4", 0.8, -0.8, 0.5, 0.5),
            S("5", 1.6, -0.8, 0.5, 0.5),
            S("6", 1.6, 0.0, 0.5, 0.5),
            S("7", 1.6, 0.8, 0.5, 0.5),
            S("8", 0.8, 0.8, 0.5, 0.5),
            S("9", 0.0, 0.8, 0.5, 0.5),
            S("10", -0.8, 0.8, 0.5, 0.5),
            S("11", -1.6, 0.8, 0.5, 0.5),
            S("12", -1.6, 0.0, 0.5, 0.5),
        ],
        0.25,
    ),
    (
        "Bosch_LGA-8_2.5x2.5mm_P0.65mm_ClockwisePinNumbering",
        "Pressure and humidity sensor BME280, LGA-8, 2.5 x 2.5 mm, pins numbered clockwise",
        (-1.25, -1.25, 1.25, 1.25),
        &[
            S("1", -0.975, -1.025, 0.35, 0.5),
            S("2", -0.325, -1.025, 0.35, 0.5),
            S("3", 0.325, -1.025, 0.35, 0.5),
            S("4", 0.975, -1.025, 0.35, 0.5),
            S("5", 0.975, 1.025, 0.35, 0.5),
            S("6", 0.325, 1.025, 0.35, 0.5),
            S("7", -0.325, 1.025, 0.35, 0.5),
            S("8", -0.975, 1.025, 0.35, 0.5),
        ],
        0.25,
    ),
    (
        "Bosch_LGA-8_2x2.5mm_P0.65mm_ClockwisePinNumbering",
        "Pressure sensor BMP280, LGA-8, 2.0 x 2.5 mm, pins numbered clockwise",
        (-1.25, -1.0, 1.25, 1.0),
        &[
            S("1", -0.975, -0.8, 0.35, 0.5),
            S("2", -0.325, -0.8, 0.35, 0.5),
            S("3", 0.325, -0.8, 0.35, 0.5),
            S("4", 0.975, -0.8, 0.35, 0.5),
            S("5", 0.975, 0.8, 0.35, 0.5),
            S("6", 0.325, 0.8, 0.35, 0.5),
            S("7", -0.325, 0.8, 0.35, 0.5),
            S("8", -0.975, 0.8, 0.35, 0.5),
        ],
        0.25,
    ),
    (
        "Bosch_LGA-8_3x3mm_P0.8mm_ClockwisePinNumbering",
        "Gas, pressure and humidity sensor BME680, LGA-8, 3 x 3 mm, pins numbered clockwise",
        (-1.5, -1.5, 1.5, 1.5),
        &[
            S("1", -1.2, -1.19, 0.5, 0.525),
            S("2", -0.4, -1.19, 0.5, 0.525),
            S("3", 0.4, -1.19, 0.5, 0.525),
            S("4", 1.2, -1.19, 0.5, 0.525),
            S("5", 1.2, 1.19, 0.5, 0.525),
            S("6", 0.4, 1.19, 0.5, 0.525),
            S("7", -0.4, 1.19, 0.5, 0.525),
            S("8", -1.2, 1.19, 0.5, 0.525),
        ],
        0.25,
    ),
    (
        "Sensirion_DFN-4_1.5x1.5mm_P0.8mm_SHT4x_NoCentralPad",
        "Humidity sensor SHT4x, DFN-4, 1.5 x 1.5 mm, without the pad under the middle",
        (-0.75, -0.75, 0.75, 0.75),
        &[S("1", -0.7, -0.4, 0.5, 0.3), S("2", -0.7, 0.4, 0.5, 0.3), S("3", 0.7, 0.4, 0.5, 0.3), S("4", 0.7, -0.4, 0.5, 0.3)],
        0.25,
    ),
    (
        "Sensirion_DFN-8-1EP_2.5x2.5mm_P0.5mm_EP1.1x1.7mm",
        "Humidity sensor SHT3x, DFN-8, 2.5 x 2.5 mm, exposed pad 1.1 x 1.7 mm",
        (-1.25, -1.25, 1.25, 1.25),
        &[
            S("1", -1.175, -0.75, 0.55, 0.25),
            S("2", -1.175, -0.25, 0.55, 0.25),
            S("3", -1.175, 0.25, 0.55, 0.25),
            S("4", -1.175, 0.75, 0.55, 0.25),
            S("5", 1.175, 0.75, 0.55, 0.25),
            S("6", 1.175, 0.25, 0.55, 0.25),
            S("7", 1.175, -0.25, 0.55, 0.25),
            S("8", 1.175, -0.75, 0.55, 0.25),
            S("9", 0.0, 0.0, 1.0, 1.7),
        ],
        0.25,
    ),
    (
        "Vishay_MOLD-3Pin",
        "Infrared receiver TSOP38xx, 3 pins in line, standing",
        (-0.2, -1.9, 5.3, 2.9),
        &[Q("1", 0.0, 0.0, 1.8, 1.8, 0.9), T("2", 2.54, 0.0, 1.8, 1.8, 0.9), T("3", 5.08, 0.0, 1.8, 1.8, 0.9)],
        0.25,
    ),
    (
        "R_LDR_5.1x4.3mm_P3.4mm_Vertical",
        "Photoresistor (LDR), round 5 mm, leads 3.4 mm apart",
        (-0.85, -2.15, 4.25, 2.15),
        &[T("1", 0.0, 0.0, 1.5, 1.5, 0.8), T("2", 3.4, 0.0, 1.5, 1.5, 0.8)],
        0.25,
    ),
    // ---- power modules ----
    (
        "Converter_DCDC_RECOM_R-78E-0.5_THT",
        "Step-down converter module in place of a 7805, RECOM R-78E-0.5, 3 pins",
        (-3.31, -6.5, 8.29, 2.0),
        &[Q("1", 0.0, 0.0, 1.5, 2.3, 1.0), T("2", 2.54, 0.0, 1.5, 2.3, 1.0), T("3", 5.08, 0.0, 1.5, 2.3, 1.0)],
        0.5,
    ),
    // ---- bridges and power packages ----
    (
        "Diode_Bridge_Round_D9.8mm",
        "Bridge rectifier, round 9.8 mm (WOG, W04G), pins on a 5.08 mm square",
        (-2.36, -2.36, 7.44, 7.44),
        &[Q("1", 0.0, 0.0, 2.0, 2.0, 1.0), T("2", 0.0, 5.08, 2.0, 2.0, 1.0), T("3", 5.08, 5.08, 2.0, 2.0, 1.0), T("4", 5.08, 0.0, 2.0, 2.0, 1.0)],
        0.25,
    ),
    (
        "Diode_Bridge_Vishay_KBU",
        "Bridge rectifier, KBU, 4 pins in line, pitch 5.08 mm",
        (-4.0, -2.0, 19.2, 5.2),
        &[Q("1", 0.0, 0.0, 3.2, 3.2, 1.6), T("2", 5.08, 0.0, 3.2, 3.2, 1.6), T("3", 10.16, 0.0, 3.2, 3.2, 1.6), T("4", 15.24, 0.0, 3.2, 3.2, 1.6)],
        0.25,
    ),
    (
        "Diode_Bridge_Vishay_KBL",
        "Bridge rectifier, KBL, 4 pins in line, pitch 5.08 mm",
        (-2.1, -4.15, 17.4, 2.35),
        &[Q("1", 0.0, 0.0, 3.2, 3.2, 1.6), T("2", 5.08, 0.0, 3.2, 3.2, 1.6), T("3", 10.16, 0.0, 3.2, 3.2, 1.6), T("4", 15.24, 0.0, 3.2, 3.2, 1.6)],
        0.25,
    ),
    // ---- small IC packages with lands of their own ----
    (
        "Texas_DSG0008A_WSON-8-1EP_2x2mm_P0.5mm_EP0.9x1.6mm",
        "WSON-8 (Texas Instruments DSG), 2 x 2 mm, pitch 0.5 mm, exposed pad 0.9 x 1.6 mm",
        (-1.0, -1.0, 1.0, 1.0),
        &[
            S("1", -0.95, -0.75, 0.6, 0.25),
            S("2", -0.95, -0.25, 0.6, 0.25),
            S("3", -0.95, 0.25, 0.6, 0.25),
            S("4", -0.95, 0.75, 0.6, 0.25),
            S("5", 0.95, 0.75, 0.6, 0.25),
            S("6", 0.95, 0.25, 0.6, 0.25),
            S("7", 0.95, -0.25, 0.6, 0.25),
            S("8", 0.95, -0.75, 0.6, 0.25),
            S("9", 0.0, 0.0, 0.9, 1.6),
        ],
        0.25,
    ),
    // ---- solder jumpers ----
    (
        "SolderJumper-2_P1.3mm_Open_Pad1.0x1.5mm",
        "Solder jumper, 2 pads, open, pads 1.0 x 1.5 mm",
        (-1.15, -0.75, 1.15, 0.75),
        &[S("1", -0.65, 0.0, 1.0, 1.5), S("2", 0.65, 0.0, 1.0, 1.5)],
        0.25,
    ),
    (
        "SolderJumper-3_P1.3mm_Open_Pad1.0x1.5mm",
        "Solder jumper, 3 pads, open, pads 1.0 x 1.5 mm",
        (-1.8, -0.75, 1.8, 0.75),
        &[S("1", -1.3, 0.0, 1.0, 1.5), S("2", 0.0, 0.0, 1.0, 1.5), S("3", 1.3, 0.0, 1.0, 1.5)],
        0.25,
    ),
];

pub(crate) fn part(name: &str) -> Option<B> {
    let &(_, text, body, pads, margin) = PARTS.iter().find(|p| p.0 == name)?;
    let mut b = B::new(text);
    for pad in pads {
        match *pad {
            S(n, x, y, w, h) => b.smd(n, x, y, w, h),
            C(n, x, y, d) => b.smd_round(n, x, y, d),
            T(n, x, y, w, h, d) => b.tht(n, x, y, w, h, d, false),
            Q(n, x, y, w, h, d) => b.tht(n, x, y, w, h, d, true),
            O(n, x, y, w, h, d, slot) => b.tht_slot(n, x, y, w, h, d, slot),
            H(x, y, d) => b.npth(x, y, d),
        }
    }
    if name.contains("_Round_") || name.starts_with("Buzzer_") {
        b.body_round((body.0 + body.2) / 2.0, (body.1 + body.3) / 2.0, (body.2 - body.0) / 2.0);
    } else {
        b.body(body.0, body.1, body.2, body.3);
    }
    if name.starts_with("Fuse") || name.starts_with("R_") {
        // Either way round: no mark at pin 1.
        b.courtyard(margin);
        return Some(b);
    }
    Some(b.done(margin))
}

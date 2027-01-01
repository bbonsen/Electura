//! More logic functions as boxes: decoders, multiplexers, latches, registers and counters. Gates
//! with their own shape are in `ics_logic`. No default footprint, as there: these parts are
//! bought in DIP as often as in SOIC or TSSOP.

use crate::builder::*;
use electura_core::Symbol;

const CAT: &str = "Logic";

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = build(
        CAT,
        &[
            Part(
                "74HC139",
                "Dual 2-to-4 line decoder/demultiplexer, active-low outputs",
                "logic decoder demultiplexer dual 2-to-4 74hc 74xx 74139",
                "",
                "L 1:~1E:i 2:1A0:i 3:1A1:i - - 15:~2E:i 14:2A0:i 13:2A1:i | \
                 R 4:~1Y0:o 5:~1Y1:o 6:~1Y2:o 7:~1Y3:o - 12:~2Y0:o 11:~2Y1:o 10:~2Y2:o 9:~2Y3:o | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC238",
                "3-to-8 line decoder/demultiplexer, active-high outputs",
                "logic decoder demultiplexer 3-to-8 74hc 74xx 74238",
                "",
                "L 1:A0:i 2:A1:i 3:A2:i - 4:~E1:i 5:~E2:i 6:E3:i | \
                 R 15:Y0:o 14:Y1:o 13:Y2:o 12:Y3:o 11:Y4:o 10:Y5:o 9:Y6:o 7:Y7:o | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC151",
                "8-to-1 line data selector/multiplexer",
                "logic multiplexer mux data selector 8-to-1 74hc 74xx 74151",
                "",
                "L 4:I0:i 3:I1:i 2:I2:i 1:I3:i 15:I4:i 14:I5:i 13:I6:i 12:I7:i - 11:S0:i 10:S1:i 9:S2:i 7:~E:i | \
                 R 5:Y:o 6:~Y:o | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC153",
                "Dual 4-to-1 line data selector/multiplexer",
                "logic multiplexer mux data selector dual 4-to-1 74hc 74xx 74153",
                "",
                "L 6:1I0:i 5:1I1:i 4:1I2:i 3:1I3:i 1:~1E:i - 10:2I0:i 11:2I1:i 12:2I2:i 13:2I3:i 15:~2E:i - 14:S0:i 2:S1:i | \
                 R 7:1Y:o 9:2Y:o | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC157",
                "Quad 2-to-1 line data selector/multiplexer",
                "logic multiplexer mux data selector quad 2-to-1 74hc 74xx 74157",
                "",
                "L 2:1I0:i 3:1I1:i 5:2I0:i 6:2I1:i 11:3I0:i 10:3I1:i 14:4I0:i 13:4I1:i - 1:S:i 15:~E:i | \
                 R 4:1Y:o 7:2Y:o 9:3Y:o 12:4Y:o | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC174",
                "Hex D flip-flop with common clock and reset",
                "logic flip-flop register hex 74hc 74xx 74174",
                "",
                "L 3:D0:i 4:D1:i 6:D2:i 11:D3:i 13:D4:i 14:D5:i - 9:CP:i^ 1:~MR:i | \
                 R 2:Q0:o 5:Q1:o 7:Q2:o 10:Q3:o 12:Q4:o 15:Q5:o | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC175",
                "Quad D flip-flop with both outputs, common clock and reset",
                "logic flip-flop register quad 74hc 74xx 74175",
                "",
                "L 4:D0:i 5:D1:i 12:D2:i 13:D3:i - 9:CP:i^ 1:~MR:i | \
                 R 2:Q0:o 3:~Q0:o 7:Q1:o 6:~Q1:o 10:Q2:o 11:~Q2:o 15:Q3:o 14:~Q3:o | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC193",
                "4-bit synchronous up/down binary counter with preset",
                "logic counter binary up down 4-bit 74hc 74xx 74193 74192",
                "",
                "L 15:D0:i 1:D1:i 10:D2:i 9:D3:i - 5:CPU:i^ 4:CPD:i^ 11:~PL:i 14:MR:i | \
                 R 3:Q0:o 2:Q1:o 6:Q2:o 7:Q3:o - 12:~TCU:o 13:~TCD:o | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC240",
                "Octal inverting buffer/line driver with tri-state outputs",
                "logic buffer inverter line driver octal tri-state 74hc 74xx 74240",
                "",
                "L 2:1A0:i 4:1A1:i 6:1A2:i 8:1A3:i 1:~1OE:i - 17:2A0:i 15:2A1:i 13:2A2:i 11:2A3:i 19:~2OE:i | \
                 R 18:~1Y0:t 16:~1Y1:t 14:~1Y2:t 12:~1Y3:t - - 3:~2Y0:t 5:~2Y1:t 7:~2Y2:t 9:~2Y3:t | T 20:VCC:w | B 10:GND:w",
            ),
            Part(
                "74HC541",
                "Octal buffer/line driver with tri-state outputs, inputs and outputs on opposite sides",
                "logic buffer line driver octal tri-state 74hc 74xx 74541",
                "",
                "L 2:A0:i 3:A1:i 4:A2:i 5:A3:i 6:A4:i 7:A5:i 8:A6:i 9:A7:i - 1:~OE1:i 19:~OE2:i | \
                 R 18:Y0:t 17:Y1:t 16:Y2:t 15:Y3:t 14:Y4:t 13:Y5:t 12:Y6:t 11:Y7:t | T 20:VCC:w | B 10:GND:w",
            ),
            Part(
                "74HC259",
                "8-bit addressable latch",
                "logic latch addressable decoder 8-bit 74hc 74xx 74259 output expander",
                "",
                "L 13:D:i 1:A0:i 2:A1:i 3:A2:i - 14:~LE:i 15:~MR:i | \
                 R 4:Q0:o 5:Q1:o 6:Q2:o 7:Q3:o 9:Q4:o 10:Q5:o 11:Q6:o 12:Q7:o | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC273",
                "Octal D flip-flop with common clock and reset",
                "logic flip-flop register octal 74hc 74xx 74273",
                "",
                "L 3:D0:i 4:D1:i 7:D2:i 8:D3:i 13:D4:i 14:D5:i 17:D6:i 18:D7:i - 11:CP:i^ 1:~MR:i | \
                 R 2:Q0:o 5:Q1:o 6:Q2:o 9:Q3:o 12:Q4:o 15:Q5:o 16:Q6:o 19:Q7:o | T 20:VCC:w | B 10:GND:w",
            ),
            Part(
                "74HC373",
                "Octal transparent latch with tri-state outputs",
                "logic latch octal transparent tri-state 74hc 74xx 74373",
                "",
                "L 3:D0:i 4:D1:i 7:D2:i 8:D3:i 13:D4:i 14:D5:i 17:D6:i 18:D7:i - 11:LE:i 1:~OE:i | \
                 R 2:Q0:t 5:Q1:t 6:Q2:t 9:Q3:t 12:Q4:t 15:Q5:t 16:Q6:t 19:Q7:t | T 20:VCC:w | B 10:GND:w",
            ),
            Part(
                "74HC374",
                "Octal D flip-flop with tri-state outputs",
                "logic flip-flop register octal tri-state 74hc 74xx 74374",
                "",
                "L 3:D0:i 4:D1:i 7:D2:i 8:D3:i 13:D4:i 14:D5:i 17:D6:i 18:D7:i - 11:CP:i^ 1:~OE:i | \
                 R 2:Q0:t 5:Q1:t 6:Q2:t 9:Q3:t 12:Q4:t 15:Q5:t 16:Q6:t 19:Q7:t | T 20:VCC:w | B 10:GND:w",
            ),
            Part(
                "74HC574",
                "Octal D flip-flop with tri-state outputs, inputs and outputs on opposite sides",
                "logic flip-flop register octal tri-state 74hc 74xx 74574",
                "",
                "L 2:D0:i 3:D1:i 4:D2:i 5:D3:i 6:D4:i 7:D5:i 8:D6:i 9:D7:i - 11:CP:i^ 1:~OE:i | \
                 R 19:Q0:t 18:Q1:t 17:Q2:t 16:Q3:t 15:Q4:t 14:Q5:t 13:Q6:t 12:Q7:t | T 20:VCC:w | B 10:GND:w",
            ),
            Part(
                "74HC393",
                "Dual 4-bit binary ripple counter",
                "logic counter binary ripple dual 4-bit divider 74hc 74xx 74393",
                "",
                "L 1:~1CP:i^ 2:1MR:i - - - 13:~2CP:i^ 12:2MR:i | \
                 R 3:1Q0:o 4:1Q1:o 5:1Q2:o 6:1Q3:o - 11:2Q0:o 10:2Q1:o 9:2Q2:o 8:2Q3:o | T 14:VCC:w | B 7:GND:w",
            ),
            Part(
                "74HC123",
                "Dual retriggerable monostable multivibrator with reset",
                "logic monostable one-shot timer pulse dual 74hc 74xx 74123",
                "",
                "L 1:~1A:i 2:1B:i 3:~1RD:i - 9:~2A:i 10:2B:i 11:~2RD:i | \
                 R 13:1Q:o 4:~1Q:o 15:1REXT/CEXT:p 14:1CEXT:p - 5:2Q:o 12:~2Q:o 7:2REXT/CEXT:p 6:2CEXT:p | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "74HC688",
                "8-bit magnitude comparator, active-low equal output",
                "logic comparator identity address decoder 8-bit 74hc 74xx 74688",
                "",
                "L 2:P0:i 4:P1:i 6:P2:i 8:P3:i 11:P4:i 13:P5:i 15:P6:i 17:P7:i - \
                   3:Q0:i 5:Q1:i 7:Q2:i 9:Q3:i 12:Q4:i 14:Q5:i 16:Q6:i 18:Q7:i - 1:~E:i | R 19:~P=Q:o | T 20:VCC:w | B 10:GND:w",
            ),
            // ---- analog multiplexers ---------------------------------------------------------------
            Part(
                "74HC4052",
                "Dual 4-channel analog multiplexer/demultiplexer",
                "analog multiplexer demultiplexer mux dual 4-channel 74hc 74xx 744052 4052",
                "",
                "L 12:1Y0:p 14:1Y1:p 15:1Y2:p 11:1Y3:p - 1:2Y0:p 5:2Y1:p 2:2Y2:p 4:2Y3:p | \
                 R 13:1Z:p 3:2Z:p - 10:S0:i 9:S1:i 6:~E:i | T 16:VCC:w | B 8:GND:w 7:VEE:w",
            ),
            Part(
                "74HC4053",
                "Triple 2-channel analog multiplexer/demultiplexer",
                "analog multiplexer demultiplexer mux switch triple 2-channel spdt 74hc 74xx 744053 4053",
                "",
                "L 12:1Y0:p 13:1Y1:p 2:2Y0:p 1:2Y1:p 5:3Y0:p 3:3Y1:p | \
                 R 14:1Z:p 15:2Z:p 4:3Z:p - 11:S1:i 10:S2:i 9:S3:i 6:~E:i | T 16:VCC:w | B 8:GND:w 7:VEE:w",
            ),
            Part(
                "74HC4067",
                "16-channel analog multiplexer/demultiplexer",
                "analog multiplexer demultiplexer mux 16-channel 74hc 74xx 744067 cd74hc4067 4067",
                "",
                "L 9:Y0:p 8:Y1:p 7:Y2:p 6:Y3:p 5:Y4:p 4:Y5:p 3:Y6:p 2:Y7:p 23:Y8:p 22:Y9:p 21:Y10:p 20:Y11:p 19:Y12:p 18:Y13:p 17:Y14:p 16:Y15:p | \
                 R 1:Z:p - 10:S0:i 11:S1:i 14:S2:i 13:S3:i 15:~E:i | T 24:VCC:w | B 12:GND:w",
            ),
            // ---- 4000 series -----------------------------------------------------------------------
            Part(
                "CD4021",
                "8-bit parallel-in serial-out shift register",
                "logic shift register parallel serial piso 8-bit cmos 4000 4021",
                "",
                "L 7:D0:i 6:D1:i 5:D2:i 4:D3:i 13:D4:i 14:D5:i 15:D6:i 1:D7:i - 11:DS:i 10:CP:i^ 9:PL:i | \
                 R 2:Q5:o 12:Q6:o 3:Q7:o | T 16:VDD:w | B 8:VSS:w",
            ),
            Part(
                "CD4046",
                "Phase-locked loop with voltage-controlled oscillator",
                "logic pll phase-locked loop vco oscillator cmos 4000 4046 74hc4046",
                "",
                "L 14:SIG_IN:i 3:COMP_IN:i 9:VCO_IN:i 5:INH:i - 6:C1A:p 7:C1B:p 11:R1:p 12:R2:p | \
                 R 2:PC1_OUT:o 13:PC2_OUT:t 1:PCP_OUT:o 4:VCO_OUT:o 10:DEM_OUT:o 15:ZENER:p | T 16:VDD:w | B 8:VSS:w",
            ),
            Part(
                "CD4094",
                "8-bit serial-in shift register with output latches and tri-state outputs",
                "logic shift register serial parallel latch 8-bit cmos 4000 4094 output expander",
                "",
                "L 2:D:i 3:CP:i^ 1:STR:i 15:OE:i | \
                 R 4:Q0:t 5:Q1:t 6:Q2:t 7:Q3:t 14:Q4:t 13:Q5:t 12:Q6:t 11:Q7:t - 9:QS1:o 10:QS2:o | T 16:VDD:w | B 8:VSS:w",
            ),
            Part(
                "CD4518",
                "Dual BCD up counter",
                "logic counter bcd decade dual cmos 4000 4518",
                "",
                "L 1:1CP0:i^ 2:1CP1:i 7:1MR:i - - 9:2CP0:i^ 10:2CP1:i 15:2MR:i | \
                 R 3:1Q0:o 4:1Q1:o 5:1Q2:o 6:1Q3:o - 11:2Q0:o 12:2Q1:o 13:2Q2:o 14:2Q3:o | T 16:VDD:w | B 8:VSS:w",
            ),
            Part(
                "CD4520",
                "Dual 4-bit binary up counter",
                "logic counter binary dual 4-bit cmos 4000 4520",
                "",
                "L 1:1CP0:i^ 2:1CP1:i 7:1MR:i - - 9:2CP0:i^ 10:2CP1:i 15:2MR:i | \
                 R 3:1Q0:o 4:1Q1:o 5:1Q2:o 6:1Q3:o - 11:2Q0:o 12:2Q1:o 13:2Q2:o 14:2Q3:o | T 16:VDD:w | B 8:VSS:w",
            ),
            Part(
                "CD4538",
                "Dual precision monostable multivibrator",
                "logic monostable one-shot timer pulse dual cmos 4000 4538",
                "",
                "L 4:1A:i 5:~1B:i 3:~1CD:i - 12:2A:i 11:~2B:i 13:~2CD:i | \
                 R 6:1Q:o 7:~1Q:o 2:1RC:p 1:1C:p - 10:2Q:o 9:~2Q:o 14:2RC:p 15:2C:p | T 16:VDD:w | B 8:VSS:w",
            ),
        ],
    );
    // ---- small functions in small packages ---------------------------------------------------------
    v.extend(build(
        CAT,
        &[
            Part(
                "74LVC1G74",
                "Single D flip-flop, positive-edge triggered, with set and reset, VSSOP-8",
                "logic flip-flop d latch single little 74lvc 1g74 2g74 vssop-8",
                "Package_SO:VSSOP-8_2.3x2mm_P0.5mm",
                "L 2:D:i 1:CP:i^ 7:~SD:i 6:~RD:i | R 5:Q:o 3:~Q:o | T 8:VCC:w | B 4:GND:w",
            ),
            Part(
                "74LVC1G79",
                "Single D flip-flop, positive-edge triggered, SOT-23-5",
                "logic flip-flop d latch single little 74lvc 1g79 sot-23-5",
                "Package_TO_SOT_SMD:SOT-23-5",
                "L 1:D:i 2:CP:i^ | R 4:Q:o | T 5:VCC:w | B 3:GND:w",
            ),
            Part(
                "74LVC1G3157",
                "Single-pole double-throw analog switch, SOT-23-6",
                "analog switch multiplexer mux spdt single little 74lvc 1g3157 sot-23-6",
                "Package_TO_SOT_SMD:SOT-23-6",
                "L 4:A:p 6:S:i | R 3:B0:p 1:B1:p | T 5:VCC:w | B 2:GND:w",
            ),
            Part(
                "74LVC1G66",
                "Single bilateral analog switch, SOT-23-5",
                "analog switch bilateral spst single little 74lvc 1g66 sot-23-5",
                "Package_TO_SOT_SMD:SOT-23-5",
                "L 1:A:p 4:C:i | R 2:B:p | T 5:VCC:w | B 3:GND:w",
            ),
        ],
    ));
    v
}

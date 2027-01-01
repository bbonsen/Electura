//! More memories and real-time clocks. The best-known EEPROMs and flash chips are in
//! `ics_interface`.

use crate::builder::*;
use electura_core::Symbol;

const MEMORY: &str = "Memory";
const CLOCK: &str = "Interface";

const SOIC8: &str = "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm";
const SOIC8_208: &str = "Package_SO:SOIC-8_5.3x5.3mm_P1.27mm";
const SOT23_5: &str = "Package_TO_SOT_SMD:SOT-23-5";
const DIP28: &str = "Package_DIP:DIP-28_W15.24mm";
const DIP32: &str = "Package_DIP:DIP-32_W15.24mm";

fn memories() -> Vec<Symbol> {
    let mut v = Vec::new();
    for (name, size, keywords) in [
        ("24LC04", "4 Kbit", "24c04 at24c04"),
        ("24LC16", "16 Kbit", "24c16 at24c16"),
        ("24LC64", "64 Kbit", "24c64 at24c64"),
        ("24LC128", "128 Kbit", "24c128 at24c128"),
        ("24LC512", "512 Kbit", "24c512 at24c512"),
        ("FM24CL16B", "16 Kbit, ferroelectric: writes at once and does not wear out", "fram ferroelectric fm24cl16"),
    ] {
        // The smallest ones and the ferroelectric one use the address bits themselves and do not connect the pins.
        let address = if matches!(name, "24LC16" | "FM24CL16B") { "| N 1 2 3" } else { "| L 6:SCL:i 5:SDA:b 7:WP:i - 1:A0:i 2:A1:i 3:A2:i" };
        let bus = if address.starts_with("| N") { "L 6:SCL:i 5:SDA:b 7:WP:i " } else { "" };
        v.push(
            ic(
                name,
                MEMORY,
                &format!("I2C serial memory {size}, SOIC-8 / DIP-8"),
                &format!("memory eeprom i2c serial {} {keywords}", name.to_lowercase()),
                &format!("{bus}{address} | T 8:VCC:w | B 4:GND:w"),
            )
            .with_fp(SOIC8),
        );
    }
    for (name, description, keywords, footprint) in [
        ("W25Q16", "SPI NOR flash 16 Mbit, quad I/O, SOIC-8 208 mil", "flash nor winbond w25q w25q16 w25q16jv", SOIC8_208),
        ("AT25SF041", "SPI NOR flash 4 Mbit, quad I/O, SOIC-8", "flash nor at25sf041 at25sf041b adesto renesas", SOIC8),
        ("AT25SF081", "SPI NOR flash 8 Mbit, quad I/O, SOIC-8", "flash nor at25sf081 adesto renesas", SOIC8),
        ("APS6404L", "SPI pseudo-static RAM 64 Mbit, quad I/O, SOIC-8", "ram psram aps6404 aps6404l esp-psram64 ly68l6400 esp32", SOIC8),
    ] {
        let select = if name == "APS6404L" { "~CE" } else { "~CS" };
        let (wp, hold) = if name == "APS6404L" { ("SIO2", "SIO3") } else { ("~WP/IO2", "~HOLD/IO3") };
        v.push(
            ic(
                name,
                MEMORY,
                description,
                &format!("memory spi qspi {keywords}"),
                &format!("L 1:{select}:i 6:CLK:i 5:DI/IO0:b 2:DO/IO1:b 3:{wp}:b 7:{hold}:b | T 8:VCC:w | B 4:GND:w"),
            )
            .with_fp(footprint),
        );
    }
    v.extend(build(
        MEMORY,
        &[
            Part(
                "24AA02E48",
                "I2C serial memory 2 Kbit with a unique 48-bit network address, SOT-23-5",
                "memory eeprom i2c serial mac address eui-48 24aa02e48 sot-23-5",
                SOT23_5,
                "L 1:SCL:i 3:SDA:b | T 4:VCC:w | B 2:VSS:w | N 5",
            ),
            // ---- parallel, in the pads of the old byte-wide standard ------------------------------
            Part(
                "62256",
                "Parallel static RAM 32K x 8, DIP-28",
                "memory ram sram parallel 62256 cy62256 hm62256 is62c256 retro dip-28",
                DIP28,
                "L 10:A0:i 9:A1:i 8:A2:i 7:A3:i 6:A4:i 5:A5:i 4:A6:i 3:A7:i 25:A8:i 24:A9:i 21:A10:i 23:A11:i 2:A12:i 26:A13:i 1:A14:i | \
                 R 11:D0:t 12:D1:t 13:D2:t 15:D3:t 16:D4:t 17:D5:t 18:D6:t 19:D7:t - 20:~CS:i 22:~OE:i 27:~WE:i | T 28:VCC:w | B 14:GND:w",
            ),
            Part(
                "AS6C4008",
                "Parallel static RAM 512K x 8, DIP-32",
                "memory ram sram parallel as6c4008 628512 retro dip-32",
                DIP32,
                "L 12:A0:i 11:A1:i 10:A2:i 9:A3:i 8:A4:i 7:A5:i 6:A6:i 5:A7:i 27:A8:i 26:A9:i 23:A10:i 25:A11:i 4:A12:i 28:A13:i 3:A14:i 31:A15:i \
                   2:A16:i 30:A17:i 1:A18:i | \
                 R 13:D0:t 14:D1:t 15:D2:t 17:D3:t 18:D4:t 19:D5:t 20:D6:t 21:D7:t - 22:~CE:i 24:~OE:i 29:~WE:i | T 32:VCC:w | B 16:VSS:w",
            ),
            Part(
                "28C256",
                "Parallel EEPROM 32K x 8, DIP-28",
                "memory eeprom parallel 28c256 at28c256 retro dip-28",
                DIP28,
                "L 10:A0:i 9:A1:i 8:A2:i 7:A3:i 6:A4:i 5:A5:i 4:A6:i 3:A7:i 25:A8:i 24:A9:i 21:A10:i 23:A11:i 2:A12:i 26:A13:i 1:A14:i | \
                 R 11:D0:t 12:D1:t 13:D2:t 15:D3:t 16:D4:t 17:D5:t 18:D6:t 19:D7:t - 20:~CS:i 22:~OE:i 27:~WE:i | T 28:VCC:w | B 14:GND:w",
            ),
            Part(
                "27C256",
                "Parallel EPROM 32K x 8, DIP-28",
                "memory eprom parallel 27c256 27256 retro uv dip-28",
                DIP28,
                "L 10:A0:i 9:A1:i 8:A2:i 7:A3:i 6:A4:i 5:A5:i 4:A6:i 3:A7:i 25:A8:i 24:A9:i 21:A10:i 23:A11:i 2:A12:i 26:A13:i 27:A14:i | \
                 R 11:D0:t 12:D1:t 13:D2:t 15:D3:t 16:D4:t 17:D5:t 18:D6:t 19:D7:t - 20:~CE:i 22:~OE:i 1:VPP:p | T 28:VCC:w | B 14:GND:w",
            ),
            Part(
                "SST39SF040",
                "Parallel NOR flash 512K x 8, DIP-32",
                "memory flash nor parallel sst39sf040 sst39sf010 sst39sf020 29f040 retro dip-32",
                DIP32,
                "L 12:A0:i 11:A1:i 10:A2:i 9:A3:i 8:A4:i 7:A5:i 6:A6:i 5:A7:i 27:A8:i 26:A9:i 23:A10:i 25:A11:i 4:A12:i 28:A13:i 29:A14:i 3:A15:i \
                   2:A16:i 30:A17:i 1:A18:i | \
                 R 13:DQ0:t 14:DQ1:t 15:DQ2:t 17:DQ3:t 18:DQ4:t 19:DQ5:t 20:DQ6:t 21:DQ7:t - 22:~CE:i 24:~OE:i 31:~WE:i | T 32:VDD:w | B 16:VSS:w",
            ),
        ],
    ));
    v
}

fn clocks() -> Vec<Symbol> {
    build(
        CLOCK,
        &[
            Part(
                "DS3231MZ",
                "Real-time clock with built-in resonator, 5 ppm, I2C, SOIC-8",
                "rtc real-time clock calendar i2c ds3231 ds3231m ds3231mz maxim soic-8",
                SOIC8,
                "L 7:SDA:b 8:SCL:i - 3:~INT/SQW:c 1:32KHZ:c 4:~RST:b | T 2:VCC:w 6:VBAT:w | B 5:GND:w",
            ),
            Part(
                "DS1302",
                "Real-time clock with trickle charger, three-wire bus, SOIC-8 / DIP-8",
                "rtc real-time clock calendar ds1302 maxim dallas soic-8",
                SOIC8,
                "L 5:CE:i 7:SCLK:i 6:I/O:b | R 2:X1:p 3:X2:p | T 1:VCC2:w 8:VCC1:w | B 4:GND:w",
            ),
            Part(
                "MCP7940N",
                "Real-time clock with battery switch-over and SRAM, I2C, SOIC-8 / DIP-8",
                "rtc real-time clock calendar i2c mcp7940 mcp7940n microchip soic-8",
                SOIC8,
                "L 5:SDA:b 6:SCL:i 7:MFP:c | R 1:X1:p 2:X2:p | T 8:VCC:w 3:VBAT:w | B 4:VSS:w",
            ),
            Part(
                "PCF8523",
                "Real-time clock with battery switch-over, 150 nA, I2C, SOIC-8",
                "rtc real-time clock calendar i2c pcf8523 pcf8523t nxp soic-8",
                SOIC8,
                "L 5:SDA:b 6:SCL:i 7:~INT1/CLKOUT:c | R 1:OSCI:p 2:OSCO:p | T 8:VDD:w 3:VBAT:w | B 4:VSS:w",
            ),
            Part(
                "BQ32000",
                "Real-time clock with battery or capacitor backup and trickle charger, I2C, SOIC-8",
                "rtc real-time clock calendar i2c bq32000 bq32002 supercapacitor soic-8",
                SOIC8,
                "L 5:SDA:b 6:SCL:i 7:~IRQ:c | R 1:OSCI:p 2:OSCO:p | T 8:VCC:w 3:VBACK:w | B 4:GND:w",
            ),
            Part(
                "RV-3028-C7",
                "Real-time clock module with built-in crystal, 45 nA, I2C",
                "rtc real-time clock calendar i2c rv-3028 rv-3028-c7 micro crystal low power",
                "",
                "L 4:SDA:b 3:SCL:i 2:~INT:c 1:CLKOUT:o 8:EVI:i | T 7:VDD:w 6:VBACKUP:w | B 5:VSS:w",
            ),
        ],
    )
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = memories();
    v.extend(clocks());
    v
}

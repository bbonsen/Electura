//! Memory and interface ICs: EEPROM, flash, RAM, level/line transceivers, USB bridges, port
//! expanders, real-time clocks and display drivers.

use crate::builder::*;
use electura_core::Symbol;

const SOIC8: &str = "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm";
const SOIC16: &str = "Package_SO:SOIC-16_3.9x9.9mm_P1.27mm";

fn memory() -> Vec<Symbol> {
    let mut v = Vec::new();
    // I2C EEPROMs share one pinout.
    for (name, size) in [("AT24C02", "2 Kbit"), ("AT24C32", "32 Kbit"), ("AT24C256", "256 Kbit"), ("24LC256", "256 Kbit")] {
        v.push(ic(
            name,
            "Memory",
            &format!("I2C serial EEPROM {size}, 8-pin (DIP-8 / SOIC-8)"),
            &format!("memory eeprom i2c serial 24c 24lc at24c {}", name.to_lowercase()),
            "L 6:SCL:i 5:SDA:b 7:WP:i - 1:A0:i 2:A1:i 3:A2:i | T 8:VCC:w | B 4:GND:w",
        ));
    }
    // SPI NOR flash, standard 8-pin pinout.
    for (name, size) in [("W25Q32", "32 Mbit"), ("W25Q64", "64 Mbit"), ("W25Q128", "128 Mbit")] {
        v.push(ic(
            name,
            "Memory",
            &format!("SPI NOR flash {size}, quad I/O, SOIC-8 208 mil"),
            &format!("memory flash spi qspi nor winbond w25q {}", name.to_lowercase()),
            "L 1:~CS:i 6:CLK:i 5:DI/IO0:b 2:DO/IO1:b 3:~WP/IO2:b 7:~HOLD/IO3:b | T 8:VCC:w | B 4:GND:w",
        )
        .with_fp("Package_SO:SOIC-8_5.3x5.3mm_P1.27mm"));
    }
    v.extend(build(
        "Memory",
        &[
            Part(
                "25LC256",
                "SPI serial EEPROM 256 Kbit, 8-pin (DIP-8 / SOIC-8)",
                "memory eeprom spi serial 25lc 25aa 25lc256",
                "",
                "L 1:~CS:i 6:SCK:i 5:SI:i 2:SO:t 3:~WP:i 7:~HOLD:i | T 8:VCC:w | B 4:VSS:w",
            ),
            Part(
                "23LC1024",
                "SPI serial SRAM 1 Mbit, 8-pin (DIP-8 / SOIC-8)",
                "memory sram ram spi serial 23lc1024 23a1024 23k256",
                "",
                "L 1:~CS:i 6:SCK:i 5:SI/SIO0:b 2:SO/SIO1:b 3:SIO2:b 7:~HOLD/SIO3:b | T 8:VCC:w | B 4:VSS:w",
            ),
        ],
    ));
    v
}

fn interface() -> Vec<Symbol> {
    build(
        "Interface",
        &[
            // ---- RS-232 / RS-485 / CAN ---------------------------------------------------------
            Part(
                "MAX232",
                "Dual RS-232 driver/receiver with charge pump, 5 V",
                "rs232 rs-232 serial transceiver level max232 uart line driver",
                "",
                "L 1:C1+:p 3:C1-:p 4:C2+:p 5:C2-:p - 11:T1IN:i 10:T2IN:i 12:R1OUT:o 9:R2OUT:o | \
                 R 2:VS+:W 6:VS-:W - 14:T1OUT:o 7:T2OUT:o 13:R1IN:i 8:R2IN:i | T 16:VCC:w | B 15:GND:w",
            ),
            Part(
                "MAX485",
                "RS-485/RS-422 half-duplex transceiver, 5 V",
                "rs485 rs-485 rs422 transceiver max485 half duplex modbus",
                "",
                "L 1:RO:o 2:~RE:i 3:DE:i 4:DI:i | R 6:A:b 7:B:b | T 8:VCC:w | B 5:GND:w",
            ),
            Part(
                "MAX3485",
                "RS-485/RS-422 half-duplex transceiver, 3.3 V",
                "rs485 rs-485 rs422 transceiver max3485 sp3485 half duplex modbus 3.3v",
                "",
                "L 1:RO:o 2:~RE:i 3:DE:i 4:DI:i | R 6:A:b 7:B:b | T 8:VCC:w | B 5:GND:w",
            ),
            Part(
                "SN65HVD230",
                "CAN transceiver, 3.3 V, with slope control and reference output, SOIC-8",
                "can bus transceiver sn65hvd230 vp230 3.3v",
                SOIC8,
                "L 1:D:i 4:R:o 8:RS:i | R 7:CANH:b 6:CANL:b 5:VREF:o | T 3:VCC:w | B 2:GND:w",
            ),
            Part(
                "TJA1050",
                "High-speed CAN transceiver, 5 V, SOIC-8",
                "can bus transceiver tja1050 5v high speed",
                SOIC8,
                "L 1:TXD:i 4:RXD:o 8:S:i | R 7:CANH:b 6:CANL:b 5:VREF:o | T 3:VCC:w | B 2:GND:w",
            ),
            Part(
                "TJA1051",
                "High-speed CAN transceiver, 5 V, SOIC-8 (TJA1051T)",
                "can bus transceiver tja1051 5v high speed",
                SOIC8,
                "L 1:TXD:i 4:RXD:o 8:S:i | R 7:CANH:b 6:CANL:b | T 3:VCC:w | B 2:GND:w | N 5",
            ),
            Part(
                "MCP2551",
                "High-speed CAN transceiver, 5 V, 8-pin (DIP-8 / SOIC-8)",
                "can bus transceiver mcp2551 5v high speed",
                "",
                "L 1:TXD:i 4:RXD:o 8:RS:i | R 7:CANH:b 6:CANL:b 5:VREF:o | T 3:VDD:w | B 2:VSS:w",
            ),
            Part(
                "MCP2515",
                "Stand-alone CAN controller with SPI interface, 18-pin (DIP-18 / SOIC-18)",
                "can bus controller spi mcp2515",
                "",
                "L 16:~CS:i 13:SCK:i 14:SI:i 15:SO:o - 12:~INT:o 17:~RESET:i - 8:OSC1:i 7:OSC2:o 3:CLKOUT/SOF:o | \
                 R 1:TXCAN:o 2:RXCAN:i - 4:~TX0RTS:i 5:~TX1RTS:i 6:~TX2RTS:i - 11:~RX0BF:o 10:~RX1BF:o | \
                 T 18:VDD:w | B 9:VSS:w",
            ),
            // ---- USB bridges -------------------------------------------------------------------
            Part(
                "CH340G",
                "USB to UART bridge, needs a 12 MHz crystal, SOP-16",
                "usb uart serial bridge converter ch340 ch340g",
                SOIC16,
                "L 5:UD+:b 6:UD-:b - 7:XI:i 8:XO:o - 4:V3:p 15:R232:i | \
                 R 2:TXD:o 3:RXD:i - 14:~RTS:o 13:~DTR:o 9:~CTS:i 10:~DSR:i 11:~RI:i 12:~DCD:i | T 16:VCC:w | B 1:GND:w",
            ),
            Part(
                "CH340C",
                "USB to UART bridge with built-in oscillator, SOP-16",
                "usb uart serial bridge converter ch340 ch340c crystal-less",
                SOIC16,
                "L 5:UD+:b 6:UD-:b - 4:V3:p 15:R232:i | \
                 R 2:TXD:o 3:RXD:i - 14:~RTS:o 13:~DTR:o 9:~CTS:i 10:~DSR:i 11:~RI:i 12:~DCD:i | \
                 T 16:VCC:w | B 1:GND:w | N 7 8",
            ),
            Part(
                "CH340N",
                "USB to UART bridge with built-in oscillator, SOP-8",
                "usb uart serial bridge converter ch340 ch340n crystal-less small",
                "",
                "L 1:UD+:b 2:UD-:b - 8:V3:p | R 6:TXD:o 7:RXD:i 4:~RTS:o | T 5:VCC:w | B 3:GND:w",
            ),
            Part(
                "CP2102",
                "USB to UART bridge, QFN-28",
                "usb uart serial bridge converter cp2102 cp210x silabs",
                "",
                "L 4:D+:b 5:D-:b 8:VBUS:i - 7:REGIN:w 9:~RST:i - 12:SUSPEND:o 11:~SUSPEND:o | \
                 R 26:TXD:o 25:RXD:i - 24:~RTS:o 23:~CTS:i 28:~DTR:o 27:~DSR:i 1:~DCD:i 2:~RI:i | \
                 T 6:VDD:w | B 3:GND:w 29:EP:w | N 10 13 14 15 16 17 18 19 20 21 22",
            ),
            Part(
                "CP2102N-QFN28",
                "USB to UART bridge, QFN-28 (CP2102N-A02-GQFN28)",
                "usb uart serial bridge converter cp2102n cp210x silabs",
                "Package_DFN_QFN:QFN-28-1EP_5x5mm_P0.5mm_EP3.35x3.35mm",
                "L 4:D+:b 5:D-:b 8:VBUS:i - 7:VREGIN:w 9:~RST:i - 12:SUSPEND:o 11:~SUSPEND:o - \
                   13:CHREN:o 14:CHR1:o 15:CHR0:o | \
                 R 26:TXD:o 25:RXD:i - 24:~RTS:o 23:~CTS:i 28:~DTR:o 27:~DSR:i 1:~DCD:i 2:~RI/CLK:b - \
                   19:GPIO0/~TXT:b 18:GPIO1/~RXT:b 17:GPIO2/RS485:b 16:GPIO3/~WAKEUP:b 22:GPIO4:b 21:GPIO5:b 20:GPIO6:b | \
                 T 6:VDD:w | B 3:GND:w 29:EP:w | N 10",
            ),
            Part(
                "FT232RL",
                "USB to UART bridge with EEPROM and CBUS I/O, SSOP-28",
                "usb uart serial bridge converter ft232 ft232rl ftdi",
                "Package_SO:SSOP-28_5.3x10.2mm_P0.65mm",
                "L 15:USBD+:b 16:USBD-:b - 19:~RESET:i 27:OSCI:i 28:OSCO:o 26:TEST:i - 17:3V3OUT:W | \
                 R 1:TXD:o 5:RXD:i - 3:~RTS:o 11:~CTS:i 2:~DTR:o 9:~DSR:i 10:~DCD:i 6:~RI:i - \
                   23:CBUS0:b 22:CBUS1:b 13:CBUS2:b 14:CBUS3:b 12:CBUS4:b | \
                 T 20:VCC:w 4:VCCIO:w | B 7:GND:w 18:GND:w 21:GND:w 25:AGND:w | N 8 24",
            ),
            // ---- port expanders, multiplexers --------------------------------------------------
            Part(
                "PCF8574",
                "8-bit I2C I/O expander, quasi-bidirectional, 16-pin (DIP-16 / SOIC-16)",
                "io expander gpio i2c pcf8574 pcf8574a port 8-bit",
                "",
                "L 15:SDA:b 14:SCL:i 13:~INT:c - 1:A0:i 2:A1:i 3:A2:i | \
                 R 4:P0:b 5:P1:b 6:P2:b 7:P3:b 9:P4:b 10:P5:b 11:P6:b 12:P7:b | T 16:VDD:w | B 8:VSS:w",
            ),
            Part(
                "MCP23017",
                "16-bit I2C I/O expander, 28-pin (DIP-28 / SOIC-28 / SSOP-28)",
                "io expander gpio i2c mcp23017 port 16-bit",
                "",
                "L 13:SDA:b 12:SCL:i 18:~RESET:i - 15:A0:i 16:A1:i 17:A2:i - 20:INTA:o 19:INTB:o | \
                 R 21:GPA0:b 22:GPA1:b 23:GPA2:b 24:GPA3:b 25:GPA4:b 26:GPA5:b 27:GPA6:b 28:GPA7:b - \
                   1:GPB0:b 2:GPB1:b 3:GPB2:b 4:GPB3:b 5:GPB4:b 6:GPB5:b 7:GPB6:b 8:GPB7:b | \
                 T 9:VDD:w | B 10:VSS:w | N 11 14",
            ),
            Part(
                "TCA9548A",
                "8-channel I2C multiplexer with reset, TSSOP-24",
                "i2c multiplexer mux switch tca9548a pca9548 8-channel",
                "Package_SO:TSSOP-24_4.4x7.8mm_P0.65mm",
                "L 23:SDA:b 22:SCL:i 3:~RESET:i - 1:A0:i 2:A1:i 21:A2:i | \
                 R 4:SD0:b 5:SC0:b 6:SD1:b 7:SC1:b 8:SD2:b 9:SC2:b 10:SD3:b 11:SC3:b \
                   13:SD4:b 14:SC4:b 15:SD5:b 16:SC5:b 17:SD6:b 18:SC6:b 19:SD7:b 20:SC7:b | \
                 T 24:VCC:w | B 12:GND:w",
            ),
            // ---- real-time clocks --------------------------------------------------------------
            Part(
                "DS1307",
                "I2C real-time clock with battery backup, 5 V, needs a 32.768 kHz crystal, 8-pin",
                "rtc real time clock i2c ds1307 calendar",
                "",
                "L 6:SCL:i 5:SDA:b 7:SQW/OUT:c | R 1:X1:i 2:X2:o - 3:VBAT:w | T 8:VCC:w | B 4:GND:w",
            ),
            Part(
                "DS3231",
                "I2C real-time clock with integrated TCXO, SOIC-16 wide (pins 5-12 are unused and must be connected to ground)",
                "rtc real time clock i2c ds3231 ds3231sn ds3231m tcxo accurate calendar",
                "Package_SO:SOIC-16W_7.5x10.3mm_P1.27mm",
                "L 16:SCL:i 15:SDA:b - 3:~INT/SQW:c 1:32KHZ:c 4:~RST:b | R 14:VBAT:w | T 2:VCC:w | \
                 B 13:GND:w 5:GND:p 6:GND:p 7:GND:p 8:GND:p 9:GND:p 10:GND:p 11:GND:p 12:GND:p",
            ),
            Part(
                "PCF8563",
                "I2C real-time clock, low power, needs a 32.768 kHz crystal, 8-pin",
                "rtc real time clock i2c pcf8563 calendar low power",
                "",
                "L 6:SCL:i 5:SDA:b 3:~INT:c 7:CLKOUT:c | R 1:OSCI:i 2:OSCO:o | T 8:VDD:w | B 4:VSS:w",
            ),
            // ---- display / LED drivers ---------------------------------------------------------
            Part(
                "MAX7219",
                "Serial 8-digit LED display driver, 24-pin",
                "led display driver 7-segment matrix max7219 max7221 spi",
                "",
                "L 1:DIN:i 13:CLK:i^ 12:LOAD:i - 24:DOUT:o - 18:ISET:p | \
                 R 14:SEG_A:o 16:SEG_B:o 20:SEG_C:o 23:SEG_D:o 21:SEG_E:o 15:SEG_F:o 17:SEG_G:o 22:SEG_DP:o - \
                   2:DIG0:o 11:DIG1:o 6:DIG2:o 7:DIG3:o 3:DIG4:o 10:DIG5:o 5:DIG6:o 8:DIG7:o | \
                 T 19:V+:w | B 4:GND:w 9:GND:w",
            ),
            Part(
                "PCA9685",
                "16-channel 12-bit PWM LED/servo controller, I2C, TSSOP-28",
                "pwm led servo driver controller i2c pca9685 16-channel",
                "Package_SO:TSSOP-28_4.4x9.7mm_P0.65mm",
                "L 27:SDA:b 26:SCL:i 25:EXTCLK:i 23:~OE:i - 1:A0:i 2:A1:i 3:A2:i 4:A3:i 5:A4:i 24:A5:i | \
                 R 6:LED0:o 7:LED1:o 8:LED2:o 9:LED3:o 10:LED4:o 11:LED5:o 12:LED6:o 13:LED7:o \
                   15:LED8:o 16:LED9:o 17:LED10:o 18:LED11:o 19:LED12:o 20:LED13:o 21:LED14:o 22:LED15:o | \
                 T 28:VDD:w | B 14:VSS:w",
            ),
        ],
    )
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = memory();
    v.extend(interface());
    v
}

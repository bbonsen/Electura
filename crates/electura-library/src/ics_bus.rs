//! More interface parts: USB, CAN and LIN, serial lines, galvanic isolation, I2C and SPI
//! expanders, Ethernet, and shifters between logic levels.

use crate::builder::*;
use electura_core::Symbol;

const CAT: &str = "Interface";
const LOGIC: &str = "Logic";

const SOIC8: &str = "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm";
const SOIC14: &str = "Package_SO:SOIC-14_3.9x8.7mm_P1.27mm";
const SOIC16: &str = "Package_SO:SOIC-16_3.9x9.9mm_P1.27mm";
const SOIC16W: &str = "Package_SO:SOIC-16W_7.5x10.3mm_P1.27mm";
const SOIC28W: &str = "Package_SO:SOIC-28W_7.5x17.9mm_P1.27mm";
const TSSOP16: &str = "Package_SO:TSSOP-16_4.4x5mm_P0.65mm";
const TSSOP20: &str = "Package_SO:TSSOP-20_4.4x6.5mm_P0.65mm";
const TSSOP24: &str = "Package_SO:TSSOP-24_4.4x7.8mm_P0.65mm";
const VSSOP8: &str = "Package_SO:VSSOP-8_2.3x2mm_P0.5mm";
const SOT23_5: &str = "Package_TO_SOT_SMD:SOT-23-5";
const SOT23_6: &str = "Package_TO_SOT_SMD:SOT-23-6";

fn usb() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "CH340E",
                "USB to serial converter without a crystal, MSOP-10",
                "usb uart serial converter bridge ch340 ch340e wch msop-10",
                "Package_SO:MSOP-10_3x3mm_P0.5mm",
                "L 1:UD+:b 2:UD-:b - 10:V3:p | R 8:TXD:o 9:RXD:i - 4:~RTS:o 5:~CTS:i 6:TNOW:o | T 7:VCC:w | B 3:GND:w",
            ),
            Part(
                "CH340K",
                "USB to serial converter without a crystal, protected against back-powering, SSOP-10",
                "usb uart serial converter bridge ch340 ch340k wch ssop-10",
                "Package_SO:SSOP-10-1EP_3.9x4.9mm_P1mm_EP2.1x3.3mm",
                "L 1:UD+:b 2:UD-:b - 10:V3:p | R 8:TXD:o 9:RXD:i - 4:~DTR:o 6:~RTS:o 5:~CTS:i | T 7:VCC:w | B 3:GND:w 11:EP:w",
            ),
            Part(
                "CP2104",
                "USB to serial converter with four GPIOs, QFN-24",
                "usb uart serial converter bridge cp2104 cp210x silicon labs qfn-24",
                "Package_DFN_QFN:QFN-24-1EP_4x4mm_P0.5mm_EP2.6x2.6mm",
                "L 3:D+:b 4:D-:b 8:VBUS:i - 9:~RST:b 16:VPP:p - 14:GPIO0:b 13:GPIO1:b 12:GPIO2:b 11:GPIO3:b | \
                 R 21:TXD:o 20:RXD:i - 19:~RTS:o 18:~CTS:i 23:~DTR:o 22:~DSR:i 24:~DCD:i 1:~RI/CLK:b - 15:SUSPEND:o 17:~SUSPEND:o | \
                 T 7:REGIN:w 6:VDD:p 5:VIO:w | B 2:GND:w 25:GND:w | N 10",
            ),
            Part(
                "FT230XS",
                "USB to serial converter with four configurable pins, SSOP-16",
                "usb uart serial converter bridge ft230x ft230xs ftdi ssop-16",
                "Package_SO:SSOP-16_3.9x4.9mm_P0.635mm",
                "L 8:USBDP:b 9:USBDM:b - 11:~RESET:i - 10:3V3OUT:W | \
                 R 1:TXD:o 4:RXD:i 2:~RTS:o 6:~CTS:i - 15:CBUS0:b 14:CBUS1:b 7:CBUS2:b 16:CBUS3:b | T 12:VCC:w 3:VCCIO:w | B 5:GND:w 13:GND:w",
            ),
            Part(
                "FT231XS",
                "USB to serial converter with full handshake, SSOP-20",
                "usb uart serial converter bridge ft231x ft231xs ftdi ssop-20",
                "Package_SO:SSOP-20_3.9x8.7mm_P0.635mm",
                "L 11:USBDP:b 12:USBDM:b - 14:~RESET:i - 13:3V3OUT:W - 18:CBUS0:b 17:CBUS1:b 10:CBUS2:b 19:CBUS3:b | \
                 R 20:TXD:o 4:RXD:i 2:~RTS:o 9:~CTS:i 1:~DTR:o 7:~DSR:i 8:~DCD:i 5:~RI:i | T 15:VCC:w 3:VCCIO:w | B 6:GND:w 16:GND:w",
            ),
            Part(
                "FT2232HL",
                "High-speed USB to two serial, FIFO, JTAG, SPI or I2C channels, LQFP-64",
                "usb uart serial jtag spi i2c fifo converter bridge ft2232 ft2232h ftdi lqfp-64",
                "Package_QFP:LQFP-64_10x10mm_P0.5mm",
                "L 8:DP:b 7:DM:b 6:REF:p - 2:OSCI:i 3:OSCO:o - 14:~RESET:i 13:TEST:i - 63:EECS:b 62:EECLK:o 61:EEDATA:b - \
                   60:~PWREN:o 36:~SUSPEND:o - 50:VREGIN:w 49:VREGOUT:W | \
                 R 16:ADBUS0:b 17:ADBUS1:b 18:ADBUS2:b 19:ADBUS3:b 21:ADBUS4:b 22:ADBUS5:b 23:ADBUS6:b 24:ADBUS7:b - \
                   26:ACBUS0:b 27:ACBUS1:b 28:ACBUS2:b 29:ACBUS3:b 30:ACBUS4:b 32:ACBUS5:b 33:ACBUS6:b 34:ACBUS7:b - \
                   38:BDBUS0:b 39:BDBUS1:b 40:BDBUS2:b 41:BDBUS3:b 43:BDBUS4:b 44:BDBUS5:b 45:BDBUS6:b 46:BDBUS7:b - \
                   48:BCBUS0:b 52:BCBUS1:b 53:BCBUS2:b 54:BCBUS3:b 55:BCBUS4:b 57:BCBUS5:b 58:BCBUS6:b 59:BCBUS7:b | \
                 T 4:VPHY:w 9:VPLL:w 12:VCORE:w 37:VCORE:w 64:VCORE:w 20:VCCIO:w 31:VCCIO:w 42:VCCIO:w 56:VCCIO:w | \
                 B 1:GND:w 5:GND:w 10:AGND:w 11:GND:w 15:GND:w 25:GND:w 35:GND:w 47:GND:w 51:GND:w",
            ),
            Part(
                "MCP2221A",
                "USB to I2C and serial converter with four GPIOs, SOIC-14",
                "usb uart i2c serial converter bridge mcp2221 mcp2221a microchip soic-14",
                SOIC14,
                "L 13:D+:b 12:D-:b 11:VUSB:p - 4:~RST:i | R 6:UTX:o 5:URX:i - 9:SDA:b 10:SCL:b - 2:GP0:b 3:GP1:b 7:GP2:b 8:GP3:b | T 1:VDD:w | B 14:VSS:w",
            ),
            Part(
                "FUSB302B",
                "USB-C port controller with Power Delivery, I2C, MLP-14",
                "usb type-c usb-c power delivery pd controller fusb302 fusb302b i2c onsemi mlp-14",
                "",
                "L 10:CC1:b 11:CC1:b 1:CC2:b 14:CC2:b - 2:VBUS:i | R 6:SCL:i 7:SDA:b 5:~INT:c | T 3:VDD:w 4:VDD:w 12:VCONN:w 13:VCONN:w | \
                 B 8:GND:w 9:GND:w 15:EP:w",
            ),
            Part(
                "CH224K",
                "USB Power Delivery and quick-charge sink, requests 5 to 20 V, SSOP-10",
                "usb type-c usb-c power delivery pd qc trigger sink decoy ch224 ch224k wch ssop-10",
                "Package_SO:SSOP-10-1EP_3.9x4.9mm_P1mm_EP2.1x3.3mm",
                "L 7:CC1:b 6:CC2:b - 4:DP:b 5:DM:b | R 9:CFG1:i 2:CFG2:i 3:CFG3:i - 10:~PG:c | T 8:VBUS:i 1:VDD:w | B 11:GND:w",
            ),
            Part(
                "STUSB4500",
                "USB Power Delivery sink controller, works without firmware, QFN-24",
                "usb type-c usb-c power delivery pd trigger sink stusb4500 st i2c qfn-24",
                "Package_DFN_QFN:QFN-24-1EP_4x4mm_P0.5mm_EP2.7x2.7mm",
                "L 2:CC1:b 1:CC1DB:b 4:CC2:b 5:CC2DB:b - 7:SCL:i 8:SDA:b 12:ADDR0:i 13:ADDR1:i - 6:RESET:i 18:VBUS_VS_DISCH:i 9:DISCH:p | \
                 R 16:~VBUS_EN_SNK:c 20:~POWER_OK2:c 14:~POWER_OK3:c - 11:~ATTACH:c 19:~ALERT:c 17:A_B_SIDE:c 15:GPIO:c - \
                   21:VREG_1V2:p 23:VREG_2V7:p | T 24:VDD:w 22:VSYS:w | B 10:GND:w 25:EP:w | N 3",
            ),
            Part(
                "USB2514B",
                "USB 2.0 hub with four ports, QFN-36",
                "usb hub high-speed 4-port usb2514 usb2514b microchip smsc qfn-36",
                "",
                "L 31:USBDP_UP:b 30:USBDM_UP:b 27:VBUS_DET:i - 33:XTALIN/CLKIN:i 32:XTALOUT:o - 26:~RESET:i 11:TEST:i 35:RBIAS:p - \
                   22:SDA/NON_REM1:b 24:SCL/CFG_SEL0:b 25:HS_IND/CFG_SEL1:b 28:SUSP_IND/LOCAL_PWR/NON_REM0:b - 14:CRFILT:p 34:PLLFILT:p | \
                 R 2:USBDP_DN1:b 1:USBDM_DN1:b 12:PRTPWR1:o 13:~OCS1:i - 4:USBDP_DN2:b 3:USBDM_DN2:b 16:PRTPWR2:o 17:~OCS2:i - \
                   7:USBDP_DN3:b 6:USBDM_DN3:b 18:PRTPWR3:o 19:~OCS3:i - 9:USBDP_DN4:b 8:USBDM_DN4:b 20:PRTPWR4:o 21:~OCS4:i | \
                 T 5:VDDA33:w 10:VDDA33:w 29:VDDA33:w 15:VDD33:w 23:VDD33:w 36:VDD33:w | B 37:VSS:w",
            ),
            Part(
                "FE1.1s",
                "USB 2.0 hub with four ports, SSOP-28",
                "usb hub high-speed 4-port fe1.1 fe1.1s terminus ssop-28",
                "Package_SO:SSOP-28_3.9x9.9mm_P0.635mm",
                "L 16:DPU:b 15:DMU:b 18:VBUSM:i 19:~BUSJ:i - 3:XIN:i 2:XOUT:o - 17:~XRSTJ:i 27:~TESTJ:i 14:REXT:p - 25:~PWRJ:o 26:~OVCJ:i | \
                 R 11:DP1:b 10:DM1:b - 9:DP2:b 8:DM2:b - 7:DP3:b 6:DM3:b - 5:DP4:b 4:DM4:b - 22:DRV:b 23:LED1:b 24:LED2:b | \
                 T 20:VDD5:w 21:VD33_O:W 13:VD33:w 12:VD18_O:W 28:VD18:w | B 1:VSS:w",
            ),
        ],
    )
}

fn field_buses() -> Vec<Symbol> {
    let mut v = Vec::new();
    // CAN transceivers all have the same eight pads, but for what pads 5 and 8 do.
    for (name, description, keywords, pad5, pad8) in [
        ("MCP2561", "CAN FD transceiver with split output, SOIC-8", "mcp2561 mcp2561fd", "5:SPLIT:p", "8:STBY:i"),
        ("MCP2562", "CAN FD transceiver with a supply of its own for the logic pins, SOIC-8", "mcp2562 mcp2562fd", "5:VIO:w", "8:STBY:i"),
        ("TJA1042", "High-speed CAN transceiver with standby and split output, SOIC-8", "tja1042 tja1042t", "5:SPLIT:p", "8:STB:i"),
        ("TJA1042-3", "High-speed CAN transceiver with standby and a supply of its own for the logic pins, SOIC-8", "tja1042 tja1042t/3", "5:VIO:w", "8:STB:i"),
        ("TCAN1042V", "CAN FD transceiver with standby and a supply of its own for the logic pins, SOIC-8", "tcan1042 tcan1042v tcan1042hgv", "5:VIO:w", "8:STB:i"),
        ("SN65HVD231", "3.3 V CAN transceiver with sleep mode, SOIC-8", "sn65hvd231 vp231 3.3v", "5:VREF:o", "8:RS:i"),
        ("SN65HVD233", "3.3 V CAN transceiver with loopback, SOIC-8", "sn65hvd233 vp233 3.3v", "5:LBK:i", "8:RS:i"),
        ("TCAN332", "3.3 V CAN FD transceiver, SOIC-8", "tcan332 3.3v", "", ""),
    ] {
        let signals = "1:TXD:i 4:RXD:o";
        let (left, top, idle) = match pad5 {
            "" => (signals.to_string(), String::new(), " | N 5 8"),
            supply if supply.ends_with(":w") => (format!("{signals} - {pad8}"), format!(" {supply}"), ""),
            signal => (format!("{signals} - {pad8} {signal}"), String::new(), ""),
        };
        v.push(
            ic(
                name,
                CAT,
                description,
                &format!("can bus can-bus transceiver automotive {keywords} soic-8"),
                &format!("L {left} | R 7:CANH:b 6:CANL:b | T 3:VCC:w{top} | B 2:GND:w{idle}"),
            )
            .with_fp(SOIC8),
        );
    }
    v.extend(build(
        CAT,
        &[
            Part(
                "MCP2518FD",
                "CAN FD controller with SPI, SOIC-14",
                "can bus can-bus controller can fd spi mcp2518 mcp2518fd mcp2517fd soic-14",
                SOIC14,
                "L 13:~CS:i 10:SCK:i 11:SDI:i 12:SDO:t - 4:~INT:o 9:~INT0/GPIO0:b 8:~INT1/GPIO1:b | R 1:TXCAN:o 2:RXCAN:i - 6:OSC1:i 5:OSC2:o 3:CLKO/SOF:o | \
                 T 14:VDD:w | B 7:VSS:w",
            ),
            Part(
                "TJA1021",
                "LIN transceiver, SOIC-8",
                "lin bus transceiver automotive tja1021 tja1021t soic-8",
                SOIC8,
                "L 4:TXD:i 1:RXD:c - 2:~SLP:i 3:~WAKE:i | R 6:LIN:b 8:INH:o | T 7:VBAT:w | B 5:GND:w",
            ),
        ],
    ));

    // ---- RS-232 and RS-485 ------------------------------------------------------------------------
    for (name, description, keywords) in [
        ("MAX3232", "RS-232 transceiver for 3 to 5.5 V, two drivers and two receivers, SOIC-16", "max3232 3.3v"),
        ("SP3232E", "RS-232 transceiver for 3 to 5.5 V, two drivers and two receivers, SOIC-16", "sp3232 sp3232e sp3232een max3232 3.3v"),
        ("MAX202", "RS-232 transceiver 5 V with 100 nF capacitors, two drivers and two receivers, SOIC-16", "max202 st202 5v"),
    ] {
        v.push(
            ic(
                name,
                CAT,
                description,
                &format!("rs232 rs-232 serial uart level converter transceiver {keywords} soic-16"),
                "L 1:C1+:p 3:C1-:p - 4:C2+:p 5:C2-:p - 11:T1IN:i 10:T2IN:i 12:R1OUT:o 9:R2OUT:o | \
                 R 2:VS+:p 6:VS-:p - - - - 14:T1OUT:o 7:T2OUT:o 13:R1IN:i 8:R2IN:i | T 16:VCC:w | B 15:GND:w",
            )
            .with_fp(SOIC16),
        );
    }
    for (name, description, keywords) in [
        ("SP3485", "RS-485 transceiver 3.3 V, half duplex, 10 Mbit/s, SOIC-8", "sp3485 sp3485en 3.3v max3485"),
        ("ST485", "RS-485 transceiver 5 V, half duplex, SOIC-8", "st485 5v max485"),
        ("SN75176", "RS-485 transceiver 5 V, half duplex, SOIC-8 / DIP-8", "sn75176 sn75176a sn75176b 5v max485"),
        ("THVD1450", "RS-485 transceiver 3 to 5.5 V, half duplex, 50 Mbit/s, protected, SOIC-8", "thvd1450 thvd1410 3.3v 5v"),
    ] {
        v.push(
            ic(
                name,
                CAT,
                description,
                &format!("rs485 rs-485 rs422 rs-422 transceiver half duplex modbus dmx serial {keywords} soic-8"),
                "L 1:RO:t 2:~RE:i 3:DE:i 4:DI:i | R 6:A:b 7:B:b | T 8:VCC:w | B 5:GND:w",
            )
            .with_fp(SOIC8),
        );
    }
    for (name, description, keywords) in [
        ("MAX490", "RS-422 and RS-485 transceiver 5 V, full duplex, SOIC-8", "max490 max488 5v"),
        ("MAX3490", "RS-422 and RS-485 transceiver 3.3 V, full duplex, SOIC-8", "max3490 max3488 3.3v"),
    ] {
        v.push(
            ic(
                name,
                CAT,
                description,
                &format!("rs485 rs-485 rs422 rs-422 transceiver full duplex serial {keywords} soic-8"),
                "L 2:RO:o 3:DI:i | R 8:A:i 7:B:i - 5:Y:o 6:Z:o | T 1:VCC:w | B 4:GND:w",
            )
            .with_fp(SOIC8),
        );
    }
    v
}

fn isolation() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "ISO7721",
                "Digital isolator, one channel each way, 100 Mbit/s, SOIC-8",
                "digital isolator galvanic isolation iso7721 iso7721d soic-8",
                SOIC8,
                "L 1:VCC1:w - 2:OUTA:o 3:INB:i - 4:GND1:w | R 8:VCC2:w - 7:INA:i 6:OUTB:o - 5:GND2:w",
            ),
            Part(
                "ISO7720",
                "Digital isolator, two channels one way, 100 Mbit/s, SOIC-8",
                "digital isolator galvanic isolation iso7720 iso7720d soic-8",
                SOIC8,
                "L 1:VCC1:w - 2:INA:i 3:INB:i - 4:GND1:w | R 8:VCC2:w - 7:OUTA:o 6:OUTB:o - 5:GND2:w",
            ),
            Part(
                "ADuM1201",
                "Digital isolator, one channel each way, 1 to 25 Mbit/s, SOIC-8",
                "digital isolator galvanic isolation icoupler adum1201 adum1201ar soic-8",
                SOIC8,
                "L 1:VDD1:w - 2:VOA:o 3:VIB:i - 4:GND1:w | R 8:VDD2:w - 7:VIA:i 6:VOB:o - 5:GND2:w",
            ),
            Part(
                "ADuM1401",
                "Digital isolator, three channels one way and one back, SOIC-16 wide",
                "digital isolator galvanic isolation icoupler adum1401 adum1401arw soic-16w spi",
                SOIC16W,
                "L 1:VDD1:w 7:VE1:i - 3:VIA:i 4:VIB:i 5:VIC:i 6:VOD:o - 2:GND1:w 8:GND1:w | \
                 R 16:VDD2:w 10:VE2:i - 14:VOA:o 13:VOB:o 12:VOC:o 11:VID:i - 15:GND2:w 9:GND2:w",
            ),
            Part(
                "ISO1540",
                "I2C isolator, both lines bidirectional, SOIC-8",
                "digital isolator galvanic isolation i2c iso1540 soic-8",
                SOIC8,
                "L 1:VCC1:w - 2:SDA1:b 3:SCL1:b - 4:GND1:w | R 8:VCC2:w - 7:SDA2:b 6:SCL2:b - 5:GND2:w",
            ),
            Part(
                "ADuM1250",
                "I2C isolator, both lines bidirectional, SOIC-8",
                "digital isolator galvanic isolation icoupler i2c adum1250 soic-8",
                SOIC8,
                "L 1:VDD1:w - 2:SDA1:b 3:SCL1:b - 4:GND1:w | R 8:VDD2:w - 7:SDA2:b 6:SCL2:b - 5:GND2:w",
            ),
            Part(
                "ISO3082",
                "Isolated RS-485 transceiver, half duplex, SOIC-16 wide",
                "rs485 rs-485 transceiver isolated galvanic isolation iso3082 iso3088 modbus soic-16w",
                SOIC16W,
                "L 1:VCC1:w - 3:R:t 4:~RE:i 5:DE:i 6:D:i - 2:GND1:w 7:GND1:w 8:GND1:w | \
                 R 16:VCC2:w - 12:A:b 13:B:b - - - 15:GND2:w 9:GND2:w 10:GND2:w | N 11 14",
            ),
            Part(
                "ISO1050",
                "Isolated CAN transceiver, SOP-8",
                "can bus can-bus transceiver isolated galvanic isolation iso1050 iso1050dub sop-8",
                "",
                "L 1:VCC1:w - 3:TXD:i 2:RXD:o - 4:GND1:w | R 8:VCC2:w - 7:CANH:b 6:CANL:b - 5:GND2:w",
            ),
        ],
    )
}

fn expanders() -> Vec<Symbol> {
    let mut v = Vec::new();
    for (name, description, keywords) in [
        ("PCA9555", "16-bit I2C port expander with interrupt, TSSOP-24", "pca9555 pca9555pw nxp"),
        ("TCA9555", "16-bit I2C port expander with interrupt and pull-ups, TSSOP-24", "tca9555 tca9555pwr ti"),
        ("TCA9535", "16-bit I2C port expander with interrupt, without pull-ups, TSSOP-24", "tca9535 tca9535pwr pca9535 ti"),
    ] {
        v.push(
            ic(
                name,
                CAT,
                description,
                &format!("gpio port expander i2c io {keywords} tssop-24"),
                "L 23:SDA:b 22:SCL:i 1:~INT:c - 21:A0:i 2:A1:i 3:A2:i | \
                 R 4:P00:b 5:P01:b 6:P02:b 7:P03:b 8:P04:b 9:P05:b 10:P06:b 11:P07:b - \
                   13:P10:b 14:P11:b 15:P12:b 16:P13:b 17:P14:b 18:P15:b 19:P16:b 20:P17:b | T 24:VCC:w | B 12:GND:w",
            )
            .with_fp(TSSOP24),
        );
    }
    v.extend(build(
        CAT,
        &[
            Part(
                "PCF8575",
                "16-bit quasi-bidirectional I2C port expander with interrupt, SSOP-24",
                "gpio port expander i2c io pcf8575 pcf8575dbr ssop-24",
                "Package_SO:SSOP-24_5.3x8.2mm_P0.65mm",
                "L 23:SDA:b 22:SCL:i 1:~INT:c - 21:A0:i 2:A1:i 3:A2:i | \
                 R 4:P00:b 5:P01:b 6:P02:b 7:P03:b 8:P04:b 9:P05:b 10:P06:b 11:P07:b - \
                   13:P10:b 14:P11:b 15:P12:b 16:P13:b 17:P14:b 18:P15:b 19:P16:b 20:P17:b | T 24:VCC:w | B 12:GND:w",
            ),
            Part(
                "MCP23008",
                "8-bit I2C port expander with interrupt, DIP-18 / SOIC-18",
                "gpio port expander i2c io mcp23008 microchip dip-18",
                "Package_DIP:DIP-18_W7.62mm",
                "L 2:SDA:b 1:SCL:i 8:INT:o 6:~RESET:i - 5:A0:i 4:A1:i 3:A2:i | \
                 R 10:GP0:b 11:GP1:b 12:GP2:b 13:GP3:b 14:GP4:b 15:GP5:b 16:GP6:b 17:GP7:b | T 18:VDD:w | B 9:VSS:w | N 7",
            ),
            Part(
                "MCP23S17",
                "16-bit SPI port expander with interrupts, SOIC-28 / DIP-28",
                "gpio port expander spi io mcp23s17 microchip soic-28",
                SOIC28W,
                "L 11:~CS:i 12:SCK:i 13:SI:i 14:SO:t - 20:INTA:o 19:INTB:o 18:~RESET:i - 15:A0:i 16:A1:i 17:A2:i | \
                 R 21:GPA0:b 22:GPA1:b 23:GPA2:b 24:GPA3:b 25:GPA4:b 26:GPA5:b 27:GPA6:b 28:GPA7:b - \
                   1:GPB0:b 2:GPB1:b 3:GPB2:b 4:GPB3:b 5:GPB4:b 6:GPB5:b 7:GPB6:b 8:GPB7:b | T 9:VDD:w | B 10:VSS:w",
            ),
            Part(
                "TCA9534",
                "8-bit I2C port expander with interrupt, TSSOP-16",
                "gpio port expander i2c io tca9534 pca9534 tca9554 tssop-16",
                TSSOP16,
                "L 15:SDA:b 14:SCL:i 13:~INT:c - 1:A0:i 2:A1:i 3:A2:i | \
                 R 4:P0:b 5:P1:b 6:P2:b 7:P3:b 9:P4:b 10:P5:b 11:P6:b 12:P7:b | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "TCA6408A",
                "8-bit I2C port expander that also shifts levels, with interrupt and reset, TSSOP-16",
                "gpio port expander i2c io level shifter tca6408 tca6408a tssop-16",
                TSSOP16,
                "L 15:SDA:b 14:SCL:i 13:~INT:c 3:~RESET:i - 2:ADDR:i | \
                 R 4:P0:b 5:P1:b 6:P2:b 7:P3:b 9:P4:b 10:P5:b 11:P6:b 12:P7:b | T 1:VCCI:w 16:VCCP:w | B 8:GND:w",
            ),
            Part(
                "PCA9536",
                "4-bit I2C port expander, SOIC-8",
                "gpio port expander i2c io pca9536 tca9536 soic-8",
                SOIC8,
                "L 7:SDA:b 6:SCL:i | R 1:IO0:b 2:IO1:b 3:IO2:b 5:IO3:b | T 8:VDD:w | B 4:VSS:w",
            ),
            Part(
                "TCA9546A",
                "4-channel I2C switch with reset, TSSOP-16",
                "i2c multiplexer mux switch tca9546 tca9546a pca9546 tssop-16",
                TSSOP16,
                "L 15:SDA:b 14:SCL:i 3:~RESET:i - 1:A0:i 2:A1:i 13:A2:i | \
                 R 4:SD0:b 5:SC0:b - 6:SD1:b 7:SC1:b - 9:SD2:b 10:SC2:b - 11:SD3:b 12:SC3:b | T 16:VCC:w | B 8:GND:w",
            ),
            Part(
                "P82B96",
                "I2C bus buffer for long cables and isolated buses, SOIC-8",
                "i2c buffer extender driver p82b96 long cable soic-8",
                SOIC8,
                "L 1:SX:b 7:SY:b | R 3:TX:c 2:RX:i - 5:TY:c 6:RY:i | T 8:VCC:w | B 4:GND:w",
            ),
            Part(
                "ATECC608",
                "Secure element with elliptic-curve keys, I2C, SOIC-8",
                "crypto authentication secure element ecc i2c atecc608 atecc608a atecc608b atecc508a soic-8",
                SOIC8,
                "L 5:SDA:b 6:SCL:i | T 8:VCC:w | B 4:GND:w | N 1 2 3 7",
            ),
        ],
    ));
    v
}

fn ethernet() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "ENC28J60",
                "10 Mbit/s Ethernet controller with SPI, SOIC-28 / DIP-28",
                "ethernet controller mac phy 10base-t spi enc28j60 network lan soic-28",
                SOIC28W,
                "L 9:~CS:i 8:SCK:i 7:SI:i 6:SO:t - 4:~INT:o 10:~RESET:i 3:CLKOUT:o - 23:OSC1:i 24:OSC2:o - 1:VCAP:p 14:RBIAS:p | \
                 R 17:TPOUT+:o 16:TPOUT-:o - 13:TPIN+:i 12:TPIN-:i - 27:LEDA:b 26:LEDB:b | \
                 T 28:VDD:w 25:VDDOSC:w 20:VDDPLL:w 19:VDDRX:w 15:VDDTX:w | B 2:VSS:w 22:VSSOSC:w 21:VSSPLL:w 11:VSSRX:w 18:VSSTX:w | N 5",
            ),
            Part(
                "W5500",
                "10/100 Mbit/s Ethernet controller with TCP/IP in hardware and SPI, LQFP-48",
                "ethernet controller mac phy tcp/ip 100base-tx spi w5500 wiznet network lan lqfp-48",
                "Package_QFP:LQFP-48_7x7mm_P0.5mm",
                "L 32:~SCS:i 33:SCLK:i 34:MISO:t 35:MOSI:i - 36:~INT:o 37:~RST:i - 30:XI/CLKIN:i 31:XO:o - \
                   45:PMODE0:i 44:PMODE1:i 43:PMODE2:i - 10:EXRES1:p 18:VBG:p 20:TOCAP:p 22:1V2O:p | \
                 R 2:TXP:o 1:TXN:o - 6:RXP:i 5:RXN:i - 25:~LINKLED:o 24:~SPDLED:o 26:~DUPLED:o 27:~ACTLED:o - \
                   23:RSVD:i 38:RSVD:i 39:RSVD:i 40:RSVD:i 41:RSVD:i 42:RSVD:i | \
                 T 28:VDD:w 4:AVDD:w 8:AVDD:w 11:AVDD:w 15:AVDD:w 17:AVDD:w 21:AVDD:w | \
                 B 29:GND:w 3:AGND:w 9:AGND:w 14:AGND:w 16:AGND:w 19:AGND:w 48:AGND:w | N 7 12 13 46 47",
            ),
            Part(
                "LAN8720A",
                "10/100 Mbit/s Ethernet PHY with RMII, QFN-24",
                "ethernet phy 100base-tx rmii lan8720 lan8720a microchip smsc network lan qfn-24",
                "Package_DFN_QFN:QFN-24-1EP_4x4mm_P0.5mm_EP2.6x2.6mm",
                "L 17:TXD0:i 18:TXD1:i 16:TXEN:i - 8:RXD0/MODE0:b 7:RXD1/MODE1:b 11:CRS_DV/MODE2:b 10:RXER/PHYAD0:b - \
                   12:MDIO:b 13:MDC:i 14:~INT/REFCLKO:b 15:~RST:i - 5:XTAL1/CLKIN:i 4:XTAL2:o | \
                 R 21:TXP:b 20:TXN:b - 23:RXP:b 22:RXN:b - 3:LED1/REGOFF:b 2:LED2/~INTSEL:b - 24:RBIAS:p 6:VDDCR:p | \
                 T 9:VDDIO:w 19:VDD1A:w 1:VDD2A:w | B 25:VSS:w",
            ),
        ],
    )
}

fn levels() -> Vec<Symbol> {
    build(
        LOGIC,
        &[
            Part(
                "TXS0102",
                "2-bit level shifter for I2C and other open-drain signals, VSSOP-8",
                "level shifter translator converter bidirectional open-drain i2c txs0102 txs0102dcu vssop-8",
                VSSOP8,
                "L 5:A1:b 4:A2:b - 6:OE:i | R 8:B1:b 1:B2:b | T 3:VCCA:w 7:VCCB:w | B 2:GND:w",
            ),
            Part(
                "TXB0102",
                "2-bit automatic level shifter for push-pull signals, VSSOP-8",
                "level shifter translator converter bidirectional auto-direction txb0102 txb0102dcu vssop-8",
                VSSOP8,
                "L 5:A1:b 4:A2:b - 6:OE:i | R 8:B1:b 1:B2:b | T 3:VCCA:w 7:VCCB:w | B 2:GND:w",
            ),
            Part(
                "TXB0101",
                "1-bit automatic level shifter for push-pull signals, SOT-23-6",
                "level shifter translator converter bidirectional auto-direction txb0101 txb0101dbv sot-23-6",
                SOT23_6,
                "L 3:A:b 5:OE:i | R 4:B:b | T 1:VCCA:w 6:VCCB:w | B 2:GND:w",
            ),
            Part(
                "TXS0104E",
                "4-bit level shifter for open-drain and push-pull signals, SOIC-14",
                "level shifter translator converter bidirectional open-drain txs0104 txs0104e soic-14",
                SOIC14,
                "L 2:A1:b 3:A2:b 4:A3:b 5:A4:b - 8:OE:i | R 13:B1:b 12:B2:b 11:B3:b 10:B4:b | T 1:VCCA:w 14:VCCB:w | B 7:GND:w | N 6 9",
            ),
            Part(
                "TXB0108",
                "8-bit automatic level shifter for push-pull signals, TSSOP-20",
                "level shifter translator converter bidirectional auto-direction txb0108 txb0108pw tssop-20",
                TSSOP20,
                "L 1:A1:b 3:A2:b 4:A3:b 5:A4:b 6:A5:b 7:A6:b 8:A7:b 9:A8:b - 10:OE:i | \
                 R 20:B1:b 18:B2:b 17:B3:b 16:B4:b 15:B5:b 14:B6:b 13:B7:b 12:B8:b | T 2:VCCA:w 19:VCCB:w | B 11:GND:w",
            ),
            Part(
                "74LVC1T45",
                "1-bit level shifter with direction pin, SOT-23-6",
                "level shifter translator converter direction 74lvc1t45 sn74lvc1t45 sn74lvc1t45dbv sot-23-6",
                SOT23_6,
                "L 3:A:b 5:DIR:i | R 4:B:b | T 1:VCCA:w 6:VCCB:w | B 2:GND:w",
            ),
            Part(
                "74LVC2T45",
                "2-bit level shifter with direction pin, VSSOP-8",
                "level shifter translator converter direction 74lvc2t45 sn74lvc2t45 sn74lvc2t45dcu vssop-8",
                VSSOP8,
                "L 2:A1:b 3:A2:b 5:DIR:i | R 7:B1:b 6:B2:b | T 1:VCCA:w 8:VCCB:w | B 4:GND:w",
            ),
            Part(
                "74LVC8T245",
                "8-bit level shifter with direction and enable, TSSOP-24",
                "level shifter translator converter direction bus transceiver 74lvc8t245 sn74lvc8t245 tssop-24",
                TSSOP24,
                "L 3:A1:b 4:A2:b 5:A3:b 6:A4:b 7:A5:b 8:A6:b 9:A7:b 10:A8:b - 2:DIR:i 22:~OE:i | \
                 R 21:B1:b 20:B2:b 19:B3:b 18:B4:b 17:B5:b 16:B6:b 15:B7:b 14:B8:b | T 1:VCCA:w 23:VCCB:w 24:VCCB:w | B 11:GND:w 12:GND:w 13:GND:w",
            ),
            Part(
                "74AVC4T245",
                "4-bit level shifter in two pairs with a direction each, 1.2 to 3.6 V, TSSOP-16",
                "level shifter translator converter direction bus transceiver 74avc4t245 sn74avc4t245 tssop-16",
                TSSOP16,
                "L 4:1A1:b 5:1A2:b 2:1DIR:i 15:~1OE:i - 6:2A1:b 7:2A2:b 3:2DIR:i 14:~2OE:i | \
                 R 13:1B1:b 12:1B2:b - - - 11:2B1:b 10:2B2:b | T 1:VCCA:w 16:VCCB:w | B 8:GND:w 9:GND:w",
            ),
            Part(
                "SN74LV1T34",
                "Single buffer that shifts a lower level up to its supply, SOT-23-5",
                "level shifter translator converter buffer sn74lv1t34 sn74lv1t34dbv 3.3v to 5v sot-23-5",
                SOT23_5,
                "L 2:A:i | R 4:Y:o | T 5:VCC:w | B 3:GND:w | N 1",
            ),
            Part(
                "PCA9306",
                "2-bit level shifter for I2C, VSSOP-8",
                "level shifter translator converter bidirectional i2c smbus pca9306 pca9306dcu vssop-8",
                VSSOP8,
                "L 2:VREF1:w - 3:SCL1:b 4:SDA1:b | R 7:VREF2:w - 6:SCL2:b 5:SDA2:b - 8:EN:i | B 1:GND:w",
            ),
            Part(
                "TCA9517",
                "I2C level shifter and bus repeater with enable, SOIC-8",
                "level shifter translator repeater buffer i2c smbus tca9517 pca9517 soic-8",
                SOIC8,
                "L 1:VCCA:w - 2:SCLA:b 3:SDAA:b | R 8:VCCB:w - 7:SCLB:b 6:SDAB:b - 5:EN:i | B 4:GND:w",
            ),
        ],
    )
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = usb();
    v.extend(field_buses());
    v.extend(isolation());
    v.extend(expanders());
    v.extend(ethernet());
    v.extend(levels());
    v
}

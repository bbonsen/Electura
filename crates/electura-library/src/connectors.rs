//! Connectors. Generic headers and terminal blocks are generated for a range of sizes; specific
//! connectors use the pad naming of the matching KiCad symbols and footprints.

use crate::builder::*;
use electura_core::{Fill, Symbol};

const CAT: &str = "Connectors";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Marker {
    /// Small rectangle: header pin.
    Pin,
    /// Circle with a slot: screw terminal.
    Screw,
}

/// Single-row connector: a body with one pin per row on the left, numbered as given.
fn row_connector(name: &str, description: &str, keywords: &str, numbers: &[String], marker: Marker) -> Sym {
    let n = numbers.len();
    let top = -((n / 2) as f64) * PITCH;
    let mut s = Sym::new(name, "J", CAT, description, keywords).value(name).hide_names().rect(
        -10.0,
        top - 5.0,
        20.0,
        n as f64 * PITCH,
        Fill::Body,
    );
    for (i, number) in numbers.iter().enumerate() {
        let y = top + i as f64 * PITCH;
        s = s.pin(number, &format!("Pin_{number}"), -20.0, y, Right, PAS);
        s = match marker {
            Marker::Pin => s.rect(-10.0, y - 1.5, 8.0, 3.0, Fill::None),
            Marker::Screw => s.circle(0.0, y, 3.0, Fill::None).line(&[(-2.1, y + 2.1), (2.1, y - 2.1)]),
        };
    }
    s
}

fn numbers(n: usize) -> Vec<String> {
    (1..=n).map(|i| i.to_string()).collect()
}

/// Two-row header, odd numbers on the left and even numbers on the right.
fn header_2xn(rows: usize) -> Symbol {
    let name = format!("Conn_02x{rows:02}");
    let top = -((rows / 2) as f64) * PITCH;
    let mut s = Sym::new(
        &name,
        "J",
        CAT,
        &format!("Pin header or socket, 2x{rows}, odd/even numbering (1-2 on the first row)"),
        "connector header socket pin dual row 2.54 idc box",
    )
    .value(&name)
    .hide_names()
    .rect(-10.0, top - 5.0, 20.0, rows as f64 * PITCH, Fill::Body);
    for r in 0..rows {
        let y = top + r as f64 * PITCH;
        let (odd, even) = (2 * r + 1, 2 * r + 2);
        s = s
            .pin(&odd.to_string(), &format!("Pin_{odd}"), -20.0, y, Right, PAS)
            .pin(&even.to_string(), &format!("Pin_{even}"), 20.0, y, Left, PAS)
            .rect(-10.0, y - 1.5, 6.0, 3.0, Fill::None)
            .rect(4.0, y - 1.5, 6.0, 3.0, Fill::None);
    }
    s.done()
}

fn generic() -> Vec<Symbol> {
    let mut v = Vec::new();
    for n in (1..=20).chain([24, 32, 40]) {
        let name = format!("Conn_01x{n:02}");
        v.push(
            row_connector(
                &name,
                &format!("Pin header or socket, 1x{n}"),
                "connector header socket pin single row 2.54 strip",
                &numbers(n),
                Marker::Pin,
            )
            .done(),
        );
    }
    for rows in (2..=20).chain([25, 32]) {
        v.push(header_2xn(rows));
    }
    for n in 2..=8 {
        let name = format!("Screw_Terminal_01x{n:02}");
        v.push(
            row_connector(
                &name,
                &format!("Screw terminal block, {n} positions"),
                "connector screw terminal block wire 5.08 3.5 phoenix",
                &numbers(n),
                Marker::Screw,
            )
            .done(),
        );
    }
    for n in 2..=8 {
        let name = format!("JST_XH_01x{n:02}");
        v.push(
            row_connector(
                &name,
                &format!("JST XH connector, {n} pins, 2.5 mm pitch"),
                "connector jst xh wire to board 2.5mm battery balance",
                &numbers(n),
                Marker::Pin,
            )
            .fp(&format!("Connector_JST:JST_XH_B{n}B-XH-A_1x{n:02}_P2.50mm_Vertical"))
            .done(),
        );
    }
    for n in 2..=6 {
        let name = format!("JST_PH_01x{n:02}");
        v.push(
            row_connector(
                &name,
                &format!("JST PH connector, {n} pins, 2.0 mm pitch"),
                "connector jst ph wire to board 2mm lipo battery",
                &numbers(n),
                Marker::Pin,
            )
            .fp(&format!("Connector_JST:JST_PH_B{n}B-PH-K_1x{n:02}_P2.00mm_Vertical"))
            .done(),
        );
    }
    v.push(
        row_connector(
            "RJ45",
            "RJ45 modular jack, 8 contacts, unshielded",
            "connector rj45 8p8c ethernet modular jack lan",
            &numbers(8),
            Marker::Pin,
        )
        .done(),
    );
    v.push({
        let mut pads = numbers(8);
        pads.push("SH".to_string());
        row_connector(
            "RJ45_Shielded",
            "RJ45 modular jack, 8 contacts, with shield (SH)",
            "connector rj45 8p8c ethernet modular jack lan shielded",
            &pads,
            Marker::Pin,
        )
        .done()
    });
    v.push(
        row_connector(
            "DB9_Male",
            "D-sub DE-9 connector, pins (male)",
            "connector d-sub dsub db9 de9 de-9 serial rs232 male plug",
            &numbers(9),
            Marker::Pin,
        )
        .done(),
    );
    v.push(
        row_connector(
            "DB9_Female",
            "D-sub DE-9 connector, sockets (female)",
            "connector d-sub dsub db9 de9 de-9 serial rs232 female socket",
            &numbers(9),
            Marker::Pin,
        )
        .done(),
    );
    v
}

fn specific() -> Vec<Symbol> {
    let mut v = build(
        CAT,
        &[
            Part(
                "USB_A",
                "USB Type-A connector (1 VBUS, 2 D-, 3 D+, 4 GND, SH shield)",
                "connector usb type-a host plug receptacle",
                "",
                "R 1:VBUS:p 3:D+:b 2:D-:b | B SH:SHIELD:p 4:GND:p",
            ),
            Part(
                "USB_B",
                "USB Type-B receptacle (1 VBUS, 2 D-, 3 D+, 4 GND, SH shield)",
                "connector usb type-b device receptacle printer",
                "",
                "R 1:VBUS:W 3:D+:b 2:D-:b | B SH:SHIELD:p 4:GND:p",
            ),
            Part(
                "USB_Micro-B",
                "USB Micro-B receptacle (1 VBUS, 2 D-, 3 D+, 4 ID, 5 GND, SH shield)",
                "connector usb micro-b micro device receptacle otg",
                "",
                "R 1:VBUS:W 3:D+:b 2:D-:b 4:ID:p | B SH:SHIELD:p 5:GND:p",
            ),
            Part(
                "USB_Mini-B",
                "USB Mini-B receptacle (1 VBUS, 2 D-, 3 D+, 4 ID, 5 GND, SH shield)",
                "connector usb mini-b mini device receptacle",
                "",
                "R 1:VBUS:W 3:D+:b 2:D-:b 4:ID:p | B SH:SHIELD:p 5:GND:p",
            ),
            Part(
                "USB_C_Receptacle_USB2.0_16P",
                "USB Type-C receptacle, USB 2.0 only, 16 contacts (pad names A1...B12 as on the KiCad 16P footprints, SH shield)",
                "connector usb type-c usb-c receptacle usb2 16 pin power delivery cc",
                "",
                "R A4:VBUS:p A9:VBUS:p B4:VBUS:p B9:VBUS:p - A5:CC1:b B5:CC2:b - A6:D+:b B6:D+:b A7:D-:b B7:D-:b - \
                   A8:SBU1:b B8:SBU2:b | \
                 B SH:SHIELD:p A1:GND:p A12:GND:p B1:GND:p B12:GND:p",
            ),
            Part(
                "USB_C_Receptacle",
                "USB Type-C receptacle, full-featured, 24 contacts (pad names A1...B12, SH shield)",
                "connector usb type-c usb-c receptacle usb3 superspeed 24 pin power delivery cc",
                "",
                "R A4:VBUS:p A9:VBUS:p B4:VBUS:p B9:VBUS:p - A5:CC1:b B5:CC2:b - A6:D+:b B6:D+:b A7:D-:b B7:D-:b - \
                   A8:SBU1:b B8:SBU2:b - A2:TX1+:b A3:TX1-:b B11:RX1+:b B10:RX1-:b - \
                   B2:TX2+:b B3:TX2-:b A11:RX2+:b A10:RX2-:b | \
                 B SH:SHIELD:p A1:GND:p A12:GND:p B1:GND:p B12:GND:p",
            ),
            Part(
                "Barrel_Jack",
                "DC barrel jack (1 centre pin, 2 sleeve)",
                "connector dc barrel jack power supply 2.1mm 5.5mm",
                "",
                "R 1:PIN:p 2:SLEEVE:p",
            ),
            Part(
                "Barrel_Jack_Switch",
                "DC barrel jack with switch (1 centre pin, 2 sleeve, 3 sleeve switch contact)",
                "connector dc barrel jack power supply 2.1mm 5.5mm switched",
                "",
                "R 1:PIN:p 3:SWITCH:p 2:SLEEVE:p",
            ),
            Part(
                "AudioJack3",
                "Audio jack 3.5 mm stereo, TRS (pads T tip, R ring, S sleeve)",
                "connector audio jack 3.5mm stereo trs headphone phone",
                "",
                "R T:TIP:p R:RING:p S:SLEEVE:p",
            ),
            Part(
                "AudioJack3_Switch",
                "Audio jack 3.5 mm stereo with switches (T tip, R ring, S sleeve; TN, RN and SN are the normalling contacts)",
                "connector audio jack 3.5mm stereo trs headphone phone switched",
                "",
                "R T:TIP:p TN:TIP_SW:p R:RING:p RN:RING_SW:p S:SLEEVE:p SN:SLEEVE_SW:p",
            ),
            Part(
                "Micro_SD_Card",
                "microSD card socket (1 DAT2, 2 DAT3/CD, 3 CMD, 4 VDD, 5 CLK, 6 VSS, 7 DAT0, 8 DAT1, SH shield)",
                "connector microsd micro sd card socket tf memory",
                "",
                "L 5:CLK:i 3:CMD:b 7:DAT0:b 8:DAT1:b 1:DAT2:b 2:DAT3/CD:b | T 4:VDD:w | B 6:VSS:w SH:SHIELD:p",
            ),
            Part(
                "SD_Card",
                "SD card socket (1 DAT3/CD, 2 CMD, 3 VSS, 4 VDD, 5 CLK, 6 VSS, 7 DAT0, 8 DAT1, 9 DAT2, 10 card detect, 11 write protect, SH shield)",
                "connector sd card socket memory mmc",
                "",
                "L 5:CLK:i 2:CMD:b 7:DAT0:b 8:DAT1:b 9:DAT2:b 1:DAT3/CD:b | R 10:CARD_DETECT:p 11:WRITE_PROTECT:p | \
                 T 4:VDD:w | B 3:VSS:w 6:VSS:w SH:SHIELD:p",
            ),
            Part(
                "Conn_ARM_SWD_10",
                "ARM Cortex debug connector, 2x5 1.27 mm (SWD / JTAG)",
                "connector arm cortex debug swd jtag 10 pin 1.27mm programming stm32",
                "",
                "L 1:VTREF:p | R 2:SWDIO/TMS:p 4:SWCLK/TCK:p 6:SWO/TDO:p 8:NC/TDI:p 10:~RESET:p | \
                 B 3:GND:p 5:GND:p 9:GNDDETECT:p | N 7",
            ),
            Part(
                "AVR_ISP_6",
                "AVR in-system programming header, 2x3",
                "connector avr isp icsp programming header 6 pin arduino",
                "",
                "L 1:MISO:p 3:SCK:p 5:~RST:p | R 2:VCC:p 4:MOSI:p 6:GND:p",
            ),
            Part(
                "Raspberry_Pi_GPIO",
                "Raspberry Pi 40-pin GPIO header (2x20, models B+ and later)",
                "connector raspberry pi gpio header 40 pin hat rpi",
                "",
                "L 1:3V3:p 3:GPIO2/SDA:b 5:GPIO3/SCL:b 7:GPIO4:b 9:GND:p 11:GPIO17:b 13:GPIO27:b 15:GPIO22:b 17:3V3:p \
                   19:GPIO10/MOSI:b 21:GPIO9/MISO:b 23:GPIO11/SCLK:b 25:GND:p 27:GPIO0/ID_SD:b 29:GPIO5:b 31:GPIO6:b \
                   33:GPIO13:b 35:GPIO19:b 37:GPIO26:b 39:GND:p | \
                 R 2:5V:p 4:5V:p 6:GND:p 8:GPIO14/TXD:b 10:GPIO15/RXD:b 12:GPIO18:b 14:GND:p 16:GPIO23:b 18:GPIO24:b \
                   20:GND:p 22:GPIO25:b 24:GPIO8/CE0:b 26:GPIO7/CE1:b 28:GPIO1/ID_SC:b 30:GND:p 32:GPIO12:b 34:GND:p \
                   36:GPIO16:b 38:GPIO20:b 40:GPIO21:b",
            ),
        ],
    );
    for s in &mut v {
        s.prefix = "J".to_string();
    }
    v.push(
        Sym::new(
            "Conn_Coaxial",
            "J",
            CAT,
            "Coaxial connector, SMA / BNC / U.FL (1 signal, 2 shield)",
            "connector coaxial coax sma bnc u.fl ipex rf antenna",
        )
        .value("SMA")
        .hide_names()
        .pin("1", "In", -20.0, 0.0, Right, PAS)
        .pin_l("2", "Ext", 0.0, 20.0, Up, 12.0, PAS)
        .line(&[(-10.0, 0.0), (0.0, 0.0)])
        .circle(0.0, 0.0, 2.5, Fill::Solid)
        .arc(0.0, 0.0, 8.0, -150.0, 150.0)
        .done(),
    );
    v
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = generic();
    v.extend(specific());
    v
}

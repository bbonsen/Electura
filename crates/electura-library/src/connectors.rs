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
    two_rows(
        &format!("Conn_02x{rows:02}"),
        rows,
        &format!("Pin header or socket, 2x{rows}, odd/even numbering (1-2 on the first row)"),
        "connector header socket pin dual row 2.54 idc box",
    )
}

fn two_rows(name: &str, rows: usize, description: &str, keywords: &str) -> Symbol {
    let top = -((rows / 2) as f64) * PITCH;
    let mut s = Sym::new(name, "J", CAT, description, keywords)
        .value(name)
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
    for (name, n, description, keywords) in [
        ("DA15_Male", 15, "D-sub DA-15 connector, pins (male)", "da15 da-15 db15 game port vga male plug"),
        ("DA15_Female", 15, "D-sub DA-15 connector, sockets (female)", "da15 da-15 db15 game port vga female socket"),
        ("DB25_Male", 25, "D-sub DB-25 connector, pins (male)", "db25 db-25 parallel port serial male plug"),
        ("DB25_Female", 25, "D-sub DB-25 connector, sockets (female)", "db25 db-25 parallel port serial female socket"),
        ("RJ11_6P4C", 4, "RJ11 modular jack, 4 contacts", "rj11 rj12 6p4c 6p6c telephone modular jack"),
        ("RJ12_6P6C", 6, "RJ12 modular jack, 6 contacts", "rj12 rj11 rj25 6p6c telephone modular jack"),
    ] {
        v.push(row_connector(name, description, &format!("connector {keywords}"), &numbers(n), Marker::Pin).done());
    }
    // Small wire-to-board connectors. The tabs that hold the surface-mounted ones are pad MP.
    for n in 2..=8 {
        v.push(mounted(
            &format!("JST_GH_01x{n:02}"),
            &format!("JST GH connector, {n} pins, 1.25 mm pitch, lying, with solder tabs (MP)"),
            "connector jst gh wire to board 1.25mm drone flight controller pixhawk locking",
            n,
            &format!("Connector_JST:JST_GH_SM{n:02}B-GHS-TB_1x{n:02}-1MP_P1.25mm_Horizontal"),
        ));
    }
    for n in 2..=8 {
        v.push(mounted(
            &format!("JST_SH_01x{n:02}"),
            &format!("JST SH connector, {n} pins, 1.0 mm pitch, lying, with solder tabs (MP)"),
            "connector jst sh wire to board 1mm qwiic stemma",
            n,
            &format!("Connector_JST:JST_SH_SM{n:02}B-SRSS-TB_1x{n:02}-1MP_P1.00mm_Horizontal"),
        ));
    }
    for n in 2..=6 {
        v.push(
            row_connector(
                &format!("Molex_KK_01x{n:02}"),
                &format!("Molex KK 254 connector, {n} pins, 2.54 mm pitch"),
                "connector molex kk kk-254 wire to board 2.54mm fan locking",
                &numbers(n),
                Marker::Pin,
            )
            .fp(&format!("Connector_Molex:Molex_KK-254_AE-6410-{n:02}A_1x{n:02}_P2.54mm_Vertical"))
            .done(),
        );
    }
    for n in 2..=6 {
        v.push(
            row_connector(
                &format!("Molex_PicoBlade_01x{n:02}"),
                &format!("Molex PicoBlade connector, {n} pins, 1.25 mm pitch"),
                "connector molex picoblade wire to board 1.25mm",
                &numbers(n),
                Marker::Pin,
            )
            .fp(&format!("Connector_Molex:Molex_PicoBlade_53047-{n:02}10_1x{n:02}_P1.25mm_Vertical"))
            .done(),
        );
    }
    for rows in [3usize, 4, 5, 7, 8, 10, 13, 17, 20] {
        v.push(
            two_rows(
                &format!("IDC_Box_02x{rows:02}"),
                rows,
                &format!("Box header for a flat cable (IDC), 2x{rows}, 2.54 mm pitch, pin 1 at the triangle"),
                "connector idc box header shrouded flat ribbon cable dual row 2.54",
            )
            .with_fp(&format!("Connector_IDC:IDC-Header_2x{rows:02}_P2.54mm_Vertical")),
        );
    }
    v
}

/// A row connector with the pad MP of its solder tabs at the bottom.
fn mounted(name: &str, description: &str, keywords: &str, n: usize, footprint: &str) -> Symbol {
    let bottom = (n - n / 2) as f64 * PITCH - 5.0;
    let edge = ((bottom + PITCH) / PITCH).ceil() * PITCH;
    row_connector(name, description, keywords, &numbers(n), Marker::Pin)
        .pin_l("MP", "MountPin", 0.0, edge, Up, edge - bottom, PAS)
        .fp(footprint)
        .done()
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
    v.extend(more());
    for s in &mut v {
        s.prefix = "J".to_string();
    }
    for (name, description, keywords, value, footprint) in [
        ("Conn_SMA", "SMA coaxial connector, upright (1 signal, 2 shield)", "connector coaxial coax sma rf antenna 50 ohm", "SMA", "Connector_Coaxial:SMA_Amphenol_132134_Vertical"),
        ("Conn_U.FL", "U.FL / IPEX miniature coaxial connector (1 signal, 2 shield)", "connector coaxial coax u.fl ufl ipex mhf rf antenna wifi", "U.FL", "Connector_Coaxial:U.FL_Hirose_U.FL-R-SMT-1_Vertical"),
    ] {
        v.push(coaxial(name, description, keywords, value).fp(footprint).done());
    }
    v.push(
        coaxial(
            "Conn_Coaxial",
            "Coaxial connector, SMA / BNC / U.FL (1 signal, 2 shield)",
            "connector coaxial coax sma bnc u.fl ipex rf antenna",
            "SMA",
        )
        .done(),
    );
    v
}

fn coaxial(name: &str, description: &str, keywords: &str, value: &str) -> Sym {
    Sym::new(name, "J", CAT, description, keywords)
        .value(value)
        .hide_names()
        .pin("1", "In", -20.0, 0.0, Right, PAS)
        .pin_l("2", "Ext", 0.0, 20.0, Up, 12.0, PAS)
        .line(&[(-10.0, 0.0), (0.0, 0.0)])
        .circle(0.0, 0.0, 2.5, Fill::Solid)
        .arc(0.0, 0.0, 8.0, -150.0, 150.0)
}

fn more() -> Vec<Symbol> {
    let mut v = build(
        CAT,
        &[
            Part(
                "USB_C_Receptacle_PowerOnly_6P",
                "USB Type-C receptacle for power only, 6 contacts (pads A5, A9, A12, B5, B9, B12 and shield SH)",
                "connector usb type-c usb-c receptacle power only charge 6 pin 5v cc",
                "",
                "R A9:VBUS:p B9:VBUS:p - A5:CC1:b B5:CC2:b | B SH:SHIELD:p A12:GND:p B12:GND:p",
            ),
            Part(
                "USB_C_Plug_USB2.0",
                "USB Type-C plug, USB 2.0 only (pad names A1...B12, SH shield)",
                "connector usb type-c usb-c plug usb2 cable cc",
                "",
                "R A4:VBUS:p A9:VBUS:p B4:VBUS:p B9:VBUS:p - A5:CC:b B5:VCONN:b - A6:D+:b A7:D-:b | \
                 B SH:SHIELD:p A1:GND:p A12:GND:p B1:GND:p B12:GND:p",
            ),
            Part(
                "USB3_A",
                "USB 3.0 Type-A connector (1 VBUS, 2 D-, 3 D+, 4 GND, 5 to 9 SuperSpeed, SH shield)",
                "connector usb3 usb 3.0 type-a host superspeed receptacle",
                "",
                "R 1:VBUS:p - 3:D+:b 2:D-:b - 6:SSRX+:b 5:SSRX-:b 9:SSTX+:b 8:SSTX-:b | B SH:SHIELD:p 7:DRAIN:p 4:GND:p",
            ),
            Part(
                "HDMI_A",
                "HDMI Type-A receptacle, 19 contacts, SH shield",
                "connector hdmi type-a video display monitor tmds",
                "",
                "R 1:D2+:b 3:D2-:b 4:D1+:b 6:D1-:b 7:D0+:b 9:D0-:b 10:CK+:b 12:CK-:b - 13:CEC:b 14:UTILITY:p 15:SCL:b 16:SDA:b 19:HPD:p | \
                 T 18:+5V:p | B SH:SHIELD:p 2:D2S:p 5:D1S:p 8:D0S:p 11:CKS:p 17:GND:p",
            ),
            Part(
                "SIM_Card",
                "SIM card socket, 6 contacts (1 VCC, 2 RST, 3 CLK, 5 GND, 6 VPP, 7 I/O)",
                "connector sim card socket smart gsm lte nano micro",
                "",
                "R 1:VCC:p 2:RST:i 3:CLK:i 7:I/O:b 6:VPP:p 5:GND:p",
            ),
            Part(
                "AudioJack2",
                "Audio jack, mono, TS (pads T tip, S sleeve)",
                "connector audio jack 3.5mm 6.35mm mono ts guitar phone",
                "",
                "R T:TIP:p S:SLEEVE:p",
            ),
            Part(
                "AudioJack4",
                "Audio jack 3.5 mm with four contacts, TRRS headset (pads T tip, R1 and R2 rings, S sleeve)",
                "connector audio jack 3.5mm trrs headset microphone phone",
                "",
                "R T:TIP:p R1:RING1:p R2:RING2:p S:SLEEVE:p",
            ),
            Part(
                "Conn_ARM_JTAG_SWD_20",
                "ARM debug connector, 2x10 2.54 mm (JTAG / SWD, J-Link and ULINK)",
                "connector arm debug jtag swd 20 pin 2.54mm j-link ulink programming",
                "",
                "L 1:VTREF:p 2:VTREF:p - 3:~TRST:p 15:~SRST:p 5:TDI:p 7:TMS/SWDIO:p 9:TCK/SWCLK:p 13:TDO/SWO:p 11:RTCK:p - 17:DBGRQ/NC:p 19:DBGACK/NC:p | \
                 R 4:GND:p 6:GND:p 8:GND:p 10:GND:p 12:GND:p 14:GND:p 16:GND:p 18:GND:p 20:GND:p",
            ),
            Part(
                "Conn_SWD_TagConnect_TC2030",
                "Tag-Connect TC2030 debug pads for ARM SWD, no connector on the board (1 VCC, 2 SWDIO, 3 ~RESET, 4 SWCLK, 5 GND, 6 SWO)",
                "connector tag-connect tc2030 swd arm cortex debug programming pogo cable 6 pin",
                "Connector:Tag-Connect_TC2030-IDC-FP_2x03_P1.27mm_Vertical",
                "L 1:VCC:p | R 2:SWDIO:p 4:SWCLK:p 6:SWO:p 3:~RESET:p | B 5:GND:p",
            ),
            Part(
                "Conn_ST_STDC14",
                "ST debug connector STDC14, 2x7 1.27 mm (SWD / JTAG and a serial port)",
                "connector stdc14 st-link swd jtag debug stm32 14 pin 1.27mm programming",
                "",
                "L 3:VCC:p | R 4:SWDIO/TMS:p 6:SWCLK/TCK:p 8:SWO/TDO:p 10:TDI:p 9:RTCK:p 12:~RESET:p - 13:VCP_RX:p 14:VCP_TX:p | \
                 B 5:GND:p 7:GND:p 11:GNDDETECT:p | N 1 2",
            ),
            Part(
                "AVR_ISP_10",
                "AVR in-system programming header, 2x5, the older layout",
                "connector avr isp icsp programming header 10 pin usbasp",
                "",
                "L 1:MOSI:p 9:MISO:p 7:SCK:p 5:~RST:p | R 2:VCC:p 4:GND:p 6:GND:p 8:GND:p 10:GND:p | N 3",
            ),
            Part(
                "AVR_UPDI_6",
                "AVR UPDI programming header, 2x3",
                "connector avr updi programming header 6 pin attiny microchip",
                "",
                "L 1:UPDI:p | R 2:VCC:p 6:GND:p | N 3 4 5",
            ),
            Part(
                "PIC_ICSP_6",
                "PIC in-circuit programming header, 1x6 (1 ~MCLR/VPP, 2 VDD, 3 VSS, 4 PGD, 5 PGC, 6 PGM)",
                "connector pic icsp pickit microchip programming header 6 pin icd",
                "",
                "L 1:~MCLR/VPP:p 2:VDD:p 3:VSS:p 4:PGD:p 5:PGC:p 6:PGM:p",
            ),
            Part(
                "Qwiic",
                "I2C connector Qwiic / STEMMA QT, JST SH 4 pins (1 GND, 2 3V3, 3 SDA, 4 SCL)",
                "connector qwiic stemma qt i2c jst sh 4 pin sparkfun adafruit",
                "Connector_JST:JST_SH_SM04B-SRSS-TB_1x04-1MP_P1.00mm_Horizontal",
                "R 2:3V3:p 3:SDA:b 4:SCL:b 1:GND:p | B MP:MP:p",
            ),
            Part(
                "ATX_24",
                "Main power connector of a PC supply, 2x12 (Molex Mini-Fit Jr.)",
                "connector atx atx-24 power supply psu pc mainboard mini-fit 24 pin",
                "",
                "L 1:+3.3V:p 2:+3.3V:p 12:+3.3V:p 13:+3.3V:p - 4:+5V:p 6:+5V:p 21:+5V:p 22:+5V:p 23:+5V:p - 10:+12V:p 11:+12V:p - 14:-12V:p 20:-5V/NC:p | \
                 R 9:+5VSB:p 8:PWR_OK:p 16:~PS_ON:p - - 3:COM:p 5:COM:p 7:COM:p 15:COM:p 17:COM:p 18:COM:p 19:COM:p 24:COM:p",
            ),
            Part(
                "RJ45_HR911105A",
                "RJ45 jack with 100BASE-TX magnetics and two LEDs, Hanrun HR911105A",
                "connector rj45 magjack ethernet magnetics transformer 10/100 lan led hr911105a hanrun",
                "Connector_RJ:RJ45_Hanrun_HR911105A_Horizontal",
                "L 1:TD+:p 4:TCT:p 2:TD-:p - 3:RD+:p 5:RCT:p 6:RD-:p - 8:GND:p SH:SHIELD:p | R 9:LED1_A:p 10:LED1_K:p - 12:LED2_A:p 11:LED2_K:p | N 7",
            ),
        ],
    );
    // Card sockets with a contact that closes when a card is in.
    v.push(ic(
        "Micro_SD_Card_Det",
        CAT,
        "microSD card socket with card-detect contact (1 to 8 as on the card, 9 detect, SH shield)",
        "connector microsd micro sd card socket tf memory detect",
        "L 5:CLK:i 3:CMD:b 7:DAT0:b 8:DAT1:b 1:DAT2:b 2:DAT3/CD:b - 9:DET:p | T 4:VDD:w | B 6:VSS:w SH:SHIELD:p",
    ));
    v.push(m2_key_m());
    v
}

/// M.2 socket with key M, for NVMe and SATA drives. PER and PET are named from the board: PER is what
/// the board receives.
fn m2_key_m() -> Symbol {
    let list = |numbers: &[u32], name: &str| numbers.iter().map(|n| format!("{n}:{name}:p")).collect::<Vec<_>>().join(" ");
    let table = format!(
        "L 41:PERN0/SATA_B+:b 43:PERP0/SATA_B-:b 47:PETN0/SATA_A-:b 49:PETP0/SATA_A+:b 29:PERN1:b 31:PERP1:b 35:PETN1:b 37:PETP1:b \
           17:PERN2:b 19:PERP2:b 23:PETN2:b 25:PETP2:b 5:PERN3:b 7:PERP3:b 11:PETN3:b 13:PETP3:b - 53:REFCLKN:b 55:REFCLKP:b | \
         R 50:~PERST:b 52:~CLKREQ:b 54:~PEWAKE:b 38:DEVSLP:b 10:~DAS/~LED1:b 69:PEDET:b 68:SUSCLK:b - 40:SMB_CLK:b 42:SMB_DATA:b 44:~ALERT:b | \
         T {} | B {} | N 6 8 20 22 24 26 28 30 32 34 36 46 48 56 58 67",
        list(&[2, 4, 12, 14, 16, 18, 70, 72, 74], "3.3V"),
        list(&[1, 3, 9, 15, 21, 27, 33, 39, 45, 51, 57, 71, 73, 75], "GND"),
    );
    ic(
        "M.2_Socket_M",
        CAT,
        "M.2 (NGFF) socket, key M, for NVMe and SATA drives (PCI Express x4)",
        "connector m.2 ngff socket key m ssd nvme pcie pci express sata",
        &table,
    )
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = generic();
    v.extend(specific());
    v
}

//! Five boards of different kinds to place, made here from the built-in symbols and the generated
//! footprints.
//!
//! | Board | What it tries |
//! |---|---|
//! | `sensor` | a microcontroller with fine pitch, many supply pins, crystal, USB: dense, two layers |
//! | `channels` | one sheet used eight times, power parts, connectors around the edge |
//! | `amplifier` | through-hole parts on an L-shaped board, two supplies, locked connectors |
//! | `carrier` | four layers, parts on both sides, a locked module, mounting holes, a cut-out, a keep-out |
//! | `logic` | 150 components: long chains between equal parts, many of them |
#![allow(dead_code)]

use electura_core::*;

pub struct Design {
    pub project: Project,
    library: std::collections::BTreeMap<String, Symbol>,
    parts: usize,
}

impl Design {
    pub fn new(name: &str) -> Design {
        let library = electura_library::builtin().into_iter().map(|s| (s.name.clone(), s)).collect();
        Design { project: Project::new(name), library, parts: 0 }
    }

    /// Add a part to a sheet, all its units side by side. `pins` is a list such as `1=+5V 2=GND`;
    /// the net joins across the project, one that begins with `/` only on its sheet, and one that
    /// begins with `>` is a port of the sheet.
    pub fn on(&mut self, sheet: usize, reference: &str, symbol: &str, footprint: &str, value: &str, pins: &str) {
        let sym = self.library.get(symbol).unwrap_or_else(|| panic!("no symbol {symbol}")).clone();
        self.project.symbols.insert(sym.id.clone(), sym.clone());
        // Rows of ten, in the order they are added: what is named together is drawn together.
        let (x, y) = (600.0 * (self.parts % 10) as f64, 600.0 * (self.parts / 10) as f64);
        self.parts += 1;
        for unit in 1..=sym.units.max(1) {
            let x = x + 150.0 * (unit - 1) as f64;
            let id = format!("p{}u{unit}", self.parts);
            let mut part = Part { id: id.clone(), symbol: sym.id.clone(), reference: reference.into(), value: value.into(), x, y, unit, ..Default::default() };
            part.props.insert("footprint".into(), footprint.into());
            let sheet = &mut self.project.sheets[sheet];
            sheet.parts.push(part);
            for one in pins.split_whitespace() {
                let (numbers, net) = one.split_once('=').unwrap_or_else(|| panic!("{reference}: {one}"));
                for number in numbers.split(',') {
                    let pin = sym.pins.iter().find(|p| p.number == number).unwrap_or_else(|| panic!("{symbol} has no pin {number}"));
                    if pin.unit != unit && !(pin.unit == 0 && unit == 1) {
                        continue;
                    }
                    let (text, kind) = match net.strip_prefix('>') {
                        Some(port) => (port, LabelKind::Port),
                        None if net.starts_with('/') => (&net[1..], LabelKind::Local),
                        None => (net, LabelKind::Global),
                    };
                    sheet.labels.push(Label { id: format!("{id}.{number}"), text: text.into(), x: x + pin.x, y: y + pin.y, kind, ..Default::default() });
                }
            }
        }
    }

    pub fn add(&mut self, reference: &str, symbol: &str, footprint: &str, value: &str, pins: &str) {
        self.on(0, reference, symbol, footprint, value, pins);
    }

    pub fn r(&mut self, reference: &str, value: &str, a: &str, b: &str) {
        self.add(reference, "R", "Resistor_SMD:R_0603_1608Metric", value, &format!("1={a} 2={b}"));
    }

    pub fn c(&mut self, reference: &str, value: &str, a: &str, b: &str) {
        let size = if value.ends_with("0u") { "Capacitor_SMD:C_0805_2012Metric" } else { "Capacitor_SMD:C_0603_1608Metric" };
        self.add(reference, "C", size, value, &format!("1={a} 2={b}"));
    }

    /// Make the board: the outline as given, everything else parked below it.
    pub fn board(mut self, outline: &[[f64; 2]]) -> Project {
        self.project.board = Some(Board { outline: outline.to_vec(), ..Default::default() });
        let report = electura_core::board::sync(&mut self.project, &electura_footprints::generate);
        assert!(report.unknown_footprint.is_empty() && report.without_footprint.is_empty() && report.unannotated == 0, "{report:?}");
        self.project
    }
}

pub fn rect(w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]]
}

/// Put a component somewhere and lock it.
pub fn lock(project: &mut Project, reference: &str, x: f64, y: f64, rot: f64) {
    let c = component(project, reference);
    (c.x, c.y, c.rot, c.locked) = (x, y, rot, true);
}

pub fn component<'a>(project: &'a mut Project, reference: &str) -> &'a mut BoardComponent {
    project.board.as_mut().unwrap().components.iter_mut().find(|c| c.reference == reference).unwrap_or_else(|| panic!("no {reference}"))
}

/// The space a component takes, `[x1, y1, x2, y2]`.
pub fn box_of(project: &Project, reference: &str) -> [f64; 4] {
    let c = project.board.as_ref().unwrap().components.iter().find(|c| c.reference == reference).unwrap();
    electura_core::board::component_box(c, &project.footprints[&c.footprint]).unwrap()
}

pub fn sensor() -> Project {
    let mut d = Design::new("Sensor node");
    d.add(
        "U1",
        "STM32F103C8T6",
        "Package_QFP:LQFP-48_7x7mm_P0.5mm",
        "STM32F103C8T6",
        "1,24,36,48,9=+3V3 23,35,47,8=GND 7=NRST 44=BOOT0 5=OSC_IN 6=OSC_OUT 32=USB_DM 33=USB_DP 34=SWDIO 37=SWCLK 42=SCL 43=SDA \
         14=FLASH_CS 15=SCK 16=MISO 17=MOSI 2=LED 10=IMU_INT 30=TX 31=RX 18=IO0 19=IO1 21=IO2 22=IO3 11=BUTTON",
    );
    for i in 1..=4 {
        d.c(&format!("C{i}"), "100n", "+3V3", "GND");
    }
    d.c("C5", "1u", "+3V3", "GND");
    d.c("C6", "10u", "+3V3", "GND");
    d.add("Y1", "Crystal_GND24", "Crystal:Crystal_SMD_3225-4Pin_3.2x2.5mm", "8MHz", "1=OSC_IN 3=OSC_OUT 2,4=GND");
    d.c("C7", "18p", "OSC_IN", "GND");
    d.c("C8", "18p", "OSC_OUT", "GND");
    d.r("R1", "10k", "BOOT0", "GND");
    d.c("C9", "100n", "NRST", "GND");
    d.add("SW1", "SW_Push", "Button_Switch_SMD:SW_SPST_B3U-1000P", "RESET", "1=NRST 2=GND");
    d.add("U2", "AMS1117-3.3", "Package_TO_SOT_SMD:SOT-223-3_TabPin2", "AMS1117-3.3", "3=+5V 2=+3V3 1=GND");
    d.c("C10", "10u", "+5V", "GND");
    d.c("C11", "22u", "+3V3", "GND");
    d.add(
        "J1",
        "USB_C_Receptacle_USB2.0_16P",
        "Connector_USB:USB_C_Receptacle_HRO_TYPE-C-31-M-12",
        "USB",
        "A4,A9,B4,B9=+5V A1,A12,B1,B12,SH=GND A5=CC1 B5=CC2 A6,B6=DP A7,B7=DM",
    );
    d.r("R2", "5k1", "CC1", "GND");
    d.r("R3", "5k1", "CC2", "GND");
    d.r("R4", "22", "DP", "USB_DP");
    d.r("R5", "22", "DM", "USB_DM");
    d.r("R6", "1k5", "USB_DP", "+3V3");
    d.add("U3", "MPU-6050", "Package_DFN_QFN:QFN-24-1EP_4x4mm_P0.5mm_EP2.65x2.65mm", "MPU-6050", "23=SCL 24=SDA 9=GND 11=GND 1=GND 12=IMU_INT 10=REG 20=CP 13,8=+3V3 18=GND");
    d.c("C12", "100n", "+3V3", "GND");
    d.c("C13", "10n", "+3V3", "GND");
    d.c("C14", "100n", "REG", "GND");
    d.c("C15", "2n2", "CP", "GND");
    d.r("R7", "4k7", "SCL", "+3V3");
    d.r("R8", "4k7", "SDA", "+3V3");
    d.add("U4", "W25Q64", "Package_SO:SOIC-8_5.3x5.3mm_P1.27mm", "W25Q64", "1=FLASH_CS 6=SCK 5=MOSI 2=MISO 3,7,8=+3V3 4=GND");
    d.c("C16", "100n", "+3V3", "GND");
    d.add("D1", "LED", "LED_SMD:LED_0603_1608Metric", "green", "1=GND 2=LED_A");
    d.r("R9", "1k", "LED", "LED_A");
    d.add("J2", "Conn_01x04", "Connector_PinHeader_2.54mm:PinHeader_1x04_P2.54mm_Vertical", "SWD", "1=+3V3 2=SWDIO 3=SWCLK 4=GND");
    d.add("J3", "Conn_01x08", "Connector_PinHeader_2.54mm:PinHeader_1x08_P2.54mm_Vertical", "IO", "1=+3V3 2=TX 3=RX 4=IO0 5=IO1 6=IO2 7=IO3 8=GND");
    d.add("SW2", "SW_Push", "Button_Switch_SMD:SW_SPST_B3U-1000P", "USER", "1=BUTTON 2=GND");
    d.r("R10", "10k", "BUTTON", "+3V3");
    d.board(&rect(50.0, 40.0))
}

pub fn channels() -> Project {
    let mut d = Design::new("Eight channels");
    d.project.sheets.push(Sheet::new("s2", "Channel"));
    let sheet = 1;
    d.on(sheet, "R1", "R", "Resistor_SMD:R_0603_1608Metric", "100", "1=>IN 2=/G");
    d.on(sheet, "R2", "R", "Resistor_SMD:R_0603_1608Metric", "100k", "1=/G 2=GND");
    d.on(sheet, "Q1", "Q_NMOS_GSD", "Package_TO_SOT_SMD:SOT-23", "AO3400A", "1=/G 2=GND 3=/OUT");
    d.on(sheet, "D1", "D_Schottky", "Diode_SMD:D_SMA", "SS34", "1=+12V 2=/OUT");
    d.on(sheet, "J1", "Conn_01x02", "Connector_JST:JST_PH_S2B-PH-K_1x02_P2.00mm_Horizontal", "OUT", "1=+12V 2=/OUT");
    d.add("U1", "74HC595", "Package_SO:SOIC-16_3.9x9.9mm_P1.27mm", "74HC595", "14=SER 11=CLK 12=LATCH 10,16=+5V 13,8=GND 15=Q0 1=Q1 2=Q2 3=Q3 4=Q4 5=Q5 6=Q6 7=Q7");
    d.c("C1", "100n", "+5V", "GND");
    d.add("U2", "78L05_TO-92", "Package_TO_SOT_THT:TO-92_Inline_Wide", "78L05", "3=+12V 1=+5V 2=GND");
    d.c("C2", "330n", "+12V", "GND");
    d.c("C3", "100n", "+5V", "GND");
    d.add("C4", "C_Polarized", "Capacitor_THT:CP_Radial_D10.0mm_P5.00mm", "470u", "1=+12V 2=GND");
    d.add("J20", "Screw_Terminal_01x02", "TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-1,5-2-5.08_1x02_P5.08mm_Horizontal", "12 V", "1=+12V 2=GND");
    d.add("J21", "Conn_01x06", "Connector_PinHeader_2.54mm:PinHeader_1x06_P2.54mm_Vertical", "control", "1=+5V 2=GND 3=SER 4=CLK 5=LATCH");
    for i in 0..8 {
        let block = Block {
            id: format!("b{i}"),
            x: 0.0,
            y: 5000.0 + 200.0 * i as f64,
            w: 100.0,
            h: 40.0,
            name: format!("Channel {}", i + 1),
            sheet: "s2".into(),
            pins: vec![BlockPin { name: "IN".into(), side: Side::Left, pos: 20.0 }],
        };
        let (x, y) = block.pin_point(&block.pins[0]);
        d.project.sheets[0].labels.push(Label { id: format!("lb{i}"), text: format!("Q{i}"), x, y, kind: LabelKind::Global, ..Default::default() });
        d.project.sheets[0].blocks.push(block);
    }
    // Every use of the sheet has references of its own.
    let ids: Vec<(String, String)> = d.project.sheets[1].parts.iter().map(|p| (p.id.clone(), p.reference.clone())).collect();
    for i in 0..8 {
        let numbered = |r: &str| {
            let (letter, k) = r.split_at(1);
            format!("{letter}{}", if letter == "R" { 2 * i + k.parse::<usize>().unwrap() } else { i + 1 })
        };
        d.project.instance_refs.insert(format!("/b{i}"), ids.iter().map(|(id, r)| (id.clone(), numbered(r))).collect());
    }
    d.board(&rect(80.0, 55.0))
}

pub fn amplifier() -> Project {
    let mut d = Design::new("Amplifier");
    let r = |d: &mut Design, name: &str, value: &str, a: &str, b: &str| {
        d.add(name, "R", "Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal", value, &format!("1={a} 2={b}"));
    };
    let disc = |d: &mut Design, name: &str, a: &str, b: &str| d.add(name, "C", "Capacitor_THT:C_Disc_D5.0mm_W2.5mm_P5.00mm", "100n", &format!("1={a} 2={b}"));
    let bulk = |d: &mut Design, name: &str, a: &str, b: &str| {
        d.add(name, "C_Polarized", "Capacitor_THT:CP_Radial_D8.0mm_P5.00mm", "220u", &format!("1={a} 2={b}"));
    };
    for (ch, u) in [("L", 1), ("R", 2)] {
        let n = |s: &str| format!("{s}_{ch}");
        d.add(
            &format!("U{u}"),
            "NE5532",
            "Package_DIP:DIP-8_W7.62mm",
            "NE5532",
            &format!("3={} 2={} 1={} 5={} 6={} 7={} 8=+12V 4=-12V", n("IN"), n("FB"), n("PRE"), n("VOL"), n("FB2"), n("DRV")),
        );
        let k = 10 * u;
        disc(&mut d, &format!("C{}", k + 1), "+12V", "GND");
        disc(&mut d, &format!("C{}", k + 2), "-12V", "GND");
        d.add(&format!("C{}", k + 3), "C", "Capacitor_THT:C_Disc_D8.0mm_W5.0mm_P5.00mm", "1u", &format!("1={} 2={}", n("JIN"), n("IN")));
        r(&mut d, &format!("R{}", k + 1), "47k", &n("IN"), "GND");
        r(&mut d, &format!("R{}", k + 2), "1k", &n("FB"), "GND");
        r(&mut d, &format!("R{}", k + 3), "10k", &n("FB"), &n("PRE"));
        r(&mut d, &format!("R{}", k + 4), "10k", &n("VOL"), "GND");
        r(&mut d, &format!("R{}", k + 5), "2k2", &n("PRE"), &n("VOL"));
        r(&mut d, &format!("R{}", k + 6), "1k", &n("FB2"), "GND");
        r(&mut d, &format!("R{}", k + 7), "4k7", &n("FB2"), &n("DRV"));
        r(&mut d, &format!("R{}", k + 8), "100", &n("DRV"), &n("OUT"));
    }
    d.add("U3", "LM7812", "Package_TO_SOT_THT:TO-220-3_Vertical", "LM7812", "1=VP 3=+12V 2=GND");
    d.add("U4", "LM7912", "Package_TO_SOT_THT:TO-220-3_Vertical", "LM7912", "2=VN 3=-12V 1=GND");
    bulk(&mut d, "C1", "VP", "GND");
    bulk(&mut d, "C2", "GND", "VN");
    bulk(&mut d, "C3", "+12V", "GND");
    bulk(&mut d, "C4", "GND", "-12V");
    let terminal = "TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-1,5-3-5.08_1x03_P5.08mm_Horizontal";
    d.add("J1", "Screw_Terminal_01x03", terminal, "supply", "1=VP 2=GND 3=VN");
    d.add("J2", "Screw_Terminal_01x03", terminal, "input", "1=JIN_L 2=GND 3=JIN_R");
    d.add("J3", "Screw_Terminal_01x03", terminal, "output", "1=OUT_L 2=GND 3=OUT_R");
    let mut p = d.board(&[[0.0, 0.0], [110.0, 0.0], [110.0, 50.0], [60.0, 50.0], [60.0, 85.0], [0.0, 85.0]]);
    lock(&mut p, "J1", 10.0, 79.5, 0.0);
    lock(&mut p, "J2", 6.0, 10.0, 90.0);
    lock(&mut p, "J3", 104.0, 20.0, 270.0);
    p
}

pub fn carrier() -> Project {
    let mut d = Design::new("Carrier");
    d.add(
        "U1",
        "ESP32-WROOM-32",
        "RF_Module:ESP32-WROOM-32",
        "ESP32-WROOM-32",
        "2=+3V3 1,15,38,39=GND 3=EN 25=IO0 34=RXD 35=TXD 33=SDA 36=SCL 26=CAN_TX 27=CAN_RX 10=LED1 11=LED2 12=LED3 28=IN1 30=IN2 31=IN3 37=IN4",
    );
    d.c("C1", "100n", "+3V3", "GND");
    d.c("C2", "10u", "+3V3", "GND");
    d.r("R1", "10k", "EN", "+3V3");
    d.c("C3", "1u", "EN", "GND");
    d.add(
        "U2",
        "CP2102N-QFN28",
        "Package_DFN_QFN:QFN-28-1EP_5x5mm_P0.5mm_EP3.35x3.35mm",
        "CP2102N",
        "4=DP 5=DM 8=VBUS_S 7,6=+3V3 9=RST 26=RXD 25=TXD 24=RTS 28=DTR 3,29=GND",
    );
    d.c("C4", "100n", "+3V3", "GND");
    d.c("C5", "4u7", "+3V3", "GND");
    d.r("R2", "1k", "RST", "+3V3");
    d.r("R3", "22k", "VBUS", "VBUS_S");
    d.r("R4", "47k", "VBUS_S", "GND");
    d.add("Q1", "MMBT3904", "Package_TO_SOT_SMD:SOT-23", "MMBT3904", "1=B1 2=RTS 3=EN");
    d.add("Q2", "MMBT3904", "Package_TO_SOT_SMD:SOT-23", "MMBT3904", "1=B2 2=DTR 3=IO0");
    d.r("R5", "10k", "DTR", "B1");
    d.r("R6", "10k", "RTS", "B2");
    d.add(
        "J1",
        "USB_C_Receptacle_USB2.0_16P",
        "Connector_USB:USB_C_Receptacle_HRO_TYPE-C-31-M-12",
        "USB",
        "A4,A9,B4,B9=VBUS A1,A12,B1,B12,SH=GND A5=CC1 B5=CC2 A6,B6=DP A7,B7=DM",
    );
    d.r("R7", "5k1", "CC1", "GND");
    d.r("R8", "5k1", "CC2", "GND");
    d.add("U3", "LM2596S-5.0", "Package_TO_SOT_SMD:TO-263-5_TabPin3", "LM2596S-5.0", "1=VIN 5=GND 2=SW 4=VBUS 3=GND");
    d.add("C6", "C_Polarized", "Capacitor_THT:CP_Radial_D10.0mm_P5.00mm", "470u", "1=VIN 2=GND");
    d.add("C7", "C_Polarized", "Capacitor_THT:CP_Radial_D10.0mm_P5.00mm", "220u", "1=VBUS 2=GND");
    d.add("L1", "L", "Inductor_SMD:L_1812_4532Metric", "33u", "1=SW 2=VBUS");
    d.add("D1", "D_Schottky", "Diode_SMD:D_SMA", "SS34", "1=SW 2=GND");
    d.add("U4", "AMS1117-3.3", "Package_TO_SOT_SMD:SOT-223-3_TabPin2", "AMS1117-3.3", "3=VBUS 2=+3V3 1=GND");
    d.c("C8", "10u", "VBUS", "GND");
    d.c("C9", "10u", "+3V3", "GND");
    d.add("U5", "SN65HVD230", "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", "SN65HVD230", "1=CAN_TX 4=CAN_RX 8=GND 7=CANH 6=CANL 3=+3V3 2=GND");
    d.c("C10", "100n", "+3V3", "GND");
    d.r("R9", "120", "CANH", "CANL");
    let terminal = |n: usize| format!("TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-1,5-{n}-5.08_1x0{n}_P5.08mm_Horizontal");
    d.add("J2", "Screw_Terminal_01x02", &terminal(2), "24 V", "1=VIN 2=GND");
    d.add("J3", "Screw_Terminal_01x02", &terminal(2), "CAN", "1=CANH 2=CANL");
    d.add("J4", "Screw_Terminal_01x05", &terminal(5), "inputs", "1=X1 2=X2 3=X3 4=X4 5=GND");
    for i in 1..=4 {
        d.r(&format!("R{}", 10 + 2 * i), "33k", &format!("X{i}"), &format!("IN{i}"));
        d.r(&format!("R{}", 11 + 2 * i), "4k7", &format!("IN{i}"), "GND");
        d.c(&format!("C{}", 20 + i), "10n", &format!("IN{i}"), "GND");
    }
    for i in 1..=3 {
        d.r(&format!("R{}", 20 + i), "1k", &format!("LED{i}"), &format!("LA{i}"));
        d.add(&format!("D{}", 1 + i), "LED", "LED_SMD:LED_0603_1608Metric", "LED", &format!("1=GND 2=LA{i}"));
    }
    d.r("R24", "4k7", "SDA", "+3V3");
    d.r("R25", "4k7", "SCL", "+3V3");
    d.add("J5", "Conn_01x04", "Connector_PinHeader_2.54mm:PinHeader_1x04_P2.54mm_Vertical", "I2C", "1=+3V3 2=SCL 3=SDA 4=GND");
    for i in 1..=4 {
        d.add(&format!("H{i}"), "MountingHole", "MountingHole:MountingHole_3.2mm_M3", "M3", "");
    }
    let mut p = d.board(&rect(90.0, 70.0));
    // The module stands at the upper edge with its antenna over a slot-shaped keep-out.
    lock(&mut p, "U1", 45.0, 16.0, 0.0);
    for (i, (x, y)) in [(4.0, 4.0), (86.0, 4.0), (86.0, 66.0), (4.0, 66.0)].into_iter().enumerate() {
        lock(&mut p, &format!("H{}", i + 1), x, y, 0.0);
    }
    // The input filters go to the bottom.
    for r in ["R12", "R13", "R14", "R15", "R16", "R17", "R18", "R19", "C21", "C22", "C23", "C24", "R9"] {
        component(&mut p, r).side = BoardSide::Bottom;
    }
    let board = p.board.as_mut().unwrap();
    let copper = |name: &str| CopperLayer { name: name.into(), thickness_um: 35.0 };
    board.stackup.copper = vec![copper("Top"), copper("GND"), copper("Power"), copper("Bottom")];
    board.zones.push(Zone { id: "z1".into(), net: "GND".into(), layer: 1, outline: vec![[0.5, 0.5], [89.5, 0.5], [89.5, 69.5], [0.5, 69.5]], ..Default::default() });
    board.cutouts.push(vec![[62.0, 28.0], [66.0, 28.0], [66.0, 44.0], [62.0, 44.0]]);
    board.keepouts.push(Keepout { id: "k1".into(), outline: vec![[15.0, 0.0], [35.0, 0.0], [35.0, 14.0], [15.0, 14.0]], components: true, copper: true, tracks: true, vias: true, ..Default::default() });
    p
}

pub fn logic() -> Project {
    let mut d = Design::new("Light chain");
    let q = ["15", "1", "2", "3", "4", "5", "6", "7"];
    for u in 1..=8 {
        let mut pins = format!("14=S{} 9=S{u} 11=CLK 12=LATCH 10,16=+5V 13=OE 8=GND", u - 1);
        for (k, pin) in q.iter().enumerate() {
            pins += &format!(" {pin}=Q{u}{k}");
        }
        d.add(&format!("U{u}"), "74HC595", "Package_SO:SOIC-16_3.9x9.9mm_P1.27mm", "74HC595", &pins);
        d.c(&format!("C{u}"), "100n", "+5V", "GND");
        for k in 0..8 {
            let n = 8 * (u - 1) + k + 1;
            d.r(&format!("R{n}"), "330", &format!("Q{u}{k}"), &format!("L{n}"));
            d.add(&format!("D{n}"), "LED", "LED_SMD:LED_0603_1608Metric", "red", &format!("1=GND 2=L{n}"));
        }
    }
    d.add("J1", "Conn_01x07", "Connector_PinHeader_2.54mm:PinHeader_1x07_P2.54mm_Vertical", "in", "1=+5V 2=GND 3=S0 4=CLK 5=LATCH 6=OE 7=S8");
    d.add("C9", "C_Polarized", "Capacitor_THT:CP_Radial_D8.0mm_P5.00mm", "220u", "1=+5V 2=GND");
    d.r("R65", "10k", "OE", "+5V");
    d.board(&rect(110.0, 80.0))
}

/// All five, by name.
pub fn boards() -> Vec<(&'static str, Project)> {
    vec![("sensor", sensor()), ("channels", channels()), ("amplifier", amplifier()), ("carrier", carrier()), ("logic", logic())]
}

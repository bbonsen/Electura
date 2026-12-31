//! Cross-check of the built-in library against the KiCad symbol and footprint libraries.
//!
//! Ignored by default because it needs a KiCad installation. Run with
//!
//! ```text
//! cargo test -p electura-library --test kicad_crosscheck -- --ignored --nocapture
//! ```
//!
//! `KICAD_SYMBOL_DIR` and `KICAD_FOOTPRINT_DIR` override the default (macOS) locations.
//!
//! What is compared, per built-in symbol that has a KiCad counterpart:
//!
//! * the set of pin numbers must be identical (exceptions are listed with their reason in
//!   [`NUMBER_EXCEPTIONS`]);
//! * for multi-unit symbols the unit of every pin must be identical;
//! * pin names are compared loosely; every remaining difference is recorded in
//!   `tests/kicad_name_differences.txt`, which is a reviewed snapshot: the test fails when the
//!   differences change (`ELECTURA_KICAD_ACCEPT=1` rewrites the snapshot after review);
//! * every `footprint` property must name an existing KiCad footprint whose pads cover the
//!   pin numbers of the symbol.
//!
//! Only pin tables are compared; no KiCad graphics are read.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::PathBuf;

use electura_core::sexpr::{self, Sexpr};
use electura_core::Symbol;
use electura_library::builtin;

/// Built-in symbols that have the same name in a KiCad library.
const SAME_NAME: &[(&str, &[&str])] = &[
    (
        "Device",
        &[
            "R", "R_US", "R_Potentiometer", "R_Potentiometer_US", "R_Variable", "Thermistor_NTC", "Thermistor_PTC",
            "Varistor", "R_Shunt", "R_Pack02", "R_Pack04", "R_Pack08", "R_Network04", "R_Network08", "C",
            "C_Polarized", "C_Variable", "L", "FerriteBead", "Transformer_1P_1S", "Crystal", "Crystal_GND24",
            "Resonator", "Fuse", "Polyfuse", "D", "D_Schottky", "D_Zener", "LED", "D_Photo", "LED_RGBA",
            "LED_RGBK", "LED_RAGB", "LED_RKGB", "D_Bridge_+-AA", "D_Bridge_+AA-", "Q_NJFET_DGS", "Q_NJFET_DSG",
            "Q_NJFET_GDS", "Q_NJFET_SGD", "Q_PJFET_DGS", "Q_PJFET_DSG", "Q_PJFET_GDS", "Q_PJFET_SGD", "Q_NIGBT_GCE",
            "Q_NIGBT_GEC", "RotaryEncoder_Switch", "Buzzer", "Speaker", "Microphone", "Battery_Cell", "Battery",
            "Solar_Cell", "Antenna",
        ],
    ),
    ("Diode_Bridge", &["MB6S"]),
    (
        "Diode",
        &[
            "1N4148", "1N4148W", "1N4001", "1N4004", "1N4007", "1N5817", "1N5819", "SS14", "SS34", "BZX84Cxx",
            "BAT54S", "BAT54C", "BAT54A", "BAV99",
        ],
    ),
    (
        "Transistor_BJT",
        &[
            "Q_NPN_BEC", "Q_NPN_BCE", "Q_NPN_EBC", "Q_NPN_ECB", "Q_NPN_CBE", "Q_PNP_BEC", "Q_PNP_BCE", "Q_PNP_EBC",
            "Q_PNP_ECB", "Q_PNP_CBE", "Q_NPN_Darlington_BCE", "Q_PNP_Darlington_BCE", "2N3904", "2N3906", "PN2222A",
            "BC547", "BC557", "BC337", "BC327", "S8050", "S8550", "BC817", "BC807", "BC847", "BC857", "MMBT3904",
            "MMBT3906", "MMBT2222A", "SS8050", "SS8550", "BD139", "BD140", "TIP41C", "TIP42C", "TIP120", "TIP122",
            "TIP127",
        ],
    ),
    (
        "Transistor_FET",
        &[
            "Q_NMOS_GSD", "Q_NMOS_GDS", "Q_NMOS_SGD", "Q_NMOS_DGS", "Q_PMOS_GSD", "Q_PMOS_GDS", "Q_PMOS_SGD",
            "Q_PMOS_DGS", "Q_Dual_NMOS_S1G1D2S2G2D1", "Q_Dual_PMOS_S1G1D2S2G2D1", "2N7000", "BS170", "2N7002",
            "BSS138", "BSS123", "BSS84", "AO3400A", "AO3401A", "IRLML6402", "IRLZ44N", "IRF540N", "IRF9540N",
            "IRF3205", "IRF4905",
        ],
    ),
    (
        "Connector",
        &[
            "RJ45", "RJ45_Shielded", "USB_A", "USB_B", "USB_C_Receptacle_USB2.0_16P", "USB_C_Receptacle", "Barrel_Jack",
            "Barrel_Jack_Switch", "Micro_SD_Card", "Conn_Coaxial", "TestPoint",
        ],
    ),
    ("Connector_Audio", &["AudioJack3", "AudioJack3_Switch"]),
    ("Switch", &["SW_Push", "SW_SPST", "SW_SPDT", "SW_DIP_x02", "SW_DIP_x04", "SW_DIP_x06", "SW_DIP_x08"]),
    ("Relay", &["Relay_SPDT", "Relay_DPDT", "G5V-2"]),
    ("Isolator", &["PC817", "LTV-817", "EL817", "TLP785", "4N35", "6N137"]),
    ("Motor", &["Motor_DC"]),
    ("Mechanical", &["MountingHole", "MountingHole_Pad", "Fiducial"]),
    (
        "Jumper",
        &["Jumper_2_Open", "Jumper_2_Bridged", "SolderJumper_2_Open", "SolderJumper_2_Bridged", "SolderJumper_3_Open"],
    ),
    (
        "Amplifier_Operational",
        &[
            "LMV321", "LM358", "LM2904", "LMV358", "TL072", "TL082", "NE5532", "LM324", "TL074", "TL084", "MCP6004",
            "LM741", "TL071", "TL081", "NE5534",
        ],
    ),
    ("Comparator", &["LM393", "LM2903", "LM339", "LM311"]),
    ("Amplifier_Audio", &["LM386"]),
    ("Analog_ADC", &["MCP3008", "MCP3208", "HX711"]),
    ("Analog_DAC", &["MCP4921", "MCP4822"]),
    ("Interface_Expansion", &["PCF8591"]),
    (
        "Regulator_Linear",
        &["AMS1117-3.3", "AMS1117-5.0", "AMS1117-1.8", "LM317_TO-220", "LM317_SOT-223", "AP2112K-3.3", "LP2985-3.3"],
    ),
    ("Regulator_Switching", &["LM2596S-ADJ", "MT3608", "XL4015"]),
    ("Battery_Management", &["DW01A"]),
    ("Power_Protection", &["USBLC6-2SC6"]),
    ("Transistor_Array", &["ULN2003A", "ULN2803A"]),
    ("Driver_Motor", &["L293D", "L298N", "TB6612FNG"]),
    (
        "74xx",
        &[
            "74HC00", "74HC02", "74HC04", "74HC14", "74HC86", "74HC74", "74HC138", "74HC164", "74HC165", "74HC244",
            "74HC245", "74HC595", "74HC4051",
        ],
    ),
    (
        "74xGxx",
        &["74LVC1G00", "74LVC1G08", "74LVC1G32", "74LVC1G86", "74LVC1G04", "74LVC1G14", "74LVC1G125"],
    ),
    ("MCU_RaspberryPi", &["RP2040"]),
    ("Memory_EEPROM", &["24LC256"]),
    ("Interface_UART", &["MAX232", "MAX3485"]),
    ("Interface_CAN_LIN", &["SN65HVD230"]),
    ("Interface_USB", &["CH340G", "CH340C", "CH340N", "FT232RL"]),
    ("Driver_LED", &["MAX7219"]),
    ("Sensor_Temperature", &["DS18B20"]),
    ("Sensor", &["DHT11", "BME280"]),
    ("Sensor_Pressure", &["BMP280"]),
    ("Sensor_Motion", &["MPU-6050"]),
    ("Interface_Optical", &["TSOP382xx"]),
    ("LED", &["WS2812B"]),
    ("RF_Module", &["ESP32-WROOM-32", "ESP32-S3-WROOM-1", "ESP32-C3-WROOM-02", "ESP-12F", "ESP-01"]),
    ("MCU_Module", &["Arduino_UNO_R3", "RaspberryPi_Pico"]),
];

/// Built-in symbols whose KiCad counterpart has another name, or that are compared with a
/// pin-compatible sibling.
const RENAMED: &[(&str, &str)] = &[
    ("Supplied", "power:PWR_FLAG"),
    ("R_Trimmer", "Device:R_Potentiometer_Trim"),
    ("LDR", "Device:R_Photo"),
    ("L_Core", "Device:L_Iron"),
    ("D_TVS_Unidirectional", "Device:D_Zener"),
    ("D_TVS_Bidirectional", "Device:D_TVS"),
    ("IRLB8721", "Transistor_FET:IRLB8721PBF"),
    ("2N7002DW", "Transistor_FET:Q_Dual_NMOS_S1G1D2S2G2D1"),
    ("USB_Micro-B", "Connector:USB_B_Micro"),
    ("USB_Mini-B", "Connector:USB_B_Mini"),
    ("Conn_ARM_SWD_10", "Connector:Conn_ARM_JTAG_SWD_10"),
    ("AVR_ISP_6", "Connector:AVR-ISP-6"),
    ("Raspberry_Pi_GPIO", "Connector:Raspberry_Pi_2_3"),
    ("DB9_Male", "Connector:DE9_Pins"),
    ("DB9_Female", "Connector:DE9_Socket"),
    ("SD_Card", "Connector:SD_Card_Receptacle"),
    ("SW_DPDT", "Switch:SW_DPDT_x2"),
    ("SRD-05VDC-SL-C", "Relay:SANYOU_SRD_Form_C"),
    ("MOC3021", "Relay_SolidState:MOC3021M"),
    ("Jumper_3", "Jumper:Jumper_3_Open"),
    ("OpAmp_Dual", "Amplifier_Operational:Opamp_Dual"),
    ("OpAmp_Quad", "Amplifier_Operational:Opamp_Quad"),
    ("OpAmp_SOT-23-5_Out1", "Amplifier_Operational:MCP6001-OT"),
    ("OpAmp_SOT-23-5_Out4", "Amplifier_Operational:LMV321"),
    ("OpAmp_Single_8Pin", "Amplifier_Operational:TL071"),
    ("MCP6001", "Amplifier_Operational:MCP6001-OT"),
    ("MCP6002", "Amplifier_Operational:MCP6002-xSN"),
    ("NE555", "Timer:NE555P"),
    ("INA219", "Sensor_Energy:INA219AxD"),
    ("INA219_SOT-23-8", "Sensor_Energy:INA219AxDCN"),
    ("ACS712", "Sensor_Current:ACS712xLCTR-05B"),
    ("ADS1115", "Analog_ADC:ADS1115IDGS"),
    ("MCP4725", "Analog_DAC:MCP4725xxx-xCH"),
    ("LM7805", "Regulator_Linear:LM7805_TO220"),
    ("LM7809", "Regulator_Linear:LM7809_TO220"),
    ("LM7812", "Regulator_Linear:LM7812_TO220"),
    ("LM7815", "Regulator_Linear:LM7815_TO220"),
    ("LM7905", "Regulator_Linear:LM7905_TO220"),
    ("LM7912", "Regulator_Linear:LM7912_TO220"),
    ("LM1117-3.3", "Regulator_Linear:LM1117MP-3.3"),
    ("LD1117S33", "Regulator_Linear:LD1117S33TR_SOT223"),
    ("AMS1117-ADJ", "Regulator_Linear:AMS1117"),
    ("78L05_TO-92", "Regulator_Linear:L78L05_TO92"),
    ("ME6211C33", "Regulator_Linear:ME6211C33M5"),
    ("MIC5205-3.3", "Regulator_Linear:MIC5205-3.3YM5"),
    ("MCP1700_SOT-23", "Regulator_Linear:MCP1700x-330xxTT"),
    ("MCP1700_TO-92", "Regulator_Linear:MCP1700x-330xxTO"),
    ("XC6206P332MR", "Regulator_Linear:XC6206PxxxMR"),
    ("LM2596S-5.0", "Regulator_Switching:LM2596S-5"),
    ("MC34063A", "Regulator_Switching:MC34063AP"),
    ("TPS5430", "Regulator_Switching:TPS5430DDA"),
    ("TP4056", "Battery_Management:TP4056-42-ESOP8"),
    ("MCP73831", "Battery_Management:MCP73831-2-OT"),
    ("DRV8833", "Driver_Motor:DRV8833PW"),
    ("A4988_Module", "Driver_Motor:Pololu_Breakout_A4988"),
    ("TL431_SOT-23", "Reference_Voltage:TL431DBZ"),
    ("TL431_TO-92", "Reference_Voltage:TL431LP"),
    ("74HC08", "74xx:74LS08"),
    ("74HC32", "74xx:74LS32"),
    ("74HC125", "74xx:74LS125"),
    ("74HC126", "74xx:74LS126"),
    ("74HC161", "74xx:74LS161"),
    ("74HC573", "74xx:74LS573"),
    ("CD4001", "4xxx:4001"),
    ("CD4011", "4xxx:4011"),
    ("CD4013", "4xxx:4013"),
    ("CD4017", "4xxx:4017"),
    ("CD4040", "4xxx:4040"),
    ("CD4051", "4xxx:4051"),
    ("CD4060", "4xxx:4060"),
    ("CD4066", "4xxx:4066"),
    ("CD4069", "4xxx:4069"),
    ("CD4070", "4xxx:4070"),
    ("CD4071", "4xxx:4071"),
    ("CD4081", "4xxx:4081"),
    ("CD4093", "4xxx:HEF4093B"),
    ("TXB0104", "Logic_LevelTranslator:TXB0104PW"),
    ("TXS0108E", "Logic_LevelTranslator:TXS0108EPW"),
    ("ATmega328P-PU", "MCU_Microchip_ATmega:ATmega328P-P"),
    ("ATmega328P-AU", "MCU_Microchip_ATmega:ATmega328P-A"),
    ("ATmega32U4-AU", "MCU_Microchip_ATmega:ATmega32U4-A"),
    ("ATtiny85", "MCU_Microchip_ATtiny:ATtiny85-20P"),
    ("ATtiny13A", "MCU_Microchip_ATtiny:ATtiny13A-P"),
    ("PIC16F628A", "MCU_Microchip_PIC16:PIC16F628A-IP"),
    ("STM32F103C8T6", "MCU_ST_STM32F1:STM32F103C8Tx"),
    ("STM32F030F4P6", "MCU_ST_STM32F0:STM32F030F4Px"),
    ("AT24C02", "Memory_EEPROM:24LC02"),
    ("AT24C32", "Memory_EEPROM:24LC32"),
    ("AT24C256", "Memory_EEPROM:24LC256"),
    ("W25Q32", "Memory_Flash:W25Q32JVSS"),
    ("W25Q64", "Memory_Flash:W25Q32JVSS"),
    ("W25Q128", "Memory_Flash:W25Q128JVS"),
    ("25LC256", "Memory_EEPROM:25LCxxx"),
    ("MAX485", "Interface_UART:MAX485E"),
    ("TJA1051", "Interface_CAN_LIN:TJA1051T"),
    ("MCP2551", "Interface_CAN_LIN:MCP2551-I-P"),
    ("MCP2515", "Interface_CAN_LIN:MCP2515-xSO"),
    ("CP2102N-QFN28", "Interface_USB:CP2102N-Axx-xQFN28"),
    ("PCF8574", "Interface_Expansion:PCF8574T"),
    ("MCP23017", "Interface_Expansion:MCP23017x-x-SP"),
    ("TCA9548A", "Interface_Expansion:TCA9548APWR"),
    ("DS1307", "Timer_RTC:DS1307+"),
    ("DS3231", "Timer_RTC:DS3231M"),
    ("PCF8563", "Timer_RTC:PCF8563T"),
    ("PCA9685", "Driver_LED:PCA9685PW"),
    ("DHT22", "Sensor:AM2302"),
    ("LM35", "Sensor_Temperature:LM35-LP"),
    ("MCP9700_SOT-23", "Sensor_Temperature:MCP9700x-ETT"),
    ("LM75", "Sensor_Temperature:LM75B"),
    ("MAX31855", "Sensor_Temperature:MAX31855KASA"),
    ("SHT3x", "Sensor_Humidity:SHT31-DIS"),
    ("ADXL345", "Sensor_Motion:ADXL343"),
    ("7Segment_CA", "Display_Character:KCSA02-105"),
    ("7Segment_CC", "Display_Character:KCSC02-105"),
    ("7Segment_4Digit_CA", "Display_Character:CA56-12EWA"),
    ("7Segment_4Digit_CC", "Display_Character:CC56-12EWA"),
    ("LCD_1602", "Display_Character:RC1602A"),
    ("Arduino_Nano", "MCU_Module:Arduino_Nano_v3.x"),
    ("WeMos_D1_mini", "RF_Module:WEMOS_D1_mini"),
    ("NRF24L01_Module", "RF:NRF24L01_Breakout"),
];

/// Built-in symbols without a KiCad counterpart, and where their pinout comes from instead.
const UNCHECKED: &[(&str, &str)] = &[
    ("SW_Push_4Pin", "four-pin tactile switch; 1-2 and 3-4 internally linked as described in the symbol"),
    ("MP1584EN", "not in KiCad; MPS MP1584 datasheet SOIC-8E pinout"),
    ("23LC1024", "not in KiCad; Microchip 23LC1024 datasheet, same layout as 25LC SPI memories"),
    ("TJA1050", "not in KiCad; NXP TJA1050 datasheet (pin 5 Vref, pin 8 S)"),
    ("CP2102", "classic CP2102 not in KiCad; Silicon Labs CP2102 datasheet QFN-28"),
    ("TMP36", "KiCad only has the SOIC-8 version; Analog Devices TMP36 TO-92 pinout"),
    ("HC-SR04", "module; 4-pin header as printed on the board"),
    ("OLED_I2C_GND_VCC_SCL_SDA", "module; header order as in the name"),
    ("OLED_I2C_VCC_GND_SCL_SDA", "module; header order as in the name"),
    ("Arduino_Pro_Mini", "board; DIP-style numbering described in the symbol"),
    ("ESP32_DevKitC", "board; DIP-style numbering described in the symbol"),
    ("ESP32_DevKit_V1", "board; DIP-style numbering described in the symbol"),
    ("BluePill_STM32F103C8", "board; DIP-style numbering described in the symbol"),
];

/// Accepted differences in the set of pin numbers, with the reason.
const NUMBER_EXCEPTIONS: &[(&str, &str)] = &[
    ("OpAmp_Single_8Pin", "generic symbol: pins 1, 5 and 8 (offset null or not connected) depend on the part"),
    ("FT232RL", "pads 8 and 24 are not connected; KiCad leaves them out, here they are hidden pins"),
];

/// Symbols drawn as one unit here and as several units in KiCad.
const UNIT_EXCEPTIONS: &[&str] = &["SW_DPDT"];

fn kicad_dir(var: &str, default: &str) -> Option<PathBuf> {
    let dir = std::env::var(var).map(PathBuf::from).unwrap_or_else(|_| PathBuf::from(default));
    dir.is_dir().then_some(dir)
}

/// The KiCad symbol a built-in symbol is compared with.
fn counterpart(name: &str) -> Option<String> {
    if let Some((_, k)) = RENAMED.iter().find(|(n, _)| *n == name) {
        return Some(k.to_string());
    }
    if let Some((lib, _)) = SAME_NAME.iter().find(|(_, names)| names.contains(&name)) {
        return Some(format!("{lib}:{name}"));
    }
    if name.starts_with("Conn_01x") {
        return Some(format!("Connector_Generic:{name}"));
    }
    if name.starts_with("Conn_02x") {
        return Some(format!("Connector_Generic:{name}_Odd_Even"));
    }
    if name.starts_with("Screw_Terminal_01x") {
        return Some(format!("Connector:{name}"));
    }
    if let Some(n) = name.strip_prefix("JST_XH_01x").or_else(|| name.strip_prefix("JST_PH_01x")) {
        return Some(format!("Connector_Generic:Conn_01x{n}"));
    }
    None
}

#[derive(Clone, Debug)]
struct KPin {
    number: String,
    name: String,
    unit: u32,
}

/// Parsed KiCad symbol libraries, loaded on demand.
struct Kicad {
    dir: PathBuf,
    libs: HashMap<String, Sexpr>,
}

impl Kicad {
    fn lib(&mut self, lib: &str) -> &Sexpr {
        if !self.libs.contains_key(lib) {
            let path = self.dir.join(format!("{lib}.kicad_sym"));
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let tree = sexpr::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            self.libs.insert(lib.to_string(), tree);
        }
        &self.libs[lib]
    }

    /// Pins of `Library:Symbol`, following `extends`; de Morgan alternates are skipped.
    fn pins(&mut self, id: &str) -> Option<Vec<KPin>> {
        let (lib, name) = id.split_once(':')?;
        let tree = self.lib(lib);
        let find = |n: &str| tree.children("symbol").find(|s| s.arg_text(0) == Some(n));
        let mut sym = find(name)?;
        while let Some(parent) = sym.child_text("extends") {
            sym = find(parent)?;
        }
        let mut pins = Vec::new();
        for sub in sym.children("symbol") {
            let sub_name = sub.arg_text(0).unwrap_or_default();
            let mut tail = sub_name.rsplit('_');
            let style: u32 = tail.next().and_then(|s| s.parse().ok()).unwrap_or(1);
            let unit: u32 = tail.next().and_then(|s| s.parse().ok()).unwrap_or(0);
            if style > 1 {
                continue;
            }
            for pin in sub.children("pin") {
                pins.push(KPin {
                    number: pin.child_text("number").unwrap_or_default().to_string(),
                    name: pin.child_text("name").unwrap_or_default().to_string(),
                    unit,
                });
            }
        }
        Some(pins)
    }
}

/// Pin name reduced to what matters for a loose comparison.
fn normal(name: &str) -> String {
    name.to_uppercase()
        .replace("~{", "")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '/'))
        .collect()
}

fn loosely_equal(ours: &str, theirs: &str) -> bool {
    let (a, b) = (normal(ours), normal(theirs));
    if a.is_empty() || b.is_empty() || a == b {
        return true;
    }
    let tokens = |s: &str| -> BTreeSet<String> { s.split('/').filter(|t| !t.is_empty()).map(str::to_string).collect() };
    let (ta, tb) = (tokens(&a), tokens(&b));
    if ta.intersection(&tb).next().is_some() {
        return true;
    }
    // A name of three or more characters contained in the other one also counts ("VBUS" in
    // "VBUS_DET"), unless the match would cut a number in two ("PA1" in "PA10").
    contains_whole(&b, &a) || contains_whole(&a, &b)
}

fn contains_whole(hay: &str, needle: &str) -> bool {
    if needle.len() < 3 {
        return false;
    }
    let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
    hay.match_indices(needle).any(|(i, _)| {
        let before = hay[..i].chars().next_back();
        let after = hay[i + needle.len()..].chars().next();
        !(digit(needle.chars().next()) && digit(before)) && !(digit(needle.chars().next_back()) && digit(after))
    })
}

fn is_generic_name(name: &str) -> bool {
    name.is_empty() || name == "~" || name.starts_with("Pin_")
}

#[test]
#[ignore = "needs the KiCad symbol libraries"]
fn pinouts_match_kicad() {
    let Some(dir) = kicad_dir("KICAD_SYMBOL_DIR", "/Applications/KiCad/KiCad.app/Contents/SharedSupport/symbols") else {
        eprintln!("KiCad symbol libraries not found; set KICAD_SYMBOL_DIR");
        return;
    };
    let mut kicad = Kicad { dir, libs: HashMap::new() };
    let all = builtin();
    let mut failures = Vec::new();
    let mut name_differences = Vec::new();
    let (mut compared, mut unchecked) = (0, Vec::new());

    for s in all.iter().filter(|s| !s.power) {
        let Some(id) = counterpart(&s.name) else {
            match UNCHECKED.iter().find(|(n, _)| *n == s.name) {
                Some((_, why)) => unchecked.push(format!("{}: {why}", s.name)),
                None => failures.push(format!("{}: neither mapped to a KiCad symbol nor listed as unchecked", s.name)),
            }
            continue;
        };
        let Some(kpins) = kicad.pins(&id) else {
            failures.push(format!("{}: KiCad symbol {id} not found", s.name));
            continue;
        };
        compared += 1;

        // Pin numbers.
        let ours: BTreeSet<&str> = s.pins.iter().map(|p| p.number.as_str()).collect();
        let theirs: BTreeSet<&str> = kpins.iter().map(|p| p.number.as_str()).collect();
        if ours != theirs {
            let missing: Vec<_> = theirs.difference(&ours).collect();
            let extra: Vec<_> = ours.difference(&theirs).collect();
            let text = format!("{} vs {id}: pins only in KiCad {missing:?}, only here {extra:?}", s.name);
            match NUMBER_EXCEPTIONS.iter().find(|(n, _)| *n == s.name) {
                Some((_, why)) => eprintln!("accepted: {text} ({why})"),
                None => failures.push(text),
            }
        }

        // Units.
        let k_units = kpins.iter().map(|p| p.unit).max().unwrap_or(1).max(1);
        if (s.units > 1 || k_units > 1) && !UNIT_EXCEPTIONS.contains(&s.name.as_str()) {
            if s.units != k_units {
                failures.push(format!("{} vs {id}: {} units here, {k_units} in KiCad", s.name, s.units));
            } else {
                for p in &s.pins {
                    if let Some(k) = kpins.iter().find(|k| k.number == p.number) {
                        if k.unit != p.unit {
                            failures.push(format!("{} vs {id}: pin {} in unit {} here, {} in KiCad", s.name, p.number, p.unit, k.unit));
                        }
                    }
                }
            }
        }

        // Names. A pad may carry several KiCad pins (stacked pins); any of them may match.
        let mut by_number: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for k in &kpins {
            by_number.entry(k.number.as_str()).or_default().push(k.name.as_str());
        }
        for p in &s.pins {
            let Some(names) = by_number.get(p.number.as_str()) else { continue };
            if is_generic_name(&p.name) || names.iter().all(|n| is_generic_name(n)) {
                continue;
            }
            if !names.iter().any(|n| loosely_equal(&p.name, n)) {
                name_differences.push(format!("{} ({id}) pin {}: here \"{}\", KiCad \"{}\"", s.name, p.number, p.name, names.join("\" / \"")));
            }
        }
    }

    eprintln!("compared {compared} symbols with KiCad; {} without a KiCad counterpart:", unchecked.len());
    for u in &unchecked {
        eprintln!("  {u}");
    }

    // Reviewed snapshot of the name differences.
    let snapshot_path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/kicad_name_differences.txt");
    let current = name_differences.join("\n") + "\n";
    if std::env::var("ELECTURA_KICAD_ACCEPT").is_ok() {
        std::fs::write(&snapshot_path, &current).unwrap();
        eprintln!("wrote {} name differences to {}", name_differences.len(), snapshot_path.display());
    } else {
        let accepted = std::fs::read_to_string(&snapshot_path).unwrap_or_default();
        let accepted: BTreeSet<&str> = accepted.lines().collect();
        for d in name_differences.iter().filter(|d| !accepted.contains(d.as_str())) {
            failures.push(format!("unreviewed name difference: {d}"));
        }
        eprintln!("{} pin-name differences, all in the reviewed snapshot", name_differences.len());
    }

    assert!(failures.is_empty(), "{} problems:\n{}", failures.len(), failures.join("\n"));
}

#[test]
#[ignore = "needs the KiCad footprint libraries"]
fn footprints_exist_and_cover_the_pins() {
    let Some(dir) = kicad_dir("KICAD_FOOTPRINT_DIR", "/Applications/KiCad/KiCad.app/Contents/SharedSupport/footprints") else {
        eprintln!("KiCad footprint libraries not found; set KICAD_FOOTPRINT_DIR");
        return;
    };
    let mut failures = Vec::new();
    let mut checked = 0;
    let all: Vec<Symbol> = builtin();
    for s in &all {
        let Some(fp) = s.props.get("footprint") else { continue };
        let Some((lib, name)) = fp.split_once(':') else {
            failures.push(format!("{}: malformed footprint {fp}", s.name));
            continue;
        };
        let path = dir.join(format!("{lib}.pretty")).join(format!("{name}.kicad_mod"));
        let Ok(text) = std::fs::read_to_string(&path) else {
            failures.push(format!("{}: footprint {fp} does not exist", s.name));
            continue;
        };
        let tree = sexpr::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let pads: BTreeSet<&str> = tree.children("pad").filter_map(|p| p.arg_text(0)).filter(|n| !n.is_empty()).collect();
        let pins: BTreeSet<&str> = s.pins.iter().map(|p| p.number.as_str()).collect();
        let no_pad: Vec<_> = pins.difference(&pads).collect();
        let no_pin: Vec<_> = pads.difference(&pins).collect();
        if !no_pad.is_empty() {
            failures.push(format!("{}: pins {no_pad:?} have no pad in {fp} (pads {pads:?})", s.name));
        }
        if !no_pin.is_empty() {
            failures.push(format!("{}: pads {no_pin:?} of {fp} have no pin", s.name));
        }
        checked += 1;
    }
    eprintln!("checked {checked} footprint assignments");
    assert!(failures.is_empty(), "{} problems:\n{}", failures.len(), failures.join("\n"));
}

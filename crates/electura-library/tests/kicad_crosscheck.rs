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
    (
        "MCU_RaspberryPi",
        &[
            "RP2350A",
        ],
    ),
    (
        "MCU_Espressif",
        &[
            "ESP32-C3", "ESP8266EX",
        ],
    ),
    (
        "Regulator_Linear",
        &[
            "AMS1117-2.5", "AMS1117-1.5", "LD1117V33", "LM317_TO-252", "LM317_TO-263", "LT1086-ADJ", "AP2127K-3.3",
            "AP2204K-3.3", "XC6220B331MR", "LD39015M33R", "AP7361C-33E",
        ],
    ),
    (
        "Regulator_Switching",
        &[
            "TPS54302", "TPS562200", "TPS563200", "TPS563201", "TPS565208", "LMR51430", "LM2576S-ADJ",
            "LM2576T-ADJ", "AP3211K", "XL1509-ADJ", "TPS62130", "TPS63000", "TPS63001",
        ],
    ),
    (
        "Regulator_Controller",
        &[
            "TL494", "SG3525",
        ],
    ),
    (
        "Regulator_SwitchedCapacitor",
        &[
            "ICL7660", "LM2776",
        ],
    ),
    (
        "Reference_Voltage",
        &[
            "REF3012", "REF3020", "REF3025", "REF3030", "REF3033", "REF3040",
        ],
    ),
    (
        "Power_Supervisor",
        &[
            "LM809",
        ],
    ),
    (
        "Battery_Management",
        &[
            "TP4057", "MCP73871", "BQ27441-G1",
        ],
    ),
    (
        "Power_Management",
        &[
            "AP2161W", "LM74700", "LM5050-1",
        ],
    ),
    (
        "Power_Protection",
        &[
            "USBLC6-4SC6", "SRV05-4", "PRTR5V0U2X", "SP0503BAHT", "NUP2105L",
        ],
    ),
    (
        "Amplifier_Operational",
        &[
            "LM321", "AD8603", "OPA2134", "OPA1678", "LM4562", "RC4558", "NJM4558", "MC33078", "TL062", "OPA2277",
            "OPA2340", "TLV2372", "TLC272", "TS912", "LMC6482", "MCP602", "MCP6022", "LM2902", "LMV324", "TL064",
            "OPA4134", "TLC274", "LMC6484", "TLV9064", "TSV914", "MCP604", "MC33079", "OPA134", "OP07", "CA3140",
        ],
    ),
    (
        "Comparator",
        &[
            "LMV331", "TL331", "LMV393", "LM2901", "LMV339",
        ],
    ),
    (
        "Amplifier_Instrumentation",
        &[
            "INA128", "INA129", "AD620", "AD623",
        ],
    ),
    (
        "Amplifier_Current",
        &[
            "INA180A1", "INA139", "INA169", "INA181", "LT6106",
        ],
    ),
    (
        "Sensor_Energy",
        &[
            "INA226", "INA228",
        ],
    ),
    (
        "Power_Management",
        &[
            "INA3221",
        ],
    ),
    (
        "Analog_ADC",
        &[
            "MCP3201", "MCP3202", "MCP3002", "MCP3204", "MCP3004",
        ],
    ),
    (
        "Analog_DAC",
        &[
            "MCP4728", "MCP4922", "MCP4802",
        ],
    ),
    (
        "Potentiometer_Digital",
        &[
            "MCP41010",
        ],
    ),
    (
        "Timer",
        &[
            "NE556", "TPL5110", "TPL5111",
        ],
    ),
    (
        "Amplifier_Audio",
        &[
            "TDA2030", "LM1875", "LM3886",
        ],
    ),
    (
        "Audio",
        &[
            "MAX98357A", "PCM5102A",
        ],
    ),
    (
        "Sensor_Audio",
        &[
            "SPH0645LM4H",
        ],
    ),
    (
        "Interface_USB",
        &[
            "CH340E", "CH340K", "CP2104", "FT230XS", "FT231XS", "FT2232HL", "CH224K", "FE1.1s",
        ],
    ),
    (
        "Interface_CAN_LIN",
        &[
            "SN65HVD231", "SN65HVD233", "TCAN332",
        ],
    ),
    (
        "Interface_UART",
        &[
            "MAX3232", "MAX202",
        ],
    ),
    (
        "Isolator",
        &[
            "ISO1540", "ADuM1250",
        ],
    ),
    (
        "Interface_Expansion",
        &[
            "TCA9534", "P82B96",
        ],
    ),
    (
        "Interface_Ethernet",
        &[
            "W5500", "LAN8720A",
        ],
    ),
    (
        "Memory_EEPROM",
        &[
            "24LC04", "24LC16", "24LC64", "24LC128", "24LC512", "28C256",
        ],
    ),
    (
        "Memory_NVRAM",
        &[
            "FM24CL16B",
        ],
    ),
    (
        "Memory_EPROM",
        &[
            "27C256",
        ],
    ),
    (
        "Memory_Flash",
        &[
            "SST39SF040",
        ],
    ),
    (
        "Timer_RTC",
        &[
            "DS3231MZ", "BQ32000", "RV-3028-C7",
        ],
    ),
    (
        "Driver_Motor",
        &[
            "DRV8837",
        ],
    ),
    (
        "Driver_FET",
        &[
            "IR2104", "IR2101", "IR2184", "IR2110", "HIP4081A", "MCP1416", "HCPL-3120", "TLP250",
        ],
    ),
    (
        "Transistor_Array",
        &[
            "ULN2004A", "TBD62783A",
        ],
    ),
    (
        "Driver_LED",
        &[
            "TLC5940NT", "TLC5940PWP", "TLC5916", "WS2811",
        ],
    ),
    (
        "LED",
        &[
            "SK6812", "SK6812MINI", "WS2812B-2020", "APA102",
        ],
    ),
    (
        "Isolator",
        &[
            "6N136", "6N138", "6N139", "H11L1", "TLP291", "LTV-357T", "LTV-827", "LTV-847", "4N25",
        ],
    ),
    (
        "Transistor_BJT",
        &[
            "BC546", "BC548", "BC549", "BC550", "BC556", "BC558", "BC559", "BC560", "BC517", "BC516", "2SC1815",
            "2SA1015", "MPSA42", "MPSA92", "BC846", "BC848", "BC849", "BC856", "BC858", "MMBTA42", "MMBTA92",
            "MMBTA06", "MMBTA56", "BCP56", "BCP53", "BD135", "BD136", "TIP125", "TIP3055",
            "TIP2955", "BC847BS", "BC857BS", "MMDT3904", "MMDT3906", "DTC114E", "DTC143Z", "DTC123J", "DTA114E",
            "DTA143Z",
        ],
    ),
    (
        "Transistor_FET",
        &[
            "IRLML6244", "IRLML0030", "IRLML2060", "IRLML6401", "DMG2301L", "DMG2302U", "DMG3404L", "FDN340P",
            "IRLZ34N", "IRF740", "FQP27P06", "IRF7404", "FDS9926A",
        ],
    ),
    (
        "Triac_Thyristor",
        &[
            "BT136-600", "BT139-600", "BTA16-600B", "Z0103MN", "BT169D", "TIC106",
        ],
    ),
    (
        "Diode",
        &[
            "1N4002", "1N5408", "1N5818", "1N5822", "1N5711", "BAT85", "BAT43", "1N4148WS", "1N4148WT", "LL4148",
            "US1M", "SS12", "SS16", "SS24", "SS26", "MBRS340", "MBR0520", "MBR0540", "PMEG4010EJ", "1N47xxA",
            "MM3Zxx", "SMAJ5.0A", "SMAJ12A", "SMAJ24A", "SMAJ33A", "1.5KExxA", "PESD5V0S1UL", "SMAJ5.0CA",
            "SMAJ12CA", "SMAJ24CA", "ESD9B5.0ST5G", "DB3", "BAS21", "BAV70", "BAS40-04",
        ],
    ),
    (
        "Diode_Bridge",
        &[
            "DF10M", "ABS10", "GBU4M",
        ],
    ),
    (
        "74xx",
        &[
            "74HC238", "74HC193", "74HC240", "74HC273", "74HC373", "74HC374", "74HC123", "74HC688", "74LS06",
            "74LS07",
        ],
    ),
    (
        "74xGxx",
        &[
            "74LVC1G79", "74LVC1G3157", "74LVC1G66", "74LVC1G02", "74LVC1G126", "74LVC1G06", "74LVC1G07",
            "74LVC1G17", "74LVC1G34", "74LVC2G04", "74LVC2G07", "74LVC2G14", "74LVC2G17", "74LVC2G34",
        ],
    ),
    (
        "Sensor_Humidity",
        &[
            "SHT4x", "SHTC3", "HDC1080",
        ],
    ),
    (
        "Sensor",
        &[
            "BME680", "APDS-9960", "MAX30102",
        ],
    ),
    (
        "Sensor_Pressure",
        &[
            "LPS22HB",
        ],
    ),
    (
        "Sensor_Gas",
        &[
            "CCS811",
        ],
    ),
    (
        "Sensor_Temperature",
        &[
            "DS18B20Z", "MAX31856",
        ],
    ),
    (
        "Sensor_Motion",
        &[
            "LSM6DS3", "LIS3DH", "BMI160", "MPU-9250", "ICM-20948", "BNO055",
        ],
    ),
    (
        "Sensor_Magnetic",
        &[
            "LIS3MDL",
        ],
    ),
    (
        "RF_Module",
        &[
            "ESP32-WROOM-32E", "ESP32-S3-MINI-1", "ESP32-C6-MINI-1", "RFM69HCW",
        ],
    ),
    (
        "RF",
        &[
            "nRF24L01P",
        ],
    ),
    (
        "RF_GPS",
        &[
            "NEO-M8N",
        ],
    ),
    (
        "Connector",
        &[
            "USB_C_Receptacle_PowerOnly_6P", "USB_C_Plug_USB2.0", "USB3_A", "HDMI_A", "SIM_Card",
            "Conn_ARM_JTAG_SWD_20", "Conn_ST_STDC14",
        ],
    ),
    (
        "Connector_Audio",
        &[
            "AudioJack2", "AudioJack4",
        ],
    ),
    (
        "Relay",
        &[
            "G5LE-1", "G6S-2",
        ],
    ),
    (
        "Device",
        &[
            "RotaryEncoder",
        ],
    ),
    (
        "Switch",
        &[
            "SW_Reed", "SW_DIP_x01", "SW_DIP_x03", "SW_DIP_x05", "SW_DIP_x10",
        ],
    ),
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
    ("STM32F030K6T6", "MCU_ST_STM32F0:STM32F030K6Tx"),
    ("STM32F030C8T6", "MCU_ST_STM32F0:STM32F030C8Tx"),
    ("STM32F042F6P6", "MCU_ST_STM32F0:STM32F042F6Px"),
    ("STM32F042K6T6", "MCU_ST_STM32F0:STM32F042K6Tx"),
    ("STM32F072CBT6", "MCU_ST_STM32F0:STM32F072CBTx"),
    ("STM32F072RBT6", "MCU_ST_STM32F0:STM32F072RBTx"),
    ("STM32F103CBT6", "MCU_ST_STM32F1:STM32F103CBTx"),
    ("STM32F103RBT6", "MCU_ST_STM32F1:STM32F103RBTx"),
    ("STM32F103RCT6", "MCU_ST_STM32F1:STM32F103RCTx"),
    ("STM32F103VET6", "MCU_ST_STM32F1:STM32F103VETx"),
    ("STM32F303K8T6", "MCU_ST_STM32F3:STM32F303K8Tx"),
    ("STM32F303CCT6", "MCU_ST_STM32F3:STM32F303CCTx"),
    ("STM32F401CCU6", "MCU_ST_STM32F4:STM32F401CCUx"),
    ("STM32F411CEU6", "MCU_ST_STM32F4:STM32F411CEUx"),
    ("STM32F401RET6", "MCU_ST_STM32F4:STM32F401RETx"),
    ("STM32F411RET6", "MCU_ST_STM32F4:STM32F411RETx"),
    ("STM32F446RET6", "MCU_ST_STM32F4:STM32F446RETx"),
    ("STM32F405RGT6", "MCU_ST_STM32F4:STM32F405RGTx"),
    ("STM32F407VGT6", "MCU_ST_STM32F4:STM32F407VGTx"),
    ("STM32H743VIT6", "MCU_ST_STM32H7:STM32H743VITx"),
    ("STM32G030F6P6", "MCU_ST_STM32G0:STM32G030F6Px"),
    ("STM32G031F8P6", "MCU_ST_STM32G0:STM32G031F8Px"),
    ("STM32G030K8T6", "MCU_ST_STM32G0:STM32G030K8Tx"),
    ("STM32G031K8T6", "MCU_ST_STM32G0:STM32G031K8Tx"),
    ("STM32G0B1KBT6", "MCU_ST_STM32G0:STM32G0B1KBTx"),
    ("STM32G030C8T6", "MCU_ST_STM32G0:STM32G030C8Tx"),
    ("STM32G0B1CBT6", "MCU_ST_STM32G0:STM32G0B1CBTx"),
    ("STM32G431KBT6", "MCU_ST_STM32G4:STM32G431KBTx"),
    ("STM32G431CBT6", "MCU_ST_STM32G4:STM32G431CBTx"),
    ("STM32G431RBT6", "MCU_ST_STM32G4:STM32G431RBTx"),
    ("STM32G474RET6", "MCU_ST_STM32G4:STM32G474RETx"),
    ("STM32L031F6P6", "MCU_ST_STM32L0:STM32L031F6Px"),
    ("STM32L031K6T6", "MCU_ST_STM32L0:STM32L031K6Tx"),
    ("STM32L432KCU6", "MCU_ST_STM32L4:STM32L432KCUx"),
    ("STM32L476RGT6", "MCU_ST_STM32L4:STM32L476RGTx"),
    ("ATmega328P-MU", "MCU_Microchip_ATmega:ATmega328P-M"),
    ("ATmega8A-PU", "MCU_Microchip_ATmega:ATmega8A-P"),
    ("ATmega1284P-PU", "MCU_Microchip_ATmega:ATmega1284P-P"),
    ("ATmega1284P-AU", "MCU_Microchip_ATmega:ATmega1284P-A"),
    ("ATmega2560-16AU", "MCU_Microchip_ATmega:ATmega2560-16A"),
    ("ATmega4809-AU", "MCU_Microchip_ATmega:ATmega4809-A"),
    ("ATtiny84A-SSU", "MCU_Microchip_ATtiny:ATtiny84A-SS"),
    ("ATtiny84A-PU", "MCU_Microchip_ATtiny:ATtiny84A-P"),
    ("ATtiny2313A-PU", "MCU_Microchip_ATtiny:ATtiny2313A-P"),
    ("ATtiny2313A-SU", "MCU_Microchip_ATtiny:ATtiny2313A-S"),
    ("ATtiny202-SSN", "MCU_Microchip_ATtiny:ATtiny202-SS"),
    ("ATtiny402-SSN", "MCU_Microchip_ATtiny:ATtiny402-SS"),
    ("ATtiny412-SSN", "MCU_Microchip_ATtiny:ATtiny412-SS"),
    ("ATtiny1614-SSN", "MCU_Microchip_ATtiny:ATtiny1614-SS"),
    ("ATtiny1616-SN", "MCU_Microchip_ATtiny:ATtiny1616-S"),
    ("ATtiny3216-SN", "MCU_Microchip_ATtiny:ATtiny3216-S"),
    ("ATtiny3217-MN", "MCU_Microchip_ATtiny:ATtiny3217-M"),
    ("PIC12F675-SN", "MCU_Microchip_PIC12:PIC12F675-xSN"),
    ("PIC12F675-P", "MCU_Microchip_PIC12:PIC12F675-xP"),
    ("PIC12F1840-SN", "MCU_Microchip_PIC12:PIC12F1840-xSN"),
    ("PIC16F84A-P", "MCU_Microchip_PIC16:PIC16F84A-XXP"),
    ("PIC16F877A-P", "MCU_Microchip_PIC16:PIC16F877A-IP"),
    ("PIC16F887-P", "MCU_Microchip_PIC16:PIC16F887-IP"),
    ("PIC16F886-SP", "MCU_Microchip_PIC16:PIC16F886-IP"),
    ("PIC16F1455-SL", "MCU_Microchip_PIC16:PIC16F1455-ISL"),
    ("PIC18F2550-SP", "MCU_Microchip_PIC18:PIC18F2550-ISP"),
    ("PIC18F4550-P", "MCU_Microchip_PIC18:PIC18F4550-IP"),
    ("MSP430G2553-N20", "MCU_Texas_MSP430:MSP430G2553IN20"),
    ("STM8S003F3P6", "MCU_ST_STM8:STM8S003F3P"),
    ("CH32V003F4P6", "MCU_WCH_RiscV:CH32V003FxPx"),
    ("CH32V003F4U6", "MCU_WCH_RiscV:CH32V003FxUx"),
    ("CH32V003A4M6", "MCU_WCH_RiscV:CH32V003AxMx"),
    ("CH32V003J4M6", "MCU_WCH_RiscV:CH32V003JxMx"),
    ("CH32V203C8T6", "MCU_WCH_RiscV:CH32V203CxTx"),
    ("ATSAMD11C14A-SSU", "MCU_Microchip_SAMD:ATSAMD11C14A-SS"),
    ("ATSAMD21E18A-AU", "MCU_Microchip_SAMD:ATSAMD21E18A-A"),
    ("ATSAMD21G18A-AU", "MCU_Microchip_SAMD:ATSAMD21G18A-A"),
    ("nRF52832-QFAA", "MCU_Nordic:nRF52832-QFxx"),
    ("LM7806", "Regulator_Linear:LM7806_TO220"),
    ("LM7808", "Regulator_Linear:LM7808_TO220"),
    ("LM7824", "Regulator_Linear:LM7824_TO220"),
    ("LM78M05_TO-252", "Regulator_Linear:LM78M05_TO252"),
    ("78L05_SOT-89", "Regulator_Linear:L78L05_SOT89"),
    ("78L05_SOIC-8", "Regulator_Linear:L78L05_SO8"),
    ("LM7909", "Regulator_Linear:LM7909_TO220"),
    ("LM7915", "Regulator_Linear:LM7915_TO220"),
    ("79L05_TO-92", "Regulator_Linear:LM79L05_TO92"),
    ("NCP1117-3.3_TO-252", "Regulator_Linear:NCP1117-3.3_TO252"),
    ("NCP1117-5.0_TO-252", "Regulator_Linear:NCP1117-5.0_TO252"),
    ("LP2950-3.3", "Regulator_Linear:LP2950-3.3_TO92"),
    ("LP2950-5.0", "Regulator_Linear:LP2950-5.0_TO92"),
    ("HT7333-A", "Regulator_Linear:HT75xx-1-SOT89"),
    ("HT7533-1", "Regulator_Linear:HT75xx-1-SOT89"),
    ("HT7550-1", "Regulator_Linear:HT75xx-1-SOT89"),
    ("MCP1702_TO-92", "Regulator_Linear:MCP1700x-330xxTO"),
    ("MCP1703A_SOT-23", "Regulator_Linear:MCP1703Ax-330xxTT"),
    ("LM317L_TO-92", "Regulator_Linear:LM317L_TO92"),
    ("LM337_TO-220", "Regulator_Linear:LM337_TO220"),
    ("LM337_SOT-223", "Regulator_Linear:LM337_SOT223"),
    ("LP5907-3.3", "Regulator_Linear:LP5907MFX-3.3"),
    ("MIC5504-3.3", "Regulator_Linear:MIC5504-3.3YM5"),
    ("MIC5219-3.3", "Regulator_Linear:MIC5219-3.3YM5"),
    ("SPX3819M5-3.3", "Regulator_Linear:SPX3819M5-L-3-3"),
    ("TLV70233", "Regulator_Linear:TLV70233_SOT23-5"),
    ("TLV70033", "Regulator_Linear:TLV70033_SOT23-5"),
    ("TLV75533P", "Regulator_Linear:TLV75533PDBV"),
    ("TLV75733P", "Regulator_Linear:TLV75733PDBV"),
    ("TPS7A2033P", "Regulator_Linear:TPS7A20xxxDBV"),
    ("TPS73633", "Regulator_Linear:TPS73633DBV"),
    ("LP2951-3.3", "Regulator_Linear:LP2951-3.3_SOIC"),
    ("TPS7A4701", "Regulator_Linear:TPS7A4701xRGW"),
    ("LT3042", "Regulator_Linear:LT3042xMSE"),
    ("TPS54202", "Regulator_Switching:TPS54202DDC"),
    ("TPS562201", "Regulator_Switching:TPS562200"),
    ("AP63203", "Regulator_Switching:AP63203WU"),
    ("AP63205", "Regulator_Switching:AP63205WU"),
    ("AP63200", "Regulator_Switching:AP63200WU"),
    ("LM2576S-5.0", "Regulator_Switching:LM2576S-5"),
    ("LM2576T-5.0", "Regulator_Switching:LM2576T-5"),
    ("LM2575S-5.0", "Regulator_Switching:LM2575-5.0BU"),
    ("TPS5450", "Regulator_Switching:TPS5430DDA"),
    ("TPS54360", "Regulator_Switching:TPS54360DDA"),
    ("TPS54560", "Regulator_Switching:TPS54560BDDA"),
    ("LMR33630", "Regulator_Switching:LMR33630ADDA"),
    ("LMR16006", "Regulator_Switching:LMR16006YQ"),
    ("MCP16301", "Regulator_Switching:MCP16301x-xCH"),
    ("TLV62565", "Regulator_Switching:TLV62565DBVx"),
    ("TPS62203", "Regulator_Switching:TPS62203DBV"),
    ("TPS62160", "Regulator_Switching:TPS62160DSG"),
    ("LM5017", "Regulator_Switching:LM5017MR"),
    ("TPS61040", "Regulator_Switching:TPS61040DBV"),
    ("TPS61200", "Regulator_Switching:TPS61200DRC"),
    ("MCP1640", "Regulator_Switching:MCP1640x-xCHY"),
    ("UC3842", "Regulator_Controller:UC3842_DIP8"),
    ("UC3843", "Regulator_Controller:UC3843_SOIC8"),
    ("VIPer22A", "Regulator_Switching:VIPer22ADIP-E"),
    ("TPS60403", "Regulator_SwitchedCapacitor:TPS60403DBV"),
    ("MCP1525", "Reference_Voltage:MCP1525-TT"),
    ("MCP1541", "Reference_Voltage:MCP1541-TT"),
    ("LM4040-2.5", "Reference_Voltage:LM4040DBZ-2.5"),
    ("LM4040-4.1", "Reference_Voltage:LM4040DBZ-4.1"),
    ("LM4040-5.0", "Reference_Voltage:LM4040DBZ-5"),
    ("REF5025", "Reference_Voltage:REF5025AD"),
    ("TLE2426", "Reference_Voltage:TLE2426xLP"),
    ("MAX809", "Power_Supervisor:LM809"),
    ("APX803", "Power_Supervisor:LM809"),
    ("TPS3839", "Power_Supervisor:TPS3839DBZ"),
    ("MCP130", "Power_Supervisor:MCP130-xxxxTT"),
    ("MAX811", "Power_Supervisor:MAX811TEUS-T"),
    ("TPS3823", "Power_Supervisor:TPS3823-xxDBV"),
    ("TPS3808", "Power_Supervisor:TPS3808DBV"),
    ("MCP73832", "Battery_Management:MCP73832-2-OT"),
    ("TP4054", "Battery_Management:LTC4054ES5-4.2"),
    ("LTC4054-4.2", "Battery_Management:LTC4054ES5-4.2"),
    ("BQ24072", "Battery_Management:BQ24072RGT"),
    ("TPS22917", "Power_Management:TPS22917DBV"),
    ("TPS22918", "Power_Management:TPS22917DBV"),
    ("TPS22810", "Power_Management:TPS22810DBV"),
    ("TPS2051C", "Power_Management:TPS2051CDBV"),
    ("TPS2592", "Power_Management:TPS2592xx"),
    ("LM66100", "Power_Management:LM66100DCK"),
    ("LTC4412", "Power_Management:LTC4412xS6"),
    ("MAX40200", "Analog_Switch:MAX40200AUK"),
    ("SM712", "Diode:SM712_SOT23"),
    ("TPD4E05U06", "Power_Protection:TPD4E05U06DQA"),
    ("TLV9001", "Amplifier_Operational:TLV9001IDCK"),
    ("TLV9061", "Amplifier_Operational:TLV9061xDBV"),
    ("TLV2371", "Amplifier_Operational:TLV2371DBV"),
    ("MCP601", "Amplifier_Operational:MCP601-xOT"),
    ("MCP6401", "Amplifier_Operational:MCP6401T-xOT"),
    ("MCP6L01", "Amplifier_Operational:MCP6L01x-xOT"),
    ("TSV911", "Amplifier_Operational:TSV911xxLx"),
    ("OPA333", "Amplifier_Operational:OPA333xxDBV"),
    ("OPA188", "Amplifier_Operational:OPA188xxDBV"),
    ("OPA340", "Amplifier_Operational:OPA340NA"),
    ("OPA365", "Amplifier_Operational:OPA365xxDBV"),
    ("OPA2604", "Amplifier_Operational:OPA2604AP"),
    ("OPA1612", "Amplifier_Operational:OPA1612AxD"),
    ("LM833", "Amplifier_Operational:Opamp_Dual"),
    ("OPA2333", "Amplifier_Operational:OPA2333xxD"),
    ("OPA2376", "Amplifier_Operational:OPA2376xxD"),
    ("TLV9002", "Amplifier_Operational:TLV9062xD"),
    ("TLV9062", "Amplifier_Operational:TLV9062xD"),
    ("TSV912", "Amplifier_Operational:TSV912IDT"),
    ("AD8606", "Amplifier_Operational:AD8606ARZ"),
    ("OPA4340", "Amplifier_Operational:OPA4340UA"),
    ("OP27", "Amplifier_Operational:OP07"),
    ("MCP6561", "Comparator:MCP6561-OT"),
    ("TLV7031", "Comparator:TLV7031DBV"),
    ("INA333", "Amplifier_Instrumentation:INA333xxDGK"),
    ("INA821", "Amplifier_Instrumentation:INA821xD"),
    ("INA199", "Amplifier_Current:INA199xxDCK"),
    ("INA240", "Amplifier_Current:INA240A1D"),
    ("MAX4080", "Amplifier_Current:MAX4080F"),
    ("ACS723", "Sensor_Current:ACS723xLCTR-05AB"),
    ("MCP3421", "Analog_ADC:MCP3421A0T-ECH"),
    ("MCP3424", "Analog_ADC:MCP3424x-xSL"),
    ("ADS1015", "Analog_ADC:ADS1015IDGS"),
    ("ADS1118", "Analog_ADC:ADS1118IDGS"),
    ("ADS1220", "Analog_ADC:ADS1220xPW"),
    ("ADS1232", "Analog_ADC:ADS1232IPW"),
    ("MCP4131", "Potentiometer_Digital:MCP4131-xxxx-P"),
    ("LMC555", "Timer:LMC555xM"),
    ("TLC555", "Timer:TLC555xD"),
    ("ICM7555", "Timer:ICM7555xB"),
    ("Si5351A", "Oscillator:Si5351A-B-GT"),
    ("AD9833", "Interface:AD9833xRM"),
    ("TS5A3159", "Analog_Switch:TS5A3159DBV"),
    ("PAM8403", "Amplifier_Audio:PAM8403D"),
    ("PAM8302A", "Amplifier_Audio:PAM8302AAD"),
    ("MCP2221A", "Interface_USB:MCP2221AxSL"),
    ("FUSB302B", "Interface_USB:FUSB302BMPX"),
    ("STUSB4500", "Interface_USB:STUSB4500QTR"),
    ("USB2514B", "Interface_USB:USB2514B_Bi"),
    ("MCP2561", "Interface_CAN_LIN:MCP2561-E-SN"),
    ("MCP2562", "Interface_CAN_LIN:MCP2562-E-SN"),
    ("TJA1042", "Interface_CAN_LIN:TJA1042T"),
    ("TJA1042-3", "Interface_CAN_LIN:TJA1042T-3"),
    ("TCAN1042V", "Interface_CAN_LIN:TJA1042T-3"),
    ("MCP2518FD", "Interface_CAN_LIN:MCP2517FD-xSL"),
    ("TJA1021", "Interface_CAN_LIN:TJA1021xT"),
    ("SP3232E", "Interface_UART:MAX3232"),
    ("SP3485", "Interface_UART:SP3485EN"),
    ("ST485", "Interface_UART:ST485E"),
    ("SN75176", "Interface_UART:SN75176AD"),
    ("THVD1450", "Interface_UART:THVD1450D"),
    ("MAX490", "Interface_UART:MAX490E"),
    ("MAX3490", "Interface_UART:MAX3490xSA"),
    ("ISO7721", "Isolator:ISO7721D"),
    ("ISO7720", "Isolator:ISO7720D"),
    ("ADuM1201", "Isolator:ADuM1201AR"),
    ("ADuM1401", "Isolator:ADuM1401xRW"),
    ("ISO3082", "Interface_UART:ISO3082DW"),
    ("ISO1050", "Interface_CAN_LIN:ISO1050DUB"),
    ("PCA9555", "Interface_Expansion:PCA9555PW"),
    ("TCA9555", "Interface_Expansion:TCA9555PWR"),
    ("TCA9535", "Interface_Expansion:TCA9535PWR"),
    ("PCF8575", "Interface_Expansion:PCF8575DBR"),
    ("MCP23008", "Interface_Expansion:MCP23008-xP"),
    ("MCP23S17", "Interface_Expansion:MCP23S17x-x-SO"),
    ("TCA6408A", "Interface_Expansion:TCA6408APW"),
    ("PCA9536", "Interface_Expansion:PCA9536D"),
    ("TCA9546A", "Interface_Expansion:TCA9546APW"),
    ("ATECC608", "Security:ATECC608A-SSHDA"),
    ("ENC28J60", "Interface_Ethernet:ENC28J60x-SO"),
    ("TXS0102", "Logic_LevelTranslator:TXS0102DCU"),
    ("TXB0102", "Logic_LevelTranslator:TXB0102DCU"),
    ("TXB0101", "Logic_LevelTranslator:TXB0101DBV"),
    ("TXS0104E", "Logic_LevelTranslator:TXS0104ED"),
    ("TXB0108", "Logic_LevelTranslator:TXB0108PW"),
    ("74LVC1T45", "Logic_LevelTranslator:SN74LVC1T45DBV"),
    ("74LVC2T45", "Logic_LevelTranslator:SN74LVC2T45DCUR"),
    ("74LVC8T245", "Logic_LevelTranslator:SN74LVC8T245"),
    ("74AVC4T245", "Logic_LevelTranslator:SN74AVC4T245PW"),
    ("SN74LV1T34", "Logic_LevelTranslator:SN74LV1T34DBV"),
    ("PCA9306", "Interface:PCA9306DC"),
    ("TCA9517", "Logic_LevelTranslator:TCA9517D"),
    ("W25Q16", "Memory_Flash:W25Q16JVSS"),
    ("AT25SF041", "Memory_Flash:AT25SF041B-SSHD-X"),
    ("AT25SF081", "Memory_Flash:AT25SF081-SSHD-X"),
    ("APS6404L", "Memory_RAM:APS6404L-3SQRx-SN"),
    ("24AA02E48", "Memory_EEPROM:24AA02E-OT"),
    ("62256", "Memory_RAM:HM62256BLP"),
    ("AS6C4008", "Memory_RAM:AS6C4008-55PCN"),
    ("DS1302", "Timer_RTC:DS1302Z+"),
    ("MCP7940N", "Timer_RTC:MCP7940N-xSN"),
    ("PCF8523", "Timer_RTC:PCF8523T"),
    ("DRV8871", "Driver_Motor:DRV8871DDA"),
    ("DRV8870", "Driver_Motor:DRV8870DDA"),
    ("A4950", "Driver_Motor:A4950E"),
    ("SN754410", "Driver_Motor:SN754410NE"),
    ("TMC2209", "Driver_Motor:TMC2209-LA"),
    ("TMC2208", "Driver_Motor:TMC2208-LA"),
    ("DRV8825_Module", "Driver_Motor:Pololu_Breakout_DRV8825"),
    ("DRV2605L", "Driver:DRV2605LDGS"),
    ("LM5109B", "Driver_FET:LM5109BMA"),
    ("UCC27524", "Driver_FET:UCC27524D"),
    ("TC4427", "Driver_FET:TC4427xOA"),
    ("TC4420", "Driver_FET:TC4422"),
    ("UCC27511A", "Driver_FET:UCC27511ADBV"),
    ("TLC5947", "Driver_LED:TLC5947DAP"),
    ("STP16CP05", "Driver_LED:STP16CP05M"),
    ("AL8860", "Driver_LED:AL8860WT"),
    ("CNY17", "Isolator:CNY17-1"),
    ("MOC3023", "Relay_SolidState:MOC3023M"),
    ("MOC3041", "Relay_SolidState:MOC3041M"),
    ("MOC3063", "Relay_SolidState:MOC3063M"),
    ("MMBT5551", "Transistor_BJT:MMBT5551L"),
    ("Si2301", "Transistor_FET:TSM2301ACX"),
    ("Si2302", "Transistor_FET:TSM2302CX"),
    ("AO3402", "Transistor_FET:AO3400A"),
    ("AO3407A", "Transistor_FET:AO3401A"),
    ("IRLML2502", "Transistor_FET:IRLML6244"),
    ("IRFZ44N", "Transistor_FET:IRLZ44N"),
    ("IRF520N", "Transistor_FET:IRF540N"),
    ("IRF640N", "Transistor_FET:IRF540N"),
    ("IRF840", "Transistor_FET:IRF840A"),
    ("FQP30N06L", "Transistor_FET:IRLZ44N"),
    ("IRFP4668", "Transistor_FET:IRFP4668PbF"),
    ("AOD4184A", "Transistor_FET:Q_NMOS_GDS"),
    ("IRLR7843", "Transistor_FET:Q_NMOS_GDS"),
    ("IRFR5305", "Transistor_FET:Q_PMOS_GDS"),
    ("IRF8721", "Transistor_FET:IRF8721PBF-1"),
    ("AO4407A", "Transistor_FET:IRF7404"),
    ("IRF7343", "Transistor_FET:IRF7343PBF"),
    ("AO4606", "Transistor_FET:IRF7343PBF"),
    ("UF4007", "Diode:1N4007"),
    ("S1M", "Diode:US1M"),
    ("SS54", "Diode:SS34"),
    ("B5819W", "Diode:MBR0540"),
    ("BZX55Cxx", "Diode:1N47xxA"),
    ("BZT52Cxx", "Diode:BZT52Bxx"),
    ("SMBJ5.0A", "Diode:SM6T15A"),
    ("SMBJ12A", "Diode:SM6T15A"),
    ("SMBJ24A", "Diode:SM6T15A"),
    ("BAS16", "Diode:BAS21"),
    ("BAT54", "Diode:BAS21"),
    ("KBPC3510", "Diode_Bridge:KBPC3510W"),
    ("BAW56", "Diode:BAT54A"),
    ("74HC139", "74xx:74LS139"),
    ("74HC151", "74xx:74LS151"),
    ("74HC153", "74xx:74LS153"),
    ("74HC157", "74xx:74LS157"),
    ("74HC174", "74xx:74LS174"),
    ("74HC175", "74xx:74LS175"),
    ("74HC541", "74xx:74HCT541"),
    ("74HC259", "74xx:74LS259"),
    ("74HC574", "74xx:74HCT574"),
    ("74HC393", "74xx:74LS393"),
    ("74HC4052", "4xxx:4052"),
    ("74HC4053", "4xxx:4053"),
    ("74HC4067", "74xx:CD74HC4067M"),
    ("CD4021", "4xxx:4021"),
    ("CD4046", "4xxx:4046"),
    ("CD4094", "4xxx:HEF4094B"),
    ("CD4518", "4xxx:4518"),
    ("CD4520", "4xxx:4520"),
    ("CD4538", "4xxx:4538"),
    ("74HC10", "74xx:74LS10"),
    ("74HC11", "74xx:74LS11"),
    ("74HC27", "74xx:74LS27"),
    ("74HC132", "74xx:74LS132"),
    ("CD40106", "4xxx:40106"),
    ("CD4049", "4xxx:4049"),
    ("CD4050", "4xxx:4050"),
    ("74LVC1G74", "74xGxx:74LVC2G74"),
    ("Si7021", "Sensor_Humidity:Si7021-A20"),
    ("MS5611", "Sensor_Pressure:MS5611-01BA"),
    ("TMP102", "Sensor_Temperature:TMP102xxDRL"),
    ("TMP117", "Sensor_Temperature:TMP117xxDRV"),
    ("MCP9808", "Sensor_Temperature:MCP9808_MSOP"),
    ("MAX31865", "Sensor_Temperature:MAX31865xAP"),
    ("A1101", "Sensor_Magnetic:A1101xLH"),
    ("A3144", "Sensor_Magnetic:A1101xUA"),
    ("A1302", "Sensor_Magnetic:A1302xLH"),
    ("DRV5055", "Sensor_Magnetic:DRV5055A1xDBZxQ1"),
    ("VL53L0X", "Sensor_Distance:VL53L0CXV0DH1"),
    ("VL53L1X", "Sensor_Distance:VL53L1CXV0FY1"),
    ("TSL2591", "Sensor_Optical:TSL25911FN"),
    ("LTR-303ALS", "Sensor_Optical:LTR-303ALS-01"),
    ("MPR121", "Sensor_Touch:MPR121QR2"),
    ("AT42QT1010", "Sensor_Touch:AT42QT1010-TSHR"),
    ("RFM95W", "RF_Module:RFM95W-868S2"),
    ("Ra-02", "RF_Module:Ai-Thinker-Ra-02"),
    ("Adafruit_Feather", "MCU_Module:Adafruit_Feather_Generic"),
    ("DA15_Male", "Connector:DA15_Pins"),
    ("DA15_Female", "Connector:DA15_Socket"),
    ("DB25_Male", "Connector:DB25_Pins"),
    ("DB25_Female", "Connector:DB25_Socket"),
    ("RJ11_6P4C", "Connector:6P4C"),
    ("RJ12_6P6C", "Connector:6P6C"),
    ("Conn_SMA", "Connector:Conn_Coaxial"),
    ("Conn_U.FL", "Connector:Conn_Coaxial"),
    ("Conn_SWD_TagConnect_TC2030", "Connector:Conn_ARM_SWD_TagConnect_TC2030"),
    ("AVR_ISP_10", "Connector:AVR-ISP-10"),
    ("AVR_UPDI_6", "Connector:AVR-UPDI-6"),
    ("PIC_ICSP_6", "Connector:Conn_PIC_ICSP_ICD"),
    ("Qwiic", "Connector_Generic_MountingPin:Conn_01x04_MountingPin"),
    ("ATX_24", "Connector:ATX-24"),
    ("RJ45_HR911105A", "Connector:RJ45_Hanrun_HR911105A_Horizontal"),
    ("Micro_SD_Card_Det", "Connector:Micro_SD_Card_Det1"),
    ("M.2_Socket_M", "Connector:Bus_M.2_Socket_M"),
    ("G6K-2", "Relay:Relay_DPDT"),
    ("Oscillator_SMD", "Oscillator:ASE-xxxMHz"),
    ("Oscillator_DIP14", "Oscillator:CXO_DIP14"),
    ("Oscillator_DIP8", "Oscillator:CXO_DIP8"),
    ("JST_GH_01x02", "Connector_Generic_MountingPin:Conn_01x02_MountingPin"),
    ("JST_SH_01x02", "Connector_Generic_MountingPin:Conn_01x02_MountingPin"),
    ("JST_GH_01x03", "Connector_Generic_MountingPin:Conn_01x03_MountingPin"),
    ("JST_SH_01x03", "Connector_Generic_MountingPin:Conn_01x03_MountingPin"),
    ("JST_GH_01x04", "Connector_Generic_MountingPin:Conn_01x04_MountingPin"),
    ("JST_SH_01x04", "Connector_Generic_MountingPin:Conn_01x04_MountingPin"),
    ("JST_GH_01x05", "Connector_Generic_MountingPin:Conn_01x05_MountingPin"),
    ("JST_SH_01x05", "Connector_Generic_MountingPin:Conn_01x05_MountingPin"),
    ("JST_GH_01x06", "Connector_Generic_MountingPin:Conn_01x06_MountingPin"),
    ("JST_SH_01x06", "Connector_Generic_MountingPin:Conn_01x06_MountingPin"),
    ("JST_GH_01x07", "Connector_Generic_MountingPin:Conn_01x07_MountingPin"),
    ("JST_SH_01x07", "Connector_Generic_MountingPin:Conn_01x07_MountingPin"),
    ("JST_GH_01x08", "Connector_Generic_MountingPin:Conn_01x08_MountingPin"),
    ("JST_SH_01x08", "Connector_Generic_MountingPin:Conn_01x08_MountingPin"),
    ("Molex_KK_01x02", "Connector_Generic:Conn_01x02"),
    ("Molex_PicoBlade_01x02", "Connector_Generic:Conn_01x02"),
    ("Molex_KK_01x03", "Connector_Generic:Conn_01x03"),
    ("Molex_PicoBlade_01x03", "Connector_Generic:Conn_01x03"),
    ("Molex_KK_01x04", "Connector_Generic:Conn_01x04"),
    ("Molex_PicoBlade_01x04", "Connector_Generic:Conn_01x04"),
    ("Molex_KK_01x05", "Connector_Generic:Conn_01x05"),
    ("Molex_PicoBlade_01x05", "Connector_Generic:Conn_01x05"),
    ("Molex_KK_01x06", "Connector_Generic:Conn_01x06"),
    ("Molex_PicoBlade_01x06", "Connector_Generic:Conn_01x06"),
    ("IDC_Box_02x03", "Connector_Generic:Conn_02x03_Odd_Even"),
    ("IDC_Box_02x04", "Connector_Generic:Conn_02x04_Odd_Even"),
    ("IDC_Box_02x05", "Connector_Generic:Conn_02x05_Odd_Even"),
    ("IDC_Box_02x07", "Connector_Generic:Conn_02x07_Odd_Even"),
    ("IDC_Box_02x08", "Connector_Generic:Conn_02x08_Odd_Even"),
    ("IDC_Box_02x10", "Connector_Generic:Conn_02x10_Odd_Even"),
    ("IDC_Box_02x13", "Connector_Generic:Conn_02x13_Odd_Even"),
    ("IDC_Box_02x17", "Connector_Generic:Conn_02x17_Odd_Even"),
    ("IDC_Box_02x20", "Connector_Generic:Conn_02x20_Odd_Even"),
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
    ("TPS7A4701", "pads 2 and 17 to 19 are not connected; KiCad leaves them out, here they are hidden pins"),
    ("BCP56", "the tab is the collector and takes its pad number 2, as in the footprint SOT-223-3_TabPin2"),
    ("BCP53", "as BCP56"),
    ("Z0103MN", "the tab is main terminal 2 and takes its pad number 2, as in the footprint SOT-223-3_TabPin2"),
    ("74LVC1G06", "pin 1 is not connected; KiCad leaves it out for this one only"),
    ("TMP117", "KiCad leaves out the thermal pad 7"),
    ("MPU-9250", "KiCad leaves out the pads that are not connected or reserved"),
    ("nRF24L01P", "KiCad leaves out the thermal pad 21"),
    ("ESP32-WROOM-32E", "KiCad writes its four ground pads as one pin [1,15,38,39]"),
];

/// Symbols drawn as one unit here and as several units in KiCad.
const UNIT_EXCEPTIONS: &[&str] = &["SW_DPDT", "NE556", "TS5A3159", "74HC139", "74HC393", "74HC123", "CD4518", "CD4520", "CD4538", "74LVC1G3157", "74LVC1G66"];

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

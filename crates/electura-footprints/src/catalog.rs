//! The curated footprint list of the chooser, and the footprint suggestions per component.

use crate::conn_row::part_name;
use crate::{catalog, generate};

const RESISTORS: &str = "Resistors";
const CAPACITORS: &str = "Capacitors";
const INDUCTORS: &str = "Inductors";
const DIODES: &str = "Diodes and LEDs";
const TRANSISTORS: &str = "Transistors";
const ICS_SMD: &str = "ICs SMD";
const ICS_THT: &str = "ICs through-hole";
const CONNECTORS: &str = "Connectors";
const MODULES: &str = "Modules";
const SWITCHES: &str = "Switches and relays";
const CRYSTALS: &str = "Crystals";
const POTENTIOMETERS: &str = "Potentiometers";
const SENSORS: &str = "Sensors";
const FUSES: &str = "Fuses";
const BATTERIES: &str = "Batteries and buzzers";
const JUMPERS: &str = "Solder jumpers";
const MOUNTING: &str = "Mounting holes";
const TEST_POINTS: &str = "Test points";

/// Fixed part of the catalogue: category, library, footprint names.
const LIST: &[(&str, &str, &[&str])] = &[
    (
        RESISTORS,
        "Resistor_SMD",
        &[
            "R_0603_1608Metric",
            "R_0805_2012Metric",
            "R_0402_1005Metric",
            "R_1206_3216Metric",
            "R_0201_0603Metric",
            "R_1210_3225Metric",
            "R_1812_4532Metric",
            "R_2010_5025Metric",
            "R_2512_6332Metric",
            "R_0603_1608Metric_Pad0.98x0.95mm_HandSolder",
            "R_0805_2012Metric_Pad1.20x1.40mm_HandSolder",
            "R_1206_3216Metric_Pad1.30x1.75mm_HandSolder",
            "R_MiniMELF_MMA-0204",
            "R_MELF_MMB-0207",
            "R_MicroMELF_MMU-0102",
        ],
    ),
    (
        RESISTORS,
        "Resistor_THT",
        &[
            "R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal",
            "R_Axial_DIN0207_L6.3mm_D2.5mm_P7.62mm_Horizontal",
            "R_Axial_DIN0207_L6.3mm_D2.5mm_P15.24mm_Horizontal",
            "R_Axial_DIN0207_L6.3mm_D2.5mm_P2.54mm_Vertical",
            "R_Axial_DIN0207_L6.3mm_D2.5mm_P5.08mm_Vertical",
            "R_Axial_DIN0204_L3.6mm_D1.6mm_P5.08mm_Horizontal",
            "R_Axial_DIN0204_L3.6mm_D1.6mm_P7.62mm_Horizontal",
            "R_Axial_DIN0309_L9.0mm_D3.2mm_P12.70mm_Horizontal",
            "R_Axial_DIN0309_L9.0mm_D3.2mm_P15.24mm_Horizontal",
            "R_Axial_DIN0411_L9.9mm_D3.6mm_P12.70mm_Horizontal",
            "R_Axial_DIN0411_L9.9mm_D3.6mm_P15.24mm_Horizontal",
            "R_Axial_DIN0414_L11.9mm_D4.5mm_P15.24mm_Horizontal",
            "R_Axial_DIN0516_L15.5mm_D5.0mm_P20.32mm_Horizontal",
            "R_Axial_DIN0617_L17.0mm_D6.0mm_P25.40mm_Horizontal",
        ],
    ),
    (
        RESISTORS,
        "Resistor_SMD",
        &[
            "R_Array_Convex_4x0402",
            "R_Array_Convex_4x0603",
            "R_Array_Concave_4x0402",
            "R_Array_Concave_4x0603",
            "R_Array_Convex_4x1206",
        ],
    ),
    (RESISTORS, "Resistor_THT", &["R_Array_SIP9", "R_Array_SIP5", "R_Array_SIP6", "R_Array_SIP8", "R_Array_SIP10"]),
    (
        POTENTIOMETERS,
        "Potentiometer_THT",
        &[
            "Potentiometer_Bourns_3296W_Vertical",
            "Potentiometer_Bourns_3386P_Vertical",
            "Potentiometer_Bourns_PTV09A-1_Single_Vertical",
        ],
    ),
    (POTENTIOMETERS, "Potentiometer_SMD", &["Potentiometer_Bourns_TC33X_Vertical"]),
    (
        CAPACITORS,
        "Capacitor_SMD",
        &[
            "C_0603_1608Metric",
            "C_0805_2012Metric",
            "C_0402_1005Metric",
            "C_1206_3216Metric",
            "C_0201_0603Metric",
            "C_1210_3225Metric",
            "C_1812_4532Metric",
            "C_2220_5750Metric",
            "C_0603_1608Metric_Pad1.08x0.95mm_HandSolder",
            "C_0805_2012Metric_Pad1.18x1.45mm_HandSolder",
            "C_1206_3216Metric_Pad1.33x1.80mm_HandSolder",
        ],
    ),
    (
        CAPACITORS,
        "Capacitor_Tantalum_SMD",
        &[
            "CP_EIA-3216-18_Kemet-A",
            "CP_EIA-3528-21_Kemet-B",
            "CP_EIA-6032-28_Kemet-C",
            "CP_EIA-7343-31_Kemet-D",
            "CP_EIA-7343-43_Kemet-X",
            "CP_EIA-2012-12_Kemet-R",
            "CP_EIA-1608-08_AVX-J",
        ],
    ),
    (
        CAPACITORS,
        "Capacitor_THT",
        &[
            "CP_Radial_D5.0mm_P2.00mm",
            "CP_Radial_D5.0mm_P2.50mm",
            "CP_Radial_D4.0mm_P1.50mm",
            "CP_Radial_D4.0mm_P2.00mm",
            "CP_Radial_D6.3mm_P2.50mm",
            "CP_Radial_D8.0mm_P3.50mm",
            "CP_Radial_D8.0mm_P5.00mm",
            "CP_Radial_D10.0mm_P5.00mm",
            "CP_Radial_D12.5mm_P5.00mm",
            "CP_Radial_D13.0mm_P5.00mm",
            "CP_Radial_D16.0mm_P7.50mm",
            "CP_Radial_D18.0mm_P7.50mm",
            "C_Disc_D5.0mm_W2.5mm_P5.00mm",
            "C_Disc_D5.0mm_W2.5mm_P2.50mm",
            "C_Disc_D3.0mm_W1.6mm_P2.50mm",
            "C_Disc_D3.0mm_W2.0mm_P2.50mm",
            "C_Disc_D6.0mm_W2.5mm_P5.00mm",
            "C_Disc_D7.5mm_W2.5mm_P5.00mm",
            "C_Disc_D8.0mm_W5.0mm_P5.00mm",
            "C_Disc_D10.0mm_W2.5mm_P5.00mm",
            "C_Disc_D12.5mm_W5.0mm_P7.50mm",
        ],
    ),
    (
        CAPACITORS,
        "Capacitor_SMD",
        &[
            "CP_Elec_4x5.4",
            "CP_Elec_5x5.4",
            "CP_Elec_6.3x5.4",
            "CP_Elec_6.3x7.7",
            "CP_Elec_8x6.2",
            "CP_Elec_8x10",
            "CP_Elec_10x10",
            "CP_Elec_4x5.8",
            "CP_Elec_5x5.8",
            "CP_Elec_6.3x5.8",
            "CP_Elec_8x6.5",
            "CP_Elec_10x12.5",
        ],
    ),
    (
        CAPACITORS,
        "Capacitor_THT",
        &[
            "C_Rect_L7.2mm_W2.5mm_P5.00mm_FKS2_FKP2_MKS2_MKP2",
            "C_Rect_L7.2mm_W3.5mm_P5.00mm_FKS2_FKP2_MKS2_MKP2",
            "C_Rect_L7.2mm_W4.5mm_P5.00mm_FKS2_FKP2_MKS2_MKP2",
            "C_Rect_L7.2mm_W7.2mm_P5.00mm_FKS2_FKP2_MKS2_MKP2",
            "C_Rect_L13.0mm_W4.0mm_P10.00mm_FKS3_FKP3_MKS4",
            "C_Rect_L13.0mm_W6.0mm_P10.00mm_FKS3_FKP3_MKS4",
            "C_Rect_L18.0mm_W6.0mm_P15.00mm_FKS3_FKP3",
            "C_Rect_L18.0mm_W9.0mm_P15.00mm_FKS3_FKP3",
            "C_Rect_L26.5mm_W8.5mm_P22.50mm_MKS4",
        ],
    ),
    (
        INDUCTORS,
        "Inductor_SMD",
        &["L_0603_1608Metric", "L_0805_2012Metric", "L_0402_1005Metric", "L_1206_3216Metric", "L_1008_2520Metric", "L_1210_3225Metric", "L_1812_4532Metric"],
    ),
    (
        INDUCTORS,
        "Inductor_SMD",
        &[
            "L_Bourns-SRN4018",
            "L_Bourns-SRN6028",
            "L_Bourns_SRN6045TA",
            "L_Coilcraft_XAL4020-XXX",
            "L_Coilcraft_XAL5030-XXX",
            "L_Coilcraft_XAL6060-XXX",
            "L_7.3x7.3_H3.5",
            "L_7.3x7.3_H4.5",
            "L_12x12mm_H4.5mm",
            "L_12x12mm_H6mm",
            "L_12x12mm_H8mm",
            "L_Sunlord_SWPA3015S",
            "L_Sunlord_SWPA4030S",
            "L_Sunlord_SWPA5040S",
            "L_Sunlord_SWPA6045S",
            "L_Sunlord_SWPA8040S",
            "L_Sunlord_MWSA0402S",
            "L_Sunlord_MWSA0503S",
            "L_Sunlord_MWSA0603S",
            "L_Sunlord_MWSA1004S",
        ],
    ),
    (
        DIODES,
        "Diode_SMD",
        &[
            "D_SOD-123",
            "D_SMA",
            "D_SOD-323",
            "D_SOD-523",
            "D_SMB",
            "D_SMC",
            "D_MiniMELF",
            "D_MELF",
            "D_MicroMELF",
            "D_0603_1608Metric",
            "D_0805_2012Metric",
            "D_1206_3216Metric",
        ],
    ),
    (
        DIODES,
        "Diode_THT",
        &[
            "D_DO-35_SOD27_P7.62mm_Horizontal",
            "D_DO-35_SOD27_P10.16mm_Horizontal",
            "D_DO-35_SOD27_P12.70mm_Horizontal",
            "D_DO-41_SOD81_P10.16mm_Horizontal",
            "D_DO-41_SOD81_P7.62mm_Horizontal",
            "D_DO-41_SOD81_P12.70mm_Horizontal",
            "D_DO-15_P12.70mm_Horizontal",
            "D_DO-15_P15.24mm_Horizontal",
            "D_DO-201AD_P15.24mm_Horizontal",
        ],
    ),
    (
        DIODES,
        "LED_SMD",
        &["LED_0603_1608Metric", "LED_0805_2012Metric", "LED_1206_3216Metric", "LED_0402_1005Metric", "LED_WS2812B_PLCC4_5.0x5.0mm_P3.2mm"],
    ),
    (DIODES, "LED_THT", &["LED_D5.0mm", "LED_D3.0mm", "LED_D8.0mm", "LED_D10.0mm"]),
    (DIODES, "Diode_SMD", &["D_SOD-123F", "D_SOD-128", "D_SOD-323F", "D_SOD-923", "D_SOD-882", "D_SMF"]),
    (
        DIODES,
        "Diode_THT",
        &[
            "Diode_Bridge_DIP-4_W7.62mm_P5.08mm",
            "Diode_Bridge_Round_D9.0mm",
            "Diode_Bridge_Round_D9.8mm",
            "Diode_Bridge_Vishay_GBU",
            "Diode_Bridge_Vishay_KBU",
            "Diode_Bridge_Vishay_KBL",
        ],
    ),
    (
        DIODES,
        "LED_SMD",
        &[
            "LED_RGB_5050-6",
            "LED_SK6812MINI_PLCC4_3.5x3.5mm_P1.75mm",
            "LED_WS2812B-2020_PLCC4_2.0x2.0mm",
            "LED_SK6812_PLCC4_5.0x5.0mm_P3.2mm",
            "LED_PLCC_2835",
        ],
    ),
    (
        TRANSISTORS,
        "Package_TO_SOT_SMD",
        &[
            "SOT-23",
            "SOT-23-3",
            "SOT-323_SC-70",
            "SOT-523",
            "SOT-89-3",
            "SOT-223",
            "SOT-223-3_TabPin2",
            "SOT-143",
            "SOT-363_SC-70-6",
            "TO-252-2",
            "TO-252-3_TabPin2",
            "TO-263-2",
            "TO-263-3_TabPin2",
        ],
    ),
    (
        TRANSISTORS,
        "Package_TO_SOT_THT",
        &[
            "TO-92_Inline",
            "TO-92",
            "TO-92_Inline_Wide",
            "TO-92L_Inline",
            "TO-220-3_Vertical",
            "TO-220-2_Vertical",
            "TO-220-3_Horizontal_TabDown",
            "TO-220F-3_Vertical",
            "TO-126-3_Vertical",
            "TO-247-3_Vertical",
        ],
    ),
    (TRANSISTORS, "Package_TO_SOT_SMD", &["SOT-723", "SOT-883", "TO-277A"]),
    (
        TRANSISTORS,
        "Package_TO_SOT_THT",
        &[
            "TO-220-2_Horizontal_TabDown",
            "TO-220F-2_Vertical",
            "TO-247-2_Vertical",
            "TO-3P-3_Vertical",
            "TO-251-3_Vertical",
            "TO-262-3_Vertical",
        ],
    ),
    (
        ICS_SMD,
        "Package_SO",
        &[
            "SOIC-8_3.9x4.9mm_P1.27mm",
            "SOIC-14_3.9x8.7mm_P1.27mm",
            "SOIC-16_3.9x9.9mm_P1.27mm",
            "SOIC-8_5.3x5.3mm_P1.27mm",
            "SOIC-8_5.3x6.2mm_P1.27mm",
            "SOIC-16W_7.5x10.3mm_P1.27mm",
            "SOIC-18W_7.5x11.6mm_P1.27mm",
            "SOIC-20W_7.5x12.8mm_P1.27mm",
            "SOIC-24W_7.5x15.4mm_P1.27mm",
            "SOIC-28W_7.5x17.9mm_P1.27mm",
            "TSSOP-8_4.4x3mm_P0.65mm",
            "TSSOP-14_4.4x5mm_P0.65mm",
            "TSSOP-16_4.4x5mm_P0.65mm",
            "TSSOP-20_4.4x6.5mm_P0.65mm",
            "TSSOP-24_4.4x7.8mm_P0.65mm",
            "TSSOP-28_4.4x9.7mm_P0.65mm",
            "TSSOP-38_4.4x9.7mm_P0.5mm",
            "TSSOP-48_6.1x12.5mm_P0.5mm",
            "TSSOP-56_6.1x14mm_P0.5mm",
            "TSSOP-8_3x3mm_P0.65mm",
            "TSSOP-10_3x3mm_P0.5mm",
            "MSOP-8_3x3mm_P0.65mm",
            "MSOP-10_3x3mm_P0.5mm",
            "VSSOP-8_3x3mm_P0.65mm",
            "SSOP-14_5.3x6.2mm_P0.65mm",
            "SSOP-16_5.3x6.2mm_P0.65mm",
            "SSOP-20_5.3x7.2mm_P0.65mm",
            "SSOP-24_5.3x8.2mm_P0.65mm",
            "SSOP-28_5.3x10.2mm_P0.65mm",
            "QSOP-16_3.9x4.9mm_P0.635mm",
            "QSOP-24_3.9x8.7mm_P0.635mm",
        ],
    ),
    (
        ICS_SMD,
        "Package_TO_SOT_SMD",
        &["SOT-23-5", "SOT-23-6", "SOT-23-8", "SOT-353_SC-70-5", "SOT-563", "TO-252-5_TabPin3", "TO-263-5_TabPin3"],
    ),
    (
        ICS_SMD,
        "Package_QFP",
        &[
            "LQFP-32_7x7mm_P0.8mm",
            "LQFP-44_10x10mm_P0.8mm",
            "LQFP-48_7x7mm_P0.5mm",
            "LQFP-64_10x10mm_P0.5mm",
            "LQFP-80_12x12mm_P0.5mm",
            "LQFP-100_14x14mm_P0.5mm",
            "LQFP-144_20x20mm_P0.5mm",
            "LQFP-176_24x24mm_P0.5mm",
            "LQFP-208_28x28mm_P0.5mm",
            "TQFP-32_7x7mm_P0.8mm",
            "TQFP-44_10x10mm_P0.8mm",
            "TQFP-48_7x7mm_P0.5mm",
            "TQFP-64_10x10mm_P0.5mm",
            "TQFP-64_14x14mm_P0.8mm",
            "TQFP-100_14x14mm_P0.5mm",
            "TQFP-144_20x20mm_P0.5mm",
        ],
    ),
    (
        ICS_SMD,
        "Package_DFN_QFN",
        &[
            "QFN-16-1EP_3x3mm_P0.5mm_EP1.7x1.7mm",
            "QFN-20-1EP_4x4mm_P0.5mm_EP2.5x2.5mm",
            "QFN-24-1EP_4x4mm_P0.5mm_EP2.6x2.6mm",
            "QFN-28-1EP_5x5mm_P0.5mm_EP3.35x3.35mm",
            "QFN-32-1EP_5x5mm_P0.5mm_EP3.45x3.45mm",
            "QFN-32-1EP_5x5mm_P0.5mm_EP3.1x3.1mm",
            "QFN-32-1EP_4x4mm_P0.4mm_EP2.9x2.9mm",
            "QFN-40-1EP_6x6mm_P0.5mm_EP4.6x4.6mm",
            "QFN-48-1EP_7x7mm_P0.5mm_EP5.6x5.6mm",
            "QFN-48-1EP_6x6mm_P0.4mm_EP4.2x4.2mm",
            "QFN-56-1EP_7x7mm_P0.4mm_EP3.2x3.2mm",
            "QFN-56-1EP_7x7mm_P0.4mm_EP5.6x5.6mm",
            "QFN-56-1EP_8x8mm_P0.5mm_EP5.6x5.6mm",
            "QFN-64-1EP_9x9mm_P0.5mm_EP7.3x7.3mm",
            "DFN-8-1EP_3x3mm_P0.65mm_EP1.7x2.05mm",
            "DFN-8-1EP_3x2mm_P0.5mm_EP1.7x1.4mm",
            "DFN-10-1EP_3x3mm_P0.5mm_EP1.65x2.38mm",
            "DFN-8-1EP_2x2mm_P0.5mm_EP0.9x1.3mm",
        ],
    ),
    (
        ICS_SMD,
        "Package_SO",
        &[
            "SOIC-8-1EP_3.9x4.9mm_P1.27mm_EP2.29x3mm",
            "SOIC-8-1EP_3.9x4.9mm_P1.27mm_EP2.41x3.3mm",
            "HSOP-8-1EP_3.9x4.9mm_P1.27mm_EP2.41x3.1mm",
            "HTSOP-8-1EP_3.9x4.9mm_P1.27mm_EP2.4x3.2mm",
            "SOIC-14W_7.5x9mm_P1.27mm",
            "SOIC-8_7.5x5.85mm_P1.27mm",
            "SOP-4_4.4x2.6mm_P1.27mm",
            "SOP-16_4.4x10.4mm_P1.27mm",
            "SSOP-10_3.9x4.9mm_P1.00mm",
            "SSOP-10-1EP_3.9x4.9mm_P1mm_EP2.1x3.3mm",
            "SSOP-16_3.9x4.9mm_P0.635mm",
            "SSOP-20_3.9x8.7mm_P0.635mm",
            "SSOP-24_3.9x8.7mm_P0.635mm",
            "SSOP-28_3.9x9.9mm_P0.635mm",
            "SSOP-20_4.4x6.5mm_P0.65mm",
            "MSOP-8-1EP_3x3mm_P0.65mm_EP1.68x1.88mm",
            "MSOP-10-1EP_3x3mm_P0.5mm_EP1.68x1.88mm",
            "MSOP-12_3x4.039mm_P0.65mm",
            "MSOP-16_3x4.039mm_P0.5mm",
            "HVSSOP-8-1EP_3x3mm_P0.65mm_EP1.57x1.89mm",
            "VSSOP-8_2.3x2mm_P0.5mm",
            "HTSSOP-16-1EP_4.4x5mm_P0.65mm_EP3x3mm",
            "HTSSOP-20-1EP_4.4x6.5mm_P0.65mm_EP2.74x3.86mm",
            "HTSSOP-24-1EP_4.4x7.8mm_P0.65mm_EP3.2x5mm",
            "HTSSOP-28-1EP_4.4x9.7mm_P0.65mm_EP2.85x5.4mm",
            "HTSSOP-28-1EP_4.4x9.7mm_P0.65mm_EP3.4x9.5mm",
            "HTSSOP-38-1EP_4.4x9.7mm_P0.5mm_EP2.74x4.75mm",
            "HTSSOP-56-1EP_6.1x14mm_P0.5mm_EP3.61x6.35mm",
        ],
    ),
    (ICS_SMD, "Package_TO_SOT_SMD", &["TSOT-23-5", "TSOT-23-6", "TSOT-23-8", "SC-74-6_1.55x2.9mm_P0.95mm"]),
    (
        ICS_SMD,
        "Package_DFN_QFN",
        &[
            "QFN-12-1EP_3x3mm_P0.5mm_EP1.65x1.65mm",
            "QFN-16-1EP_4x4mm_P0.65mm_EP2.1x2.1mm",
            "QFN-16-1EP_4x4mm_P0.65mm_EP2.5x2.5mm",
            "QFN-20-1EP_3x3mm_P0.4mm_EP1.65x1.65mm",
            "QFN-20-1EP_3x4mm_P0.5mm_EP1.65x2.65mm",
            "QFN-20-1EP_5x5mm_P0.65mm_EP3.35x3.35mm",
            "QFN-24-1EP_4x4mm_P0.5mm_EP2.7x2.7mm",
            "QFN-24-1EP_4x5mm_P0.5mm_EP2.65x3.65mm",
            "QFN-28-1EP_4x4mm_P0.4mm_EP2.4x2.4mm",
            "QFN-28-1EP_4x5mm_P0.5mm_EP2.65x3.65mm",
            "QFN-32-1EP_5x5mm_P0.5mm_EP3.7x3.7mm",
            "QFN-36-1EP_6x6mm_P0.5mm_EP3.7x3.7mm",
            "QFN-38-1EP_4x6mm_P0.4mm_EP2.65x4.65mm",
            "QFN-40-1EP_5x5mm_P0.4mm_EP3.8x3.8mm",
            "QFN-44-1EP_7x7mm_P0.5mm_EP5.15x5.15mm",
            "QFN-48-1EP_6x6mm_P0.4mm_EP4.6x4.6mm",
            "QFN-60-1EP_7x7mm_P0.4mm_EP3.4x3.4mm",
            "QFN-64-1EP_8x8mm_P0.4mm_EP6.5x6.5mm",
            "QFN-68-1EP_8x8mm_P0.4mm_EP5.2x5.2mm",
        ],
    ),
    (
        ICS_SMD,
        "Package_SON",
        &[
            "Texas_DSG0008A_WSON-8-1EP_2x2mm_P0.5mm_EP0.9x1.6mm",
            "WSON-6-1EP_2x2mm_P0.65mm_EP1x1.6mm",
            "WSON-8-1EP_3x3mm_P0.5mm_EP1.6x2.0mm",
            "WSON-8-1EP_4x4mm_P0.8mm_EP2.6x3mm",
            "WSON-10-1EP_2.5x2.5mm_P0.5mm_EP1.2x2mm",
            "WSON-10-1EP_4x4mm_P0.8mm_EP2.6x3mm",
            "WSON-12-1EP_3x3mm_P0.5mm_EP1.5x2.5mm",
            "WSON-12-1EP_4x4mm_P0.5mm_EP2.6x3mm",
            "VSON-8-1EP_3x3mm_P0.65mm_EP1.65x2.4mm",
            "VSON-10-1EP_3x3mm_P0.5mm_EP1.2x2mm",
            "HVSON-8-1EP_3x3mm_P0.65mm_EP1.6x2.4mm",
            "HVSON-8-1EP_4x4mm_P0.8mm_EP2.2x3.1mm",
        ],
    ),
    (
        ICS_SMD,
        "Package_LGA",
        &[
            "LGA-14_3x2.5mm_P0.5mm_LayoutBorder3x4y",
            "LGA-16_3x3mm_P0.5mm_LayoutBorder3x5y",
            "Bosch_LGA-14_3x2.5mm_P0.5mm",
            "LGA-12_2x2mm_P0.5mm",
            "LGA-16_4x4mm_P0.65mm_LayoutBorder4x4y",
        ],
    ),
    (ICS_SMD, "Package_DIP", &["SMDIP-4_W7.62mm", "SMDIP-4_W9.53mm", "SMDIP-6_W7.62mm", "SMDIP-6_W9.53mm", "SMDIP-8_W7.62mm", "SMDIP-8_W9.53mm"]),
    (
        ICS_THT,
        "Package_DIP",
        &[
            "DIP-8_W7.62mm",
            "DIP-4_W7.62mm",
            "DIP-6_W7.62mm",
            "DIP-14_W7.62mm",
            "DIP-16_W7.62mm",
            "DIP-18_W7.62mm",
            "DIP-20_W7.62mm",
            "DIP-24_W7.62mm",
            "DIP-28_W7.62mm",
            "DIP-24_W15.24mm",
            "DIP-28_W15.24mm",
            "DIP-32_W15.24mm",
            "DIP-40_W15.24mm",
            "DIP-8_W7.62mm_Socket",
            "DIP-14_W7.62mm_Socket",
            "DIP-16_W7.62mm_Socket",
            "DIP-28_W7.62mm_Socket",
            "DIP-40_W15.24mm_Socket",
            "DIP-8_W7.62mm_LongPads",
            "DIP-14_W7.62mm_LongPads",
            "DIP-16_W7.62mm_LongPads",
        ],
    ),
    (ICS_THT, "Package_TO_SOT_THT", &["TO-220-5_Vertical"]),
    (ICS_THT, "Package_TO_SOT_THT", &["TO-220-4_Vertical"]),
    (
        MODULES,
        "Module",
        &["Arduino_Nano", "Arduino_UNO_R3", "Pololu_Breakout-16_15.2x20.3mm"],
    ),
    (
        MODULES,
        "RF_Module",
        &["ESP32-WROOM-32", "ESP32-S3-WROOM-1", "ESP32-C3-WROOM-02", "ESP-12E", "ESP-01", "WEMOS_D1_mini_light", "nRF24L01_Breakout"],
    ),
    (MODULES, "Module", &["RaspberryPi_Pico_Common_THT", "Adafruit_Feather"]),
    (MODULES, "RF_Module", &["HOPERF_RFM9XW_SMD", "Ai-Thinker-Ra-01-LoRa"]),
    (MODULES, "RF_GPS", &["ublox_NEO"]),
    (MODULES, "Converter_DCDC", &["Converter_DCDC_RECOM_R-78E-0.5_THT"]),
    (
        SENSORS,
        "Package_LGA",
        &[
            "Bosch_LGA-8_2.5x2.5mm_P0.65mm_ClockwisePinNumbering",
            "Bosch_LGA-8_2x2.5mm_P0.65mm_ClockwisePinNumbering",
            "Bosch_LGA-8_3x3mm_P0.8mm_ClockwisePinNumbering",
        ],
    ),
    (SENSORS, "Sensor_Humidity", &["Sensirion_DFN-4_1.5x1.5mm_P0.8mm_SHT4x_NoCentralPad", "Sensirion_DFN-8-1EP_2.5x2.5mm_P0.5mm_EP1.1x1.7mm"]),
    (SENSORS, "Sensor", &["Aosong_DHT11_5.5x12.0_P2.54mm"]),
    (SENSORS, "OptoDevice", &["ST_VL53L0X", "Vishay_MOLD-3Pin", "R_LDR_5.1x4.3mm_P3.4mm_Vertical"]),
    (
        SWITCHES,
        "Button_Switch_THT",
        &["SW_PUSH_6mm", "SW_PUSH_6mm_H4.3mm", "SW_PUSH_6mm_H5mm", "SW_PUSH_6mm_H7.3mm", "SW_PUSH_6mm_H9.5mm", "SW_PUSH_6mm_H13mm"],
    ),
    (
        SWITCHES,
        "Button_Switch_SMD",
        &["SW_SPST_PTS645Sx43SMTR92", "SW_SPST_SKQG_WithStem", "SW_Push_1TS009xxxx-xxxx-xxxx_6x6x5mm", "SW_SPST_B3U-1000P"],
    ),
    (SWITCHES, "Relay_THT", &["Relay_SPDT_SANYOU_SRD_Series_Form_C", "Relay_DPDT_Omron_G5V-2"]),
    (
        SWITCHES,
        "Button_Switch_THT",
        &[
            "SW_PUSH-12mm",
            "SW_DIP_SPSTx02_Slide_9.78x7.26mm_W7.62mm_P2.54mm",
            "SW_DIP_SPSTx04_Slide_9.78x12.34mm_W7.62mm_P2.54mm",
            "SW_DIP_SPSTx08_Slide_9.78x22.5mm_W7.62mm_P2.54mm",
        ],
    ),
    (
        SWITCHES,
        "Button_Switch_SMD",
        &[
            "SW_SPST_B3S-1000",
            "SW_Push_1P1T_XKB_TS-1187A",
            "SW_Push_1P1T_NO_CK_KMR2",
            "SW_SPDT_CK_JS102011SAQN",
            "SW_DIP_SPSTx02_Slide_9.78x7.26mm_W8.61mm_P2.54mm",
            "SW_DIP_SPSTx04_Slide_9.78x12.34mm_W8.61mm_P2.54mm",
            "SW_DIP_SPSTx08_Slide_9.78x22.5mm_W8.61mm_P2.54mm",
        ],
    ),
    (SWITCHES, "Rotary_Encoder", &["RotaryEncoder_Alps_EC11E-Switch_Vertical_H20mm"]),
    (SWITCHES, "Relay_THT", &["Relay_SPDT_Omron-G5LE-1", "Relay_DPDT_Omron_G6S-2", "Relay_SPDT_Finder_36.11", "Relay_DPDT_Finder_40.52"]),
    (
        CRYSTALS,
        "Crystal",
        &[
            "Crystal_HC49-U_Vertical",
            "Crystal_HC49-4H_Vertical",
            "Crystal_SMD_HC49-SD",
            "Crystal_SMD_3225-4Pin_3.2x2.5mm",
            "Crystal_SMD_5032-4Pin_5.0x3.2mm",
            "Crystal_SMD_5032-2Pin_5.0x3.2mm",
            "Crystal_SMD_2520-4Pin_2.5x2.0mm",
            "Crystal_SMD_3215-2Pin_3.2x1.5mm",
        ],
    ),
    (
        CRYSTALS,
        "Crystal",
        &[
            "Crystal_SMD_2016-4Pin_2.0x1.6mm",
            "Crystal_SMD_7050-4Pin_7.0x5.0mm",
            "Crystal_SMD_2012-2Pin_2.0x1.2mm",
            "Crystal_SMD_7050-2Pin_7.0x5.0mm",
        ],
    ),
    (
        CRYSTALS,
        "Oscillator",
        &[
            "Oscillator_SMD_Abracon_ASE-4Pin_3.2x2.5mm",
            "Oscillator_SMD_EuroQuartz_XO53-4Pin_5.0x3.2mm",
            "Oscillator_SMD_Abracon_ASV-4Pin_7.0x5.1mm",
        ],
    ),
    (
        FUSES,
        "Fuse",
        &[
            "Fuse_0603_1608Metric",
            "Fuse_0805_2012Metric",
            "Fuse_1206_3216Metric",
            "Fuse_1210_3225Metric",
            "Fuse_1812_4532Metric",
            "Fuse_2920_7451Metric",
            "Fuse_Littelfuse-NANO2-451_453",
            "Fuseholder_Cylinder-5x20mm_Schurter_0031_8201_Horizontal_Open",
            "Fuseholder_TR5_Littelfuse_No560_No460",
        ],
    ),
    (BATTERIES, "Battery", &["BatteryHolder_Keystone_3034_1x20mm", "BatteryHolder_Keystone_103_1x20mm"]),
    (BATTERIES, "Buzzer_Beeper", &["Buzzer_12x9.5RM7.6", "Buzzer_15x7.5RM7.6", "Buzzer_TDK_PS1240P02BT_D12.2mm_H6.5mm"]),
    (
        MOUNTING,
        "MountingHole",
        &[
            "MountingHole_3.2mm_M3",
            "MountingHole_3.2mm_M3_Pad",
            "MountingHole_2.2mm_M2",
            "MountingHole_2.2mm_M2_Pad",
            "MountingHole_2.7mm_M2.5",
            "MountingHole_2.7mm_M2.5_Pad",
            "MountingHole_4.3mm_M4",
            "MountingHole_4.3mm_M4_Pad",
            "MountingHole_5.3mm_M5",
            "MountingHole_5.3mm_M5_Pad",
            "MountingHole_6.4mm_M6",
            "MountingHole_6.4mm_M6_Pad",
            "MountingHole_2.5mm",
            "MountingHole_3mm",
            "MountingHole_3.5mm",
            "MountingHole_4mm",
        ],
    ),
    (
        TEST_POINTS,
        "TestPoint",
        &[
            "TestPoint_Pad_D1.5mm",
            "TestPoint_Pad_D1.0mm",
            "TestPoint_Pad_D2.0mm",
            "TestPoint_Pad_D2.5mm",
            "TestPoint_Pad_D3.0mm",
            "TestPoint_Pad_1.0x1.0mm",
            "TestPoint_Pad_1.5x1.5mm",
            "TestPoint_Pad_2.0x2.0mm",
            "TestPoint_THTPad_D1.5mm_Drill0.7mm",
            "TestPoint_THTPad_D2.0mm_Drill1.0mm",
            "TestPoint_THTPad_D2.5mm_Drill1.2mm",
            "TestPoint_THTPad_1.5x1.5mm_Drill0.7mm",
            "TestPoint_THTPad_2.0x2.0mm_Drill1.0mm",
        ],
    ),
    (JUMPERS, "Jumper", &["SolderJumper-2_P1.3mm_Open_Pad1.0x1.5mm", "SolderJumper-3_P1.3mm_Open_Pad1.0x1.5mm"]),
];

/// Connectors outside the families below: library and footprint names.
const OTHER_CONNECTORS: &[(&str, &[&str])] = &[
    (
        "Connector",
        &[
            "Tag-Connect_TC2030-IDC-FP_2x03_P1.27mm_Vertical",
            "Tag-Connect_TC2030-IDC-NL_2x03_P1.27mm_Vertical",
            "FanPinHeader_1x03_P2.54mm_Vertical",
            "NS-Tech_Grove_1x04_P2mm_Vertical",
        ],
    ),
    (
        "Connector_USB",
        &[
            "USB_C_Receptacle_GCT_USB4105-xx-A_16P_TopMnt_Horizontal",
            "USB_C_Receptacle_GCT_USB4125-xx-x_6P_TopMnt_Horizontal",
            "USB_Micro-B_Molex-105017-0001",
            "USB_Mini-B_Lumberg_2486_01_Horizontal",
        ],
    ),
    ("Connector_BarrelJack", &["BarrelJack_Horizontal"]),
    ("Connector_RJ", &["RJ45_Hanrun_HR911105A_Horizontal"]),
    ("Connector_Coaxial", &["SMA_Amphenol_132134_Vertical", "U.FL_Hirose_U.FL-R-SMT-1_Vertical"]),
];

/// Connector series by number of contacts: library, name (see [`part_name`]), contacts a row.
const SERIES: &[(&str, &str, &[usize])] = &[
    ("Connector_IDC", "IDC-Header_2x{nn}_P2.54mm_Vertical", &[3, 4, 5, 7, 8, 10, 13, 17, 20]),
    ("Connector_JST", "JST_GH_SM{nn}B-GHS-TB_1x{nn}-1MP_P1.25mm_Horizontal", &[2, 3, 4, 5, 6, 7, 8, 10]),
    ("Connector_JST", "JST_GH_BM{nn}B-GHS-TBT_1x{nn}-1MP_P1.25mm_Vertical", &[2, 3, 4, 5, 6, 8]),
    ("Connector_JST", "JST_SH_SM{nn}B-SRSS-TB_1x{nn}-1MP_P1.00mm_Horizontal", &[2, 3, 4, 5, 6, 7, 8, 10]),
    ("Connector_JST", "JST_SH_BM{nn}B-SRSS-TB_1x{nn}-1MP_P1.00mm_Vertical", &[2, 3, 4, 5, 6]),
    ("Connector_JST", "JST_PH_S{n}B-PH-SM4-TB_1x{nn}-1MP_P2.00mm_Horizontal", &[2, 3, 4, 5, 6]),
    ("Connector_JST", "JST_PH_B{n}B-PH-SM4-TB_1x{nn}-1MP_P2.00mm_Vertical", &[2, 3, 4, 5, 6]),
    ("Connector_JST", "JST_EH_B{n}B-EH-A_1x{nn}_P2.50mm_Vertical", &[2, 3, 4, 5, 6]),
    ("Connector_JST", "JST_VH_B{n}P-VH_1x{nn}_P3.96mm_Vertical", &[2, 3, 4, 5]),
    ("Connector_JST", "JST_ZH_B{n}B-ZR_1x{nn}_P1.50mm_Vertical", &[2, 3, 4, 5, 6]),
    ("Connector_Molex", "Molex_KK-254_AE-6410-{nn}A_1x{nn}_P2.54mm_Vertical", &[2, 3, 4, 5, 6, 8]),
    ("Connector_Molex", "Molex_PicoBlade_53047-{nn}10_1x{nn}_P1.25mm_Vertical", &[2, 3, 4, 5, 6]),
    ("Connector_Molex", "Molex_PicoBlade_53261-{nn}71_1x{nn}-1MP_P1.25mm_Horizontal", &[2, 3, 4, 5, 6]),
    ("Connector_Molex", "Molex_PicoBlade_53398-{nn}71_1x{nn}-1MP_P1.25mm_Vertical", &[2, 3, 4, 5, 6]),
    ("Connector_Molex", "Molex_Mini-Fit_Jr_5566-{2n}A_2x{nn}_P4.20mm_Vertical", &[1, 2, 3, 4, 12]),
    ("Connector_FFC-FPC", "Hirose_FH12-{n}S-0.5SH_1x{nn}-1MP_P0.50mm_Horizontal", &[6, 10, 20, 24, 30, 40, 50]),
    ("Connector_Phoenix_MC", "PhoenixContact_MC_1,5_{n}-G-3.5_1x{nn}_P3.50mm_Horizontal", &[2, 3, 4, 6]),
    ("Connector_Phoenix_MC", "PhoenixContact_MC_1,5_{n}-G-3.81_1x{nn}_P3.81mm_Horizontal", &[2, 3, 4, 6]),
    ("Connector_Phoenix_MSTB", "PhoenixContact_MSTBA_2,5_{n}-G-5,08_1x{nn}_P5.08mm_Horizontal", &[2, 3, 4, 6]),
    ("Connector_PinHeader_2.54mm", "PinHeader_2x{nn}_P2.54mm_Horizontal", &[2, 3, 4, 5]),
    ("Connector_PinSocket_2.54mm", "PinSocket_1x{nn}_P2.54mm_Horizontal", &[2, 3, 4, 6, 8]),
    ("Connector_PinHeader_2.54mm", "PinHeader_2x{nn}_P2.54mm_Vertical_SMD", &[3, 5]),
    ("Connector_PinHeader_1.27mm", "PinHeader_2x{nn}_P1.27mm_Vertical_SMD", &[5, 7, 10]),
];

fn header(kind: &str, rows: usize, n: usize, pitch: &str) -> String {
    format!("Connector_{kind}_{pitch}mm:{kind}_{rows}x{n:02}_P{pitch}mm_Vertical")
}

fn jst(series: &str, n: usize, side: bool) -> String {
    let (suffix, pitch) = if series == "PH" { ("PH-K", "2.00") } else { ("XH-A", "2.50") };
    let (letter, mount) = if side { ('S', "Horizontal") } else { ('B', "Vertical") };
    format!("Connector_JST:JST_{series}_{letter}{n}B-{suffix}_1x{n:02}_P{pitch}mm_{mount}")
}

fn screw(n: usize, pitch: &str) -> String {
    let part = match pitch {
        "5.08" => format!("MKDS-1,5-{n}-5.08"),
        "5.00" => format!("MKDS-1,5-{n}"),
        _ => format!("PT-1,5-{n}-3.5-H"),
    };
    format!("TerminalBlock_Phoenix:TerminalBlock_Phoenix_{part}_1x{n:02}_P{pitch}mm_Horizontal")
}

/// Category and id of every catalogue entry, in display order.
pub(crate) fn ids() -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    for (category, library, names) in LIST {
        out.extend(names.iter().map(|n| (*category, format!("{library}:{n}"))));
    }
    let mut connectors: Vec<String> = Vec::new();
    connectors.extend((1..=20).chain([24, 30, 32, 36, 40]).map(|n| header("PinHeader", 1, n, "2.54")));
    connectors.extend((2..=10).chain([13, 17, 20, 25]).map(|n| header("PinHeader", 2, n, "2.54")));
    connectors.extend((2..=6).map(|n| format!("Connector_PinHeader_2.54mm:PinHeader_1x{n:02}_P2.54mm_Horizontal")));
    connectors.extend((1..=10).chain([15, 16, 20]).map(|n| header("PinSocket", 1, n, "2.54")));
    connectors.extend([3, 4, 5, 8, 10, 20].map(|n| header("PinSocket", 2, n, "2.54")));
    connectors.extend((2..=6).map(|n| header("PinHeader", 1, n, "2.00")));
    connectors.extend([3, 5, 7, 10].map(|n| header("PinHeader", 2, n, "2.00")));
    connectors.extend((2..=6).map(|n| header("PinHeader", 1, n, "1.27")));
    connectors.extend([3, 5, 7, 10].map(|n| header("PinHeader", 2, n, "1.27")));
    connectors.extend((2..=8).map(|n| jst("XH", n, false)));
    connectors.extend((2..=8).map(|n| jst("PH", n, false)));
    connectors.extend((2..=6).map(|n| jst("XH", n, true)));
    connectors.extend((2..=6).map(|n| jst("PH", n, true)));
    connectors.extend([2, 3, 4, 5, 6, 8].map(|n| screw(n, "5.08")));
    connectors.extend([2, 3, 4].map(|n| screw(n, "5.00")));
    connectors.extend([2, 3, 4, 6].map(|n| screw(n, "3.50")));
    connectors.extend(["USB_C_Receptacle_HRO_TYPE-C-31-M-12", "USB_B_OST_USB-B1HSxx_Horizontal", "USB_A_Molex_67643_Horizontal"].map(|n| format!("Connector_USB:{n}")));
    for (library, pattern, counts) in SERIES {
        connectors.extend(counts.iter().map(|n| format!("{library}:{}", part_name(pattern, *n))));
    }
    for (library, names) in OTHER_CONNECTORS {
        connectors.extend(names.iter().map(|n| format!("{library}:{n}")));
    }
    // Connectors come after the ICs in the chooser.
    let at = out.iter().position(|(c, _)| *c == MODULES).unwrap_or(out.len());
    out.splice(at..at, connectors.into_iter().map(|id| (CONNECTORS, id)));
    out
}

/// The catalogue ids whose name starts with `prefix` (after the library) and that have `pads`
/// connections.
fn from_catalog(categories: &[&str], pads: usize) -> Vec<String> {
    catalog().into_iter().filter(|e| categories.contains(&e.category.as_str()) && e.pads == pads).map(|e| e.id).collect()
}

fn owned(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|s| s.to_string()).collect()
}

/// Orders IC packages for a suggestion: the packages most parts come in first, and of each
/// family its main variant before the others (other body widths, sockets, long pads).
fn rank_ics(ids: &mut Vec<String>) {
    let order = ["SOIC-", "DIP-", "TSSOP-", "SOT-", "SSOP-", "MSOP-", "LQFP-", "TQFP-", "QFN-", "DFN-", "TO-"];
    let family = |id: &str| {
        let name = id.rsplit(':').next().unwrap_or(id);
        order.iter().position(|f| name.starts_with(f)).unwrap_or(order.len())
    };
    let mut seen = vec![false; order.len() + 1];
    let mut keyed: Vec<(bool, usize, String)> = ids
        .drain(..)
        .map(|id| {
            let f = family(&id);
            let secondary = std::mem::replace(&mut seen[f], true);
            (secondary, f, id)
        })
        .collect();
    keyed.sort_by_key(|k| (k.0, k.1));
    ids.extend(keyed.into_iter().map(|k| k.2));
}

pub(crate) fn suggest(prefix: &str, pads: usize) -> Vec<String> {
    let prefix = prefix.trim().to_ascii_uppercase();
    let mut out: Vec<String> = match (prefix.as_str(), pads) {
        ("R" | "RV" | "TH" | "RT", 2) => owned(&[
            "Resistor_SMD:R_0603_1608Metric",
            "Resistor_SMD:R_0805_2012Metric",
            "Resistor_SMD:R_0402_1005Metric",
            "Resistor_SMD:R_1206_3216Metric",
            "Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal",
            "Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P7.62mm_Horizontal",
            "Resistor_SMD:R_0201_0603Metric",
            "Resistor_SMD:R_1210_3225Metric",
            "Resistor_SMD:R_2512_6332Metric",
            "Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P2.54mm_Vertical",
        ]),
        ("C", 2) => owned(&[
            "Capacitor_SMD:C_0603_1608Metric",
            "Capacitor_SMD:C_0805_2012Metric",
            "Capacitor_SMD:C_0402_1005Metric",
            "Capacitor_SMD:C_1206_3216Metric",
            "Capacitor_THT:C_Disc_D5.0mm_W2.5mm_P5.00mm",
            "Capacitor_THT:C_Disc_D5.0mm_W2.5mm_P2.50mm",
            "Capacitor_THT:CP_Radial_D5.0mm_P2.00mm",
            "Capacitor_THT:CP_Radial_D6.3mm_P2.50mm",
            "Capacitor_THT:CP_Radial_D8.0mm_P3.50mm",
            "Capacitor_THT:CP_Radial_D10.0mm_P5.00mm",
            "Capacitor_SMD:C_1210_3225Metric",
            "Capacitor_Tantalum_SMD:CP_EIA-3216-18_Kemet-A",
            "Capacitor_Tantalum_SMD:CP_EIA-3528-21_Kemet-B",
        ]),
        ("L" | "FB", 2) => owned(&[
            "Inductor_SMD:L_0603_1608Metric",
            "Inductor_SMD:L_0805_2012Metric",
            "Inductor_SMD:L_0402_1005Metric",
            "Inductor_SMD:L_1206_3216Metric",
            "Inductor_SMD:L_1210_3225Metric",
            "Inductor_SMD:L_1812_4532Metric",
        ]),
        ("D", 2) => owned(&[
            "Diode_SMD:D_SOD-123",
            "Diode_SMD:D_SMA",
            "Diode_SMD:D_SOD-323",
            "Diode_THT:D_DO-35_SOD27_P7.62mm_Horizontal",
            "Diode_THT:D_DO-41_SOD81_P10.16mm_Horizontal",
            "Diode_SMD:D_SMB",
            "Diode_SMD:D_MiniMELF",
            "LED_SMD:LED_0603_1608Metric",
            "LED_SMD:LED_0805_2012Metric",
            "LED_SMD:LED_1206_3216Metric",
            "LED_THT:LED_D5.0mm",
            "LED_THT:LED_D3.0mm",
        ]),
        ("LED", 2) => owned(&[
            "LED_SMD:LED_0603_1608Metric",
            "LED_SMD:LED_0805_2012Metric",
            "LED_SMD:LED_1206_3216Metric",
            "LED_SMD:LED_0402_1005Metric",
            "LED_THT:LED_D5.0mm",
            "LED_THT:LED_D3.0mm",
        ]),
        ("D" | "LED", 4) => owned(&["LED_SMD:LED_WS2812B_PLCC4_5.0x5.0mm_P3.2mm"]),
        ("D", 3) => owned(&["Package_TO_SOT_SMD:SOT-23", "Package_TO_SOT_SMD:SOT-323_SC-70"]),
        ("Q", 3) => owned(&[
            "Package_TO_SOT_SMD:SOT-23",
            "Package_TO_SOT_THT:TO-92_Inline",
            "Package_TO_SOT_THT:TO-220-3_Vertical",
            "Package_TO_SOT_SMD:SOT-323_SC-70",
            "Package_TO_SOT_SMD:SOT-223-3_TabPin2",
            "Package_TO_SOT_SMD:TO-252-3_TabPin2",
            "Package_TO_SOT_SMD:SOT-89-3",
            "Package_TO_SOT_THT:TO-126-3_Vertical",
            "Package_TO_SOT_SMD:TO-263-3_TabPin2",
            "Package_TO_SOT_THT:TO-92",
            "Package_TO_SOT_THT:TO-247-3_Vertical",
        ]),
        ("Q", 4) => owned(&["Package_TO_SOT_SMD:SOT-223", "Package_TO_SOT_SMD:SOT-143"]),
        ("Q", 6) => owned(&["Package_TO_SOT_SMD:SOT-363_SC-70-6", "Package_TO_SOT_SMD:SOT-23-6"]),
        ("SW" | "S" | "BTN", 2 | 4) => {
            let mut v = owned(&["Button_Switch_THT:SW_PUSH_6mm", "Button_Switch_SMD:SW_SPST_PTS645Sx43SMTR92", "Button_Switch_SMD:SW_SPST_SKQG_WithStem"]);
            if pads == 2 {
                v.extend(owned(&["Button_Switch_SMD:SW_Push_1TS009xxxx-xxxx-xxxx_6x6x5mm", "Button_Switch_SMD:SW_SPST_B3U-1000P"]));
            }
            v
        }
        ("Y" | "X", 2) => owned(&[
            "Crystal:Crystal_HC49-U_Vertical",
            "Crystal:Crystal_SMD_HC49-SD",
            "Crystal:Crystal_SMD_5032-2Pin_5.0x3.2mm",
            "Crystal:Crystal_SMD_3215-2Pin_3.2x1.5mm",
            "Crystal:Crystal_HC49-4H_Vertical",
        ]),
        ("Y" | "X", 4) => owned(&["Crystal:Crystal_SMD_3225-4Pin_3.2x2.5mm", "Crystal:Crystal_SMD_5032-4Pin_5.0x3.2mm", "Crystal:Crystal_SMD_2520-4Pin_2.5x2.0mm"]),
        ("K" | "RL", _) => from_catalog(&[SWITCHES], pads).into_iter().filter(|id| id.starts_with("Relay")).collect(),
        ("H" | "MH", 0 | 1) => {
            let plated = pads == 1;
            catalog().into_iter().filter(|e| e.category == MOUNTING && (e.pads == 1) == plated).map(|e| e.id).collect()
        }
        ("TP", 1) => from_catalog(&[TEST_POINTS], 1),
        ("J" | "P" | "CN" | "CON" | "JP", n) if (1..=40).contains(&n) => {
            let mut v = vec![header("PinHeader", 1, n, "2.54")];
            if n % 2 == 0 && n >= 4 {
                v.push(header("PinHeader", 2, n / 2, "2.54"));
            }
            v.push(header("PinSocket", 1, n, "2.54"));
            if (2..=16).contains(&n) {
                v.push(jst("XH", n, false));
                v.push(jst("PH", n, false));
                v.push(screw(n, "5.08"));
                v.push(screw(n, "3.50"));
            }
            v.push(header("PinHeader", 1, n, "2.00"));
            v.push(header("PinHeader", 1, n, "1.27"));
            v
        }
        ("U" | "IC" | "A" | "Q", n) if n >= 3 => {
            let mut v = from_catalog(&[ICS_SMD, ICS_THT, MODULES], n);
            if prefix != "A" {
                // Three-terminal regulators and sensors come in transistor packages.
                v.extend(from_catalog(&[TRANSISTORS], n));
            }
            rank_ics(&mut v);
            if prefix == "A" {
                // Modules first for assemblies.
                v.sort_by_key(|id| !(id.starts_with("Module:") || id.starts_with("RF_Module:")));
            }
            v
        }
        _ => Vec::new(),
    };
    out.dedup();
    out.retain(|id| generate(id).is_some());
    out
}

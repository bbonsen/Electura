//! Modules and development boards.
//!
//! Where KiCad ships a footprint for a module the pad numbers follow that footprint (named in
//! the `footprint` property). Boards without an established footprint are numbered like a DIP
//! package, counter-clockwise seen from the top; their description says so.

use crate::builder::*;
use electura_core::Symbol;

fn wireless() -> Vec<Symbol> {
    build(
        "MCU",
        &[
            Part(
                "ESP32-WROOM-32",
                "ESP32 Wi-Fi and Bluetooth module, 38 castellated pads plus ground pad",
                "esp32 wroom wifi bluetooth ble module espressif mcu wireless",
                "RF_Module:ESP32-WROOM-32",
                "L 3:EN:i - 4:SENSOR_VP:i 5:SENSOR_VN:i 6:IO34:i 7:IO35:i 8:IO32:b 9:IO33:b 10:IO25:b 11:IO26:b \
                   12:IO27:b 13:IO14:b 14:IO12:b 16:IO13:b 23:IO15:b - \
                   17:SD2:b 18:SD3:b 19:CMD:b 20:CLK:b 21:SD0:b 22:SD1:b | \
                 R 25:IO0:b 35:TXD0/IO1:b 24:IO2:b 34:RXD0/IO3:b 26:IO4:b 29:IO5:b 27:IO16:b 28:IO17:b 30:IO18:b \
                   31:IO19:b 33:IO21:b 36:IO22:b 37:IO23:b | \
                 T 2:3V3:w | B 1:GND:w 15:GND:w 38:GND:w 39:GND:w | N 32",
            ),
            Part(
                "ESP32-S3-WROOM-1",
                "ESP32-S3 Wi-Fi and Bluetooth LE module, 40 castellated pads plus ground pad",
                "esp32 esp32-s3 wroom wifi bluetooth ble module espressif mcu wireless usb",
                "RF_Module:ESP32-S3-WROOM-1",
                "L 3:EN:i - 27:IO0:b 39:IO1:b 38:IO2:b 15:IO3:b 4:IO4:b 5:IO5:b 6:IO6:b 7:IO7:b 12:IO8:b 17:IO9:b \
                   18:IO10:b 19:IO11:b 20:IO12:b 21:IO13:b 22:IO14:b 8:IO15:b 9:IO16:b 10:IO17:b 11:IO18:b | \
                 R 13:IO19/USB_D-:b 14:IO20/USB_D+:b - 23:IO21:b 28:IO35:b 29:IO36:b 30:IO37:b 31:IO38:b 32:IO39:b \
                   33:IO40:b 34:IO41:b 35:IO42:b 37:TXD0/IO43:b 36:RXD0/IO44:b 26:IO45:b 16:IO46:b 24:IO47:b 25:IO48:b | \
                 T 2:3V3:w | B 1:GND:w 40:GND:w 41:GND:w",
            ),
            Part(
                "ESP32-C3-WROOM-02",
                "ESP32-C3 RISC-V Wi-Fi and Bluetooth LE module, 18 castellated pads plus ground pad",
                "esp32 esp32-c3 wroom risc-v wifi bluetooth ble module espressif mcu wireless",
                "RF_Module:ESP32-C3-WROOM-02",
                "L 2:EN:i - 18:IO0:b 17:IO1:b 16:IO2:b 15:IO3:b 3:IO4:b 4:IO5:b 5:IO6:b 6:IO7:b | \
                 R 7:IO8:b 8:IO9:b 10:IO10:b 13:IO18:b 14:IO19:b - 11:RXD/IO20:b 12:TXD/IO21:b | \
                 T 1:3V3:w | B 9:GND:w 19:GND:w",
            ),
            Part(
                "ESP-12F",
                "ESP8266 Wi-Fi module ESP-12E/ESP-12F, 22 castellated pads",
                "esp8266 esp-12 esp-12e esp-12f wifi module espressif ai-thinker mcu wireless",
                "RF_Module:ESP-12E",
                "L 1:~RST:i 3:EN:i 2:ADC:i - 9:CS0:b 10:MISO:b 11:GPIO9:b 12:GPIO10:b 13:MOSI:b 14:SCLK:b | \
                 R 18:GPIO0:b 22:TXD/GPIO1:b 17:GPIO2:b 21:RXD/GPIO3:b 19:GPIO4:b 20:GPIO5:b 6:GPIO12:b 7:GPIO13:b \
                   5:GPIO14:b 16:GPIO15:b 4:GPIO16:b | \
                 T 8:VCC:w | B 15:GND:w",
            ),
            Part(
                "ESP-01",
                "ESP8266 Wi-Fi module ESP-01, 2x4 pin header (numbering of the KiCad ESP-01 footprint)",
                "esp8266 esp-01 esp01 wifi module espressif ai-thinker wireless",
                "RF_Module:ESP-01",
                "L 7:~RST:i 6:EN:i | R 3:GPIO0:b 5:TXD/GPIO1:b 2:GPIO2:b 4:RXD/GPIO3:b | T 8:VCC:w | B 1:GND:w",
            ),
        ],
    )
}

fn boards() -> Vec<Symbol> {
    build(
        "MCU",
        &[
            Part(
                "Arduino_UNO_R3",
                "Arduino Uno R3 shield headers (numbering of the KiCad Arduino_UNO_R3 footprint)",
                "arduino uno r3 shield board module atmega328 development",
                "Module:Arduino_UNO_R3",
                "L 2:IOREF:p 3:~RESET:i 4:3V3:p 5:5V:p 8:VIN:p - 9:A0:b 10:A1:b 11:A2:b 12:A3:b 13:A4/SDA:b 14:A5/SCL:b | \
                 R 15:D0/RX:b 16:D1/TX:b 17:D2:b 18:D3:b 19:D4:b 20:D5:b 21:D6:b 22:D7:b 23:D8:b 24:D9:b 25:D10:b \
                   26:D11:b 27:D12:b 28:D13:b - 30:AREF:p 31:SDA:b 32:SCL:b | \
                 B 6:GND:w 7:GND:w 29:GND:w | N 1",
            ),
            Part(
                "Arduino_Nano",
                "Arduino Nano v3 module, 2x15 pins (numbering of the KiCad Arduino_Nano footprint)",
                "arduino nano v3 board module atmega328 development",
                "Module:Arduino_Nano",
                "L 1:D1/TX:b 2:D0/RX:b 3:~RESET:i 4:GND:w 5:D2:b 6:D3:b 7:D4:b 8:D5:b 9:D6:b 10:D7:b 11:D8:b 12:D9:b \
                   13:D10:b 14:D11:b 15:D12:b | \
                 R 30:VIN:p 29:GND:w 28:~RESET:i 27:5V:p 26:A7:i 25:A6:i 24:A5/SCL:b 23:A4/SDA:b 22:A3:b 21:A2:b \
                   20:A1:b 19:A0:b 18:AREF:p 17:3V3:p 16:D13:b",
            ),
            Part(
                "Arduino_Pro_Mini",
                "Arduino Pro Mini module, the two 12-pin rows only, numbered like a DIP-24 (1 TXO ... 12 D9, \
                 13 D10 ... 24 RAW); A4-A7 and the programming header are not included",
                "arduino pro mini board module atmega328 development sparkfun",
                "",
                "L 1:TXO:b 2:RXI:b 3:~RST:i 4:GND:w 5:D2:b 6:D3:b 7:D4:b 8:D5:b 9:D6:b 10:D7:b 11:D8:b 12:D9:b | \
                 R 24:RAW:p 23:GND:w 22:~RST:i 21:VCC:p 20:A3:b 19:A2:b 18:A1:b 17:A0:b 16:D13:b 15:D12:b 14:D11:b 13:D10:b",
            ),
            Part(
                "RaspberryPi_Pico",
                "Raspberry Pi Pico / Pico W module, 2x20 pins",
                "raspberry pi pico rp2040 board module development pico w",
                "",
                "L 1:GP0:b 2:GP1:b 3:GND:w 4:GP2:b 5:GP3:b 6:GP4:b 7:GP5:b 8:GND:w 9:GP6:b 10:GP7:b 11:GP8:b 12:GP9:b \
                   13:GND:w 14:GP10:b 15:GP11:b 16:GP12:b 17:GP13:b 18:GND:w 19:GP14:b 20:GP15:b | \
                 R 40:VBUS:p 39:VSYS:p 38:GND:w 37:3V3_EN:i 36:3V3:p 35:ADC_VREF:p 34:GP28/ADC2:b 33:AGND:w \
                   32:GP27/ADC1:b 31:GP26/ADC0:b 30:RUN:i 29:GP22:b 28:GND:w 27:GP21:b 26:GP20:b 25:GP19:b 24:GP18:b \
                   23:GND:w 22:GP17:b 21:GP16:b",
            ),
            Part(
                "WeMos_D1_mini",
                "WeMos/LOLIN D1 mini ESP8266 board, 2x8 pins (numbering of the KiCad WEMOS_D1_mini footprint)",
                "wemos lolin d1 mini esp8266 wifi board module development",
                "RF_Module:WEMOS_D1_mini_light",
                "L 1:~RST:i 2:A0:i 3:D0:b 4:D5/SCK:b 5:D6/MISO:b 6:D7/MOSI:b 7:D8/CS:b 8:3V3:p | \
                 R 16:TX:b 15:RX:b 14:D1/SCL:b 13:D2/SDA:b 12:D3:b 11:D4:b 10:GND:w 9:5V:p",
            ),
            Part(
                "ESP32_DevKitC",
                "ESP32-DevKitC V4 board, 2x19 pins, numbered like a DIP-38 with the antenna at the top \
                 (1 3V3 ... 19 5V down the left, 20 CLK ... 38 GND up the right)",
                "esp32 devkitc devkit board module development wifi bluetooth 38 pin",
                "",
                "L 1:3V3:p 2:EN:i 3:VP/IO36:i 4:VN/IO39:i 5:IO34:i 6:IO35:i 7:IO32:b 8:IO33:b 9:IO25:b 10:IO26:b \
                   11:IO27:b 12:IO14:b 13:IO12:b 14:GND:w 15:IO13:b 16:SD2/IO9:b 17:SD3/IO10:b 18:CMD/IO11:b 19:5V:p | \
                 R 38:GND:w 37:IO23:b 36:IO22:b 35:TX/IO1:b 34:RX/IO3:b 33:IO21:b 32:GND:w 31:IO19:b 30:IO18:b \
                   29:IO5:b 28:IO17:b 27:IO16:b 26:IO4:b 25:IO0:b 24:IO2:b 23:IO15:b 22:SD1/IO8:b 21:SD0/IO7:b 20:CLK/IO6:b",
            ),
            Part(
                "ESP32_DevKit_V1",
                "ESP32 DevKit V1 (DOIT) board, 2x15 pins, numbered like a DIP-30 with the antenna at the top \
                 (1 EN ... 15 VIN down the left, 16 3V3 ... 30 D23 up the right)",
                "esp32 devkit doit board module development wifi bluetooth 30 pin",
                "",
                "L 1:EN:i 2:VP/IO36:i 3:VN/IO39:i 4:IO34:i 5:IO35:i 6:IO32:b 7:IO33:b 8:IO25:b 9:IO26:b 10:IO27:b \
                   11:IO14:b 12:IO12:b 13:IO13:b 14:GND:w 15:VIN:p | \
                 R 30:IO23:b 29:IO22:b 28:TX0/IO1:b 27:RX0/IO3:b 26:IO21:b 25:IO19:b 24:IO18:b 23:IO5:b \
                   22:TX2/IO17:b 21:RX2/IO16:b 20:IO4:b 19:IO2:b 18:IO15:b 17:GND:w 16:3V3:p",
            ),
            Part(
                "BluePill_STM32F103C8",
                "Blue Pill STM32F103C8T6 board, 2x20 pins, numbered like a DIP-40 with the USB connector at the bottom \
                 (1 VBAT ... 20 GND down the left, 21 PB12 ... 40 3V3 up the right); the SWD header is not included",
                "blue pill bluepill stm32 stm32f103 board module development",
                "",
                "L 1:VBAT:p 2:PC13:b 3:PC14:b 4:PC15:b 5:PA0:b 6:PA1:b 7:PA2:b 8:PA3:b 9:PA4:b 10:PA5:b 11:PA6:b \
                   12:PA7:b 13:PB0:b 14:PB1:b 15:PB10:b 16:PB11:b 17:NRST:i 18:3V3:p 19:GND:w 20:GND:w | \
                 R 40:3V3:p 39:GND:w 38:5V:p 37:PB9:b 36:PB8:b 35:PB7:b 34:PB6:b 33:PB5:b 32:PB4:b 31:PB3:b \
                   30:PA15:b 29:PA12:b 28:PA11:b 27:PA10:b 26:PA9:b 25:PA8:b 24:PB15:b 23:PB14:b 22:PB13:b 21:PB12:b",
            ),
        ],
    )
}

fn radio() -> Vec<Symbol> {
    build(
        "Interface",
        &[Part(
            "NRF24L01_Module",
            "nRF24L01+ 2.4 GHz radio module, 2x4 pin header (numbering of the KiCad nRF24L01_Breakout footprint)",
            "nrf24l01 nrf24 radio 2.4ghz transceiver module wireless spi",
            "RF_Module:nRF24L01_Breakout",
            "L 3:CE:i 4:~CSN:i 5:SCK:i 6:MOSI:i 7:MISO:o 8:IRQ:o | T 2:VCC:w | B 1:GND:w",
        )],
    )
}

/// Pads `from` to `to` that are all the same ground.
fn grounds(from: u32, to: u32) -> String {
    (from..=to).map(|n| format!("{n}:GND:w")).collect::<Vec<_>>().join(" ")
}

fn more_radios() -> Vec<Symbol> {
    build(
        "Interface",
        &[
            Part(
                "RFM95W",
                "LoRa transceiver module 868 / 915 MHz (SX1276), SPI, 16 castellated pads; RFM96W and RFM98W for 433 MHz have the same pads",
                "lora radio transceiver module sx1276 rfm95 rfm95w rfm96 rfm98 hoperf lorawan wireless spi",
                "RF_Module:HOPERF_RFM9XW_SMD",
                "L 4:SCK:i 3:MOSI:i 2:MISO:t 5:NSS:i - 6:RESET:b | \
                 R 9:ANT:p - 14:DIO0:b 15:DIO1:b 16:DIO2:b 11:DIO3:b 12:DIO4:b 7:DIO5:b | T 13:3.3V:w | B 1:GND:w 8:GND:w 10:GND:w",
            ),
            Part(
                "RFM69HCW",
                "FSK transceiver module 433 / 868 / 915 MHz, 20 dBm, SPI, 16 castellated pads (the pads of the RFM95W)",
                "fsk radio transceiver module sx1231 rfm69 rfm69hcw hoperf wireless spi",
                "RF_Module:HOPERF_RFM9XW_SMD",
                "L 4:SCK:i 3:MOSI:i 2:MISO:t 5:NSS:i - 6:RESET:b | \
                 R 9:ANT:p - 14:DIO0:b 15:DIO1:b 16:DIO2:b 11:DIO3:b 12:DIO4:b 7:DIO5:b | T 13:3.3V:w | B 1:GND:w 8:GND:w 10:GND:w",
            ),
            Part(
                "Ra-02",
                "LoRa transceiver module 433 MHz (SX1278) with U.FL socket, SPI, 16 castellated pads",
                "lora radio transceiver module sx1278 ra-02 ai-thinker wireless spi",
                "RF_Module:Ai-Thinker-Ra-01-LoRa",
                "L 12:SCK:i 14:MOSI:i 13:MISO:t 15:NSS:i - 4:RESET:b | \
                 R 5:DIO0:b 6:DIO1:b 7:DIO2:b 8:DIO3:b 10:DIO4:b 11:DIO5:b | T 3:3.3V:w | B 1:GND:w 2:GND:w 9:GND:w 16:GND:w",
            ),
            Part(
                "nRF24L01P",
                "2.4 GHz transceiver 2 Mbit/s, SPI, QFN-20",
                "radio transceiver 2.4ghz nrf24l01 nrf24l01p nordic wireless spi qfn-20",
                "Package_DFN_QFN:QFN-20-1EP_4x4mm_P0.5mm_EP2.5x2.5mm",
                "L 3:SCK:i 4:MOSI:i 5:MISO:t 2:CSN:i 1:CE:i - 6:IRQ:o | R 12:ANT1:p 13:ANT2:p 11:VDD_PA:p - 10:XC1:p 9:XC2:p - 16:IREF:p 19:DVDD:p | \
                 T 7:VDD:w 15:VDD:w 18:VDD:w | B 8:VSS:w 14:VSS:w 17:VSS:w 20:VSS:w 21:EP:w",
            ),
            Part(
                "NEO-M8N",
                "GNSS receiver module for GPS, GLONASS, Galileo and BeiDou, 24 castellated pads",
                "gps gnss glonass galileo receiver module neo-m8n neo-6m neo-7m u-blox uart i2c",
                "RF_GPS:ublox_NEO",
                "L 21:RXD/SPI_MOSI:i 20:TXD/SPI_MISO:o 18:SDA/SPI_CS:b 19:SCL/SPI_CLK:i 2:D_SEL:i - 8:~RESET:i 1:~SAFEBOOT:i 4:EXTINT:i | \
                 R 11:RF_IN:p 9:VCC_RF:p 14:LNA_EN:o - 3:TIMEPULSE:o 6:USB_DP:b 5:USB_DM:b - 15:RESERVED:p 16:RESERVED:p 17:RESERVED:p | \
                 T 23:VCC:w 22:V_BCKP:w 7:VDD_USB:w | B 10:GND:w 12:GND:w 13:GND:w 24:GND:w",
            ),
        ],
    )
}

fn more_modules() -> Vec<Symbol> {
    let mut v = build(
        "MCU",
        &[
            Part(
                "ESP32-WROOM-32E",
                "ESP32 Wi-Fi and Bluetooth module, revision 3 chip, 38 castellated pads plus ground pad",
                "esp32 wroom wroom-32e wroom-32d wifi bluetooth ble module espressif mcu wireless",
                "",
                "L 3:EN:i - 4:SENSOR_VP:i 5:SENSOR_VN:i 6:IO34:i 7:IO35:i 8:IO32:b 9:IO33:b 10:IO25:b 11:IO26:b \
                   12:IO27:b 13:IO14:b 14:IO12:b 16:IO13:b 23:IO15:b | \
                 R 25:IO0:b 35:TXD0/IO1:b 24:IO2:b 34:RXD0/IO3:b 26:IO4:b 29:IO5:b 27:IO16:b 28:IO17:b 30:IO18:b \
                   31:IO19:b 33:IO21:b 36:IO22:b 37:IO23:b | \
                 T 2:3V3:w | B 1:GND:w 15:GND:w 38:GND:w 39:GND:w | N 17 18 19 20 21 22 32",
            ),
            Part(
                "Adafruit_Feather",
                "Feather board of any kind, 16 + 12 pins (numbering of the KiCad Adafruit_Feather footprint)",
                "feather adafruit board module development samd21 esp32 nrf52 32u4",
                "Module:Adafruit_Feather",
                "L 1:~RST:i 2:3V3:p 3:AREF:p 4:GND:w 5:A0:b 6:A1:b 7:A2:b 8:A3:b 9:A4:b 10:A5:b 11:SCK:b 12:MOSI:b 13:MISO:b 14:RX:b 15:TX:b 16:SPARE:b | \
                 R 28:VBAT:p 27:EN:i 26:USB:p 25:D13:b 24:D12:b 23:D11:b 22:D10:b 21:D9:b 20:D6:b 19:D5:b 18:SCL:b 17:SDA:b",
            ),
        ],
    );
    v.push(
        ic(
            "ESP32-S3-MINI-1",
            "MCU",
            "ESP32-S3 Wi-Fi and Bluetooth LE module, small, 65 pads",
            "esp32 esp32-s3 mini wifi bluetooth ble module espressif mcu wireless usb",
            &format!(
                "L 45:EN:i - 4:IO0:b 5:IO1:b 6:IO2:b 7:IO3:b 8:IO4:b 9:IO5:b 10:IO6:b 11:IO7:b 12:IO8:b 13:IO9:b 14:IO10:b 15:IO11:b \
                   16:IO12:b 17:IO13:b 18:IO14:b 19:IO15:b 20:IO16:b 21:IO17:b 22:IO18:b | \
                 R 23:IO19/USB_D-:b 24:IO20/USB_D+:b - 25:IO21:b 26:IO26:b 28:IO33:b 29:IO34:b 31:IO35:b 32:IO36:b 33:IO37:b 34:IO38:b \
                   35:IO39:b 36:IO40:b 37:IO41:b 38:IO42:b 39:TXD0/IO43:b 40:RXD0/IO44:b 41:IO45:b 44:IO46:b 27:IO47:b 30:IO48:b | \
                 T 3:3V3:w | B 1:GND:w 2:GND:w 42:GND:w 43:GND:w {}",
                grounds(46, 65)
            ),
        ),
    );
    v.push(
        ic(
            "ESP32-C6-MINI-1",
            "MCU",
            "ESP32-C6 RISC-V module with Wi-Fi 6, Bluetooth LE, Zigbee and Thread, small, 53 pads",
            "esp32 esp32-c6 mini risc-v wifi bluetooth ble zigbee thread matter module espressif mcu wireless",
            &format!(
                "L 8:EN:i - 12:IO0:b 13:IO1:b 5:IO2:b 6:IO3:b 9:IO4:b 10:IO5:b 15:IO6:b 16:IO7:b 22:IO8:b 23:IO9:b | \
                 R 17:IO12/USB_D-:b 18:IO13/USB_D+:b - 19:IO14:b 20:IO15:b 24:IO18:b 25:IO19:b 26:IO20:b 27:IO21:b 28:IO22:b 29:IO23:b - \
                   31:TXD0/IO16:b 30:RXD0/IO17:b | \
                 T 3:3V3:w | B 1:GND:w 2:GND:w 11:GND:w 14:GND:w {} | N 4 7 21 32 33 34 35",
                grounds(36, 53)
            ),
        ),
    );
    v
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = wireless();
    v.extend(boards());
    v.extend(radio());
    v.extend(more_radios());
    v.extend(more_modules());
    for s in &mut v {
        // Boards plug in through headers; modules are soldered parts.
        if s.name.starts_with("Arduino")
            || s.name.starts_with("Raspberry")
            || s.name.starts_with("WeMos")
            || s.name.starts_with("ESP32_DevKit")
            || s.name.starts_with("BluePill")
            || s.name.starts_with("Adafruit")
            || s.name.starts_with("Seeed")
        {
            s.prefix = "A".to_string();
        }
    }
    v
}

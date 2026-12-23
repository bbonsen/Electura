//! Sensors, and optoelectronic parts that are drawn as boxes (displays, addressable LEDs,
//! logic-output optocouplers, IR receivers).

use crate::builder::*;
use electura_core::Symbol;

const TO92: &str = "Package_TO_SOT_THT:TO-92_Inline";
const SOIC8: &str = "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm";

fn sensors() -> Vec<Symbol> {
    build(
        "Sensors",
        &[
            Part(
                "DS18B20",
                "1-Wire digital temperature sensor, TO-92 (1 GND, 2 DQ, 3 VDD)",
                "temperature sensor 1-wire onewire ds18b20 dallas digital thermometer",
                TO92,
                "L 2:DQ:b | T 3:VDD:w | B 1:GND:w",
            ),
            Part(
                "DHT11",
                "Temperature and humidity sensor, single-wire, 4 pins (1 VDD, 2 DATA, 3 NC, 4 GND)",
                "temperature humidity sensor dht11 single wire",
                "",
                "L 2:DATA:b | T 1:VDD:w | B 4:GND:w | N 3",
            ),
            Part(
                "DHT22",
                "Temperature and humidity sensor AM2302, single-wire, 4 pins (1 VDD, 2 DATA, 3 not used, 4 GND)",
                "temperature humidity sensor dht22 am2302 single wire",
                "",
                "L 2:DATA:b | T 1:VDD:w | B 4:GND:w | N 3",
            ),
            Part(
                "LM35",
                "Analog temperature sensor 10 mV/\u{b0}C, TO-92 (1 +VS, 2 VOUT, 3 GND)",
                "temperature sensor analog lm35 centigrade",
                TO92,
                "R 2:VOUT:o | T 1:+VS:w | B 3:GND:w",
            ),
            Part(
                "TMP36",
                "Analog temperature sensor 10 mV/\u{b0}C with 500 mV offset, TO-92 (1 +VS, 2 VOUT, 3 GND)",
                "temperature sensor analog tmp36 tmp35 tmp37",
                TO92,
                "R 2:VOUT:o | T 1:+VS:w | B 3:GND:w",
            ),
            Part(
                "MCP9700_SOT-23",
                "Analog temperature sensor 10 mV/\u{b0}C, SOT-23 (1 VDD, 2 VOUT, 3 GND)",
                "temperature sensor analog mcp9700 mcp9700a thermistor ic",
                "Package_TO_SOT_SMD:SOT-23",
                "R 2:VOUT:o | T 1:VDD:w | B 3:GND:w",
            ),
            Part(
                "LM75",
                "I2C digital temperature sensor with over-temperature output, 8-pin",
                "temperature sensor i2c lm75 lm75a lm75b digital thermostat",
                "",
                "L 1:SDA:b 2:SCL:i 3:OS:c | R 7:A0:i 6:A1:i 5:A2:i | T 8:VCC:w | B 4:GND:w",
            ),
            Part(
                "MAX31855",
                "Thermocouple-to-digital converter with cold-junction compensation, SPI, SOIC-8",
                "thermocouple temperature sensor spi max31855 k-type",
                SOIC8,
                "L 3:T+:p 2:T-:p | R 5:SCK:i 6:~CS:i 7:SO:t | T 4:VCC:w | B 1:GND:w | N 8",
            ),
            Part(
                "BME280",
                "Humidity, pressure and temperature sensor, I2C/SPI, LGA-8",
                "humidity pressure temperature sensor i2c spi bme280 bosch barometer environmental",
                "",
                "L 4:SCK:i 3:SDI:b 5:SDO:b 2:CSB:i | T 8:VDD:w 6:VDDIO:w | B 1:GND:w 7:GND:w",
            ),
            Part(
                "BMP280",
                "Pressure and temperature sensor, I2C/SPI, LGA-8",
                "pressure temperature sensor i2c spi bmp280 bosch barometer altitude",
                "",
                "L 4:SCK:i 3:SDI:b 5:SDO:b 2:CSB:i | T 8:VDD:w 6:VDDIO:w | B 1:GND:w 7:GND:w",
            ),
            Part(
                "SHT3x",
                "Humidity and temperature sensor SHT30/SHT31/SHT35, I2C, DFN-8 (pin 7 R: tie to VSS)",
                "humidity temperature sensor i2c sht30 sht31 sht35 sht3x sensirion",
                "",
                "L 1:SDA:b 4:SCL:i 2:ADDR:i 6:~RESET:i | R 3:ALERT:o - 7:R:p | T 5:VDD:w | B 8:VSS:w 9:EP:p",
            ),
            Part(
                "MPU-6050",
                "6-axis accelerometer and gyroscope, I2C, QFN-24",
                "accelerometer gyroscope imu motion sensor i2c mpu6050 mpu-6050 invensense 6-axis",
                "",
                "L 23:SCL:i 24:SDA:b 9:AD0:i - 11:FSYNC:i 1:CLKIN:i | \
                 R 12:INT:o - 6:AUX_DA:b 7:AUX_CL:o - 10:REGOUT:p 20:CPOUT:p | \
                 T 13:VDD:w 8:VLOGIC:w | B 18:GND:w | N 2 3 4 5 14 15 16 17 19 21 22",
            ),
            Part(
                "ADXL345",
                "3-axis accelerometer, I2C/SPI, LGA-14 (pins 3 and 11 reserved)",
                "accelerometer motion sensor i2c spi adxl345 adxl343 3-axis",
                "",
                "L 14:SCL/SCLK:i 13:SDA/SDI/SDIO:b 12:SDO/ADDR:b 7:~CS:i | R 8:INT1:o 9:INT2:o - 3:RES:p 11:RES:p | \
                 T 6:VS:w 1:VDDIO:w | B 2:GND:w 4:GND:w 5:GND:w | N 10",
            ),
            Part(
                "HC-SR04",
                "Ultrasonic distance sensor module, 4-pin header (1 VCC, 2 TRIG, 3 ECHO, 4 GND)",
                "ultrasonic distance range sensor module hc-sr04 sonar",
                "",
                "L 2:TRIG:i 3:ECHO:o | T 1:VCC:w | B 4:GND:w",
            ),
        ],
    )
}

fn opto() -> Vec<Symbol> {
    let mut v = build(
        "Opto",
        &[
            Part(
                "6N137",
                "High-speed 10 MBd optocoupler with logic output and enable, 8-pin",
                "optocoupler optoisolator opto isolator high speed logic 6n137",
                "",
                "L 2:A:p 3:K:p | R 6:VO:c 7:EN:i | T 8:VCC:w | B 5:GND:w | N 1 4",
            ),
            Part(
                "TSOP382xx",
                "Infrared remote-control receiver module (1 OUT, 2 GND, 3 VS), e.g. TSOP38238",
                "infrared ir receiver remote control tsop382 tsop38238 38khz",
                "",
                "R 1:OUT:o | T 3:VS:w | B 2:GND:w",
            ),
            Part(
                "WS2812B",
                "Addressable RGB LED with integrated driver, 5050 package (1 VDD, 2 DOUT, 3 VSS, 4 DIN)",
                "led rgb addressable neopixel ws2812 ws2812b pixel smart",
                "LED_SMD:LED_WS2812B_PLCC4_5.0x5.0mm_P3.2mm",
                "L 4:DIN:i | R 2:DOUT:o | T 1:VDD:w | B 3:VSS:w",
            ),
            Part(
                "7Segment_CA",
                "7-segment LED display, one digit, common anode, standard 10-pin pinout (5161BS, SA56-11)",
                "7-segment seven segment led display digit common anode 5161bs sa56",
                "",
                "L 7:A:p 6:B:p 4:C:p 2:D:p 1:E:p 9:F:p 10:G:p 5:DP:p | R 3:CA:p 8:CA:p",
            ),
            Part(
                "7Segment_CC",
                "7-segment LED display, one digit, common cathode, standard 10-pin pinout (5161AS, SC56-11)",
                "7-segment seven segment led display digit common cathode 5161as sc56",
                "",
                "L 7:A:p 6:B:p 4:C:p 2:D:p 1:E:p 9:F:p 10:G:p 5:DP:p | R 3:CC:p 8:CC:p",
            ),
            Part(
                "7Segment_4Digit_CA",
                "7-segment LED display, four digits multiplexed, common anode, 12-pin pinout (5641BS, CA56-12)",
                "7-segment seven segment led display 4 digit multiplexed common anode 5641bs ca56 clock",
                "",
                "L 11:A:p 7:B:p 4:C:p 2:D:p 1:E:p 10:F:p 5:G:p 3:DP:p | R 12:DIG1:p 9:DIG2:p 8:DIG3:p 6:DIG4:p",
            ),
            Part(
                "7Segment_4Digit_CC",
                "7-segment LED display, four digits multiplexed, common cathode, 12-pin pinout (5641AS, CC56-12)",
                "7-segment seven segment led display 4 digit multiplexed common cathode 5641as cc56 clock",
                "",
                "L 11:A:p 7:B:p 4:C:p 2:D:p 1:E:p 10:F:p 5:G:p 3:DP:p | R 12:DIG1:p 9:DIG2:p 8:DIG3:p 6:DIG4:p",
            ),
            Part(
                "LCD_1602",
                "Character LCD 16x2 with HD44780 controller, 16-pin header",
                "lcd display character 1602 16x2 2004 hd44780 alphanumeric",
                "",
                "L 4:RS:i 5:R/W:i 6:E:i - 7:D0:b 8:D1:b 9:D2:b 10:D3:b 11:D4:b 12:D5:b 13:D6:b 14:D7:b | \
                 R 3:VO:p - 15:LED+:p 16:LED-:p | T 2:VDD:w | B 1:VSS:w",
            ),
            Part(
                "OLED_I2C_GND_VCC_SCL_SDA",
                "OLED display module (SSD1306 / SH1106), I2C, 4-pin header in the order GND, VCC, SCL, SDA",
                "oled display module i2c ssd1306 sh1106 0.96 1.3 128x64",
                "",
                "L 3:SCL:i 4:SDA:b | T 2:VCC:w | B 1:GND:w",
            ),
            Part(
                "OLED_I2C_VCC_GND_SCL_SDA",
                "OLED display module (SSD1306 / SH1106), I2C, 4-pin header in the order VCC, GND, SCL, SDA",
                "oled display module i2c ssd1306 sh1106 0.96 1.3 128x64",
                "",
                "L 3:SCL:i 4:SDA:b | T 1:VCC:w | B 2:GND:w",
            ),
        ],
    );
    for s in &mut v {
        if s.name.starts_with("7Segment") || s.name.starts_with("LCD") || s.name.starts_with("OLED") {
            s.prefix = "DS".to_string();
        }
        if s.name == "WS2812B" {
            s.prefix = "D".to_string();
        }
    }
    v
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = sensors();
    v.extend(opto());
    v
}

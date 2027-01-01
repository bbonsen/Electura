//! More sensors: climate, temperature, motion, magnetism, light, distance and touch. The best
//! known are in `ics_sensors`.

use crate::builder::*;
use electura_core::Symbol;

const CAT: &str = "Sensors";

const SOT23: &str = "Package_TO_SOT_SMD:SOT-23";
const SOT23_6: &str = "Package_TO_SOT_SMD:SOT-23-6";
const SOT563: &str = "Package_TO_SOT_SMD:SOT-563";
const SOIC8: &str = "Package_SO:SOIC-8_3.9x4.9mm_P1.27mm";
const WSON6: &str = "Package_SON:WSON-6-1EP_2x2mm_P0.65mm_EP1x1.6mm";

fn climate() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "SHT4x",
                "Humidity and temperature sensor SHT40/SHT41/SHT45, I2C, DFN-4",
                "humidity temperature sensor i2c sht40 sht41 sht45 sht4x sensirion",
                "Sensor_Humidity:Sensirion_DFN-4_1.5x1.5mm_P0.8mm_SHT4x_NoCentralPad",
                "L 1:SDA:b 2:SCL:i | T 3:VDD:w | B 4:VSS:w",
            ),
            Part(
                "SHTC3",
                "Humidity and temperature sensor for battery supply, I2C, DFN-4",
                "humidity temperature sensor i2c shtc3 sensirion low power",
                "",
                "L 3:SDA:b 2:SCL:i | T 1:VDD:w | B 4:VSS:w 5:EP:p",
            ),
            Part(
                "Si7021",
                "Humidity and temperature sensor, I2C, DFN-6",
                "humidity temperature sensor i2c si7021 si7021-a20 htu21d gy-21",
                "",
                "L 1:SDA:b 6:SCL:i | T 5:VDD:w | B 2:GND:w 7:EP:w | N 3 4",
            ),
            Part(
                "HDC1080",
                "Humidity and temperature sensor, I2C, WSON-6",
                "humidity temperature sensor i2c hdc1080 texas",
                "",
                "L 1:SDA:b 6:SCL:i | T 5:VDD:w | B 2:GND:w 7:EP:p | N 3 4",
            ),
            Part(
                "BME680",
                "Gas, humidity, pressure and temperature sensor, I2C/SPI, LGA-8",
                "humidity pressure temperature gas voc air quality sensor i2c spi bme680 bme688 bosch",
                "Package_LGA:Bosch_LGA-8_3x3mm_P0.8mm_ClockwisePinNumbering",
                "L 4:SCK:i 3:SDI:b 5:SDO:b 2:CSB:i | T 8:VDD:w 6:VDDIO:w | B 1:GND:w 7:GND:w",
            ),
            Part(
                "LPS22HB",
                "Barometric pressure sensor 260 to 1260 hPa, I2C/SPI, LGA-10",
                "pressure barometer altitude sensor i2c spi lps22hb st",
                "",
                "L 2:SCL/SPC:i 4:SDA/SDI:b 5:SA0/SDO:b 6:CS:i | R 7:INT_DRDY:o | T 10:VDD:w 1:VDDIO:w | B 8:GND:w 9:GND:w 3:RES:w",
            ),
            Part(
                "MS5611",
                "Barometric pressure sensor 10 to 1200 mbar for altimeters, I2C/SPI",
                "pressure barometer altitude sensor i2c spi ms5611 ms5611-01ba gy-63",
                "",
                "L 8:SCLK:i 7:SDI/SDA:b 6:SDO:o 4:CSB:i 5:CSB:i 2:PS:i | T 1:VDD:w | B 3:GND:w",
            ),
            Part(
                "CCS811",
                "Air-quality sensor for volatile organic compounds, I2C, LGA-10",
                "gas air quality voc co2 sensor i2c ccs811 ams",
                "",
                "L 9:SDA:b 10:SCL:i 1:ADDR:i 2:~RESET:i 7:~WAKE:i | R 3:~INT:c - 4:PWM:p 5:SENSE:p 8:AUX:p | T 6:VDD:w | B 11:EP:w",
            ),
        ],
    )
}

fn temperature() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "TMP102",
                "I2C digital temperature sensor 0.5 \u{b0}C with alert output, SOT-563",
                "temperature sensor i2c tmp102 tmp112 texas digital thermostat sot-563",
                SOT563,
                "L 6:SDA:b 1:SCL:i 4:ADD0:i | R 3:ALERT:c | T 5:V+:w | B 2:GND:w",
            ),
            Part(
                "TMP117",
                "I2C digital temperature sensor 0.1 \u{b0}C with alert output, WSON-6",
                "temperature sensor i2c tmp117 tmp116 texas precise digital wson-6",
                WSON6,
                "L 6:SDA:b 1:SCL:i 4:ADD0:i | R 3:ALERT:c | T 5:V+:w | B 2:GND:w 7:EP:p",
            ),
            Part(
                "MCP9808",
                "I2C digital temperature sensor 0.25 \u{b0}C with alert output, MSOP-8",
                "temperature sensor i2c mcp9808 microchip digital thermostat msop-8",
                "Package_SO:MSOP-8_3x3mm_P0.65mm",
                "L 1:SDA:b 2:SCL:i 7:A0:i 6:A1:i 5:A2:i | R 3:ALERT:c | T 8:VDD:w | B 4:GND:w",
            ),
            Part(
                "DS18B20Z",
                "1-Wire digital temperature sensor, SOIC-8",
                "temperature sensor 1-wire onewire ds18b20 ds18b20z dallas digital thermometer soic-8",
                SOIC8,
                "L 4:DQ:b | T 3:VDD:w | B 5:GND:w | N 1 2 6 7 8",
            ),
            Part(
                "MAX31856",
                "Thermocouple-to-digital converter for all common types, with linearisation, SPI, TSSOP-14",
                "thermocouple temperature sensor adc spi max31856 type k j t n s r tssop-14",
                "Package_SO:TSSOP-14_4.4x5mm_P0.65mm",
                "L 4:T+:p 3:T-:p 2:BIAS:p | R 10:SCK:i 12:SDI:i 11:SDO:t 9:~CS:i - 7:~DRDY:o 13:~FAULT:o | T 5:AVDD:w 8:DVDD:w | B 1:AGND:w 14:DGND:w | N 6",
            ),
            Part(
                "MAX31865",
                "Converter for platinum resistance thermometers PT100 and PT1000, SPI, SSOP-20",
                "rtd pt100 pt1000 temperature sensor adc spi max31865 max31865xap ssop-20",
                "Package_SO:SSOP-20_5.3x7.2mm_P0.65mm",
                "L 4:BIAS:p 5:REFIN+:p 6:REFIN-:p 7:ISENSOR:p - 8:FORCE+:p 9:FORCE2:p 10:RTDIN+:p 11:RTDIN-:p 12:FORCE-:p | \
                 R 15:SCLK:i 14:SDI:i 17:SDO:t 16:~CS:i - 1:~DRDY:o | T 3:VDD:w 2:DVDD:w | B 19:GND1:w 13:GND2:w 18:DGND:w | N 20",
            ),
        ],
    )
}

fn motion() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "LSM6DS3",
                "Six-axis motion sensor: accelerometer and gyroscope, I2C/SPI, LGA-14",
                "accelerometer gyroscope imu 6-axis i2c spi lsm6ds3 lsm6dso lsm6dsl st",
                "Package_LGA:LGA-14_3x2.5mm_P0.5mm_LayoutBorder3x4y",
                "L 13:SCL:i 14:SDA:b 1:SDO/SA0:b 12:CS:i - 2:SDX:b 3:SCX:b | R 4:INT1:o 9:INT2:o | T 8:VDD:w 5:VDDIO:w | B 6:GND:w 7:GND:w | N 10 11",
            ),
            Part(
                "LIS3DH",
                "Three-axis accelerometer 2 to 16 g, low power, I2C/SPI, LGA-16",
                "accelerometer 3-axis i2c spi lis3dh st motion tap",
                "Package_LGA:LGA-16_3x3mm_P0.5mm_LayoutBorder3x5y",
                "L 4:SCL/SPC:i 6:SDA/SDI:b 7:SDO/SA0:b 8:CS:i - 16:ADC1:i 15:ADC2:i 13:ADC3:i | R 11:INT1:o 9:INT2:o | \
                 T 14:VDD:w 1:VDDIO:w | B 5:GND:w 12:GND:w 10:RES:w | N 2 3",
            ),
            Part(
                "BMI160",
                "Six-axis motion sensor: accelerometer and gyroscope, low power, I2C/SPI, LGA-14",
                "accelerometer gyroscope imu 6-axis i2c spi bmi160 bosch",
                "Package_LGA:Bosch_LGA-14_3x2.5mm_P0.5mm",
                "L 13:SCX:i 14:SDX:b 1:SDO:b 12:CSB:i - 2:ASDX:b 3:ASCX:b 10:OCSB:p 11:OSDO:p | R 4:INT1:o 9:INT2:o | T 8:VDD:w 5:VDDIO:w | B 7:GND:w 6:GNDIO:w",
            ),
            Part(
                "MPU-9250",
                "Nine-axis motion sensor: accelerometer, gyroscope and compass, I2C/SPI, QFN-24",
                "accelerometer gyroscope magnetometer compass imu 9-axis i2c spi mpu9250 mpu-9250 invensense",
                "",
                "L 23:SCL/SCLK:i 24:SDA/SDI:b 9:AD0/SDO:b 22:~CS:i - 11:FSYNC:i 7:AUX_CL:b 21:AUX_DA:b | \
                 R 12:INT:o - 10:REGOUT:p 1:RESV:p 19:RESV:p | T 13:VDD:w 8:VDDIO:w | B 18:GND:w 20:RESV:w | N 2 3 4 5 6 14 15 16 17",
            ),
            Part(
                "ICM-20948",
                "Nine-axis motion sensor: accelerometer, gyroscope and compass, low power, 1.8 V I2C/SPI, QFN-24",
                "accelerometer gyroscope magnetometer compass imu 9-axis i2c spi icm20948 icm-20948 invensense tdk",
                "",
                "L 23:SCL/SCLK:i 24:SDA/SDI:b 9:AD0/SDO:b 22:~CS:i - 11:FSYNC:i 7:AUX_CL:b 21:AUX_DA:b | \
                 R 12:INT1:o 19:RESV:p - 10:REGOUT:p | T 13:VDD:w 8:VDDIO:w | B 18:GND:w 20:RESV:w | N 1 2 3 4 5 6 14 15 16 17",
            ),
            Part(
                "BNO055",
                "Nine-axis orientation sensor with its own processor, I2C/UART, LGA-28",
                "accelerometer gyroscope magnetometer compass imu 9-axis orientation fusion i2c uart bno055 bosch",
                "",
                "L 19:COM1/SCL:b 20:COM0/SDA:b 18:COM2:b 17:COM3:i 5:PS1:i 6:PS0:i - 11:~RESET:i 4:~BOOT_LOAD_PIN:i | \
                 R 14:INT:o 10:~BL_IND:o - 9:CAP:p 26:XOUT32:p 27:XIN32:p | T 3:VDD:w 28:VDDIO:w | B 2:GND:w 25:GNDIO:w 15:PIN15:w 16:PIN16:w | \
                 N 1 7 8 12 13 21 22 23 24",
            ),
            Part(
                "LIS3MDL",
                "Three-axis magnetometer 4 to 16 gauss, I2C/SPI, LGA-12",
                "magnetometer compass 3-axis i2c spi lis3mdl st",
                "",
                "L 1:SCL/SPC:i 11:SDA/SDI:b 9:SDO/SA1:b 10:CS:i | R 7:INT:o 8:DRDY:o - 4:C1:p | T 5:VDD:w 6:VDDIO:w | B 3:GND:w 2:RES:w 12:RES:w",
            ),
        ],
    )
}

fn magnetic() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "A1101",
                "Hall-effect switch for one pole, 3.8 to 24 V, SOT-23 (1 VCC, 2 VOUT, 3 GND)",
                "hall sensor magnetic switch unipolar a1101 a3144 allegro sot-23",
                SOT23,
                "R 2:VOUT:c | T 1:VCC:w | B 3:GND:w",
            ),
            Part(
                "A3144",
                "Hall-effect switch for one pole, 4.5 to 24 V, TO-92 flat (1 VCC, 2 GND, 3 VOUT)",
                "hall sensor magnetic switch unipolar a3144 a1101 44e allegro tachometer",
                "",
                "R 3:VOUT:c | T 1:VCC:w | B 2:GND:w",
            ),
            Part(
                "A1302",
                "Linear Hall-effect sensor 1.3 mV/G, SOT-23 (1 VCC, 2 VOUT, 3 GND)",
                "hall sensor magnetic linear analog a1302 a1301 allegro sot-23",
                SOT23,
                "R 2:VOUT:o | T 1:VCC:w | B 3:GND:w",
            ),
            Part(
                "DRV5055",
                "Linear Hall-effect sensor 3.3 or 5 V, SOT-23 (1 VCC, 2 OUT, 3 GND)",
                "hall sensor magnetic linear analog drv5055 texas sot-23 keyboard",
                SOT23,
                "R 2:OUT:o | T 1:VCC:w | B 3:GND:w",
            ),
        ],
    )
}

fn light_and_touch() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "VL53L0X",
                "Laser distance sensor to 2 m, time of flight, I2C",
                "distance range tof time of flight laser lidar sensor i2c vl53l0x st",
                "OptoDevice:ST_VL53L0X",
                "L 9:SDA:b 10:SCL:i 5:XSHUT:i | R 7:GPIO1:c | T 11:AVDD:w 1:AVDDVCSEL:w | B 3:GND:w 4:GND2:w 6:GND3:w 12:GND4:w 2:AVSSVCSEL:w | N 8",
            ),
            Part(
                "VL53L1X",
                "Laser distance sensor to 4 m, time of flight, I2C",
                "distance range tof time of flight laser lidar sensor i2c vl53l1x st",
                "",
                "L 9:SDA:b 10:SCL:i 5:XSHUT:i | R 7:GPIO1:c | T 11:AVDD:w 1:AVDDVCSEL:w | B 3:GND:w 4:GND2:w 6:GND3:w 12:GND4:w 2:AVSSVCSEL:w | N 8",
            ),
            Part(
                "APDS-9960",
                "Gesture, proximity, colour and ambient-light sensor, I2C",
                "gesture proximity colour color rgb light sensor i2c apds9960 apds-9960 broadcom",
                "",
                "L 1:SDA:b 7:SCL:i 2:~INT:c | R 5:LEDA:p 4:LEDK:p 3:LDR:p | T 8:VDD:w | B 6:GND:w",
            ),
            Part(
                "TSL2591",
                "Ambient-light sensor with a wide range, visible and infrared, I2C, DFN-6",
                "light lux ambient sensor i2c tsl2591 tsl25911 ams",
                "",
                "L 6:SDA:b 1:SCL:i 2:INT:c | T 5:VDD:w | B 3:GND:w | N 4",
            ),
            Part(
                "LTR-303ALS",
                "Ambient-light sensor 0.01 to 64k lux, I2C, DFN-6",
                "light lux ambient sensor i2c ltr303 ltr-303als lite-on",
                "",
                "L 6:SDA:b 4:SCL:i 5:INT:c | T 1:VDD:w | B 3:GND:w | N 2",
            ),
            Part(
                "MAX30102",
                "Pulse-oximeter and heart-rate sensor with LEDs, I2C",
                "heart rate pulse oximeter spo2 optical sensor i2c max30102 max30100",
                "",
                "L 3:SDA:b 2:SCL:i 13:~INT:c | T 11:VDD:w 9:VLED+:w 10:VLED+:w | B 12:GND:w 4:PGND:w | N 1 5 6 7 8 14",
            ),
            Part(
                "MPR121",
                "Capacitive touch controller for 12 electrodes, I2C, QFN-20",
                "touch capacitive sensor keypad proximity i2c mpr121 mpr121qr2 nxp",
                "",
                "L 3:SDA:b 2:SCL:i 4:ADDR:i 1:~IRQ:c - 7:REXT:p 5:VREG:p | \
                 R 8:ELE0:p 9:ELE1:p 10:ELE2:p 11:ELE3:p 12:ELE4:p 13:ELE5:p 14:ELE6:p 15:ELE7:p 16:ELE8:p 17:ELE9:p 18:ELE10:p 19:ELE11:p | \
                 T 20:VDD:w | B 6:VSS:w",
            ),
            Part(
                "AT42QT1010",
                "Capacitive touch sensor for one key, SOT-23-6",
                "touch capacitive sensor button single key at42qt1010 qtouch sot-23-6",
                SOT23_6,
                "L 3:SNSK:p 4:SNS:p 6:SYNC:i | R 1:OUT:o | T 5:VDD:w | B 2:VSS:w",
            ),
        ],
    )
}

pub(crate) fn symbols() -> Vec<Symbol> {
    let mut v = climate();
    v.extend(temperature());
    v.extend(motion());
    v.extend(magnetic());
    v.extend(light_and_touch());
    v
}

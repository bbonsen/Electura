//! Microcontrollers as box symbols. Pins are grouped by function and port, supply pins on the
//! top and bottom edges.

use crate::builder::*;
use electura_core::Symbol;

const CAT: &str = "MCU";

pub(crate) fn symbols() -> Vec<Symbol> {
    build(
        CAT,
        &[
            Part(
                "ATmega328P-PU",
                "8-bit AVR microcontroller, 32 KB flash, DIP-28 (Arduino Uno)",
                "microcontroller mcu avr atmega328 atmega328p arduino uno dip-28 8-bit",
                "Package_DIP:DIP-28_W7.62mm",
                "L 1:~RESET/PC6:b - 9:XTAL1/PB6:b 10:XTAL2/PB7:b - 21:AREF:p - \
                   23:PC0/ADC0:b 24:PC1/ADC1:b 25:PC2/ADC2:b 26:PC3/ADC3:b 27:PC4/SDA:b 28:PC5/SCL:b | \
                 R 2:PD0/RXD:b 3:PD1/TXD:b 4:PD2/INT0:b 5:PD3/INT1:b 6:PD4:b 11:PD5:b 12:PD6:b 13:PD7:b - \
                   14:PB0:b 15:PB1/OC1A:b 16:PB2/SS:b 17:PB3/MOSI:b 18:PB4/MISO:b 19:PB5/SCK:b | \
                 T 7:VCC:w 20:AVCC:w | B 8:GND:w 22:GND:w",
            ),
            Part(
                "ATmega328P-AU",
                "8-bit AVR microcontroller, 32 KB flash, TQFP-32 (Arduino Nano / Pro Mini)",
                "microcontroller mcu avr atmega328 atmega328p arduino nano tqfp-32 8-bit",
                "Package_QFP:TQFP-32_7x7mm_P0.8mm",
                "L 29:~RESET/PC6:b - 7:XTAL1/PB6:b 8:XTAL2/PB7:b - 20:AREF:p - \
                   23:PC0/ADC0:b 24:PC1/ADC1:b 25:PC2/ADC2:b 26:PC3/ADC3:b 27:PC4/SDA:b 28:PC5/SCL:b 19:ADC6:i 22:ADC7:i | \
                 R 30:PD0/RXD:b 31:PD1/TXD:b 32:PD2/INT0:b 1:PD3/INT1:b 2:PD4:b 9:PD5:b 10:PD6:b 11:PD7:b - \
                   12:PB0:b 13:PB1/OC1A:b 14:PB2/SS:b 15:PB3/MOSI:b 16:PB4/MISO:b 17:PB5/SCK:b | \
                 T 4:VCC:w 6:VCC:w 18:AVCC:w | B 3:GND:w 5:GND:w 21:GND:w",
            ),
            Part(
                "ATmega32U4-AU",
                "8-bit AVR microcontroller with USB, 32 KB flash, TQFP-44 (Arduino Leonardo / Pro Micro)",
                "microcontroller mcu avr atmega32u4 usb arduino leonardo pro micro tqfp-44 8-bit",
                "Package_QFP:TQFP-44_10x10mm_P0.8mm",
                "L 13:~RESET:i - 17:XTAL1:i 16:XTAL2:o - 42:AREF:p - 7:VBUS:i 4:D+:b 3:D-:b 6:UCAP:p - \
                   1:PE6/INT6:b 33:PE2/~HWB:b - \
                   41:PF0/ADC0:b 40:PF1/ADC1:b 39:PF4/ADC4:b 38:PF5/ADC5:b 37:PF6/ADC6:b 36:PF7/ADC7:b | \
                 R 8:PB0/SS:b 9:PB1/SCLK:b 10:PB2/MOSI:b 11:PB3/MISO:b 28:PB4:b 29:PB5:b 30:PB6:b 12:PB7:b - \
                   31:PC6:b 32:PC7:b - \
                   18:PD0/SCL:b 19:PD1/SDA:b 20:PD2/RXD1:b 21:PD3/TXD1:b 25:PD4:b 22:PD5:b 26:PD6:b 27:PD7:b | \
                 T 14:VCC:w 34:VCC:w 24:AVCC:w 44:AVCC:w 2:UVCC:w | \
                 B 15:GND:w 23:GND:w 35:GND:w 43:GND:w 5:UGND:w",
            ),
            Part(
                "ATtiny85",
                "8-bit AVR microcontroller, 8 KB flash, 8-pin (DIP-8 / SOIC-8)",
                "microcontroller mcu avr attiny85 attiny45 attiny25 digispark 8-pin 8-bit",
                "",
                "L 1:~RESET/PB5:b 2:PB3/XTAL1:b 3:PB4/XTAL2:b | R 5:PB0/MOSI:b 6:PB1/MISO:b 7:PB2/SCK:b | \
                 T 8:VCC:w | B 4:GND:w",
            ),
            Part(
                "ATtiny13A",
                "8-bit AVR microcontroller, 1 KB flash, 8-pin (DIP-8 / SOIC-8)",
                "microcontroller mcu avr attiny13 attiny13a 8-pin 8-bit",
                "",
                "L 1:~RESET/PB5:b 2:PB3:b 3:PB4:b | R 5:PB0/MOSI:b 6:PB1/MISO:b 7:PB2/SCK:b | T 8:VCC:w | B 4:GND:w",
            ),
            Part(
                "PIC16F628A",
                "8-bit PIC microcontroller, 2K words flash, 18-pin (DIP-18 / SOIC-18)",
                "microcontroller mcu pic pic16 pic16f628 pic16f628a microchip 8-bit",
                "",
                "L 4:~MCLR/RA5:i 16:RA7/OSC1:b 15:RA6/OSC2:b - \
                   17:RA0/AN0:b 18:RA1/AN1:b 1:RA2/AN2:b 2:RA3/AN3:b 3:RA4/T0CKI:b | \
                 R 6:RB0/INT:b 7:RB1/RX:b 8:RB2/TX:b 9:RB3/CCP1:b 10:RB4/PGM:b 11:RB5:b 12:RB6/PGC:b 13:RB7/PGD:b | \
                 T 14:VDD:w | B 5:VSS:w",
            ),
            Part(
                "STM32F103C8T6",
                "32-bit ARM Cortex-M3 microcontroller, 64 KB flash, 72 MHz, LQFP-48 (Blue Pill)",
                "microcontroller mcu stm32 stm32f1 stm32f103 arm cortex-m3 blue pill lqfp-48 32-bit",
                "Package_QFP:LQFP-48_7x7mm_P0.5mm",
                "L 7:NRST:i 44:BOOT0:i - 5:PD0/OSC_IN:b 6:PD1/OSC_OUT:b - 2:PC13:b 3:PC14/OSC32_IN:b 4:PC15/OSC32_OUT:b - \
                   18:PB0:b 19:PB1:b 20:PB2/BOOT1:b 39:PB3:b 40:PB4:b 41:PB5:b 42:PB6:b 43:PB7:b 45:PB8:b 46:PB9:b \
                   21:PB10:b 22:PB11:b 25:PB12:b 26:PB13:b 27:PB14:b 28:PB15:b | \
                 R 10:PA0:b 11:PA1:b 12:PA2:b 13:PA3:b 14:PA4:b 15:PA5:b 16:PA6:b 17:PA7:b 29:PA8:b 30:PA9:b \
                   31:PA10:b 32:PA11:b 33:PA12:b 34:PA13/SWDIO:b 37:PA14/SWCLK:b 38:PA15:b | \
                 T 1:VBAT:w 24:VDD:w 36:VDD:w 48:VDD:w 9:VDDA:w | B 23:VSS:w 35:VSS:w 47:VSS:w 8:VSSA:w",
            ),
            Part(
                "STM32F030F4P6",
                "32-bit ARM Cortex-M0 microcontroller, 16 KB flash, 48 MHz, TSSOP-20",
                "microcontroller mcu stm32 stm32f0 stm32f030 arm cortex-m0 tssop-20 32-bit",
                "Package_SO:TSSOP-20_4.4x6.5mm_P0.65mm",
                "L 4:NRST:i 1:BOOT0:i - 2:PF0/OSC_IN:b 3:PF1/OSC_OUT:b - 14:PB1:b | \
                 R 6:PA0:b 7:PA1:b 8:PA2:b 9:PA3:b 10:PA4:b 11:PA5:b 12:PA6:b 13:PA7:b 17:PA9:b 18:PA10:b \
                   19:PA13/SWDIO:b 20:PA14/SWCLK:b | \
                 T 16:VDD:w 5:VDDA:w | B 15:VSS:w",
            ),
            Part(
                "RP2040",
                "Dual-core ARM Cortex-M0+ microcontroller, 133 MHz, external QSPI flash, QFN-56",
                "microcontroller mcu rp2040 raspberry pi pico arm cortex-m0+ qfn-56 32-bit",
                "Package_DFN_QFN:QFN-56-1EP_7x7mm_P0.4mm_EP3.2x3.2mm",
                "L 26:RUN:i 19:TESTEN:i - 20:XIN:i 21:XOUT:o - 24:SWCLK:i 25:SWDIO:b - 47:USB_DP:b 46:USB_DM:b - \
                   56:~QSPI_SS:b 52:QSPI_SCLK:o 53:QSPI_SD0:b 55:QSPI_SD1:b 54:QSPI_SD2:b 51:QSPI_SD3:b - \
                   45:VREG_VOUT:W | \
                 R 2:GPIO0:b 3:GPIO1:b 4:GPIO2:b 5:GPIO3:b 6:GPIO4:b 7:GPIO5:b 8:GPIO6:b 9:GPIO7:b 11:GPIO8:b \
                   12:GPIO9:b 13:GPIO10:b 14:GPIO11:b 15:GPIO12:b 16:GPIO13:b 17:GPIO14:b 18:GPIO15:b 27:GPIO16:b \
                   28:GPIO17:b 29:GPIO18:b 30:GPIO19:b 31:GPIO20:b 32:GPIO21:b 34:GPIO22:b 35:GPIO23:b 36:GPIO24:b \
                   37:GPIO25:b 38:GPIO26/ADC0:b 39:GPIO27/ADC1:b 40:GPIO28/ADC2:b 41:GPIO29/ADC3:b | \
                 T 1:IOVDD:w 10:IOVDD:w 22:IOVDD:w 33:IOVDD:w 42:IOVDD:w 49:IOVDD:w 23:DVDD:w 50:DVDD:w \
                   48:USB_VDD:w 43:ADC_AVDD:w 44:VREG_VIN:w | \
                 B 57:GND:w",
            ),
        ],
    )
}

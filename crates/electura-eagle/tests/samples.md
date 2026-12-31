# Designs the ignored tests were run with

These files are not in the repository: Eagle files carry copies of Eagle's own libraries. They can
be fetched from the public repositories below, at the commit named. Put them in one folder (each
`.sch` next to its `.brd`) and name that folder in `ELECTURA_EAGLE_SAMPLES`.

| Design | Repository and commit | Licence | What it has |
|---|---|---|---|
| `chargerDischarger.V6` | github.com/DeltaLabo/cell_charger_discharger `f4b147c3a360d7cbbb1ae5212a030ed0826eb06c` | MIT | modules, curved lines |
| `TINRS-SimpleMixer`, `MIDICV` | github.com/ThisIsNotRocketScience/Eurorack-Modules `c25d133181b6601075f49ec451a3f781ab2493f3` | MIT | modules, a pin on two nets |
| `femtoUSB_r1.0.1-rgb`, `atmel-samd21.lbr` | github.com/femtoduino/femto-usb `3b0757e438f7e71c113634b8b79e3e4c98cc137e` | MIT | small SMD board, a library |
| `TinyLispComputer` | github.com/technoblogy/tiny-lisp-computer `e67fc23e863930f691a6140dedca76b3cb53e701` | MIT | lines that touch other nets |
| `daq-beaglebone` | github.com/google/prudaq `8ef53f45aab16a095edc50d1e144e191d13303c1` | Apache-2.0 | a bus, 225 curved tracks |
| `BeagleBone_Black_Wireless` | github.com/jadonk/beaglebone-black-wireless `99533ffc244bae6a579e2064a43dfab9b6fb3c55` | CC-BY-4.0 | six copper layers, 1510 pads |

The fixtures in `fixtures/` were written by hand for these tests and contain nothing of Eagle's
libraries.

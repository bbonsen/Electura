# Public designs for the comparison tests

None of these files is in this repository. `tests/samples.rs` reads them from the folder in
`ELECTURA_ALTIUM_SAMPLES`. Chosen for their licence and for what is in them; about 59 MB in all.

| Design | Commit | Licence |
|---|---|---|
| github.com/pms67/LeDSP-Audio-SoM (`hw_design/`) | `fa37d7161a38cb1b083bdf1d2239660dbda70c01` | MIT |
| github.com/nodemcu/nodemcu-devkit-v1.0 | `7cb0a330a25fad85e701c768ef46064c17d54446` | MIT |
| github.com/benjaminpaik/WaveSketchHW | `762be42c367b31a240f904b85fa53773d3a8abd4` | BSD-3-Clause |
| github.com/antmicro/google-coral-baseboard | `1958e554ffe243a874930245e18f2636c58ed1b8` | Apache-2.0 |
| github.com/Alberto0235/STM32F746-Application-Board | `e76abed567ada0d0af330754f8976b41e0be3c45` | MIT |
| github.com/google/mimosa (`pcba_freedomport`) | `b3507769b33e27ca2ecd08687a3cdc11d67649a0` | Apache-2.0 |
| github.com/google/usb-cereal | `7e271267d8a0f584d37ff979022955b31a461954` | Apache-2.0 |
| github.com/S-LABc/AMS-AS5600-AS5601-Sensors-Board | `2b1c804c34897dd784b2ccdbb7bc3211c6b9cf5b` | MIT |
| github.com/jsloan256/enceladus | `b24cb01369cd50b2618e90887187cf3673c27a9e` | CC-BY-4.0 |
| github.com/issus/AltiumSharp (`TestData`) | `544728d4aad1cc7fc4a484b49e4baeae5622e0b8` | MIT |

**State:** all pass. Nine projects with a board come in with every pad on the net that Altium stored for it, and
with the pads, vias and straight tracks KiCad's import finds (places, sizes, turns, holes, layers and nets). Texts in
a font lie where KiCad has them. Of the libraries, 40 pads and 35 pins are as Altium lists them, and 85 footprints
and 118 symbols as KiCad reads them (33 more symbols have another name in KiCad's list and are not compared).
Four lists of AltiumSharp are not valid JSON and are passed over.

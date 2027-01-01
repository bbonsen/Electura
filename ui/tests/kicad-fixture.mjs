// A small set of libraries in KiCad's format, made for the tests, as the files of a folder.

const pin = (n, name, kind = 'passive', y = 0) => `(pin ${kind} line (at -5.08 ${y} 0) (length 2.54) (name "${name}" (effects (font (size 1.27 1.27)))) (number "${n}" (effects (font (size 1.27 1.27)))))`;
const symbol = (name, { value = name, footprint = '', about = '', words = '', body = '', more = '' }) => `(symbol "${name}" ${more} (property "Reference" "U" (at 0 0 0)) (property "Value" "${value}" (at 0 0 0)) (property "Footprint" "${footprint}" (at 0 0 0)) (property "Description" "${about}" (at 0 0 0)) (property "ki_keywords" "${words}" (at 0 0 0)) ${body})`;
const library = (...list) => `(kicad_symbol_lib (version 20231120) (generator "test") (generator_version "9.9")\n${list.join('\n')})`;
const box = (name) => `(symbol "${name}_1_1" (rectangle (start -2.54 2.54) (end 2.54 -2.54)) ${pin(1, 'IN', 'input', 1.27)} ${pin(2, 'OUT', 'output', -1.27)})`;
const pad = (n, x) => `(pad "${n}" smd rect (at ${x} 0) (size 1 1.5) (layers "F.Cu" "F.Paste" "F.Mask"))`;
const footprint = (name, about) => `(footprint "${name}" (version 20240108) (generator "test") (layer "F.Cu") (descr "${about}") (tags "odd") (attr smd)
  (fp_rect (start -2 -1) (end 2 1) (stroke (width 0.05) (type solid)) (fill none) (layer "F.CrtYd")) ${pad(1, -1.3)} ${pad(2, 1.3)}
  (model "\${KICAD9_3DMODEL_DIR}/Odd.3dshapes/${name}.step" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0))))`;

export const texts = {
  'share/symbols/Zeta.kicad_sym': library(
    symbol('ZX9000', { footprint: 'Odd:Odd_2Pad', about: 'Frobnicator, 5 V', words: 'frob', body: box('ZX9000') }),
    symbol('ZX9001', { value: 'ZX9001', footprint: 'Odd:Odd_2Pad', about: 'Frobnicator, 3.3 V', more: '(extends "ZX9000")' }),
    symbol('NE555P', { about: 'Timer of another library', body: box('NE555P') })),
  'share/symbols/Split.kicad_symdir/AA.kicad_sym': library(symbol('AA', { about: 'In a file of its own', body: box('AA') })),
  'share/symbols/Broken.kicad_sym': '(kicad_symbol_lib (symbol "X"',
  'share/footprints/Odd.pretty/Odd_2Pad.kicad_mod': footprint('Odd_2Pad', 'Two pads, far apart'),
  'share/footprints/Odd.pretty/Odd_Other.kicad_mod': footprint('Odd_Other', 'Another one'),
  'share/readme.txt': 'nothing',
};

/** What the file input of a browser gives for the folder; `more` are further files, path -> text. */
export const folder = (more = {}) => Object.entries({ ...texts, ...more }).map(([path, text]) => Object.assign(new File([text], path.split('/').pop()), { webkitRelativePath: path }));

//! Letters made of lines, for text on the silkscreen. Drawn for Electura on a grid four units wide
//! and six high, with descenders to eight; a board house needs strokes, not a font.

/// The strokes of one character: groups of points, two digits each (x, then y down).
fn glyph(c: char) -> &'static str {
    match c {
        'A' => "060220 204246 0444",
        'B' => "06003041423303 3344453606",
        'C' => "4130100105163645",
        'D' => "00063645413000",
        'E' => "40000646 0333",
        'F' => "400006 0333",
        'G' => "4130100105163645 4323",
        'H' => "0006 4046 0343",
        'I' => "1030 2026 1636",
        'J' => "4045361605",
        'K' => "0006 4004 2246",
        'L' => "000646",
        'M' => "0600234046",
        'N' => "06004640",
        'O' => "100105163645413010",
        'P' => "06003041423303",
        'Q' => "100105163645413010 2446",
        'R' => "06003041423303 2346",
        'S' => "413010010213334445361605",
        'T' => "0040 2026",
        'U' => "000516364540",
        'V' => "002640",
        'W' => "0016233640",
        'X' => "0046 4006",
        'Y' => "002340 2326",
        'Z' => "00400646",
        'a' => "12324346 441405163645",
        'b' => "0006 0312324345361605",
        'c' => "4232120305163646",
        'd' => "4046 4332120305163645",
        'e' => "044443321203051636",
        'f' => "40302126 1333",
        'g' => "42473818 4332120305163645",
        'h' => "0006 0312324346",
        'i' => "2226 2020",
        'j' => "32372818 3030",
        'k' => "0006 4204 1346",
        'l' => "10202536",
        'm' => "0602 03122226 22324346",
        'n' => "0602 0312324346",
        'o' => "120305163645433212",
        'p' => "0208 0312324345361605",
        'q' => "4248 4332120305163645",
        'r' => "0602 04133242",
        's' => "423212031434453606",
        't' => "20253646 0242",
        'u' => "0205163645 4246",
        'v' => "022642",
        'w' => "0216243642",
        'x' => "0246 4206",
        'y' => "0226 4208",
        'z' => "02420646",
        '0' => "100105163645413010 1432",
        '1' => "112026 1636",
        '2' => "01103041420646",
        '3' => "011030414233 13334445361605",
        '4' => "36300444",
        '5' => "400002324345361605",
        '6' => "4130100105163645443303",
        '7' => "004016",
        '8' => "100102133344453616050413 3342413010",
        '9' => "4313020110304145361605",
        '-' => "0343",
        '+' => "0343 2125",
        '_' => "0747",
        '=' => "0242 0444",
        '.' => "2626",
        ',' => "2517",
        ':' => "2222 2626",
        ';' => "2222 2517",
        '/' => "4006",
        '\\' => "0046",
        '|' => "2008",
        '(' => "30121436",
        ')' => "10323416",
        '[' => "30101636",
        ']' => "10303616",
        '{' => "30212213242536",
        '}' => "10212233242516",
        '<' => "410345",
        '>' => "014305",
        '#' => "1016 3036 0242 0444",
        '*' => "2125 0244 0442",
        '%' => "4006 0111 3545",
        '&' => "461120310405162644",
        '@' => "3432222434 3444434130100105163646",
        '!' => "2024 2626",
        '?' => "0110304142332324 2626",
        '"' => "1012 3032",
        '\'' => "2022",
        '`' => "1021",
        '^' => "022042",
        '~' => "03123443",
        '$' => "413010010213334445361605 2027",
        'µ' | 'μ' => "0208 05163645 4246",
        'Ω' => "061614030110304143343646",
        '°' => "1001122110",
        '±' => "0343 2125 0646",
        _ => "",
    }
}

/// Characters the font has a drawing for, the space included.
pub fn has(c: char) -> bool {
    c == ' ' || !glyph(c).is_empty()
}

fn strokes(c: char) -> Vec<Vec<[f64; 2]>> {
    // Anything else becomes an empty box, so that it is seen to be missing.
    let text = if has(c) { glyph(c) } else { "0040460600" };
    let digit = |b: u8| f64::from(b - b'0');
    text.split(' ').map(|stroke| stroke.as_bytes().chunks(2).map(|p| [digit(p[0]), digit(p[1])]).collect()).collect()
}

const ADVANCE: f64 = 5.6;

/// How wide a text is, without the width of its lines, for capitals `height` high.
pub fn width(text: &str, height: f64) -> f64 {
    (text.chars().count() as f64 * ADVANCE - (ADVANCE - 4.0)).max(0.0) * height / 6.0
}

/// The lines of a text whose middle is at height 0, capitals `height` high, starting at x = 0 and
/// reading to the right; y points down.
pub fn lines(text: &str, height: f64) -> Vec<Vec<[f64; 2]>> {
    let k = height / 6.0;
    let mut out = Vec::new();
    for (i, c) in text.chars().enumerate() {
        for stroke in strokes(c) {
            out.push(stroke.iter().map(|p| [(p[0] + i as f64 * ADVANCE) * k, (p[1] - 3.0) * k]).collect());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_printable_character_has_a_drawing_inside_its_cell() {
        for c in (' '..='~').chain("µμΩ°±".chars()) {
            assert!(has(c), "{c} is missing");
            for s in strokes(c) {
                assert!(s.iter().all(|p| p[0] <= 4.0 && p[1] <= 8.0), "{c}: {s:?}");
            }
            assert!(glyph(c).split(' ').all(|s| s.len() % 2 == 0), "{c}: half a point");
        }
        assert!(!has('é') && strokes('é').len() == 1);
    }

    #[test]
    fn text_has_the_height_and_width_asked_for() {
        let b = electura_core::geom::points_box(&lines("H8E", 1.2).concat());
        assert!((b[3] - b[1] - 1.2).abs() < 1e-9 && (b[2] - width("H8E", 1.2)).abs() < 1e-9);
    }
}

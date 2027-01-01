//! Small helpers shared by the KiCad importers and exporters.

use electura_core::sexpr::Sexpr;
use electura_core::MM_PER_UNIT;

/// Round to 0.01 and normalise `-0.0` to `0.0`.
pub(crate) fn round2(v: f64) -> f64 {
    let r = (v * 100.0).round() / 100.0;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// Millimetres → schematic units, rounded to 0.01 unit.
pub(crate) fn mm_to_units(mm: f64) -> f64 {
    round2(mm / MM_PER_UNIT)
}

/// Schematic units → millimetres, rounded to 0.1 µm (KiCad's file resolution).
pub(crate) fn units_to_mm(units: f64) -> f64 {
    let mm = (units * MM_PER_UNIT * 10_000.0).round() / 10_000.0;
    if mm == 0.0 {
        0.0
    } else {
        mm
    }
}

/// Normalise an angle in degrees to `[0, 360)`.
pub(crate) fn norm_deg(a: f64) -> f64 {
    let r = a.rem_euclid(360.0);
    if r >= 360.0 {
        0.0
    } else {
        r
    }
}

/// Normalise a right-angle rotation given as a float (KiCad writes `90`, old files `90.0`) to one
/// of 0, 90, 180, 270.
pub(crate) fn quadrant(angle: f64) -> i32 {
    let q = (norm_deg(angle) / 90.0).round() as i32;
    (q.rem_euclid(4)) * 90
}

/// True when a node is hidden: the old bare `hide` atom or the newer `(hide yes)` child.
pub(crate) fn is_hidden(node: &Sexpr) -> bool {
    node.has_flag("hide") || node.child_text("hide") == Some("yes")
}

/// True for the "no value" markers KiCad uses in property values.
pub(crate) fn is_blank(value: &str) -> bool {
    let v = value.trim();
    v.is_empty() || v == "~"
}

/// Map a KiCad property (field) name to an Electura `props` key: well-known names become their
/// lowercase Electura key, everything else is kept as it is.
pub(crate) fn prop_key(name: &str) -> String {
    let lower = name.trim().to_lowercase();
    let key = match lower.as_str() {
        "value" => "value",
        "footprint" => "footprint",
        "datasheet" => "datasheet",
        "lcsc" | "lcsc part" | "lcsc part #" | "lcsc#" | "lcsc part number" | "lcsc_part" | "jlcpcb part" | "jlcpcb part #" | "jlc" => {
            "lcsc"
        }
        "mpn" | "manufacturer part number" | "manufacturer_part_number" | "mfr part" | "mfr. part" | "mfr part #" | "part number" => {
            "mpn"
        }
        "mouser" | "mouser part" | "mouser part number" | "mouser_part_number" | "mouser pn" | "mouser_pn" | "mouser #" => "mouser",
        "digikey" | "digi-key" | "digikey part number" | "digi-key part number" | "digikey_part_number" | "digi-key_part_number" | "digikey pn" | "digikey_pn" | "digi-key pn" | "digi-key_pn" | "digikey #" => "digikey",
        "manufacturer" | "mfr" | "mfg" | "manufacturer_name" => "manufacturer",
        _ => return name.to_string(),
    };
    key.to_string()
}

/// Inverse of [`prop_key`] for the well-known keys: the conventional KiCad field name.
pub(crate) fn kicad_field_name(key: &str) -> String {
    match key {
        "value" => "Value",
        "footprint" => "Footprint",
        "datasheet" => "Datasheet",
        "lcsc" => "LCSC",
        "mouser" => "Mouser",
        "digikey" => "Digi-Key",
        "mpn" => "MPN",
        "manufacturer" => "Manufacturer",
        other => return other.to_string(),
    }
    .to_string()
}

/// Reference designator prefix: the reference without its trailing number or `?`
/// (`R12` → `R`, `U?` → `U`, `#PWR045` → `#PWR`).
pub(crate) fn ref_prefix(reference: &str) -> String {
    reference.trim().trim_end_matches(|c: char| c.is_ascii_digit() || c == '?').to_string()
}

// ---------------------------------------------------------------------------------------------
// S-expression building
// ---------------------------------------------------------------------------------------------

/// `(tag items…)`
pub(crate) fn node(tag: &str, items: Vec<Sexpr>) -> Sexpr {
    Sexpr::tagged(tag, items)
}
pub(crate) fn atom(s: &str) -> Sexpr {
    Sexpr::atom(s)
}
pub(crate) fn string(s: &str) -> Sexpr {
    Sexpr::str(s)
}
pub(crate) fn num(v: f64) -> Sexpr {
    Sexpr::num(v)
}
/// `(tag a b)` with numeric arguments.
pub(crate) fn nums(tag: &str, values: &[f64]) -> Sexpr {
    node(tag, values.iter().map(|v| num(*v)).collect())
}
/// `(tag yes|no)`
pub(crate) fn yes_no(tag: &str, value: bool) -> Sexpr {
    node(tag, vec![atom(if value { "yes" } else { "no" })])
}

/// `(effects (font (size s s)) [(justify …)] [(hide yes)])`
pub(crate) fn effects(size_mm: f64, justify: &[&str], hide: bool) -> Sexpr {
    let mut items = vec![node("font", vec![nums("size", &[size_mm, size_mm])])];
    if !justify.is_empty() {
        items.push(node("justify", justify.iter().map(|j| atom(j)).collect()));
    }
    if hide {
        items.push(yes_no("hide", true));
    }
    node("effects", items)
}

/// `(stroke (width w) (type default))`
pub(crate) fn stroke(width_mm: f64) -> Sexpr {
    node("stroke", vec![nums("width", &[width_mm]), node("type", vec![atom("default")])])
}

// ---------------------------------------------------------------------------------------------
// Deterministic UUIDs
// ---------------------------------------------------------------------------------------------

/// A deterministic UUID derived from a seed string, so that exporting the same project twice
/// gives byte-identical files. (FNV-1a based; formatted as a version-4 style UUID.)
pub(crate) fn uuid_from(seed: &str) -> String {
    fn fnv(seed: &str, offset: u64) -> u64 {
        let mut h: u64 = offset;
        for b in seed.as_bytes() {
            h ^= u64::from(*b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        // Final avalanche (splitmix64) so that similar seeds give unrelated ids.
        h ^= h >> 30;
        h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h ^= h >> 27;
        h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
        h ^ (h >> 31)
    }
    let a = fnv(seed, 0xcbf2_9ce4_8422_2325);
    let b = fnv(seed, 0x8422_2325_cbf2_9ce4);
    format!(
        "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
        (a >> 32) as u32,
        (a >> 16) as u16,
        (a & 0x0fff) as u16,
        (((b >> 48) as u16) & 0x3fff) | 0x8000,
        b & 0x0000_ffff_ffff_ffff
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_units() {
        assert_eq!(mm_to_units(2.54), 10.0);
        assert_eq!(mm_to_units(-1.27), -5.0);
        assert_eq!(units_to_mm(150.0), 38.1);
        assert_eq!(mm_to_units(-0.0001).to_bits(), 0.0f64.to_bits());
    }

    #[test]
    fn quadrants() {
        assert_eq!(quadrant(0.0), 0);
        assert_eq!(quadrant(90.0), 90);
        assert_eq!(quadrant(-90.0), 270);
        assert_eq!(quadrant(360.0), 0);
        assert_eq!(quadrant(900.0), 180);
    }

    #[test]
    fn prefixes_and_keys() {
        assert_eq!(ref_prefix("R12"), "R");
        assert_eq!(ref_prefix("U?"), "U");
        assert_eq!(ref_prefix("#PWR045"), "#PWR");
        assert_eq!(prop_key("LCSC Part #"), "lcsc");
        for key in ["lcsc", "mouser", "digikey", "mpn", "manufacturer", "datasheet", "footprint", "value"] {
            assert_eq!(prop_key(&kicad_field_name(key)), key);
        }
        assert_eq!(prop_key("Tolerance"), "Tolerance");
        assert_eq!(kicad_field_name("mpn"), "MPN");
    }

    #[test]
    fn uuids_are_stable_and_distinct() {
        let a = uuid_from("demo/s1/p1");
        assert_eq!(a, uuid_from("demo/s1/p1"));
        assert_ne!(a, uuid_from("demo/s1/p2"));
        assert_eq!(a.len(), 36);
        assert_eq!(a.as_bytes()[14], b'4');
    }
}

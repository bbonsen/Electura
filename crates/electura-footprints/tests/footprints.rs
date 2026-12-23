//! Checks that need no KiCad installation: coverage of the built-in symbol library, catalogue
//! consistency and geometric sanity of every generated footprint.

use electura_core::{Footprint, Graphic, Pad, PadKind, PadShape};
use electura_footprints::{catalog, generate, suggest};
use std::collections::{BTreeMap, BTreeSet};

/// Footprint name → the pin-number sets of the built-in symbols that use it.
fn builtin_footprints() -> BTreeMap<String, Vec<(String, BTreeSet<String>)>> {
    let mut map: BTreeMap<String, Vec<(String, BTreeSet<String>)>> = BTreeMap::new();
    for symbol in electura_library::builtin() {
        if let Some(fp) = symbol.props.get("footprint").filter(|f| !f.is_empty()) {
            let pins = symbol.pins.iter().map(|p| p.number.clone()).collect();
            map.entry(fp.clone()).or_default().push((symbol.name.clone(), pins));
        }
    }
    map
}

fn pad_numbers(fp: &Footprint) -> BTreeSet<String> {
    fp.pads.iter().map(|p| p.number.clone()).filter(|n| !n.is_empty()).collect()
}

/// Every footprint this crate is expected to generate: the catalogue, the built-in library and
/// everything `suggest` can return.
fn all_ids() -> BTreeSet<String> {
    let mut ids: BTreeSet<String> = catalog().into_iter().map(|e| e.id).collect();
    ids.extend(builtin_footprints().into_keys());
    for prefix in ["R", "C", "L", "D", "LED", "Q", "U", "J", "SW", "Y", "K", "H", "TP", "A", "JP", "FB"] {
        for pads in 0..=64 {
            ids.extend(suggest(prefix, pads));
        }
    }
    ids
}

#[test]
fn builtin_library_footprints_generate_with_the_symbol_pin_numbers() {
    let used = builtin_footprints();
    assert!(used.len() >= 59, "the built-in library names {} footprints, expected at least 59", used.len());
    let mut problems = Vec::new();
    for (name, symbols) in &used {
        let Some(fp) = generate(name) else {
            problems.push(format!("{name}: not generated"));
            continue;
        };
        assert_eq!(&fp.id, name);
        let pads = pad_numbers(&fp);
        for (symbol, pins) in symbols {
            let missing: Vec<&String> = pins.difference(&pads).collect();
            if !missing.is_empty() {
                problems.push(format!("{name}: symbol {symbol} has pins {missing:?} without a pad"));
            }
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

#[test]
fn catalog_entries_generate_and_are_unique() {
    let entries = catalog();
    assert!(entries.len() >= 300, "catalogue has only {} entries", entries.len());
    let mut seen = BTreeSet::new();
    for e in &entries {
        assert!(seen.insert(e.id.clone()), "duplicate catalogue id {}", e.id);
        let fp = generate(&e.id).unwrap_or_else(|| panic!("catalogue entry {} does not generate", e.id));
        assert_eq!(fp.id, e.id);
        assert_eq!(fp.name, e.name);
        assert!(e.id.ends_with(&format!(":{}", e.name)), "{} is not Library:Name", e.id);
        assert_eq!(e.pads, pad_numbers(&fp).len(), "{}", e.id);
        assert!(!e.description.is_empty() && !e.category.is_empty(), "{}", e.id);
        // The name alone gives the same footprint.
        let by_name = generate(&e.name).expect("name without library");
        assert_eq!(by_name.pads, fp.pads);
    }
    // The catalogue is assembled from a fixed list: every listed id must have generated.
    let categories: BTreeSet<&str> = entries.iter().map(|e| e.category.as_str()).collect();
    for c in ["Resistors", "Capacitors", "Inductors", "Diodes and LEDs", "Transistors", "ICs SMD", "ICs through-hole", "Connectors", "Modules", "Switches and relays", "Crystals", "Mounting holes", "Test points"] {
        assert!(categories.contains(c), "category {c} is empty");
    }
}

/// Copper-to-copper distance of two pads (negative when they overlap). Round pads are taken as
/// circles, all others as their bounding rectangle.
fn pad_gap(a: &Pad, b: &Pad) -> f64 {
    let round = |p: &Pad| p.shape == PadShape::Round;
    let to_rect = |c: &Pad, r: &Pad| {
        let dx = ((c.x - r.x).abs() - r.w / 2.0).max(0.0);
        let dy = ((c.y - r.y).abs() - r.h / 2.0).max(0.0);
        dx.hypot(dy) - c.w / 2.0
    };
    match (round(a), round(b)) {
        (true, true) => (a.x - b.x).hypot(a.y - b.y) - (a.w + b.w) / 2.0,
        (true, false) => to_rect(a, b),
        (false, true) => to_rect(b, a),
        (false, false) => ((a.x - b.x).abs() - (a.w + b.w) / 2.0).max((a.y - b.y).abs() - (a.h + b.h) / 2.0),
    }
}

fn graphic_box(g: &Graphic) -> (f64, f64, f64, f64) {
    match g {
        Graphic::Line { pts, .. } => pts.iter().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, p| (b.0.min(p[0]), b.1.min(p[1]), b.2.max(p[0]), b.3.max(p[1]))),
        Graphic::Rect { x, y, w, h, .. } => (*x, *y, x + w, y + h),
        Graphic::Circle { cx, cy, r, .. } | Graphic::Arc { cx, cy, r, .. } => (cx - r, cy - r, cx + r, cy + r),
        Graphic::Text { .. } => (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
    }
}

/// Whether the silkscreen shape runs over the copper box `(x0, y0, x1, y1)`.
fn silk_hits(g: &Graphic, b: (f64, f64, f64, f64)) -> bool {
    match g {
        Graphic::Line { pts, .. } => pts.windows(2).any(|s| {
            // Sample the segment; generated silkscreen segments are short and axis-aligned.
            (0..=50).any(|i| {
                let t = i as f64 / 50.0;
                let (x, y) = (s[0][0] + (s[1][0] - s[0][0]) * t, s[0][1] + (s[1][1] - s[0][1]) * t);
                x > b.0 && x < b.2 && y > b.1 && y < b.3
            })
        }),
        Graphic::Circle { cx, cy, r, .. } => {
            // The circle line: its distance to the box is between nearest and farthest corner.
            let nearest = (cx.clamp(b.0, b.2) - cx).hypot(cy.clamp(b.1, b.3) - cy);
            let farthest = [(b.0, b.1), (b.0, b.3), (b.2, b.1), (b.2, b.3)].iter().map(|c| (c.0 - cx).hypot(c.1 - cy)).fold(0.0, f64::max);
            if r < &0.2 {
                nearest < *r
            } else {
                nearest < *r && farthest > *r
            }
        }
        _ => false,
    }
}

#[test]
fn generated_footprints_are_sane() {
    let ids = all_ids();
    assert!(ids.len() > 350, "only {} footprints to check", ids.len());
    let mut problems = Vec::new();
    for id in &ids {
        let Some(fp) = generate(id) else {
            problems.push(format!("{id}: not generated"));
            continue;
        };
        let mut bad = |what: String| problems.push(format!("{id}: {what}"));
        if fp.pads.is_empty() {
            bad("no pads".into());
        }
        // Duplicate numbers only where copper pads of one net belong to the package: the tab of
        // a TabPin package, the two legs of a switch contact.
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for p in fp.pads.iter().filter(|p| !p.number.is_empty()) {
            *count.entry(p.number.as_str()).or_default() += 1;
        }
        // ... and the shield pads of a USB receptacle.
        let duplicates_allowed = id.contains("TabPin") || id.contains(":SW_") || id.contains(":USB_") || id.contains(":SOT-89");
        if !duplicates_allowed {
            for (n, c) in &count {
                if *c > 1 {
                    bad(format!("pad number {n} occurs {c} times"));
                }
            }
        }
        let mut copper = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for p in &fp.pads {
            if !(p.w > 0.0 && p.h > 0.0) || !p.x.is_finite() || !p.y.is_finite() {
                bad(format!("pad {} has size {} x {}", p.number, p.w, p.h));
            }
            match p.kind {
                PadKind::Smd => {
                    if p.drill.is_some() {
                        bad(format!("SMD pad {} has a drill", p.number));
                    }
                }
                PadKind::Through => match p.drill {
                    Some(d) if d > 0.0 && d < p.w.min(p.h) - 0.15 => {}
                    other => bad(format!("through pad {} ({} x {}) has drill {other:?}", p.number, p.w, p.h)),
                },
                PadKind::Npth => {
                    if p.drill.is_none_or(|d| d <= 0.0) || !p.number.is_empty() {
                        bad("non-plated hole without drill or with a number".into());
                    }
                }
            }
            copper = (copper.0.min(p.x - p.w / 2.0), copper.1.min(p.y - p.h / 2.0), copper.2.max(p.x + p.w / 2.0), copper.3.max(p.y + p.h / 2.0));
        }
        // Pads of different nets do not touch.
        for (i, a) in fp.pads.iter().enumerate() {
            for b in &fp.pads[i + 1..] {
                let gap = pad_gap(a, b);
                // The USB type C receptacle joins contacts of its two rows on one land.
                let joined = fp.name.starts_with("USB_C_") && a.x == b.x && a.y == b.y;
                if a.number != b.number && gap < 0.1 && !joined {
                    bad(format!("pads {} and {} are {gap:.3} mm apart", a.number, b.number));
                }
            }
        }
        // One closed courtyard that encloses all pads and the body.
        let courtyards: Vec<&Graphic> = fp.graphics.iter().filter(|g| g.layer == "courtyard").map(|g| &g.shape).collect();
        let fab = fp.graphics.iter().filter(|g| g.layer == "fab").map(|g| graphic_box(&g.shape)).fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |b, g| (b.0.min(g.0), b.1.min(g.1), b.2.max(g.2), b.3.max(g.3)));
        // Test points are bare pads: they have no body.
        if fab.0 > fab.2 && !fp.name.starts_with("TestPoint_") {
            bad("no fabrication outline".into());
        }
        match courtyards.as_slice() {
            [Graphic::Rect { x, y, w, h, .. }] => {
                let e = 1e-6;
                if copper.0 < x - e || copper.1 < y - e || copper.2 > x + w + e || copper.3 > y + h + e {
                    bad(format!("courtyard {x},{y} {w}x{h} does not enclose the pads {copper:?}"));
                }
                if fab.0 <= fab.2 && (fab.0 < x - e || fab.1 < y - e || fab.2 > x + w + e || fab.3 > y + h + e) {
                    bad("courtyard does not enclose the body".into());
                }
            }
            [Graphic::Circle { cx, cy, r, .. }] => {
                for p in &fp.pads {
                    if (p.x - cx).hypot(p.y - cy) + p.w.max(p.h) / 2.0 > r + 1e-6 {
                        bad("round courtyard does not enclose the pad".into());
                    }
                }
            }
            other => bad(format!("{} courtyard shapes", other.len())),
        }
        // Silkscreen stays off the copper.
        for g in fp.graphics.iter().filter(|g| g.layer == "silk") {
            for p in &fp.pads {
                let m = 0.05;
                if silk_hits(&g.shape, (p.x - p.w / 2.0 - m, p.y - p.h / 2.0 - m, p.x + p.w / 2.0 + m, p.y + p.h / 2.0 + m)) {
                    bad(format!("silkscreen over pad {}", p.number));
                }
            }
        }
        // Layers are the documented ones.
        for g in &fp.graphics {
            if !["silk", "fab", "courtyard"].contains(&g.layer.as_str()) {
                bad(format!("unknown layer {}", g.layer));
            }
        }
        // The footprint survives the project file format.
        let json = serde_json::to_string(&fp).expect("serialise");
        let back: Footprint = serde_json::from_str(&json).expect("deserialise");
        if back != fp {
            bad("does not round-trip through JSON".into());
        }
    }
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn ics_and_polarised_parts_have_a_pin_1_mark() {
    for id in all_ids() {
        let fp = generate(&id).unwrap();
        let connections = pad_numbers(&fp).len();
        let polarised = ["CP_", "D_", "LED_"].iter().any(|p| fp.name.starts_with(p));
        if connections >= 3 || polarised {
            let dot = fp.graphics.iter().any(|g| g.layer == "silk" && matches!(g.shape, Graphic::Circle { r, .. } if r < 0.2));
            assert!(dot, "{id} has no pin-1 mark");
        }
    }
}

#[test]
fn families_follow_their_name_parameters() {
    // Pin counts, pitch and row spacing come from the name, for sizes outside the catalogue too.
    let soic = generate("Package_SO:SOIC-12_3.9x7.5mm_P1.27mm").expect("SOIC-12");
    assert_eq!(soic.pads.len(), 12);
    assert_eq!((soic.pads[0].x, soic.pads[0].y), (-2.475, -3.175));
    assert_eq!((soic.pads[11].x, soic.pads[11].y), (2.475, -3.175));
    let dip = generate("DIP-22_W10.16mm").expect("DIP-22");
    assert_eq!(dip.pads.len(), 22);
    assert_eq!((dip.pads[11].x, dip.pads[11].y), (10.16, 25.4));
    let qfp = generate("LQFP-120_16x16mm_P0.5mm").expect("LQFP-120");
    assert_eq!(qfp.pads.len(), 120);
    // Pin 31 is the first pad of the bottom side, pin 91 the first of the top side.
    assert!(qfp.pads[30].y > 8.0 && qfp.pads[30].x < 0.0);
    assert!(qfp.pads[90].y < -8.0 && qfp.pads[90].x > 0.0);
    let qfn = generate("QFN-20-1EP_4x4mm_P0.5mm_EP2.5x2.5mm").expect("QFN-20");
    assert_eq!(qfn.pads.len(), 21);
    assert_eq!(qfn.pads[20].number, "21");
    assert_eq!((qfn.pads[20].w, qfn.pads[20].h), (2.5, 2.5));
    let header = generate("PinHeader_2x07_P2.54mm_Vertical").expect("2x07 header");
    assert_eq!(header.pads.len(), 14);
    assert_eq!((header.pads[1].x, header.pads[1].y), (2.54, 0.0));
    assert_eq!((header.pads[13].x, header.pads[13].y), (2.54, 15.24));
    let socket = generate("PinSocket_2x07_P2.54mm_Vertical").expect("2x07 socket");
    assert_eq!((socket.pads[1].x, socket.pads[1].y), (-2.54, 0.0));
    let r = generate("R_Axial_DIN0207_L6.3mm_D2.5mm_P12.70mm_Horizontal").expect("axial resistor");
    assert_eq!(r.pads[1].x, 12.7);
    let cap = generate("CP_Radial_D6.3mm_P2.50mm").expect("radial capacitor");
    assert_eq!((cap.pads[1].x, cap.pads[1].drill), (2.5, Some(0.8)));
    let hole = generate("MountingHole_3.2mm_M3").expect("M3 hole");
    assert_eq!((hole.pads[0].kind, hole.pads[0].drill), (PadKind::Npth, Some(3.2)));
    let plated = generate("MountingHole_3.2mm_M3_Pad").expect("M3 plated hole");
    assert_eq!((plated.pads[0].kind, plated.pads[0].w), (PadKind::Through, 6.4));
    // A library prefix, also a nested one, is accepted and kept in the id.
    let with_lib = generate("kicad:Resistor_SMD:R_0603_1608Metric").expect("with library");
    assert_eq!(with_lib.id, "kicad:Resistor_SMD:R_0603_1608Metric");
    assert_eq!(with_lib.name, "R_0603_1608Metric");
}

#[test]
fn nonsense_names_are_rejected() {
    for name in [
        "",
        ":",
        "Resistor_SMD:",
        "R",
        "R_0603",
        "R_0603_2012Metric",
        "R_0603_1608Metric_",
        "R_0603_1608Metric_Pad2.00x0.95mm_HandSolder",
        "X_0603_1608Metric",
        "SOIC",
        "SOIC-8",
        "SOIC-8_3.9x4.9mm",
        "SOIC-8_3.9x4.9mm_P1.27",
        "SOIC-7_3.9x4.9mm_P1.27mm",
        "SOIC-8_3.9x4.9mm_P0.8mm",
        "SOIC-8_4.2x4.9mm_P1.27mm",
        "SOIC-48_3.9x4.9mm_P1.27mm",
        "SOIC-8_3.9x4.9mm_P1.27mm_Extra",
        "SOIC-8_3.9x4.9mm_P-1.27mm",
        "SOIC-8_3.9x4.9mm_P1e3mm",
        "SOIC-0_3.9x4.9mm_P1.27mm",
        "SOIC-8_NaNxNaNmm_PNaNmm",
        "SOIC-8-1EP_3.9x4.9mm_P1.27mm",
        "SOIC-8_3.9x4.9mm_P1.27mm_EP2x2mm",
        "TSSOP-20_5.0x6.5mm_P0.65mm",
        "LQFP-48_7x9mm_P0.5mm",
        "LQFP-50_7x7mm_P0.5mm",
        "LQFP-200_7x7mm_P0.5mm",
        "LQFP-8_20x20mm_P0.5mm",
        "QFN-28-1EP_5x5mm_P0.5mm_EP9x9mm",
        "QFN-28-1EP_5x5mm_P0.5mm",
        "QFN-128_5x5mm_P0.5mm",
        "DIP-7_W7.62mm",
        "DIP-8_W8mm",
        "DIP-8_W7.62mm_Banana",
        "DIP-400_W7.62mm",
        "PinHeader_1x4_P2.54mm_Vertical",
        "PinHeader_3x04_P2.54mm_Vertical",
        "PinHeader_1x99_P2.54mm_Vertical",
        "PinHeader_1x04_P3.00mm_Vertical",
        "PinHeader_1x04_P2.54mm_Sideways",
        "JST_XH_B4B-XH-A_1x05_P2.50mm_Vertical",
        "JST_PH_B4B-PH-K_1x04_P2.50mm_Vertical",
        "R_Axial_DIN0207_L9.9mm_D2.5mm_P10.16mm_Horizontal",
        "R_Axial_DIN0207_L6.3mm_D2.5mm_P5.08mm_Horizontal",
        "CP_Radial_D5.0mm_P7.50mm",
        "CP_Radial_D99.0mm_P5.00mm",
        "C_Disc_D5.0mm_W2.5mm_P12.00mm",
        "CP_EIA-9999-18_Kemet-A",
        "CP_EIA-3216-18_Acme-A",
        "LED_D4.0mm",
        "MountingHole_3.2mm_M4",
        "MountingHole_99mm",
        "TestPoint_Pad_D0.1mm",
        "TestPoint_THTPad_D1.0mm_Drill1.0mm",
        "TO-220-3",
        "SOT-23-7",
        "ESP32",
        "Arduino",
        "Connector_USB:USB_C_Receptacle",
        "USB_Micro-B",
        "SOIC-8_3.9x4.9mm_P1.27mm\u{0}",
        "SÖIC-8_3.9x4.9mm_P1.27mm",
    ] {
        assert!(generate(name).is_none(), "'{name}' should not generate a footprint");
    }
}

#[test]
fn suggestions_are_generatable_and_ordered() {
    let first = |prefix: &str, pads: usize, n: usize| suggest(prefix, pads).into_iter().take(n).collect::<Vec<_>>();
    assert_eq!(
        first("R", 2, 5),
        [
            "Resistor_SMD:R_0603_1608Metric",
            "Resistor_SMD:R_0805_2012Metric",
            "Resistor_SMD:R_0402_1005Metric",
            "Resistor_SMD:R_1206_3216Metric",
            "Resistor_THT:R_Axial_DIN0207_L6.3mm_D2.5mm_P10.16mm_Horizontal"
        ]
    );
    assert_eq!(first("C", 2, 2), ["Capacitor_SMD:C_0603_1608Metric", "Capacitor_SMD:C_0805_2012Metric"]);
    assert_eq!(first("D", 2, 1), ["Diode_SMD:D_SOD-123"]);
    assert!(suggest("D", 2).contains(&"LED_SMD:LED_0603_1608Metric".to_string()));
    assert_eq!(first("LED", 2, 1), ["LED_SMD:LED_0603_1608Metric"]);
    assert_eq!(first("Q", 3, 2), ["Package_TO_SOT_SMD:SOT-23", "Package_TO_SOT_THT:TO-92_Inline"]);
    assert_eq!(first("U", 8, 3), ["Package_SO:SOIC-8_3.9x4.9mm_P1.27mm", "Package_DIP:DIP-8_W7.62mm", "Package_SO:TSSOP-8_4.4x3mm_P0.65mm"]);
    assert_eq!(first("U", 16, 2), ["Package_SO:SOIC-16_3.9x9.9mm_P1.27mm", "Package_DIP:DIP-16_W7.62mm"]);
    assert_eq!(first("J", 4, 2), ["Connector_PinHeader_2.54mm:PinHeader_1x04_P2.54mm_Vertical", "Connector_PinHeader_2.54mm:PinHeader_2x02_P2.54mm_Vertical"]);
    assert_eq!(first("J", 1, 1), ["Connector_PinHeader_2.54mm:PinHeader_1x01_P2.54mm_Vertical"]);
    assert_eq!(first("SW", 2, 1), ["Button_Switch_THT:SW_PUSH_6mm"]);
    assert!(!suggest("SW", 4).is_empty());
    assert_eq!(first("Y", 2, 1), ["Crystal:Crystal_HC49-U_Vertical"]);
    assert_eq!(first("Y", 4, 1), ["Crystal:Crystal_SMD_3225-4Pin_3.2x2.5mm"]);
    assert_eq!(first("K", 5, 1), ["Relay_THT:Relay_SPDT_SANYOU_SRD_Series_Form_C"]);
    assert!(suggest("r", 2) == suggest("R", 2), "the prefix is case-insensitive");
    assert!(suggest("R", 3).is_empty() && suggest("ZZ", 2).is_empty() && suggest("U", 0).is_empty());
    for prefix in ["R", "C", "L", "D", "LED", "Q", "U", "J", "SW", "Y", "K", "H", "TP", "A"] {
        for pads in 0..=64 {
            for id in suggest(prefix, pads) {
                let fp = generate(&id).unwrap_or_else(|| panic!("suggest({prefix}, {pads}) gave {id}, which does not generate"));
                let n = pad_numbers(&fp).len();
                // A footprint may have more pads than asked for only for switches (two legs per
                // contact are the same number, so never more connections).
                assert!(n == pads || (prefix == "SW" && n == 2), "suggest({prefix}, {pads}) gave {id} with {n} connections");
            }
        }
    }
}

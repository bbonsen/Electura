//! Footprints whose pins are not where KiCad has them: checked against the maker's drawing instead.

fn pads(name: &str) -> Vec<(String, f64, f64)> {
    let f = electura_footprints::generate(name).unwrap_or_else(|| panic!("no {name}"));
    f.pads.iter().map(|p| (p.number.clone(), p.x, p.y)).collect()
}

fn at(pads: &[(String, f64, f64)], number: &str) -> (f64, f64) {
    pads.iter().find(|p| p.0 == number).map(|p| (p.1, p.2)).unwrap_or_else(|| panic!("no pad {number}"))
}

/// Finder, 40 series: seen from the copper side with the coil on the left, A1 12 11 14 are on top. From above they are below.
#[test]
fn finder_40_52() {
    let p = pads("Relay_THT:Relay_DPDT_Finder_40.52");
    for (x, top, bottom) in [(0.0, "A2", "A1"), (15.0, "22", "12"), (20.0, "21", "11"), (25.0, "24", "14")] {
        assert_eq!((at(&p, top), at(&p, bottom)), ((x, 0.0), (x, 7.5)));
    }
}

/// Bourns, PTV09: from above with the lugs away from you, 1 2 3 from left to right. Our lugs are on the right, a quarter turn clockwise: 1 2 3 from top to bottom.
#[test]
fn bourns_ptv09a_1() {
    let p = pads("Potentiometer_THT:Potentiometer_Bourns_PTV09A-1_Single_Vertical");
    assert!(at(&p, "MP").0 > 0.0);
    assert_eq!([at(&p, "1"), at(&p, "2"), at(&p, "3")], [(0.0, -5.0), (0.0, -2.5), (0.0, 0.0)]);
}

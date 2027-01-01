//! The built-in symbols and the built-in footprints belong together.

#[test]
fn the_footprint_of_a_symbol_exists_and_has_its_pins() {
    let (mut with, mut wrong) = (0, Vec::new());
    for symbol in electura_library::builtin() {
        let Some(id) = symbol.props.get("footprint").filter(|id| !id.is_empty()) else { continue };
        with += 1;
        let Some(footprint) = electura_footprints::generate(id) else {
            wrong.push(format!("{}: there is no {id}", symbol.name));
            continue;
        };
        for pin in &symbol.pins {
            if !footprint.pads.iter().any(|pad| pad.number == pin.number) {
                wrong.push(format!("{}: pin {} is not on {id}", symbol.name, pin.number));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    assert!(with > 700, "only {with} symbols have a footprint");
}

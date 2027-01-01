//! Boards checked against KiCad's own importer of Altium files. The tests need `kicad-cli`:
//! `cargo test --release -p electura-altium --test kicad -- --ignored --nocapture`.

mod common;
#[path = "../../electura-kicad/tests/common/mod.rs"]
mod kicad;

use common::judge::{align, converted, read, scratch};
use common::pads::{difference, pads};
use electura_altium::export_project;
use kicad::board_fixture::{asym3, free_form, odd, routed_project};

#[test]
#[ignore = "needs kicad-cli"]
fn kicad_reads_exported_boards() {
    for layers in [2, 4] {
        let dir = scratch(&format!("export-{layers}"));
        let project = routed_project("Board", &[asym3(), odd(), free_form()], layers);
        let out = export_project(&project, &|_| None);
        let (name, data) = out.files.iter().find(|f| f.0.ends_with(".PcbDoc")).unwrap();
        let file = dir.join(name);
        std::fs::write(&file, data).unwrap();
        let mut got = read(&converted(&file, &dir).unwrap());
        let ours = pads(&project);
        align(&ours, &mut got.pads);
        let diff = difference(&ours, &got.pads, 2e-3, true);
        assert!(diff.is_empty(), "{} of {} pads: {:#?}", diff.len(), ours.len(), &diff[..diff.len().min(12)]);
        let b = project.board.as_ref().unwrap();
        let length: f64 = b.tracks.iter().flat_map(|t| t.pts.windows(2)).map(|w| (w[0][0] - w[1][0]).hypot(w[0][1] - w[1][1])).sum();
        assert_eq!((got.copper, got.vias, got.zones), (layers, b.vias.len(), b.zones.len()));
        assert!((got.tracks - length).abs() < 0.05, "{} {length}", got.tracks);
    }
}

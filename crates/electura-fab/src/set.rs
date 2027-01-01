//! A set of files for one board and one board house.

use electura_core::board::{bottom_layer, placed_pads};
use electura_core::bom;
use electura_core::netlist::{netlist, Netlist};
use electura_core::{pour, BoardSide, Project};
use serde_json::json;

use crate::check::{self, Report};
use crate::plot::{self, LayerKind, Side};
use crate::preset::{Preset, Service, UnplatedSlots};
use crate::{drill, gerber, ipc2581, netlist as ipc, place, zip};

/// One file to hand in at the board house.
#[derive(Clone, Debug, PartialEq)]
pub struct Upload {
    /// `board`, `bom` or `placement`.
    pub kind: &'static str,
    pub name: String,
    /// Where it goes on the site.
    pub about: String,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Set {
    /// The start of every file name.
    pub name: String,
    pub uploads: Vec<Upload>,
    pub report: Report,
}

/// A name every file system and order page takes: letters, digits, `.`, `-` and `_`.
pub fn file_name(name: &str) -> String {
    let clean: String = name.trim().chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') { c } else { '_' }).collect();
    let clean = clean.trim_matches(['.', '_']).to_string();
    if clean.is_empty() { "board".into() } else { clean }
}

/// Write the files of the project's board. `name` starts every file name, `date` is the time as
/// `2026-12-30T12:00:00+01:00`, if the host tells it.
pub fn write(project: &Project, preset: &Preset, service: &Service, name: &str, date: Option<&str>) -> Result<Set, String> {
    let board = project.board.as_ref().ok_or("The project has no board yet.")?;
    let name = file_name(name);
    let list = netlist(project);
    let pours = pour::pour(project);
    let plot = plot::plot(project, &list, &pours, preset)?;
    let layers = bottom_layer(board) + 1;
    let header = gerber::Header { project: name.clone(), date: date.map(String::from), origin: plot.origin, layers, attributes: preset.attributes };

    let names = &preset.files;
    let fill = |pattern: &str| pattern.replace("{name}", &name);
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut described = Vec::new();
    for layer in &plot.layers {
        let pattern = match layer.kind {
            LayerKind::Copper(0) => names.copper_top.clone(),
            LayerKind::Copper(i) if i + 1 == layers => names.copper_bottom.clone(),
            LayerKind::Copper(i) => names.copper_inner.replace("{i}", &i.to_string()),
            LayerKind::Mask(Side::Top) => names.mask_top.clone(),
            LayerKind::Mask(Side::Bottom) => names.mask_bottom.clone(),
            LayerKind::Paste(Side::Top) => names.paste_top.clone(),
            LayerKind::Paste(Side::Bottom) => names.paste_bottom.clone(),
            LayerKind::Silk(Side::Top) => names.silk_top.clone(),
            LayerKind::Silk(Side::Bottom) => names.silk_bottom.clone(),
            LayerKind::Outline => names.outline.clone(),
        };
        // Nobody needs a stencil without openings.
        if matches!(layer.kind, LayerKind::Paste(_)) && layer.objects.is_empty() {
            continue;
        }
        let number = if let LayerKind::Copper(i) = layer.kind { (i + 1).to_string() } else { String::new() };
        let file = fill(&pattern.replace("{n}", &number));
        let (function, polarity) = gerber::function(layer.kind, layers);
        described.push(json!({ "Path": file, "FileFunction": function, "FilePolarity": polarity }));
        files.push((file, gerber::write(layer, &header).into_bytes()));
    }
    for file in drill::files(&plot.holes) {
        let mut path = fill(if file.plated { &names.drill_plated } else { &names.drill_unplated });
        if !file.through(layers) {
            let at = path.rfind('.').unwrap_or(path.len());
            path.insert_str(at, &format!("-L{}-L{}", file.span[0], file.span[1]));
        }
        described.push(json!({ "Path": path, "FileFunction": file.function(layers) }));
        files.push((path, drill::write(&file, &header, preset.drill).into_bytes()));
    }
    if let Some(pattern) = &names.netlist {
        files.push((fill(pattern), ipc::write(&placed_pads(project, &list), &board.vias, &header).into_bytes()));
    }
    if let Some(pattern) = &names.job {
        let b = electura_core::shape::bounds(board);
        let size = |i: usize| if b[0].is_finite() { b[i + 2] - b[i] } else { 0.0 };
        let mut head = json!({ "GenerationSoftware": { "Vendor": "Electura", "Application": "Electura", "Version": env!("CARGO_PKG_VERSION") } });
        if let Some(d) = date {
            head["CreationDate"] = json!(d);
        }
        let job = json!({
            "Header": head,
            "GeneralSpecs": {
                "ProjectId": { "Name": name, "GUID": header.id(), "Revision": "1" },
                "Size": { "X": size(0), "Y": size(1) },
                "LayerNumber": layers,
                "BoardThickness": board.stackup.thickness,
            },
            "DesignRules": [{ "Layers": "Outer", "PadToPad": board.rules.clearance, "PadToTrack": board.rules.clearance, "TrackToTrack": board.rules.clearance, "MinLineWidth": board.rules.min_track_width }],
            "FilesAttributes": described,
        });
        files.push((fill(pattern), (serde_json::to_string_pretty(&job).map_err(|e| e.to_string())? + "\n").into_bytes()));
    }

    let mut report = check::check(project, &list, &plot, &pours, preset, service);
    report.notes.splice(0..0, not_fitted(&list).map(|refs| format!("Not fitted, and so not in the parts list and the placement file: {refs}.")));
    let mut uploads = vec![Upload { kind: "board", name: format!("{name}-{}.zip", preset.id), about: preset.upload.board.clone(), data: zip::write(&files, date) }];

    let mut rows = bom::bom(&list);
    if let Some(most) = preset.bom.max_refs {
        rows = rows
            .into_iter()
            .flat_map(|r| r.refs.chunks(most).map(|refs| bom::BomRow { refs: refs.to_vec(), qty: refs.len(), ..r.clone() }).collect::<Vec<_>>())
            .collect();
    }
    if !rows.is_empty() {
        let text = bom::table(&rows, &preset.bom.columns, &preset.bom.separator, |row, field| (field == "mounting").then(|| place::mounting_of(row, project)));
        uploads.push(Upload { kind: "bom", name: format!("{name}-bom.csv"), about: preset.upload.bom.clone(), data: text.into_bytes() });
    }

    let placed = place::rows(project, &list, &header);
    let (taken, by_hand): (Vec<_>, Vec<_>) = placed.iter().partition(|r| !preset.placement.smd_only || r.mounting != "Thru-hole");
    if !by_hand.is_empty() {
        let refs: Vec<String> = by_hand.iter().map(|r| r.reference.clone()).collect();
        report.notes.push(format!("Through-hole parts are not in the placement file, as {} asks: {}.", preset.name, check::list(&refs, 12)));
    }
    let sides: &[Option<BoardSide>] = if preset.placement.per_side { &[Some(BoardSide::Top), Some(BoardSide::Bottom)] } else { &[None] };
    for side in sides {
        let rows: Vec<&place::Row> = taken.iter().copied().filter(|r| side.is_none_or(|s| r.side == s)).collect();
        if rows.is_empty() {
            continue;
        }
        let suffix = match side {
            Some(BoardSide::Top) => "-top",
            Some(BoardSide::Bottom) => "-bottom",
            None => "",
        };
        let data = place::write(&rows, &preset.placement).into_bytes();
        uploads.push(Upload { kind: "placement", name: format!("{name}-placement{suffix}.csv"), about: preset.upload.placement.clone(), data });
    }
    Ok(Set { name, uploads, report })
}

/// Write the project's board with its parts as one IPC-2581 file, in place of the files of [`write`].
pub fn write_ipc2581(project: &Project, preset: &Preset, service: &Service, name: &str, date: Option<&str>) -> Result<Set, String> {
    let board = project.board.as_ref().ok_or("The project has no board yet.")?;
    let name = file_name(name);
    let list = netlist(project);
    let pours = pour::pour(project);
    // Every slot is a hole here: the file says of each whether it is plated.
    let preset = Preset { unplated_slots: UnplatedSlots::Drill, ..preset.clone() };
    let plot = plot::plot(project, &list, &pours, &preset)?;
    let header = gerber::Header { project: name.clone(), date: date.map(String::from), origin: plot.origin, layers: bottom_layer(board) + 1, attributes: preset.attributes };
    let data = ipc2581::write(project, &list, &plot, &header)?.into_bytes();
    let mut report = check::check(project, &list, &plot, &pours, &preset, service);
    let homeless = ipc2581::without_place(project, &list);
    let homeless = (!homeless.is_empty()).then(|| format!("Not in the file, as the board has no place for {}: {}.", if homeless.len() == 1 { "it" } else { "them" }, check::list(&homeless, 12)));
    report.notes.splice(0..0, not_fitted(&list).map(|refs| format!("In the file, and marked there as not fitted: {refs}.")).into_iter().chain(homeless));
    let about = "Board, parts list and placement in one file (IPC-2581, revision C). Ask first whether the board house takes it";
    let uploads = vec![Upload { kind: "board", name: format!("{name}-ipc2581.xml"), about: about.into(), data }];
    Ok(Set { name, uploads, report })
}

/// The parts that are not fitted, by reference.
fn not_fitted(list: &Netlist) -> Option<String> {
    let refs: Vec<String> = list.components.iter().filter(|c| c.dnp).map(|c| c.reference.clone()).collect();
    (!refs.is_empty()).then(|| check::list(&refs, 12))
}

/// Give the board the rules of a service: what is smaller than the house makes becomes as large as
/// it has to be, and the smallest sizes allowed become the house's. Says what changed.
pub fn apply_rules(project: &mut Project, service: &Service) -> Result<Vec<String>, String> {
    let board = project.board.as_mut().ok_or("The project has no board yet.")?;
    let inner = bottom_layer(board) > 1;
    let l = &service.limits;
    let r = &mut board.rules;
    let mut changes = Vec::new();
    let mut set = |name: &str, value: &mut f64, wanted: Option<f64>, only_up: bool| {
        if let Some(w) = wanted.filter(|w| (*w - *value).abs() > 1e-9 && (!only_up || *w > *value)) {
            changes.push(format!("{name}: {value} → {w} mm"));
            *value = w;
        }
    };
    let least = |a: Option<f64>, b: Option<f64>| a.into_iter().chain(b).reduce(f64::min);
    let edge = if inner { l.edge_inner.or(l.edge) } else { l.edge };
    let (via_ring, ring) = if inner { (l.ring_inner.or(l.via_ring), l.ring_inner.or(l.ring)) } else { (l.via_ring, l.ring) };
    // One ring for vias and pads: the smaller, so that nothing the house makes counts as an error.
    // The check before export looks at both.
    let ring = least(via_ring, ring);
    set("Smallest track", &mut r.min_track_width, l.track, false);
    set("Smallest hole", &mut r.min_drill, least(l.via_drill, l.drill), false);
    set("Smallest copper ring", &mut r.min_annular_ring, ring, false);
    set("Clearance", &mut r.clearance, l.clearance, true);
    set("New tracks", &mut r.track_width, l.track, true);
    set("Holes of new vias", &mut r.via_drill, l.via_drill, true);
    let via = ring.map(|ring| r.via_drill + 2.0 * ring);
    set("New vias", &mut r.via_diameter, via, true);
    set("Copper to the board edge", &mut r.edge_clearance, edge, true);
    for (name, class) in &mut r.classes {
        for (what, value, wanted) in [("clearance", &mut class.clearance, l.clearance), ("tracks", &mut class.track_width, l.track)] {
            if let Some(v) = value {
                set(&format!("Class {name}, {what}"), v, wanted, true);
            }
        }
    }
    if let Some(h) = l.holes.filter(|h| r.hole_clearance.is_none_or(|v| v < *h)) {
        changes.push(format!("Distance between holes: {} → {h} mm", r.hole_clearance.map_or("not set".into(), |v| v.to_string())));
        r.hole_clearance = Some(h);
    }
    let tool = r.cutter.unwrap_or(electura_core::shape::CUTTER);
    if let Some(t) = l.unplated_slot.filter(|t| (t - tool).abs() > 1e-9) {
        changes.push(format!("Milling tool for cut-outs: {tool} → {t} mm"));
        r.cutter = Some(t);
    }
    Ok(changes)
}

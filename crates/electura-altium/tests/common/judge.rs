//! KiCad's own importer of Altium boards, as an independent judge.
#![allow(dead_code)]

use electura_core::board::PlacedPad;
use electura_core::sexpr;
use electura_core::{PadKind, PadShape};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn cli() -> PathBuf {
    let list = [std::env::var("KICAD_CLI").unwrap_or_default(), "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli".into(), "/usr/bin/kicad-cli".into(), "/usr/local/bin/kicad-cli".into()];
    list.iter().filter(|c| !c.is_empty()).map(PathBuf::from).find(|p| p.is_file()).expect("kicad-cli not found (set KICAD_CLI)")
}

pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join("electura-altium-tests").join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a folder to work in");
    dir
}

/// Let KiCad convert an Altium board and give back the text of its file.
pub fn converted(board: &Path, dir: &Path) -> Result<String, String> {
    let out = dir.join("converted.kicad_pcb");
    let _ = std::fs::remove_file(&out);
    let res = Command::new(cli()).args(["pcb", "import", "--format", "altium", "-o"]).arg(&out).arg(board).output().map_err(|e| e.to_string())?;
    std::fs::read_to_string(&out).map_err(|_| format!("KiCad wrote nothing: {}{}", String::from_utf8_lossy(&res.stdout), String::from_utf8_lossy(&res.stderr)))
}

pub struct Judged {
    pub boxes: Vec<(String, [f64; 2], f64)>,
    pub pads: Vec<PlacedPad>,
    pub tracks: f64,
    pub vias: usize,
    pub zones: usize,
    pub copper: usize,
}

/// What is on a board of KiCad.
pub fn read(text: &str) -> Judged {
    let root = sexpr::parse(text).expect("a KiCad board");
    let list = |s: &sexpr::Sexpr, name: &str| -> Vec<sexpr::Sexpr> { s.children(name).cloned().collect() };
    let number = |s: &sexpr::Sexpr, i: usize| s.arg_f64(i).unwrap_or(0.0);
    let copper: Vec<String> = root.child("layers").map(|l| l.items().iter().filter_map(|i| i.arg_text(0)).filter(|n| n.ends_with(".Cu")).map(str::to_string).collect()).unwrap_or_default();
    let last = copper.len().saturating_sub(1);
    let numbered: BTreeMap<String, String> = list(&root, "net").iter().filter_map(|n| Some((n.arg_text(0)?.to_string(), n.arg_text(1)?.to_string()))).collect();
    let mut pads = Vec::new();
    for f in list(&root, "footprint") {
        let at = f.child("at").cloned().expect("a place");
        let (fx, fy, turn) = (number(&at, 0), number(&at, 1), number(&at, 2));
        let reference = list(&f, "property").iter().find(|p| p.arg_text(0) == Some("Reference")).and_then(|p| p.arg_text(1)).unwrap_or("").to_string();
        let (s, c) = turn.to_radians().sin_cos();
        for p in list(&f, "pad") {
            let at = p.child("at").cloned().expect("a place");
            let (x, y) = (number(&at, 0), number(&at, 1));
            let size = p.child("size").cloned().expect("a size");
            let layers: Vec<String> = p.child("layers").map(|l| (0..).map_while(|i| l.arg_text(i).map(str::to_string)).collect()).unwrap_or_default();
            let on = |n: &str| layers.iter().any(|l| l == n);
            let drill = p.child("drill");
            let oval = drill.is_some_and(|d| d.arg_text(0) == Some("oval"));
            let holes = drill.map(|d| if oval { (number(d, 1), number(d, 2)) } else { (number(d, 0), 0.0) }).filter(|h| h.0 > 0.0);
            let kind = match p.arg_text(1) {
                Some("thru_hole") => PadKind::Through,
                Some("np_thru_hole") => PadKind::Npth,
                _ => PadKind::Smd,
            };
            let net = p.child("net").and_then(|n| n.arg_text(1).map(str::to_string).or_else(|| n.arg_text(0).map(|n| numbered.get(n).cloned().unwrap_or_else(|| n.to_string())))).unwrap_or_default();
            pads.push(PlacedPad {
                reference: reference.clone(),
                number: p.arg_text(0).unwrap_or("").to_string(),
                net,
                x: fx + x * c + y * s,
                y: fy - x * s + y * c,
                rot: (-number(&at, 2)).rem_euclid(360.0),
                w: number(&size, 0),
                h: number(&size, 1),
                shape: match p.arg_text(2) {
                    Some("circle") => PadShape::Round,
                    Some("oval") => PadShape::Oval,
                    Some("roundrect") => PadShape::RoundRect,
                    Some("custom") => PadShape::Polygon,
                    _ => PadShape::Rect,
                },
                kind,
                drill: holes.map(|h| if oval { h.0.min(h.1) } else { h.0 }),
                slot: holes.filter(|h| oval && (h.0 - h.1).abs() > 1e-6).map(|h| h.0.max(h.1)),
                radius: None,
                polygons: Vec::new(),
                first_layer: if kind == PadKind::Smd && on("B.Cu") { last } else { 0 },
                last_layer: if kind == PadKind::Smd && !on("B.Cu") { 0 } else { last },
            });
        }
    }
    let ends = |s: &sexpr::Sexpr| {
        let p = |n: &str| s.child(n).map_or([0.0; 2], |q| [number(q, 0), number(q, 1)]);
        (p("start"), p("end"))
    };
    let tracks = list(&root, "segment").iter().map(ends).map(|(a, b)| (a[0] - b[0]).hypot(a[1] - b[1])).sum();
    let zones = list(&root, "zone").iter().filter(|z| z.child("keepout").is_none()).count();
    // Texts in a font: what they say, their middle, and their longer side.
    let boxes = list(&root, "gr_text_box").iter().filter(|t| t.child("effects").and_then(|e| e.child("font")).is_some_and(|f| f.child("face").is_some())).map(|t| (t.arg_text(0).unwrap_or_default().to_string(), ends(t))).map(|(t, (a, b))| (t, [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], (a[0] - b[0]).abs().max((a[1] - b[1]).abs()))).collect();
    Judged { boxes, pads, tracks, vias: list(&root, "via").len(), zones, copper: copper.len() }
}

/// Move `b` so that it lies on `a`: by the difference that most pads of the same name have.
pub fn align(a: &[PlacedPad], b: &mut [PlacedPad]) {
    let key = |p: &PlacedPad| (p.reference.clone(), p.number.clone());
    let single = |l: &[PlacedPad]| {
        let mut m: BTreeMap<(String, String), Vec<[f64; 2]>> = BTreeMap::new();
        l.iter().for_each(|p| m.entry(key(p)).or_default().push([p.x, p.y]));
        m.retain(|_, v| v.len() == 1);
        m
    };
    let (x, y) = (single(a), single(b));
    let mut d: Vec<Vec<f64>> = (0..2).map(|i| x.iter().filter_map(|(k, p)| Some(p[0][i] - y.get(k)?[0][i])).collect()).collect();
    let mid = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(0.0)
    };
    let (dx, dy) = (mid(&mut d[0]), mid(&mut d[1]));
    for p in b {
        p.x += dx;
        p.y += dy;
    }
}

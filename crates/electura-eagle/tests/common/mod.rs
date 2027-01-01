//! What an Eagle file states, read again with nothing of the importer but its XML reader: the
//! judge of the tests.
#![allow(dead_code)]

use electura_core::board::placed_pads;
use electura_core::netlist::netlist;
use electura_core::{BoardSide, Project};
use electura_eagle::xml::{parse, Element};
use std::collections::{BTreeMap, BTreeSet};

/// Net name → (component, pad).
pub type Nets = BTreeMap<String, BTreeSet<(String, String)>>;

/// The nets of the pads as the board states them: Eagle writes them itself.
pub fn board_nets(brd: &str) -> Nets {
    let root = parse(brd).unwrap();
    let board = root.child("drawing").unwrap().child("board").unwrap();
    let mut out = Nets::new();
    for s in board.items("signals", "signal") {
        let pads: BTreeSet<_> = s.all("contactref").map(|c| (c.get("element").to_string(), c.get("pad").to_string())).collect();
        if !pads.is_empty() {
            out.insert(s.get("name").to_string(), pads);
        }
    }
    out
}

fn named<'a>(list: impl Iterator<Item = &'a Element>, name: &str) -> Option<&'a Element> {
    list.into_iter().find(|e| e.get("name") == name)
}

/// The nets of the pads as the schematic states them, with modules spelled out. Pins without a
/// pad have the name of the pin, in brackets.
pub fn schematic_nets(sch: &str) -> Nets {
    let root = parse(sch).unwrap();
    let top = root.child("drawing").unwrap().child("schematic").unwrap();
    let mut out = Nets::new();
    scope(top, top, "", None, &BTreeMap::new(), &mut out);
    out.retain(|_, pads| !pads.is_empty());
    out
}

fn scope(top: &Element, s: &Element, instance: &str, offset: Option<u64>, outside: &BTreeMap<String, String>, out: &mut Nets) {
    let full = |net: &str| match outside.get(net) {
        Some(o) => o.clone(),
        None if instance.is_empty() => net.to_string(),
        None => format!("{instance}:{net}"),
    };
    for sheet in s.items("sheets", "sheet") {
        for net in sheet.items("nets", "net") {
            for r in net.items("segment", "pinref") {
                let part = named(s.items("parts", "part"), r.get("part")).unwrap();
                let lib = top.items("libraries", "library").find(|l| l.get("name") == part.get("library") && l.get("urn") == part.get("library_urn")).unwrap();
                let set = named(lib.items("devicesets", "deviceset"), part.get("deviceset")).unwrap();
                let device = named(set.items("devices", "device"), part.get("device")).unwrap();
                if device.get("package").is_empty() {
                    continue;
                }
                let name = part.get("name");
                let reference = match offset {
                    Some(o) => {
                        let letters = name.trim_end_matches(char::is_numeric);
                        format!("{letters}{}", name[letters.len()..].parse::<u64>().unwrap_or(0) + o)
                    }
                    None if instance.is_empty() => name.to_string(),
                    None => format!("{instance}:{name}"),
                };
                let pads = device.items("connects", "connect").filter(|c| c.get("gate") == r.get("gate") && c.get("pin") == r.get("pin")).flat_map(|c| c.get("pad").split(' '));
                out.entry(full(net.get("name"))).or_default().extend(pads.map(|p| (reference.clone(), p.to_string())));
            }
        }
        for m in sheet.items("moduleinsts", "moduleinst") {
            let module = named(top.items("modules", "module"), m.get("module")).unwrap();
            let mut ports = BTreeMap::new();
            for net in sheet.items("nets", "net") {
                for p in net.items("segment", "portref").filter(|p| p.get("moduleinst") == m.get("name")) {
                    ports.insert(p.get("port").to_string(), full(net.get("name")));
                }
            }
            scope(top, module, m.get("name"), m.get("offset").parse().ok().filter(|o| *o > 0), &ports, out);
        }
    }
}

/// The nets of the project: those the file names, and the others.
pub fn project_nets(p: &Project) -> Nets {
    let mut out = Nets::new();
    for n in netlist(p).nets {
        out.insert(n.name, n.nodes.into_iter().map(|n| (n.reference, n.pin)).collect());
    }
    out
}

/// Nets that have a pad in common are one: Eagle can put one pin on two nets.
pub fn joined(nets: &Nets) -> Nets {
    let mut out: Vec<(String, BTreeSet<(String, String)>)> = Vec::new();
    for (name, pads) in nets {
        let (mut name, mut pads) = (name.clone(), pads.clone());
        while let Some(i) = out.iter().position(|(_, p)| !p.is_disjoint(&pads)) {
            let (n, p) = out.swap_remove(i);
            name = if name.contains("N$") { n } else { name };
            pads.extend(p);
        }
        out.push((name, pads));
    }
    out.into_iter().collect()
}

/// Every net of the file has to be a net of the project with the same pads, by the same name
/// unless Eagle made the name up. Returns what differs.
pub fn differences(stated: &Nets, p: &Project) -> Vec<String> {
    let ours = project_nets(p);
    let net_of: BTreeMap<&(String, String), &String> = ours.iter().flat_map(|(n, pads)| pads.iter().map(move |p| (p, n))).collect();
    let mut out = Vec::new();
    for (name, pads) in &joined(stated) {
        let found: BTreeSet<Option<&String>> = pads.iter().map(|p| net_of.get(p).copied()).collect();
        if found.len() != 1 || found.contains(&None) {
            out.push(format!("{name} is on {found:?}"));
            continue;
        }
        let ours_name = found.into_iter().next().flatten().unwrap();
        let more: Vec<_> = ours[ours_name].difference(pads).collect();
        if !more.is_empty() {
            out.push(format!("{name} has too much: {more:?}"));
        }
        let local = |n: &str| n.rsplit([':', '/']).next().unwrap().to_string();
        if !name.contains("N$") && local(name) != local(ours_name) {
            out.push(format!("{name} is called {ours_name}"));
        }
    }
    out
}

/// Where the pads are by the file: component, pad → x, y (y down, from the first pad) and layer.
pub fn pad_places(brd: &str) -> BTreeMap<(String, String), Vec<[f64; 3]>> {
    let root = parse(brd).unwrap();
    let board = root.child("drawing").unwrap().child("board").unwrap();
    let mut out: BTreeMap<(String, String), Vec<[f64; 3]>> = BTreeMap::new();
    for e in board.items("elements", "element") {
        let lib = board.items("libraries", "library").find(|l| l.get("name") == e.get("library") && l.get("urn") == e.get("library_urn")).unwrap();
        let package = named(lib.items("packages", "package"), e.get("package")).unwrap();
        let mirrored = e.get("rot").contains('M');
        let angle: f64 = e.get("rot").trim_start_matches(char::is_alphabetic).parse().unwrap_or(0.0);
        for p in package.all("pad").chain(package.all("smd")) {
            let (x, y) = (p.n("x"), p.n("y"));
            let (s, c) = angle.to_radians().sin_cos();
            let (mut tx, ty) = (x * c - y * s, x * s + y * c);
            if mirrored {
                tx = -tx;
            }
            let layer = if p.name == "pad" { 0.0 } else if (p.get("layer") == "16") != mirrored { 16.0 } else { 1.0 };
            out.entry((e.get("name").to_string(), p.get("name").to_string())).or_default().push([e.n("x") + tx, -(e.n("y") + ty), layer]);
        }
    }
    out
}

/// The same for the project.
pub fn project_pads(p: &Project) -> BTreeMap<(String, String), Vec<[f64; 3]>> {
    let mut out: BTreeMap<(String, String), Vec<[f64; 3]>> = BTreeMap::new();
    let bottom = p.board.as_ref().unwrap().stackup.copper.len() - 1;
    for pad in placed_pads(p, &netlist(p)).into_iter().filter(|p| p.kind != electura_core::PadKind::Npth) {
        let layer = if pad.first_layer != pad.last_layer { 0.0 } else if pad.first_layer == bottom { 16.0 } else { 1.0 };
        out.entry((pad.reference, pad.number)).or_default().push([pad.x, pad.y, layer]);
    }
    out
}

/// The largest distance of a pad from where the file has it, after taking off the shift of the
/// whole board; an error when a pad is missing or on the wrong side.
pub fn pads_apart(brd: &str, p: &Project) -> Result<f64, String> {
    let (stated, ours) = (pad_places(brd), project_pads(p));
    let mut shift: Option<[f64; 2]> = None;
    let mut worst = 0.0f64;
    for (key, places) in &stated {
        let Some(found) = ours.get(key).filter(|f| f.len() == places.len()) else { return Err(format!("{key:?} is not there")) };
        for (a, b) in places.iter().zip(found) {
            if a[2] != b[2] {
                return Err(format!("{key:?} is on the wrong side"));
            }
            let s = *shift.get_or_insert([b[0] - a[0], b[1] - a[1]]);
            worst = worst.max((b[0] - a[0] - s[0]).hypot(b[1] - a[1] - s[1]));
        }
    }
    Ok(worst)
}

pub fn side(s: BoardSide) -> &'static str {
    if s == BoardSide::Top { "top" } else { "bottom" }
}

/// What differs between a project and the same one after a way through another format: nets,
/// parts, and everything on the board. Empty when they are the same.
pub fn changes(a: &Project, b: &Project) -> Vec<String> {
    // What was not from Eagle is from a library named after it when it comes back.
    let id = |id: &str| if a.footprints.keys().any(|k| k.starts_with("eagle:")) { id.to_string() } else { id.rsplit(':').next().unwrap_or(id).replace(' ', "_") };
    let mut out = Vec::new();
    // By their pins: names that were made up may be others.
    let groups = |p: &Project| project_nets(p).into_values().filter(|n| n.len() > 1).collect::<BTreeSet<_>>();
    let (x, y) = (groups(a), groups(b));
    out.extend(x.difference(&y).map(|n| format!("net gone: {n:?}")));
    out.extend(y.difference(&x).map(|n| format!("net new: {n:?}")));
    let parts = |p: &Project| netlist(p).components.into_iter().map(|c| format!("{} {:?} {} {}", c.reference, c.value, id(&c.footprint), c.dnp)).collect::<Vec<_>>();
    set_changes("part", parts(a), parts(b), &mut out);
    let (Some(p), Some(q)) = (&a.board, &b.board) else {
        out.extend((a.board.is_some() != b.board.is_some()).then(|| "the board".to_string()));
        return out;
    };
    let n = |v: f64| format!("{:.4}", v + 0.0);
    let pts = |l: &[[f64; 2]]| l.iter().map(|q| format!("{},{}", n(q[0]), n(q[1]))).collect::<Vec<_>>().join(" ");
    let made_up = |s: &str| if s.starts_with("Net-(") || s.starts_with("N$") { "*".to_string() } else { s.to_string() };
    let component = |b: &electura_core::Board| b.components.iter().map(|c| format!("{} {} {} {} {:?} {} {} {}", c.reference, n(c.x), n(c.y), n(c.rot), c.side, c.locked, c.free, id(&c.footprint))).collect::<Vec<_>>();
    set_changes("component", component(p), component(q), &mut out);
    let segment = |b: &electura_core::Board| {
        let ends = |w: &[[f64; 2]]| if pts(&w[..1]) < pts(&w[1..]) { pts(w) } else { pts(&[w[1], w[0]]) };
        b.tracks.iter().flat_map(|t| t.pts.windows(2).map(|w| format!("{} {} {} {}", made_up(&t.net), t.layer, n(t.width), ends(w))).collect::<Vec<_>>()).collect::<Vec<_>>()
    };
    set_changes("track", segment(p), segment(q), &mut out);
    let via = |b: &electura_core::Board| b.vias.iter().map(|v| format!("{} {} {} {} {} {} {}", made_up(&v.net), n(v.x), n(v.y), n(v.drill), n(v.diameter), v.from, v.to)).collect::<Vec<_>>();
    set_changes("via", via(p), via(q), &mut out);
    let zone = |b: &electura_core::Board| b.zones.iter().map(|z| format!("{} {} {:?} {:?} {}", made_up(&z.net), z.layer, z.clearance, z.thermal, pts(&z.outline))).collect::<Vec<_>>();
    set_changes("zone", zone(p), zone(q), &mut out);
    let keepout = |b: &electura_core::Board| b.keepouts.iter().map(|k| format!("{:?} {} {} {} {} {}", k.layers, k.tracks, k.vias, k.copper, k.components, pts(&k.outline))).collect::<Vec<_>>();
    set_changes("keepout", keepout(p), keepout(q), &mut out);
    let drawing = |b: &electura_core::Board| b.drawings.iter().map(|d| format!("{} {} {:?}", d.layer, n(d.line_width()), d.shape)).collect::<Vec<_>>();
    set_changes("drawing", drawing(p), drawing(q), &mut out);
    if pts(&p.outline) != pts(&q.outline) || p.cutouts.len() != q.cutouts.len() {
        out.push(format!("outline: {} and {}", pts(&p.outline), pts(&q.outline)));
    }
    let footprint = |x: &Project| x.footprints.values().map(|f| format!("{} {:?}", id(&f.id), f.pads)).collect::<Vec<_>>();
    set_changes("footprint", footprint(a), footprint(b), &mut out);
    let classes = |b: &electura_core::Board| b.rules.classes.iter().map(|(n, c)| format!("{n} {:?} {:?} {:?}", c.clearance, c.track_width, c.nets)).collect::<Vec<_>>();
    set_changes("class", classes(p), classes(q), &mut out);
    let (r, s) = (&p.rules, &q.rules);
    if (r.clearance, r.track_width, r.min_track_width, r.via_drill, r.via_diameter, r.edge_clearance) != (s.clearance, s.track_width, s.min_track_width, s.via_drill, s.via_diameter, s.edge_clearance) {
        out.push(format!("rules: {r:?} and {s:?}"));
    }
    if p.stackup != q.stackup {
        out.push(format!("layers: {:?} and {:?}", p.stackup, q.stackup));
    }
    out
}

fn set_changes(what: &str, a: Vec<String>, b: Vec<String>, out: &mut Vec<String>) {
    // Two of the same are two.
    let counted = |l: Vec<String>| {
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        let mut number = |x: String| {
            let n = seen.entry(x.clone()).or_default();
            *n += 1;
            format!("{x} #{n}")
        };
        l.into_iter().map(&mut number).collect::<BTreeSet<_>>()
    };
    let (a, b) = (counted(a), counted(b));
    out.extend(a.difference(&b).map(|x| format!("{what} gone: {x}")));
    out.extend(b.difference(&a).map(|x| format!("{what} new: {x}")));
}

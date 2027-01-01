//! Sheets as `.SchDoc` files.

use super::records::List;
use crate::cfb::Builder;
use crate::notes::Notes;
use crate::schematic::doc::kind;
use crate::schematic::on_line;
use crate::text::to_altium;
use electura_core::drawing::Align;
use electura_core::netlist::ComponentUnit;
use electura_core::{bus, Fill, Graphic, Label, LabelKind, Part, PinDir, PinType, PortDir, Project, Sheet, Side, Symbol};
use std::collections::{BTreeMap, BTreeSet, HashMap};

const HEADER: &str = "Protel for Windows - Schematic Capture Binary File Version 5.0";
/// Colours as Altium has them by default: blue, green and red in one number.
const LINE: i64 = 128;
const NET: i64 = 8_388_608;
const BODY: i64 = 11_599_871;
const ENTRY: i64 = 8_454_143;
/// How far a wire reaches that is only there to carry a name.
const STUB: f64 = 5.0;

/// The id that Altium knows something by: eight letters, always the same for the same thing.
pub fn unique_id(what: &str) -> String {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in what.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    (0..8)
        .map(|_| {
            let c = (b'A' + (h % 26) as u8) as char;
            h /= 26;
            c
        })
        .collect()
}

pub fn part_id(sheet: &str, part: &str) -> String {
    unique_id(&format!("part {sheet} {part}"))
}

pub fn block_id(block: &str) -> String {
    unique_id(&format!("sheet symbol {block}"))
}

/// The ids of the sheet symbols on the way to a part, and its own: `\ABCDEFGH\IJKLMNOP`.
pub fn unique_path(p: &Project, u: &ComponentUnit) -> Option<String> {
    p.sheet(&u.sheet)?;
    let blocks: String = u.path.split('/').filter(|b| !b.is_empty()).map(|b| format!("\\{}", block_id(b))).collect();
    Some(format!("{blocks}\\{}", part_id(&u.sheet, &u.part)))
}

/// Names in Altium do not differ by their case alone.
#[derive(Default)]
pub struct Names {
    of: HashMap<String, String>,
    taken: BTreeSet<String>,
    changed: BTreeSet<String>,
}

impl Names {
    pub fn get(&mut self, name: &str) -> String {
        if let Some(n) = self.of.get(name) {
            return n.clone();
        }
        let mut out = name.to_string();
        let mut n = 2;
        while !self.taken.insert(out.to_lowercase()) {
            out = format!("{name}_{n}");
            n += 1;
        }
        if out != name {
            self.changed.insert(format!("{name} ({out})"));
        }
        self.of.insert(name.to_string(), out.clone());
        out
    }

    pub fn tell(&self, notes: &mut Notes) {
        notes.about("Names that differ only by their case are one name in Altium; they were changed: ", &self.changed.iter().collect::<Vec<_>>(), ".");
    }
}

/// Write every sheet under its file name.
pub fn sheets(p: &Project, files: &[String], names: &mut Names, notes: &mut Notes) -> Vec<(String, Vec<u8>)> {
    let file_of: HashMap<&str, &String> = p.sheets.iter().zip(files).map(|(s, f)| (s.id.as_str(), f)).collect();
    let out: Vec<_> = p
        .sheets
        .iter()
        .zip(files)
        .map(|(s, f)| {
            let mut w = Writer::new(p, s, names, notes);
            w.sheet(&file_of);
            (f.clone(), w.finish())
        })
        .collect();
    if p.instance_refs.values().any(|r| !r.is_empty()) {
        notes.say("Sheets that are shown several times: Altium gives their parts a reference for every place itself, from the setting of the project; the board has the ones from here.");
    }
    out
}

struct Writer<'a> {
    p: &'a Project,
    s: &'a Sheet,
    names: &'a mut Names,
    notes: &'a mut Notes,
    list: Vec<Vec<u8>>,
    /// What is added to every place, and the height of the sheet.
    dx: f64,
    dy: f64,
    h: f64,
    fonts: Vec<i64>,
    /// Names on this sheet that reach the whole project.
    global: BTreeSet<String>,
}

fn quarter(rot: i32) -> i64 {
    i64::from((360 - rot.rem_euclid(360)) / 90 % 4)
}

impl<'a> Writer<'a> {
    fn new(p: &'a Project, s: &'a Sheet, names: &'a mut Names, notes: &'a mut Notes) -> Writer<'a> {
        // The sheet is as large as what is on it.
        let mut b = [0.0f64, 0.0, 1150.0, 760.0];
        let mut add = |x: f64, y: f64| {
            if x.is_finite() && y.is_finite() {
                b = [b[0].min(x - 100.0), b[1].min(y - 100.0), b[2].max(x + 200.0), b[3].max(y + 200.0)];
            }
        };
        s.parts.iter().for_each(|q| add(q.x, q.y));
        s.wires.iter().for_each(|w| (add(w.x1, w.y1), add(w.x2, w.y2)).0);
        s.labels.iter().for_each(|l| add(l.x, l.y));
        s.texts.iter().for_each(|t| add(t.x, t.y));
        s.blocks.iter().for_each(|q| (add(q.x, q.y), add(q.x + q.w, q.y + q.h)).0);
        let ten = |v: f64| (v / 10.0).ceil() * 10.0;
        let (dx, dy) = (ten(-b[0]).max(0.0), ten(-b[1]).max(0.0));
        let fonts = {
            let sizes: BTreeSet<i64> = s.texts.iter().map(|t| points(t.size)).chain(parts_of(p, s).flat_map(|(_, y)| y.graphics.iter()).filter_map(|g| if let Graphic::Text { size, .. } = g { Some(points(*size)) } else { None })).collect();
            [10].into_iter().chain(sizes.into_iter().filter(|z| *z != 10)).take(200).collect()
        };
        let mut global: BTreeSet<String> = s.labels.iter().filter(|l| l.kind == LabelKind::Global).map(|l| l.text.trim().to_string()).collect();
        for (part, y) in parts_of(p, s) {
            if y.power {
                global.insert(power_name(part, y));
            } else {
                global.extend(y.pins.iter().filter(|q| q.hidden && q.kind == PinType::PowerIn).map(|q| q.name.trim().to_string()));
            }
        }
        let mut w = Writer { p, s, names, notes, list: Vec::new(), dx, dy, h: ten(b[3]) + dy, fonts, global };
        let fonts = w.fonts.iter().enumerate().fold(List::new(kind::SHEET).set("FONTIDCOUNT", w.fonts.len()), |l, (i, z)| l.set(&format!("SIZE{}", i + 1), z).set(&format!("FONTNAME{}", i + 1), "Arial"));
        let head = fonts
            .yes("USEMBCS", true)
            .yes("ISBOC", true)
            .yes("HOTSPOTGRIDON", true)
            .set("HOTSPOTGRIDSIZE", 4)
            .set("SYSTEMFONT", 1)
            .yes("BORDERON", true)
            .set("AREACOLOR", 16_317_695)
            .yes("SNAPGRIDON", true)
            .set("SNAPGRIDSIZE", 10)
            .yes("VISIBLEGRIDON", true)
            .set("VISIBLEGRIDSIZE", 10)
            .yes("USECUSTOMSHEET", true)
            .set("CUSTOMX", (ten(b[2]) + dx) as i64)
            .set("CUSTOMY", w.h as i64)
            .set("CUSTOMXZONES", 6)
            .set("CUSTOMYZONES", 4)
            .set("CUSTOMMARGINWIDTH", 20)
            .set("DISPLAY_UNIT", 4);
        w.add(head);
        w
    }

    fn add(&mut self, l: List) -> usize {
        self.list.push(l.block());
        self.list.len() - 1
    }

    fn at(&self, l: List, x: f64, y: f64) -> List {
        self.point(l, "LOCATION", x, y)
    }

    fn point(&self, l: List, name: &str, x: f64, y: f64) -> List {
        l.unit(&format!("{name}.X"), x + self.dx).unit(&format!("{name}.Y"), self.h - self.dy - y)
    }

    fn font(&self, size: f64) -> usize {
        self.fonts.iter().position(|f| *f == points(size)).unwrap_or(0) + 1
    }

    fn finish(self) -> Vec<u8> {
        let head = List::default().set("HEADER", HEADER).set("WEIGHT", self.list.len()).block();
        let mut c = Builder::default();
        c.add(&["FileHeader"], [vec![head], self.list].concat().concat());
        c.add(&["Storage"], List::default().set("HEADER", "Icon storage").block());
        c.add(&["Additional"], List::default().set("HEADER", HEADER).block());
        c.finish()
    }

    fn sheet(&mut self, file_of: &HashMap<&str, &String>) {
        for (key, name) in [("title", "Title"), ("revision", "Revision"), ("company", "CompanyName"), ("date", "Date")] {
            if let Some(v) = self.p.meta.get(key).filter(|v| !v.is_empty()) {
                self.add(List::new(kind::PARAMETER).set("OWNERPARTID", -1).yes("ISHIDDEN", true).set("TEXT", v).set("NAME", name));
            }
        }
        let missing = self.s.parts.iter().filter(|q| !self.p.symbols.contains_key(&q.symbol)).count();
        self.notes.lost.many("parts whose symbol is not in the project", missing);
        let mut numbers: BTreeMap<String, usize> = BTreeMap::new();
        for (part, y) in parts_of(self.p, self.s) {
            if y.power {
                self.power(part, y);
            } else {
                let n = numbers.entry(part.symbol.clone()).or_default();
                *n += 1;
                self.part(part, y);
            }
        }
        self.wires();
        self.labels();
        for b in &self.s.blocks {
            self.block(b, file_of);
        }
        for f in &self.s.flags {
            let l = self.at(List::new(kind::NO_ERC).set("OWNERPARTID", -1), f.x, f.y).set("COLOR", 255).yes("ISACTIVE", true).yes("SUPPRESSALL", true);
            self.add(l);
        }
        self.notes.lost.many("lines, shapes, text boxes, tables and pictures on sheets", self.s.drawings.len());
        for t in &self.s.texts {
            // A label of Altium is one line.
            let pitch = t.size * 1.25;
            let along = (t.align != Align::Start) as i64 + (t.align == Align::End) as i64;
            let (justified, up) = match t.valign {
                Align::Start => (if along > 0 { 6 } else { 0 }, 0.0),
                Align::Middle => (3, (t.text.lines().count().max(1) - 1) as f64 * pitch / 2.0),
                Align::End => (0, (t.text.lines().count().max(1) - 1) as f64 * pitch),
            };
            let turned = t.rot.rem_euclid(180) == 90;
            for (i, line) in t.text.lines().enumerate().filter(|(_, l)| !l.trim().is_empty()) {
                let down = i as f64 * pitch - up;
                let (x, y) = if turned { (t.x + down, t.y) } else { (t.x, t.y + down) };
                let mut l = self.at(List::new(kind::LABEL).set("OWNERPARTID", -1), x, y);
                if justified + along > 0 {
                    l = l.set("JUSTIFICATION", justified + along);
                }
                if turned {
                    l = l.set("ORIENTATION", 1);
                }
                let l = l.set("COLOR", NET).set("FONTID", self.font(t.size)).set("TEXT", line);
                self.add(l);
            }
        }
    }

    // --- parts -------------------------------------------------------------------------------------

    fn power(&mut self, part: &Part, y: &Symbol) {
        let name = self.names.get(&power_name(part, y));
        let word = format!("{} {}", y.id, y.name).to_lowercase();
        let has = |list: &[&str]| list.iter().any(|w| word.contains(w));
        let style = match () {
            () if has(&["circle"]) => 0,
            () if has(&["arrow"]) => 1,
            () if has(&["wave"]) => 3,
            () if has(&["earth"]) => 6,
            () if has(&["signal ground", "gnda", "agnd"]) => 5,
            () if has(&["gnd", "ground", "vss"]) => 4,
            () => 2,
        };
        for pin in &y.pins {
            let (px, py) = part.transform(pin.x, pin.y);
            let l = List::new(kind::POWER).set("OWNERPARTID", -1).set("STYLE", style).yes("SHOWNETNAME", true);
            let l = self.at(l, px, py).set("ORIENTATION", direction(part, pin.dir)).set("COLOR", LINE).set("FONTID", 1).set("TEXT", to_altium(&name));
            self.add(l);
        }
    }

    fn part(&mut self, part: &Part, y: &Symbol) {
        let sheet = &self.s.id;
        let graphical = part.reference.starts_with('#');
        let name = y.name.as_str();
        let l = List::new(kind::COMPONENT)
            .set("LIBREFERENCE", name)
            .set("COMPONENTDESCRIPTION", &y.description)
            .set("PARTCOUNT", y.units + 1)
            .set("DISPLAYMODECOUNT", 1)
            .set("OWNERPARTID", -1);
        let l = self
            .at(l, part.x, part.y)
            .set("ORIENTATION", quarter(part.rot))
            .yes("ISMIRRORED", part.mirror)
            .set("CURRENTPARTID", part.unit.max(1))
            .set("SOURCELIBRARYNAME", "Electura.SchLib")
            .set("AREACOLOR", BODY)
            .set("COLOR", LINE)
            .set("UNIQUEID", part_id(sheet, &part.id));
        let l = if graphical { l.set("COMPONENTKIND", 2) } else { l };
        let owner = self.add(l);
        let mut b = [part.x, part.y, part.x, part.y];
        for g in &y.graphics {
            if let Some((l, pts)) = self.graphic(g, part) {
                self.add(l.set("OWNERINDEX", owner));
                for q in pts {
                    b = [b[0].min(q.0), b[1].min(q.1), b[2].max(q.0), b[3].max(q.1)];
                }
            }
        }
        for pin in &y.pins {
            let (px, py) = part.transform(pin.x, pin.y);
            let toward = direction(part, pin.dir);
            // The direction from the body to the end that is connected.
            let away = (toward + 2) % 4;
            let (dx, dy) = [(1.0, 0.0), (0.0, -1.0), (-1.0, 0.0), (0.0, 1.0)][toward as usize];
            let electrical = match pin.kind {
                PinType::Input => 0,
                PinType::Bidirectional => 1,
                PinType::Output => 2,
                PinType::OpenCollector => 3,
                PinType::TriState => 5,
                PinType::OpenEmitter => 6,
                PinType::PowerIn | PinType::PowerOut => 7,
                PinType::Passive | PinType::Nc | PinType::Unspecified => 4,
            };
            let flags = away + if pin.hidden { 4 } else { 0 } + if y.hide_pin_names { 0 } else { 8 } + if y.hide_pin_numbers { 0 } else { 16 };
            let l = List::new(kind::PIN).set("OWNERINDEX", owner).set("OWNERPARTID", pin.unit).set("FORMALTYPE", 1).set("ELECTRICAL", electrical).set("PINCONGLOMERATE", flags).unit("PINLENGTH", pin.length);
            let l = if pin.inverted { l.set("SYMBOL_OUTEREDGE", 1) } else { l };
            let l = if pin.clock { l.set("SYMBOL_INNEREDGE", 3) } else { l };
            let l = self.at(l, px + dx * pin.length, py + dy * pin.length).set("NAME", to_altium(&pin.name)).set("DESIGNATOR", &pin.number);
            // A hidden supply pin joins the net of its name here; Altium wants it said.
            let l = if pin.hidden && pin.kind == PinType::PowerIn && !pin.name.trim().is_empty() { l.set("HIDDENNETNAME", to_altium(&self.names.get(pin.name.trim()))) } else { l };
            self.add(l);
        }
        let label = |w: &Writer, l: List, y: f64| w.at(l.set("OWNERINDEX", owner).set("OWNERPARTID", -1), b[0], y).set("COLOR", NET).set("FONTID", 1);
        let reference = part.reference.trim_start_matches('#');
        let l = label(self, List::new(kind::DESIGNATOR), b[1] - 5.0).set("TEXT", if reference.is_empty() { "?" } else { reference }).set("NAME", "Designator").set("READONLYSTATE", 1);
        self.add(l);
        let l = label(self, List::new(kind::PARAMETER), b[3] + 12.0).set("TEXT", &part.value).set("NAME", "Comment");
        self.add(l);
        for (k, v) in part.props.iter().filter(|(k, v)| *k != "footprint" && !v.is_empty()) {
            let name = match k.as_str() {
                "mpn" => "Manufacturer Part Number",
                "manufacturer" => "Manufacturer",
                "datasheet" => "Datasheet",
                "lcsc" => "LCSC",
                "mouser" => "Mouser Part Number",
                "digikey" => "Digi-Key Part Number",
                other => other,
            };
            let l = label(self, List::new(kind::PARAMETER), b[3] + 24.0).yes("ISHIDDEN", true).set("TEXT", v).set("NAME", name);
            self.add(l);
        }
        if let Some(f) = part.props.get("footprint").or_else(|| y.props.get("footprint")).filter(|f| !f.is_empty()) {
            let list = self.add(List::new(kind::IMPLEMENTATIONS).set("OWNERINDEX", owner));
            let name = super::board::pattern(f);
            self.add(List::new(kind::IMPLEMENTATION).set("OWNERINDEX", list).set("MODELNAME", name).set("MODELTYPE", "PCBLIB").set("DATAFILECOUNT", 0).yes("ISCURRENT", true));
        }
    }

    /// A drawing of a symbol at its place on the sheet, and the places it reaches.
    fn graphic(&mut self, g: &Graphic, part: &Part) -> Option<(List, Vec<(f64, f64)>)> {
        let to = |p: &[f64; 2]| part.transform(p[0], p[1]);
        let new = |k: i64, unit: u32| List::new(k).set("OWNERPARTID", unit).set("LINEWIDTH", 1).set("COLOR", LINE);
        let filled = |l: List, f: Fill| match f {
            Fill::None => l,
            Fill::Body => l.set("AREACOLOR", BODY).yes("ISSOLID", true),
            Fill::Solid => l.set("AREACOLOR", LINE).yes("ISSOLID", true),
        };
        Some(match g {
            Graphic::Line { pts, closed, fill, unit } => {
                let all: Vec<(f64, f64)> = pts.iter().map(to).collect();
                if all.len() < 2 {
                    return None;
                }
                let l = filled(new(if *closed { kind::POLYGON } else { kind::POLYLINE }, *unit), *fill).set("LOCATIONCOUNT", all.len());
                let l = all.iter().enumerate().fold(l, |l, (i, p)| l.unit(&format!("X{}", i + 1), p.0 + self.dx).unit(&format!("Y{}", i + 1), self.h - self.dy - p.1));
                (l, all)
            }
            Graphic::Rect { x, y, w, h, fill, unit } => {
                let (a, b) = (to(&[*x, *y]), to(&[x + w, y + h]));
                let l = self.at(filled(new(kind::RECT, *unit), *fill), a.0.min(b.0), a.1.max(b.1));
                (self.point(l, "CORNER", a.0.max(b.0), a.1.min(b.1)), vec![a, b])
            }
            Graphic::Circle { cx, cy, r, fill, unit } => {
                let c = to(&[*cx, *cy]);
                (self.at(filled(new(kind::ELLIPSE, *unit), *fill), c.0, c.1).unit("RADIUS", *r).unit("SECONDARYRADIUS", *r), vec![(c.0 - r, c.1 - r), (c.0 + r, c.1 + r)])
            }
            Graphic::Arc { cx, cy, r, a1, a2, unit } => {
                let c = to(&[*cx, *cy]);
                // Angles go the other way round with y up.
                let angle = |a: f64| {
                    let (s, k) = a.to_radians().sin_cos();
                    let p = to(&[cx + 100.0 * k, cy + 100.0 * s]);
                    let d = (c.1 - p.1).atan2(p.0 - c.0).to_degrees().rem_euclid(360.0);
                    (d * 1000.0).round() / 1000.0
                };
                let (from, end) = if part.mirror { (angle(*a1), angle(*a2)) } else { (angle(*a2), angle(*a1)) };
                (self.at(new(kind::ARC, *unit), c.0, c.1).unit("RADIUS", *r).set("STARTANGLE", from).set("ENDANGLE", end), vec![(c.0 - r, c.1 - r), (c.0 + r, c.1 + r)])
            }
            Graphic::Text { x, y, text, size, anchor, unit } => {
                let p = to(&[*x, *y]);
                let along = to(&[x + 1.0, *y]).0 - p.0;
                let place = match (anchor.as_str(), along) {
                    ("start", a) if a > 0.5 => 3,
                    ("start", a) if a < -0.5 => 5,
                    ("end", a) if a > 0.5 => 5,
                    ("end", a) if a < -0.5 => 3,
                    _ => 4,
                };
                (self.at(List::new(kind::LABEL).set("OWNERPARTID", unit), p.0, p.1).set("JUSTIFICATION", place).set("COLOR", LINE).set("FONTID", self.font(*size)).set("TEXT", text), vec![p])
            }
        })
    }

    // --- nets --------------------------------------------------------------------------------------

    fn line(&mut self, k: i64, a: (f64, f64), b: (f64, f64)) {
        let l = List::new(k).set("OWNERPARTID", -1).set("LINEWIDTH", 1).set("COLOR", NET).set("LOCATIONCOUNT", 2);
        let l = [a, b].iter().enumerate().fold(l, |l, (i, p)| l.unit(&format!("X{}", i + 1), p.0 + self.dx).unit(&format!("Y{}", i + 1), self.h - self.dy - p.1));
        self.add(l);
    }

    fn wires(&mut self) {
        for w in &self.s.wires {
            self.line(if w.bus { kind::BUS } else { kind::WIRE }, (w.x1, w.y1), (w.x2, w.y2));
        }
        // A dot where a wire ends on the middle of another, as Altium draws it.
        let mut dots = BTreeSet::new();
        let ends: Vec<(f64, f64)> = self.s.wires.iter().filter(|w| !w.bus).flat_map(|w| [(w.x1, w.y1), (w.x2, w.y2)]).collect();
        for (x, y) in ends {
            let inside = self.s.wires.iter().any(|w| !w.bus && on_line(x, y, [w.x1, w.y1, w.x2, w.y2]) && (x - w.x1).hypot(y - w.y1) > 0.05 && (x - w.x2).hypot(y - w.y2) > 0.05);
            if inside && dots.insert(((x * 100.0).round() as i64, (y * 100.0).round() as i64)) {
                let l = self.at(List::new(kind::JUNCTION).set("OWNERPARTID", -1), x, y).set("COLOR", NET);
                self.add(l);
            }
        }
    }

    fn net_label(&mut self, l: &Label, name: &str) {
        let (x, y) = (l.x, l.y);
        let lines = &self.s.wires;
        if !lines.iter().any(|w| on_line(x, y, [w.x1, w.y1, w.x2, w.y2])) {
            // Altium wants a name on a wire, not on a bare pin.
            let (dx, dy) = [(STUB, 0.0), (0.0, STUB), (-STUB, 0.0), (0.0, -STUB)][(l.rot.rem_euclid(360) / 90) as usize];
            self.line(if bus::is_bus(name) { kind::BUS } else { kind::WIRE }, (x, y), (x + dx, y + dy));
        }
        let r = self.at(List::new(kind::NET_LABEL).set("OWNERPARTID", -1), x, y).set("ORIENTATION", quarter(l.rot)).set("COLOR", LINE).set("FONTID", 1).set("TEXT", to_altium(name));
        self.add(r);
    }

    fn labels(&mut self) {
        let s = self.s;
        let count = |text: &str| s.labels.iter().filter(|l| l.kind != LabelKind::Global && l.text.trim() == text).count();
        let mut groups = BTreeSet::new();
        for l in &s.labels {
            let text = l.text.trim();
            if text.is_empty() {
                continue;
            }
            if text.contains('{') && bus::is_bus(text) {
                groups.insert(text.to_string());
                continue;
            }
            // A name for this sheet that is also one for the whole project: two nets here, one in Altium.
            let name = if l.kind != LabelKind::Global && self.global.contains(text) { self.names.get(&format!("{text}_local")) } else { self.names.get(text) };
            match l.kind {
                LabelKind::Local => self.net_label(l, &name),
                // Only power ports reach everywhere in a project with sheets in sheets.
                LabelKind::Global if bus::is_bus(text) => {
                    self.net_label(l, &name);
                    self.notes.lost.add("reach of buses that are named for the whole project (their names stay on their sheet)");
                }
                LabelKind::Global => {
                    let r = List::new(kind::POWER).set("OWNERPARTID", -1).set("STYLE", 0).yes("SHOWNETNAME", true);
                    let r = self.at(r, l.x, l.y).set("ORIENTATION", quarter(l.rot)).set("COLOR", LINE).set("FONTID", 1).set("TEXT", to_altium(&name));
                    self.add(r);
                    self.notes.simpler.add("global labels (power ports in Altium)");
                }
                LabelKind::Port => {
                    self.port(l, &name);
                    // In Altium a port and a net label of the same name need a wire between them.
                    if count(text) > 1 {
                        self.net_label(l, &name);
                    }
                }
            }
        }
        for b in &s.blocks {
            groups.extend(b.pins.iter().map(|q| q.name.trim().to_string()).filter(|n| n.contains('{') && bus::is_bus(n)));
        }
        self.notes.about(
            &format!("Groups of nets in one bus are not written (they would have to be signal harnesses); on sheet {} the connections through these are missing in Altium: ", s.name),
            &groups.into_iter().collect::<Vec<_>>(),
            ".",
        );
    }

    fn port(&mut self, l: &Label, name: &str) {
        let s = self.s;
        // A port is connected at both of its ends: the far one must not touch anything.
        let step = [(10.0, 0.0), (0.0, 10.0), (-10.0, 0.0), (0.0, -10.0)][(l.rot.rem_euclid(360) / 90) as usize];
        let mut n = (name.chars().count() as f64 * 0.6 + 2.0).ceil();
        let pins: Vec<(f64, f64)> = parts_of(self.p, s).flat_map(|(q, y)| y.pins.iter().map(move |i| q.transform(i.x, i.y))).collect();
        let hits = |x: f64, y: f64| {
            s.wires.iter().any(|w| on_line(x, y, [w.x1, w.y1, w.x2, w.y2])) || pins.iter().any(|q| (q.0 - x).hypot(q.1 - y) < 0.1) || s.labels.iter().any(|o| (o.x - x).hypot(o.y - y) < 0.1)
        };
        for _ in 0..50 {
            if !hits(l.x + step.0 * n, l.y + step.1 * n) {
                break;
            }
            n += 1.0;
        }
        let far = (l.x + step.0 * n, l.y + step.1 * n);
        let upright = step.0 == 0.0;
        // Its place is its left or its lower end.
        let (x, y) = (l.x.min(far.0), l.y.max(far.1));
        let r = List::new(kind::PORT).set("OWNERPARTID", -1).set("STYLE", if upright { 7 } else { 3 }).set("IOTYPE", io(l.dir)).set("ALIGNMENT", 1).unit("WIDTH", n * 10.0);
        let r = self.at(r, x, y).set("COLOR", LINE).set("AREACOLOR", ENTRY).set("TEXTCOLOR", LINE).set("NAME", to_altium(name)).set("FONTID", 1).set("HEIGHT", 10);
        self.add(r);
    }

    fn block(&mut self, b: &electura_core::Block, file_of: &HashMap<&str, &String>) {
        let l = List::new(kind::SHEET_SYMBOL).set("OWNERPARTID", -1);
        let l = self.at(l, b.x, b.y).unit("XSIZE", b.w).unit("YSIZE", b.h).set("COLOR", LINE).set("AREACOLOR", ENTRY).yes("ISSOLID", true).set("UNIQUEID", block_id(&b.id));
        let owner = self.add(l);
        let child = self.p.sheet(&b.sheet);
        let globals: BTreeSet<&str> = child.map(|c| c.labels.iter().filter(|l| l.kind == LabelKind::Global).map(|l| l.text.trim()).collect()).unwrap_or_default();
        for pin in b.pins.iter().filter(|q| !(q.name.contains('{') && bus::is_bus(q.name.trim()))) {
            let raw = pin.name.trim();
            let port = child.and_then(|c| c.labels.iter().find(|l| l.kind == LabelKind::Port && l.text.trim() == raw));
            let name = if globals.contains(raw) || child.is_some_and(|c| has_power(self.p, c, raw)) { self.names.get(&format!("{raw}_local")) } else { self.names.get(raw) };
            let side = match pin.side {
                Side::Left => 0,
                Side::Right => 1,
                Side::Top => 2,
                Side::Bottom => 3,
            };
            let all = (pin.pos.max(0.0) * 100_000.0).round() as i64;
            let l = List::new(kind::SHEET_ENTRY).set("OWNERINDEX", owner).set("OWNERPARTID", -1).set("SIDE", side).set("DISTANCEFROMTOP", all / 1_000_000);
            let l = if all % 1_000_000 != 0 { l.set("DISTANCEFROMTOP_FRAC1", all % 1_000_000) } else { l };
            let l = l.set("COLOR", LINE).set("AREACOLOR", ENTRY).set("TEXTCOLOR", LINE).set("TEXTFONTID", 1).set("IOTYPE", port.map_or(0, |p| io(p.dir))).set("STYLE", 3).set("NAME", to_altium(&name));
            self.add(l);
        }
        let text = |w: &Writer, k: i64, up: f64, t: &str| w.at(List::new(k).set("OWNERINDEX", owner).set("OWNERPARTID", -1), b.x, b.y - up).set("COLOR", NET).set("FONTID", 1).set("TEXT", t);
        let l = text(self, kind::SHEET_NAME, 12.0, &b.name);
        self.add(l);
        let l = text(self, kind::FILE_NAME, 0.0, file_of.get(b.sheet.as_str()).map_or("", |f| f.as_str()));
        self.add(l);
    }
}

/// Whether a sheet has a power symbol or a hidden supply pin of this name.
fn has_power(p: &Project, s: &Sheet, name: &str) -> bool {
    parts_of(p, s).any(|(q, y)| if y.power { power_name(q, y) == name } else { y.pins.iter().any(|i| i.hidden && i.kind == PinType::PowerIn && i.name.trim() == name) })
}

fn io(d: PortDir) -> i64 {
    match d {
        PortDir::Passive => 0,
        PortDir::Out => 1,
        PortDir::In => 2,
        PortDir::Bidir => 3,
    }
}

fn parts_of<'a>(p: &'a Project, s: &'a Sheet) -> impl Iterator<Item = (&'a Part, &'a Symbol)> {
    s.parts.iter().filter_map(|q| Some((q, p.symbols.get(&q.symbol)?)))
}

fn power_name(part: &Part, y: &Symbol) -> String {
    let v = part.value.trim();
    if v.is_empty() { y.name.trim().to_string() } else { v.to_string() }
}

/// The size of a font in points for the height of its letters.
fn points(size: f64) -> i64 {
    ((size / 0.8).round() as i64).clamp(2, 200)
}

/// A direction in the symbol as Altium's quarter on the sheet: 0 right, 1 up, 2 left, 3 down.
fn direction(part: &Part, d: PinDir) -> i64 {
    let (x, y) = match d {
        PinDir::Right => (1.0, 0.0),
        PinDir::Left => (-1.0, 0.0),
        PinDir::Up => (0.0, -1.0),
        PinDir::Down => (0.0, 1.0),
    };
    let o = Part { x: 0.0, y: 0.0, ..part.clone() }.transform(x, y);
    match o {
        (x, _) if x > 0.5 => 0,
        (x, _) if x < -0.5 => 2,
        (_, y) if y < 0.0 => 1,
        _ => 3,
    }
}


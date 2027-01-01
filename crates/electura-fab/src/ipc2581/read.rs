//! Reads IPC-2581 files, revisions B and C: what is on the layers, the holes, the outline and the parts.
//!
//! The check on the writer, and on files of other programs: it uses nothing of the writer but the way
//! XML is read, and what it does not understand is a note, never a guess.

use std::collections::{BTreeMap, HashMap};

use electura_core::xml::{parse, Element};
use serde::Serialize;

use crate::read::{spin, sweep, Form, Image, Item};

type P = [f64; 2];

/// A component of the board with what the parts list says about it.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    #[serde(rename = "ref")]
    pub reference: String,
    pub value: String,
    /// The number the parts list orders it by.
    pub number: String,
    pub package: String,
    /// Where the machine picks it up, and the origin of its package.
    pub at: P,
    pub origin: P,
    /// Counter-clockwise, seen from the side the part is on.
    pub rotation: f64,
    pub bottom: bool,
    pub mounting: String,
    /// `false` when the file says that the part is not to be fitted.
    pub fitted: bool,
    /// Other facts of the parts list, such as the manufacturer.
    pub facts: Vec<(String, String)>,
    /// The pins of the package at their places on the board.
    #[serde(skip)]
    pub pins: Vec<(String, P)>,
}

/// A layer of the stack, in millimetres.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Level {
    pub name: String,
    pub function: String,
    pub thickness: f64,
}

/// What a file says.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Reading {
    pub revision: String,
    /// Every layer with something on it, holes and outline among them, under its name. Their attributes
    /// are those the same layer has as a Gerber or drill file.
    pub layers: Vec<(String, Image)>,
    pub parts: Vec<Part>,
    pub stack: Vec<Level>,
    /// Pins by net: component and pin.
    #[serde(skip)]
    pub nets: BTreeMap<String, Vec<(String, String)>>,
}

/// Whether a file starts like one of this kind.
pub fn is_ipc2581(text: &str) -> bool {
    let start: String = text.chars().take(2000).collect();
    start.contains("<IPC-2581")
}

fn units(e: &Element) -> Result<f64, String> {
    match e.get("units") {
        "MILLIMETER" => Ok(1.0),
        "INCH" => Ok(25.4),
        "MICRON" => Ok(0.001),
        other => Err(format!("the unit '{other}' is not known")),
    }
}

fn number(e: &Element, name: &str) -> Result<f64, String> {
    e.num(name).ok_or_else(|| format!("'{}' has no number '{name}'", e.name))
}

fn point(e: &Element, x: &str, y: &str, unit: f64) -> Result<P, String> {
    Ok([number(e, x)? * unit, number(e, y)? * unit])
}

/// Turned first, then mirrored, then moved.
#[derive(Clone, Copy, Default)]
struct Place {
    turn: f64,
    mirror: bool,
    to: P,
}

impl Place {
    fn of(e: &Element, unit: f64, notes: &mut Vec<String>) -> Result<Place, String> {
        let to = e.child("Location").map_or(Ok([0.0, 0.0]), |l| point(l, "x", "y", unit))?;
        let Some(x) = e.child("Xform") else { return Ok(Place { to, ..Default::default() }) };
        if x.n("xOffset") != 0.0 || x.n("yOffset") != 0.0 || x.num("scale").is_some_and(|s| s != 1.0) {
            notes.push("Something is moved or scaled in a way this reader does not know.".into());
        }
        Ok(Place { turn: x.n("rotation"), mirror: x.get("mirror") == "true", to })
    }

    fn point(&self, p: P) -> P {
        let p = if self.turn == 0.0 { p } else { spin(p, self.turn) };
        [if self.mirror { -p[0] } else { p[0] } + self.to[0], p[1] + self.to[1]]
    }

    fn form(&self, f: &Form) -> Form {
        match f {
            Form::Dot { x, y, r } => {
                let [x, y] = self.point([*x, *y]);
                Form::Dot { x, y, r: *r }
            }
            Form::Line { a, b, r } => Form::Line { a: self.point(*a), b: self.point(*b), r: *r },
            Form::Area { pts } => Form::Area { pts: pts.iter().map(|p| self.point(*p)).collect() },
        }
    }
}

/// The points of an outline or line: `PolyBegin` and the steps after it.
fn points(e: &Element, unit: f64) -> Result<Vec<P>, String> {
    let begin = e.child("PolyBegin").ok_or_else(|| format!("'{}' has no beginning", e.name))?;
    let mut out = vec![point(begin, "x", "y", unit)?];
    for step in &e.children {
        let from = out[out.len() - 1];
        match step.name.as_str() {
            "PolyStepSegment" => out.push(point(step, "x", "y", unit)?),
            "PolyStepCurve" => {
                let (to, centre) = (point(step, "x", "y", unit)?, point(step, "centerX", "centerY", unit)?);
                out.extend(sweep(from, to, centre, step.get("clockwise") == "true"));
            }
            _ => {}
        }
    }
    Ok(out)
}

/// Lines from point to point.
fn stroke(pts: &[P], width: f64) -> Vec<Form> {
    if let [p] = pts {
        return vec![Form::Dot { x: p[0], y: p[1], r: width / 2.0 }];
    }
    pts.windows(2).map(|w| Form::Line { a: w[0], b: w[1], r: width / 2.0 }).collect()
}

/// A rectangle around zero whose corners are round where `round` says so: upper right, upper left,
/// lower left, lower right.
fn rectangle(w: f64, h: f64, r: f64, round: [bool; 4]) -> Vec<P> {
    let (x, y) = (w / 2.0, h / 2.0);
    let r = r.min(x).min(y);
    let mut out = Vec::new();
    for (round, [i, j]) in round.into_iter().zip([[1.0, 1.0], [-1.0, 1.0], [-1.0, -1.0], [1.0, -1.0]]) {
        if !round || r <= 0.0 {
            out.push([i * x, j * y]);
            continue;
        }
        let c = [i * (x - r), j * (y - r)];
        // Counter-clockwise from one side to the next.
        let (a, b) = if i * j > 0.0 { ([c[0] + i * r, c[1]], [c[0], c[1] + j * r]) } else { ([c[0], c[1] + j * r], [c[0] + i * r, c[1]]) };
        out.push(a);
        out.extend(sweep(a, b, c, false));
    }
    out
}

struct Lists {
    shapes: HashMap<String, Vec<Form>>,
    pens: HashMap<String, f64>,
    notes: Vec<String>,
}

impl Lists {
    /// The width of the line a shape is drawn with, when it has one.
    fn pen(&self, e: &Element, unit: f64) -> Option<f64> {
        let own = e.child("LineDesc").and_then(|l| l.num("lineWidth")).map(|w| w * unit);
        own.or_else(|| e.child("LineDescRef").and_then(|r| self.pens.get(r.get("id"))).copied())
    }

    /// An outline as it is filled or drawn.
    fn closed(&self, e: &Element, mut pts: Vec<P>, unit: f64) -> Vec<Form> {
        let pen = self.pen(e, unit).filter(|w| *w > 0.0);
        let hollow = e.child("FillDesc").is_some_and(|f| f.get("fillProperty") == "HOLLOW");
        let mut out = Vec::new();
        if pts.len() > 1 && pts.first() == pts.last() {
            pts.pop();
        }
        if let Some(w) = pen.or(hollow.then_some(0.0)) {
            let mut around = pts.clone();
            around.extend(pts.first());
            out = stroke(&around, w);
        }
        if !hollow && pts.len() >= 3 {
            out.push(Form::Area { pts });
        }
        out
    }

    /// The forms of a shape. What is no shape gives none.
    fn shape(&mut self, e: &Element, unit: f64) -> Result<Vec<Form>, String> {
        let mm = |name: &str| number(e, name).map(|v| v * unit);
        Ok(match e.name.as_str() {
            "StandardPrimitiveRef" | "UserPrimitiveRef" => {
                let id = e.get("id");
                self.shapes.get(id).cloned().ok_or_else(|| format!("the shape '{id}' is not in the file"))?
            }
            "Circle" => {
                let r = mm("diameter")? / 2.0;
                let hollow = e.child("FillDesc").is_some_and(|f| f.get("fillProperty") == "HOLLOW");
                if hollow { self.closed(e, sweep([r, 0.0], [r, 0.0], [0.0, 0.0], false), unit) } else { vec![Form::Dot { x: 0.0, y: 0.0, r: r + self.pen(e, unit).unwrap_or(0.0) / 2.0 }] }
            }
            "RectCenter" => self.closed(e, rectangle(mm("width")?, mm("height")?, 0.0, [false; 4]), unit),
            "RectRound" => {
                let round = ["upperRight", "upperLeft", "lowerLeft", "lowerRight"].map(|c| e.get(c) != "false");
                self.closed(e, rectangle(mm("width")?, mm("height")?, mm("radius")?, round), unit)
            }
            "Oval" => {
                let (w, h) = (mm("width")?, mm("height")?);
                let half = [(w - h).max(0.0) / 2.0, (h - w).max(0.0) / 2.0];
                vec![Form::Line { a: [-half[0], -half[1]], b: half, r: w.min(h) / 2.0 }]
            }
            "Contour" => {
                let Some(polygon) = e.child("Polygon") else { return Err("an area without an outline".into()) };
                let mut out = self.closed(polygon, points(polygon, unit)?, unit);
                // Each hole is reached from the first corner and back on the same way, which leaves no
                // trace when crossings are counted.
                if let Some(Form::Area { pts }) = out.last_mut() {
                    let start = pts[0];
                    for hole in e.all("Cutout") {
                        let hole = points(hole, unit)?;
                        pts.push(start);
                        pts.extend(&hole);
                        pts.extend(hole.first().filter(|f| hole.last() != Some(f)));
                    }
                }
                out
            }
            "Polyline" => stroke(&points(e, unit)?, self.pen(e, unit).unwrap_or(0.0)),
            "Line" => stroke(&[point(e, "startX", "startY", unit)?, point(e, "endX", "endY", unit)?], self.pen(e, unit).unwrap_or(0.0)),
            "Arc" => {
                let (a, b, c) = (point(e, "startX", "startY", unit)?, point(e, "endX", "endY", unit)?, point(e, "centerX", "centerY", unit)?);
                let mut pts = vec![a];
                pts.extend(sweep(a, b, c, e.get("clockwise") == "true"));
                stroke(&pts, self.pen(e, unit).unwrap_or(0.0))
            }
            "UserSpecial" => {
                let mut out = Vec::new();
                for c in &e.children {
                    out.extend(self.shape(c, unit)?);
                }
                out
            }
            "Location" | "Xform" | "PinRef" | "NonstandardAttribute" | "LineDesc" | "LineDescRef" | "FillDesc" | "FillDescRef" => Vec::new(),
            other => {
                self.notes.push(format!("A shape of the kind '{other}' was left out."));
                Vec::new()
            }
        })
    }
}

/// The function of a layer in the words of Gerber, with the number of a copper layer.
fn function(layer: &Element, copper: &[&str]) -> Vec<String> {
    let name = layer.get("name");
    let side = match layer.get("side") {
        "TOP" => "Top",
        "BOTTOM" => "Bot",
        _ => "",
    };
    let words = match layer.get("layerFunction") {
        "SOLDERMASK" => vec!["Soldermask", side],
        "SILKSCREEN" | "LEGEND" => vec!["Legend", side],
        "SOLDERPASTE" | "PASTEMASK" => vec!["Paste", side],
        _ => match copper.iter().position(|c| *c == name) {
            Some(i) => return vec!["Copper".into(), format!("L{}", i + 1), if i == 0 { "Top" } else if i + 1 == copper.len() { "Bot" } else { "Inr" }.into()],
            None => vec!["Other", name],
        },
    };
    words.into_iter().map(String::from).collect()
}

fn image(format: &'static str, function: Vec<String>) -> Image {
    Image { format, attributes: BTreeMap::from([("FileFunction".to_string(), function)]), ..Default::default() }
}

pub fn read(text: &str) -> Result<Reading, String> {
    let root = parse(text)?;
    if root.name != "IPC-2581" {
        return Err("this is not an IPC-2581 file".into());
    }
    let mut out = Reading { revision: root.get("revision").to_string(), ..Default::default() };
    let content = root.child("Content").ok_or("the file has no list of contents")?;
    let mut lists = Lists { shapes: HashMap::new(), pens: HashMap::new(), notes: vec![] };
    for list in content.all("DictionaryLineDesc") {
        let unit = units(list)?;
        for entry in list.all("EntryLineDesc") {
            let width = entry.child("LineDesc").map_or(0.0, |l| l.n("lineWidth"));
            lists.pens.insert(entry.get("id").into(), width * unit);
        }
    }
    for (list, entry) in [("DictionaryStandard", "EntryStandard"), ("DictionaryUser", "EntryUser")] {
        for list in content.all(list) {
            let unit = units(list)?;
            for e in list.all(entry) {
                let mut forms = Vec::new();
                for c in &e.children {
                    forms.extend(lists.shape(c, unit)?);
                }
                lists.shapes.insert(e.get("id").into(), forms);
            }
        }
    }

    let ecad = root.child("Ecad").ok_or("the file has no board")?;
    let unit = units(ecad.child("CadHeader").ok_or("the file does not say its unit")?)?;
    let cad = ecad.child("CadData").ok_or("the file has no board")?;
    let layers: HashMap<&str, &Element> = cad.all("Layer").map(|l| (l.get("name"), l)).collect();
    let conducts = |name: &str| layers.get(name).is_some_and(|l| matches!(l.get("layerFunction"), "CONDUCTOR" | "SIGNAL" | "PLANE" | "MIXED" | "CONDFOIL" | "CONDFILM"));
    for row in cad.items("Stackup", "StackupGroup").flat_map(|g| g.all("StackupLayer")) {
        let name = row.get("layerOrGroupRef");
        let function = layers.get(name).map_or("", |l| l.get("layerFunction"));
        out.stack.push(Level { name: name.into(), function: function.into(), thickness: row.n("thickness") * unit });
    }
    // Copper counts from the top: as the stack has it, or else the list of layers.
    let mut copper: Vec<&str> = cad.items("Stackup", "StackupGroup").flat_map(|g| g.all("StackupLayer")).map(|r| r.get("layerOrGroupRef")).filter(|n| conducts(n)).collect();
    if copper.is_empty() {
        copper = cad.all("Layer").map(|l| l.get("name")).filter(|n| conducts(n)).collect();
    }
    let mut steps = cad.all("Step");
    let step = steps.next().ok_or("the file has no board")?;
    if steps.next().is_some() {
        lists.notes.push("The file has several boards or panels; the first one is shown.".into());
    }

    if let Some(profile) = step.child("Profile") {
        let mut edge = image("ipc2581", vec!["Profile".into(), "NP".into()]);
        for ring in profile.children.iter().filter(|c| matches!(c.name.as_str(), "Polygon" | "Cutout")) {
            edge.lines += 1;
            let mut pts = points(ring, unit)?;
            if pts.first() != pts.last() {
                pts.push(pts[0]);
            }
            edge.items.extend(stroke(&pts, 0.1).into_iter().map(|form| Item { form, clear: false }));
        }
        out.layers.push(("Profile".into(), edge));
    }

    for features in step.all("LayerFeature") {
        let name = features.get("layerRef");
        let layer = *layers.get(name).ok_or_else(|| format!("the layer '{name}' is not in the file"))?;
        let mut sheet = image("ipc2581", function(layer, &copper));
        // Holes with plating and without.
        let mut holes: [(Image, BTreeMap<i64, usize>); 2] = ["Plated", "NonPlated"].map(|plated| {
            let end = |which: &str, other: usize| layer.child("Span").and_then(|s| copper.iter().position(|c| *c == s.get(which))).map_or(other, |i| i + 1).to_string();
            (image("ipc2581", vec![plated.into(), end("fromLayer", 1), end("toLayer", copper.len())]), BTreeMap::new())
        });
        for set in features.all("Set") {
            let clear = set.get("polarity") == "NEGATIVE";
            for e in &set.children {
                match e.name.as_str() {
                    "Pad" | "Features" | "Fiducial" => {
                        let place = Place::of(e, unit, &mut lists.notes)?;
                        for c in &e.children {
                            let forms = lists.shape(c, unit)?;
                            match (c.name.as_str(), &forms[..]) {
                                (_, []) => {}
                                ("StandardPrimitiveRef" | "UserPrimitiveRef", _) => sheet.flashes += 1,
                                _ => {
                                    let areas = forms.iter().filter(|f| matches!(f, Form::Area { .. })).count();
                                    sheet.areas += areas;
                                    sheet.lines += forms.len() - areas;
                                }
                            }
                            sheet.items.extend(forms.iter().map(|f| Item { form: place.form(f), clear }));
                        }
                        for pin in e.all("PinRef").filter(|_| e.name == "Pad" && conducts(name)) {
                            let pin = (pin.get("componentRef").to_string(), pin.get("pin").to_string());
                            let all = out.nets.entry(set.get("net").to_string()).or_default();
                            if !all.contains(&pin) {
                                all.push(pin);
                            }
                        }
                    }
                    "Hole" | "SlotCavity" => {
                        let bare = e.get("platingStatus") == "NONPLATED";
                        let (image, tools) = &mut holes[usize::from(bare)];
                        let forms = if e.name == "Hole" {
                            let [x, y] = point(e, "x", "y", unit)?;
                            image.flashes += 1;
                            vec![Form::Dot { x, y, r: number(e, "diameter")? * unit / 2.0 }]
                        } else {
                            let place = Place::of(e, unit, &mut lists.notes)?;
                            image.lines += 1;
                            let mut forms = Vec::new();
                            for c in &e.children {
                                forms.extend(lists.shape(c, unit)?.iter().map(|f| place.form(f)));
                            }
                            forms
                        };
                        for form in forms {
                            if let Form::Dot { r, .. } | Form::Line { r, .. } = form {
                                *tools.entry((r * 2e6).round() as i64).or_default() += 1;
                            }
                            image.items.push(Item { form, clear: false });
                        }
                    }
                    "NonstandardAttribute" | "ColorRef" | "SpecRef" => {}
                    other => lists.notes.push(format!("'{other}' on the layer '{name}' was left out.")),
                }
            }
        }
        for (i, (mut image, tools)) in holes.into_iter().enumerate() {
            if image.items.is_empty() {
                continue;
            }
            image.tools = tools.into_iter().map(|(d, n)| (d as f64 / 1e6, n)).collect();
            out.layers.push((if i == 1 { format!("{name}, unplated") } else { name.to_string() }, image));
        }
        if !sheet.items.is_empty() {
            out.layers.push((name.to_string(), sheet));
        }
    }

    parts(&root, step, unit, &mut lists, &mut out)?;
    let notes = std::mem::take(&mut lists.notes);
    out.layers = out.layers.into_iter().map(|(n, i)| (n, i.finish())).collect();
    if let Some((_, first)) = out.layers.first_mut() {
        first.notes.extend(notes);
        first.notes.sort();
        first.notes.dedup();
    }
    Ok(out)
}

/// The components with what the parts list knows of them, and where they lie as layers of their own.
fn parts(root: &Element, step: &Element, unit: f64, lists: &mut Lists, out: &mut Reading) -> Result<(), String> {
    let mut listed: HashMap<&str, (&Element, bool)> = HashMap::new();
    for item in root.items("Bom", "BomItem") {
        for r in item.all("RefDes") {
            listed.insert(r.get("name"), (item, r.get("populate") != "false"));
        }
    }
    let packages: HashMap<&str, &Element> = step.all("Package").map(|p| (p.get("name"), p)).collect();
    // By side, fitted or not.
    let mut sheets: [Image; 4] = [("Parts", "Top"), ("Parts", "Bot"), ("NotFitted", "Top"), ("NotFitted", "Bot")].map(|(kind, side)| image("ipc2581", vec![kind.into(), side.into()]));
    for c in step.all("Component") {
        let reference = c.get("refDes");
        let place = Place::of(c, unit, &mut lists.notes)?;
        let item = listed.get(reference);
        let facts: Vec<(String, String)> = item
            .into_iter()
            .flat_map(|(item, _)| item.items("Characteristics", "Textual"))
            .map(|t| (t.get("textualCharacteristicName").to_string(), t.get("textualCharacteristicValue").to_string()))
            .collect();
        let mut part = Part {
            reference: reference.into(),
            value: facts.iter().find(|f| f.0 == "Value").map_or(String::new(), |f| f.1.clone()),
            number: c.get("part").into(),
            package: c.get("packageRef").into(),
            at: place.to,
            origin: place.to,
            rotation: place.turn,
            bottom: place.mirror,
            mounting: c.get("mountType").into(),
            fitted: item.is_none_or(|i| i.1),
            facts,
            pins: vec![],
        };
        if let Some(package) = packages.get(c.get("packageRef")) {
            if let Some(p) = package.child("PickupPoint") {
                part.at = place.point(point(p, "x", "y", unit)?);
            }
            for pin in package.all("Pin") {
                let at = pin.child("Location").map_or(Ok([0.0, 0.0]), |l| point(l, "x", "y", unit))?;
                part.pins.push((pin.get("number").into(), place.point(at)));
            }
            let sheet = &mut sheets[usize::from(part.bottom) + if part.fitted { 0 } else { 2 }];
            if let Some(polygon) = package.child("Outline").and_then(|o| o.child("Polygon")) {
                let mut pts: Vec<P> = points(polygon, unit)?.into_iter().map(|p| place.point(p)).collect();
                if pts.first() != pts.last() {
                    pts.push(pts[0]);
                }
                let mut forms = stroke(&pts, 0.1);
                // A cross through what is not fitted.
                if let (false, [a, b, c, d, _]) = (part.fitted, &pts[..]) {
                    forms.extend([Form::Line { a: *a, b: *c, r: 0.05 }, Form::Line { a: *b, b: *d, r: 0.05 }]);
                }
                sheet.lines += 1;
                sheet.items.extend(forms.into_iter().map(|form| Item { form, clear: false }));
            }
        }
        out.parts.push(part);
    }
    for sheet in sheets.into_iter().filter(|s| !s.items.is_empty()) {
        let name = sheet.attributes["FileFunction"].join(" ");
        out.layers.push((name, sheet));
    }
    Ok(())
}

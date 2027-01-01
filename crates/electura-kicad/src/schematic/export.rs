//! Electura project → KiCad schematic files (KiCad 8 format).

use super::{drawing, flip_rotation, orientation_to_kicad, strictly_inside, EPS, SCHEMATIC_VERSION};
use crate::project::{custom_rules, project_file};
use crate::symbols::{is_reserved_field, pin_vector, sanitize_name, style_of, symbol_bbox, symbol_node, TEXT_MM};
use crate::text::name_to_kicad;
use crate::util::{atom, effects, kicad_field_name, node, num, nums, string, stroke, units_to_mm, uuid_from, yes_no};
use crate::variants::{variant_nodes, variants, Variant, SYMBOL};
use electura_core::sexpr::{self, Sexpr};
use electura_core::{path_key, Block, Id, Label, LabelKind, Part, PortDir, Project, Sheet, Side, Symbol, Wire, MM_PER_UNIT};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Deepest sheet nesting exported.
const MAX_DEPTH: usize = 32;
/// Paper sizes KiCad knows, landscape, in millimetres.
const PAPERS: [(&str, f64, f64); 5] =
    [("A4", 297.0, 210.0), ("A3", 420.0, 297.0), ("A2", 594.0, 420.0), ("A1", 841.0, 594.0), ("A0", 1189.0, 841.0)];
/// Free space kept around the drawing when it has to be moved onto the page, in millimetres.
const PAGE_MARGIN_MM: f64 = 25.4;
/// Free space at the edge of the page that a drawing which stays where it is leaves, in millimetres.
const PAGE_EDGE_MM: f64 = 5.0;
/// Estimated width of one character of KiCad's default font, relative to the text height.
const CHAR_WIDTH: f64 = 0.9;

/// Export a project to KiCad.
///
/// Returns `(file name, text)` pairs: `<name>.kicad_sch` for the root sheet (first), one
/// `.kicad_sch` file per other sheet that is reachable from the root, and `<name>.kicad_pro` (last)
/// with the design rules and net classes of the board; rules KiCad has no field for are in
/// `<name>.kicad_dru` before it. The files belong in one folder.
///
/// The output is deterministic: the same project always gives the same text. Sheets that no
/// block refers to are not exported. Drawings that lie outside the page (Electura's canvas is
/// unbounded) are moved onto it, sheet by sheet. Configurations become KiCad's variants, which make
/// the files need KiCad 10; the others KiCad 8 opens as well.
pub fn export_schematic(project: &Project) -> Result<Vec<(String, String)>, String> {
    let project = super::flag::to_kicad(project);
    let plan = Plan::new(&project)?;
    let mut files = Vec::with_capacity(plan.sheets.len() + 1);
    for sheet in &plan.sheets {
        files.push((format!("{}.kicad_sch", plan.file_stem[sheet.id.as_str()]), sheet_text(&plan, sheet)));
    }
    files.extend(custom_rules(&project).map(|text| (format!("{}.kicad_dru", plan.project_name), text)));
    files.push((format!("{}.kicad_pro", plan.project_name), project_file(&project, &plan.project_name, sheet_list(&plan))));
    Ok(files)
}

// ---------------------------------------------------------------------------------------------
// Planning: hierarchy, names and references
// ---------------------------------------------------------------------------------------------

/// One place where a sheet appears in the hierarchy.
struct Instance {
    /// Electura instance key (`/`, `/b1/b4`).
    key: String,
    /// KiCad instance path: `/<root uuid>/<sheet symbol uuid>/…`.
    kicad_path: String,
    page: usize,
}

struct Plan<'a> {
    project: &'a Project,
    /// File-system safe project name.
    project_name: String,
    root_uuid: String,
    /// Sheets reachable from the root, root first.
    sheets: Vec<&'a Sheet>,
    file_stem: HashMap<&'a str, String>,
    instances: HashMap<&'a str, Vec<Instance>>,
    /// Electura symbol id → (KiCad `Lib:Name`, unit sub-symbol prefix). An alternate body style
    /// is part of the symbol it belongs to, see [`Plan::style`].
    lib_ids: BTreeMap<&'a str, (String, String)>,
    /// (instance key, part id) → reference of power symbols, which Electura does not annotate.
    power_refs: HashMap<(String, &'a str), String>,
    variants: Vec<Variant>,
}

impl<'a> Plan<'a> {
    fn new(project: &'a Project) -> Result<Plan<'a>, String> {
        let root = project.sheet(&project.root).ok_or_else(|| format!("the project has no root sheet '{}'", project.root))?;
        let project_name = file_safe(&project.name, "project");
        let mut plan = Plan {
            project,
            root_uuid: uuid_from(&format!("{}|sheet|{}", project.name, root.id)),
            project_name,
            sheets: Vec::new(),
            file_stem: HashMap::new(),
            instances: HashMap::new(),
            lib_ids: BTreeMap::new(),
            power_refs: HashMap::new(),
            variants: variants(project),
        };
        let root_path = format!("/{}", plan.root_uuid);
        let mut page = 0;
        plan.visit(root, Vec::new(), root_path, &mut Vec::new(), &mut page)?;

        // File names: the root takes the project name, the others their sheet name.
        let mut used: BTreeSet<String> = BTreeSet::new();
        for (i, sheet) in plan.sheets.iter().enumerate() {
            let base = if i == 0 { plan.project_name.clone() } else { file_safe(&sheet.name, "sheet") };
            let mut stem = base.clone();
            let mut n = 2;
            while !used.insert(stem.to_lowercase()) {
                stem = format!("{base}_{n}");
                n += 1;
            }
            plan.file_stem.insert(sheet.id.as_str(), stem);
        }

        // KiCad library ids of the symbols.
        let mut used: BTreeSet<String> = BTreeSet::new();
        let own: Vec<&String> = project.symbols.keys().filter(|id| plan.style(id).is_none()).collect();
        for id in own {
            let (lib, name) = split_symbol_id(id);
            let mut item = name.clone();
            let mut n = 2;
            while !used.insert(format!("{lib}:{item}")) {
                item = format!("{name}_{n}");
                n += 1;
            }
            plan.lib_ids.insert(id.as_str(), (format!("{lib}:{item}"), item));
        }

        plan.number_power_symbols();
        Ok(plan)
    }

    fn visit(
        &mut self,
        sheet: &'a Sheet,
        blocks: Vec<Id>,
        kicad_path: String,
        stack: &mut Vec<&'a str>,
        page: &mut usize,
    ) -> Result<(), String> {
        if stack.contains(&sheet.id.as_str()) {
            return Err(format!("sheet '{}' contains itself", sheet.name));
        }
        if stack.len() >= MAX_DEPTH {
            return Err(format!("sheets are nested more than {MAX_DEPTH} levels deep"));
        }
        *page += 1;
        if !self.instances.contains_key(sheet.id.as_str()) {
            self.sheets.push(sheet);
        }
        self.instances.entry(sheet.id.as_str()).or_default().push(Instance {
            key: path_key(&blocks),
            kicad_path: kicad_path.clone(),
            page: *page,
        });
        stack.push(sheet.id.as_str());
        for block in &sheet.blocks {
            let child = self
                .project
                .sheet(&block.sheet)
                .ok_or_else(|| format!("block '{}' on sheet '{}' shows sheet '{}', which does not exist", block.name, sheet.name, block.sheet))?;
            let mut child_blocks = blocks.clone();
            child_blocks.push(block.id.clone());
            let child_path = format!("{kicad_path}/{}", self.item_uuid(sheet, &block.id));
            self.visit(child, child_blocks, child_path, stack, page)?;
        }
        stack.pop();
        Ok(())
    }

    /// The symbol an alternate body style belongs to, and the number of the style.
    fn style<'b>(&self, symbol: &'b str) -> Option<(&'b str, u32)> {
        style_of(symbol, &|id| self.project.symbols.contains_key(id))
    }

    fn item_uuid(&self, sheet: &Sheet, item: &str) -> String {
        uuid_from(&format!("{}|{}|{}", self.project.name, sheet.id, item))
    }

    /// Reference designator of a part in one sheet instance.
    fn reference(&self, instance: &Instance, part: &'a Part) -> String {
        if let Some(r) = self.power_refs.get(&(instance.key.clone(), part.id.as_str())) {
            return r.clone();
        }
        let own = self.project.instance_refs.get(&instance.key).and_then(|m| m.get(&part.id)).unwrap_or(&part.reference);
        if own.trim().is_empty() {
            let prefix = self.project.symbols.get(&part.symbol).map_or("U", |s| s.prefix.as_str());
            format!("{prefix}?")
        } else {
            own.clone()
        }
    }

    /// KiCad wants every power symbol to carry a unique reference that starts with `#`.
    /// Electura leaves power symbols unannotated, so number them here: references that already
    /// are unique `#…` references (imported from KiCad) are kept.
    fn number_power_symbols(&mut self) {
        let mut taken: BTreeSet<String> = BTreeSet::new();
        let mut pending: Vec<(String, &'a str)> = Vec::new();
        for sheet in &self.sheets {
            for instance in &self.instances[sheet.id.as_str()] {
                for part in &sheet.parts {
                    if !self.project.symbols.get(&part.symbol).is_some_and(|s| s.power) {
                        continue;
                    }
                    let own = self.project.instance_refs.get(&instance.key).and_then(|m| m.get(&part.id)).unwrap_or(&part.reference);
                    let annotated = own.starts_with('#') && own.ends_with(|c: char| c.is_ascii_digit());
                    if annotated && taken.insert(own.clone()) {
                        self.power_refs.insert((instance.key.clone(), part.id.as_str()), own.clone());
                    } else {
                        pending.push((instance.key.clone(), part.id.as_str()));
                    }
                }
            }
        }
        let mut n = 0;
        for slot in pending {
            let reference = loop {
                n += 1;
                let candidate = format!("#PWR{n:02}");
                if taken.insert(candidate.clone()) {
                    break candidate;
                }
            };
            self.power_refs.insert(slot, reference);
        }
    }
}

/// A name that is safe as a file name on every platform.
pub(crate) fn file_safe(name: &str, fallback: &str) -> String {
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| if c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') { '_' } else { c })
        .collect();
    let cleaned = cleaned.trim_matches(|c| c == '.' || c == ' ').to_string();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned
    }
}

/// Split an Electura symbol id into a KiCad library nickname and symbol name:
/// `kicad:Device:R` → (`Device`, `R`), `builtin:R` → (`builtin`, `R`), `x` → (`electura`, `x`).
fn split_symbol_id(id: &str) -> (String, String) {
    let rest = id.strip_prefix("kicad:").unwrap_or(id);
    let (lib, name) = match rest.split_once(':') {
        Some((lib, name)) if !lib.is_empty() && !name.is_empty() => (lib, name),
        _ => ("electura", rest),
    };
    (sanitize_name(lib).replace('~', "_"), sanitize_name(name).replace('~', "_"))
}

// ---------------------------------------------------------------------------------------------
// One sheet
// ---------------------------------------------------------------------------------------------

/// Where the sheet's drawing lands on the KiCad page.
pub(super) struct Page {
    paper: Sexpr,
    /// Offset added to every coordinate, in schematic units.
    dx: f64,
    dy: f64,
}

impl Page {
    /// A page that leaves everything in its place.
    pub(super) fn as_it_is() -> Page {
        Page { paper: node("paper", Vec::new()), dx: 0.0, dy: 0.0 }
    }
    pub(super) fn x(&self, x: f64) -> f64 {
        units_to_mm(x + self.dx)
    }
    pub(super) fn y(&self, y: f64) -> f64 {
        units_to_mm(y + self.dy)
    }
    /// `(tag x y)` of a sheet point.
    fn point(&self, tag: &str, x: f64, y: f64) -> Sexpr {
        nums(tag, &[self.x(x), self.y(y)])
    }
    /// `(at x y angle)`
    fn at(&self, x: f64, y: f64, angle: i32) -> Sexpr {
        nums("at", &[self.x(x), self.y(y), f64::from(angle)])
    }
}

/// A part with its symbol and the sheet positions of its pins.
struct Placed<'a> {
    part: &'a Part,
    symbol: Option<&'a Symbol>,
}

impl Placed<'_> {
    fn pins(&self) -> impl Iterator<Item = &electura_core::Pin> + '_ {
        let unit = self.part.unit;
        self.symbol.into_iter().flat_map(move |s| s.pins.iter().filter(move |p| p.unit == 0 || p.unit == unit))
    }
}

fn sheet_text(plan: &Plan, sheet: &Sheet) -> String {
    let project = plan.project;
    let is_root = sheet.id == project.root;
    let instances = &plan.instances[sheet.id.as_str()];
    let placed: Vec<Placed> = sheet.parts.iter().map(|part| Placed { part, symbol: project.symbols.get(&part.symbol) }).collect();
    let page = layout_page(sheet, &placed);
    let uuid = |item: &str| plan.item_uuid(sheet, item);

    let mut items = vec![
        node("version", vec![atom(SCHEMATIC_VERSION)]),
        node("generator", vec![string("electura")]),
        node("generator_version", vec![string(env!("CARGO_PKG_VERSION"))]),
        node("uuid", vec![string(&if is_root { plan.root_uuid.clone() } else { uuid("sheet") })]),
        page.paper.clone(),
    ];
    if is_root {
        let meta = |key: &str| project.meta.get(key).map(String::as_str).unwrap_or("");
        let mut block = Vec::new();
        for (tag, key) in [("title", "title"), ("date", "date"), ("rev", "revision"), ("company", "company")] {
            if !meta(key).is_empty() {
                block.push(node(tag, vec![string(meta(key))]));
            }
        }
        if !block.is_empty() {
            items.push(node("title_block", block));
        }
    }

    // Library symbols used on this sheet, in id order.
    let used: BTreeSet<&str> = sheet.parts.iter().map(|p| plan.style(&p.symbol).map_or(p.symbol.as_str(), |(base, _)| base)).collect();
    let mut lib_symbols = Vec::new();
    for id in used {
        if let (Some(sym), Some((lib_id, base))) = (project.symbols.get(id), plan.lib_ids.get(id)) {
            let styles: Vec<(u32, &Symbol)> =
                project.symbols.values().filter_map(|s| plan.style(&s.id).filter(|(of, _)| *of == id).map(|(_, n)| (n, s))).collect();
            lib_symbols.push(symbol_node(sym, &styles, lib_id, base));
        }
    }
    items.push(node("lib_symbols", lib_symbols));

    for (i, (x, y)) in junctions(sheet, &placed).into_iter().enumerate() {
        items.push(node(
            "junction",
            vec![
                page.point("at", x, y),
                nums("diameter", &[0.0]),
                nums("color", &[0.0, 0.0, 0.0, 0.0]),
                node("uuid", vec![string(&uuid(&format!("junction{i}")))]),
            ],
        ));
    }
    for flag in &sheet.flags {
        items.push(node("no_connect", vec![page.point("at", flag.x, flag.y), node("uuid", vec![string(&uuid(&flag.id))])]));
    }
    for w in &sheet.wires {
        items.push(wire_node(sheet, w, &page, &uuid(&w.id)));
    }
    for t in &sheet.texts {
        items.push(drawing::text_to_kicad(t, &page, &uuid(&t.id)));
    }
    items.extend(sheet.drawings.iter().filter_map(|d| drawing::drawing_to_kicad(d, &page, &project.pictures, &uuid)));
    for l in &sheet.labels {
        items.push(label_node(l, &page, &uuid(&l.id)));
    }
    for p in &placed {
        items.push(part_node(plan, sheet, p, instances, &page));
    }
    for b in &sheet.blocks {
        items.push(block_node(plan, sheet, b, instances, &page));
    }
    if is_root {
        items.push(node("sheet_instances", vec![node("path", vec![string("/"), node("page", vec![string("1")])])]));
    }
    sexpr::to_string(&node("kicad_sch", items))
}

/// Pick the paper and, when the drawing does not lie on it, the offset that moves it there.
fn layout_page(sheet: &Sheet, placed: &[Placed]) -> Page {
    let mut b = (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut add = |x: f64, y: f64| b = (b.0.min(x), b.1.min(y), b.2.max(x), b.3.max(y));
    for w in &sheet.wires {
        add(w.x1, w.y1);
        add(w.x2, w.y2);
    }
    for p in placed {
        let (x0, y0, x1, y1) = part_bbox(p);
        add(x0, y0);
        add(x1, y1);
    }
    for l in &sheet.labels {
        add(l.x, l.y);
    }
    for t in &sheet.texts {
        add(t.x, t.y);
    }
    for f in &sheet.flags {
        add(f.x, f.y);
    }
    for k in &sheet.blocks {
        add(k.x, k.y);
        add(k.x + k.w, k.y + k.h);
    }
    // A frame or a logo often is at the very edge of the page, and is no reason to move everything.
    for d in &sheet.drawings {
        let [x0, y0, x1, y1] = d.bounds();
        let edge = PAGE_EDGE_MM / MM_PER_UNIT;
        add(x0 + edge, y0 + edge);
        add(x1 - edge, y1 - edge);
    }
    if b.0 > b.2 {
        return Page { paper: node("paper", vec![string("A4")]), dx: 0.0, dy: 0.0 };
    }
    let (x0, y0, x1, y1) = (units_to_mm(b.0), units_to_mm(b.1), units_to_mm(b.2), units_to_mm(b.3));
    // The drawing already lies on a standard page: keep every coordinate.
    for (name, w, h) in PAPERS {
        if x0 >= PAGE_EDGE_MM && y0 >= PAGE_EDGE_MM && x1 <= w - PAGE_EDGE_MM && y1 <= h - PAGE_EDGE_MM {
            return Page { paper: node("paper", vec![string(name)]), dx: 0.0, dy: 0.0 };
        }
    }
    // Otherwise move it to the top-left margin, by whole 100 mil grid steps.
    let snap = |mm: f64| (mm / 2.54).round() * 10.0;
    let (dx, dy) = (snap(PAGE_MARGIN_MM - x0), snap(PAGE_MARGIN_MM - y0));
    let (need_w, need_h) = (x1 - x0 + 2.0 * PAGE_MARGIN_MM, y1 - y0 + 2.0 * PAGE_MARGIN_MM);
    let paper = match PAPERS.iter().find(|(_, w, h)| need_w <= *w && need_h <= *h) {
        Some((name, _, _)) => node("paper", vec![string(name)]),
        None => node("paper", vec![string("User"), num(need_w.ceil()), num(need_h.ceil())]),
    };
    Page { paper, dx, dy }
}

/// Bounding box of a placed part in sheet coordinates.
fn part_bbox(p: &Placed) -> (f64, f64, f64, f64) {
    let Some(sym) = p.symbol else { return (p.part.x, p.part.y, p.part.x, p.part.y) };
    let (x0, y0, x1, y1) = symbol_bbox(sym, p.part.unit);
    let corners = [p.part.transform(x0, y0), p.part.transform(x1, y1)];
    (
        corners[0].0.min(corners[1].0),
        corners[0].1.min(corners[1].1),
        corners[0].0.max(corners[1].0),
        corners[0].1.max(corners[1].1),
    )
}

fn point_key(x: f64, y: f64) -> (i64, i64) {
    ((x * 100.0).round() as i64, (y * 100.0).round() as i64)
}

/// Points that need a KiCad junction dot.
///
/// KiCad only connects wires at shared end points and at junctions, and a pin only to a wire
/// *end* or a junction. Electura also connects a wire end or a pin that lies on the middle of a
/// wire, so those points get a junction; as in KiCad, so do points where three or more wire
/// ends (or two and a pin) meet. Wires that merely cross get none.
fn junctions(sheet: &Sheet, placed: &[Placed]) -> Vec<(f64, f64)> {
    let mut out: BTreeMap<(i64, i64), (f64, f64)> = BTreeMap::new();
    for bus in [false, true] {
        let wires: Vec<&Wire> = sheet.wires.iter().filter(|w| w.bus == bus).collect();
        // Candidate points with the number of wire ends and pins there.
        let mut spots: BTreeMap<(i64, i64), (f64, f64, usize, usize)> = BTreeMap::new();
        for w in &wires {
            for (x, y) in [(w.x1, w.y1), (w.x2, w.y2)] {
                spots.entry(point_key(x, y)).or_insert((x, y, 0, 0)).2 += 1;
            }
        }
        if !bus {
            let mut pin_at = |x: f64, y: f64| spots.entry(point_key(x, y)).or_insert((x, y, 0, 0)).3 += 1;
            for p in placed {
                for pin in p.pins() {
                    let (x, y) = p.part.transform(pin.x, pin.y);
                    pin_at(x, y);
                }
            }
            for b in &sheet.blocks {
                for pin in &b.pins {
                    let (x, y) = b.pin_point(pin);
                    pin_at(x, y);
                }
            }
        }
        for (key, (x, y, ends, pins)) in spots {
            let through = wires.iter().filter(|w| strictly_inside(x, y, w)).count();
            if ends + through >= 1 && ends + pins >= 1 && ends + pins + 2 * through >= 3 {
                out.insert(key, (x, y));
            }
        }
    }
    out.into_values().collect()
}

/// A wire, a bus, or — for a short diagonal wire that taps a bus — a KiCad bus entry.
fn wire_node(sheet: &Sheet, w: &Wire, page: &Page, uuid: &str) -> Sexpr {
    let (dx, dy) = (w.x2 - w.x1, w.y2 - w.y1);
    let on_bus = |x: f64, y: f64| sheet.wires.iter().any(|b| b.bus && on_wire(x, y, b));
    let diagonal = dx.abs() > 0.0 && (dx.abs() - dy.abs()).abs() < 0.01;
    if !w.bus && diagonal && (on_bus(w.x1, w.y1) != on_bus(w.x2, w.y2)) {
        return node(
            "bus_entry",
            vec![page.point("at", w.x1, w.y1), nums("size", &[units_to_mm(dx), units_to_mm(dy)]), stroke(0.0), node("uuid", vec![string(uuid)])],
        );
    }
    node(
        if w.bus { "bus" } else { "wire" },
        vec![
            node("pts", vec![page.point("xy", w.x1, w.y1), page.point("xy", w.x2, w.y2)]),
            stroke(0.0),
            node("uuid", vec![string(uuid)]),
        ],
    )
}

/// True when the point lies on the wire, ends included.
fn on_wire(x: f64, y: f64, w: &Wire) -> bool {
    let near = |px: f64, py: f64| (x - px).abs() < EPS && (y - py).abs() < EPS;
    near(w.x1, w.y1) || near(w.x2, w.y2) || strictly_inside(x, y, w)
}

fn label_node(l: &Label, page: &Page, uuid: &str) -> Sexpr {
    let angle = flip_rotation(l.rot);
    let text = name_to_kicad(&l.text);
    let shape = node(
        "shape",
        vec![atom(match l.dir {
            PortDir::In => "input",
            PortDir::Out => "output",
            PortDir::Bidir => "bidirectional",
            PortDir::Passive => "passive",
        })],
    );
    // KiCad justifies the text away from the connection point.
    let side = if matches!(angle, 180 | 270) { "right" } else { "left" };
    match l.kind {
        LabelKind::Local => node(
            "label",
            vec![string(&text), page.at(l.x, l.y, angle), effects(TEXT_MM, &[side, "bottom"], false), node("uuid", vec![string(uuid)])],
        ),
        LabelKind::Global => node(
            "global_label",
            vec![
                string(&text),
                shape,
                page.at(l.x, l.y, angle),
                effects(TEXT_MM, &[side], false),
                node("uuid", vec![string(uuid)]),
                node(
                    "property",
                    vec![string("Intersheetrefs"), string("${INTERSHEET_REFS}"), page.at(l.x, l.y, 0), effects(TEXT_MM, &[side], true)],
                ),
            ],
        ),
        LabelKind::Port => node(
            "hierarchical_label",
            vec![string(&text), shape, page.at(l.x, l.y, angle), effects(TEXT_MM, &[side], false), node("uuid", vec![string(uuid)])],
        ),
    }
}

/// `(property "name" "value" (at …) (effects …))` of a symbol or sheet field.
fn field(name: &str, value: &str, at: Sexpr, justify: &[&str], hide: bool) -> Sexpr {
    node("property", vec![string(name), string(value), at, effects(TEXT_MM, justify, hide)])
}

fn part_node(plan: &Plan, sheet: &Sheet, p: &Placed, instances: &[Instance], page: &Page) -> Sexpr {
    let part = p.part;
    let uuid = |item: &str| plan.item_uuid(sheet, &format!("{}|{item}", part.id));
    let (symbol, style) = plan.style(&part.symbol).unwrap_or((part.symbol.as_str(), 1));
    let lib_id = plan.lib_ids.get(symbol).map(|(id, _)| id.clone()).unwrap_or_else(|| {
        let (lib, name) = split_symbol_id(&part.symbol);
        format!("{lib}:{name}")
    });
    let is_power = p.symbol.is_some_and(|s| s.power);
    let (angle, mirror) = orientation_to_kicad(part.rot, part.mirror);
    let reference = instances.first().map(|i| plan.reference(i, part)).unwrap_or_else(|| part.reference.clone());
    let is_virtual = reference.starts_with('#');
    let value = if is_power { name_to_kicad(&part.value) } else { part.value.clone() };

    let mut items = vec![node("lib_id", vec![string(&lib_id)]), page.at(part.x, part.y, angle)];
    if let Some(axis) = mirror {
        items.push(node("mirror", vec![atom(axis)]));
    }
    items.push(nums("unit", &[f64::from(part.unit.max(1))]));
    if style > 1 {
        items.push(nums("convert", &[f64::from(style)]));
    }
    items.push(yes_no("exclude_from_sim", false));
    items.push(yes_no("in_bom", !is_virtual));
    items.push(yes_no("on_board", !is_virtual));
    items.push(yes_no("dnp", part.dnp));
    items.push(node("uuid", vec![string(&uuid("symbol"))]));

    // Visible fields: reference and value (for power symbols only the value, the net name).
    let mut visible: Vec<(&str, &str)> = Vec::new();
    if !is_virtual {
        visible.push(("Reference", &reference));
    }
    if !value.is_empty() {
        visible.push(("Value", &value));
    }
    let spots = field_positions(p, is_power, &visible);
    // KiCad turns field text with the symbol: write the angle that makes it read horizontally.
    let text_angle = if part.rot.rem_euclid(180) == 90 { 90 } else { 0 };
    let hidden_at = page.at(part.x, part.y, 0);
    let place = |name: &str| match visible.iter().position(|(n, _)| *n == name) {
        Some(i) => (nums("at", &[page.x(spots[i].0), page.y(spots[i].1), f64::from(text_angle)]), false),
        None => (hidden_at.clone(), true),
    };
    let (ref_at, ref_hidden) = place("Reference");
    items.push(field("Reference", &reference, ref_at, &[], ref_hidden));
    let (value_at, value_hidden) = place("Value");
    items.push(field("Value", &value, value_at, &[], value_hidden));
    let prop = |key: &str| part.props.get(key).map(String::as_str).unwrap_or("");
    // KiCad names a footprint `Library:Name`; ids of footprints taken from KiCad libraries carry
    // a `kicad:` prefix here, which the board export drops as well.
    let footprint = prop("footprint");
    let footprint = match footprint.strip_prefix("kicad:") {
        Some(rest) if rest.contains(':') => rest,
        _ => footprint,
    };
    items.push(field("Footprint", footprint, hidden_at.clone(), &[], true));
    for (name, value) in other_fields(part, p.symbol) {
        items.push(field(&name, &value, hidden_at.clone(), &[], true));
    }

    for (i, pin) in p.pins().enumerate() {
        items.push(node("pin", vec![string(&pin.number), node("uuid", vec![string(&uuid(&format!("pin{i}")))])]));
    }
    let paths: Vec<Sexpr> = instances
        .iter()
        .map(|inst| {
            let mut path = vec![
                string(&inst.kicad_path),
                node("reference", vec![string(&plan.reference(inst, part))]),
                nums("unit", &[f64::from(part.unit.max(1))]),
            ];
            path.extend(variant_nodes(plan.variants.iter(), &[format!("{}|{}", inst.key, part.id)], SYMBOL));
            node("path", path)
        })
        .collect();
    let mut project_node = vec![string(&plan.project_name)];
    project_node.extend(paths);
    items.push(node("instances", vec![node("project", project_node)]));
    node("symbol", items)
}

/// The fields of a part besides reference, value and footprint, under KiCad's names. The board has
/// them as well, or KiCad finds that the two differ.
pub(crate) fn other_fields(part: &Part, symbol: Option<&Symbol>) -> Vec<(String, String)> {
    let description = part.props.get("Description").or(symbol.map(|s| &s.description)).cloned().unwrap_or_default();
    let mut out = vec![("Datasheet".to_string(), part.props.get("datasheet").cloned().unwrap_or_default()), ("Description".to_string(), description)];
    let own = part.props.iter().filter(|(key, _)| !matches!(key.as_str(), "value" | "footprint" | "datasheet") && !is_reserved_field(key));
    out.extend(own.map(|(key, value)| (kicad_field_name(key), value.clone())));
    out
}

/// Where to put the visible fields of a part, in sheet coordinates (text centres): beside the
/// body on a side that has no pins, one line per field.
fn field_positions(p: &Placed, is_power: bool, visible: &[(&str, &str)]) -> Vec<(f64, f64)> {
    let (x0, y0, x1, y1) = part_bbox(p);
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let line = 10.0; // line pitch: 100 mil
    let gap = 5.0;
    let half_width = |text: &str| text.chars().count() as f64 * CHAR_WIDTH * 5.0 / 2.0;
    let n = visible.len() as f64;
    // Sides of the body that pins stick out of.
    let (mut left, mut right, mut top, mut bottom) = (false, false, false, false);
    let origin = p.part.transform(0.0, 0.0);
    for pin in p.pins() {
        let (vx, vy) = pin_vector(pin.dir);
        let tip = p.part.transform(vx, vy);
        // The body lies in direction (dx, dy) from the pin: the pin sticks out the other way.
        let (dx, dy) = (tip.0 - origin.0, tip.1 - origin.1);
        left |= dx > 0.5;
        right |= dx < -0.5;
        top |= dy > 0.5;
        bottom |= dy < -0.5;
    }
    #[derive(PartialEq)]
    enum Where {
        Right,
        Above,
        Below,
        Left,
    }
    let place = if is_power {
        // A power symbol's name goes on the far side of its body: below a ground, above a rail.
        if y1 - p.part.y > p.part.y - y0 {
            Where::Below
        } else {
            Where::Above
        }
    } else if !right && (top || bottom) {
        Where::Right
    } else if !top {
        Where::Above
    } else if !bottom {
        Where::Below
    } else if !left {
        Where::Left
    } else {
        Where::Above
    };
    visible
        .iter()
        .enumerate()
        .map(|(i, (_, text))| {
            let i = i as f64;
            match place {
                Where::Right => (x1 + gap + half_width(text), cy + (i - (n - 1.0) / 2.0) * line),
                Where::Left => (x0 - gap - half_width(text), cy + (i - (n - 1.0) / 2.0) * line),
                Where::Above => (cx, y0 - gap - (n - 1.0 - i) * line),
                Where::Below => (cx, y1 + gap + i * line),
            }
        })
        .collect()
}

fn block_node(plan: &Plan, sheet: &Sheet, b: &Block, parent_instances: &[Instance], page: &Page) -> Sexpr {
    let project = plan.project;
    let uuid = plan.item_uuid(sheet, &b.id);
    let child = project.sheet(&b.sheet);
    let file = child.and_then(|c| plan.file_stem.get(c.id.as_str())).map(|stem| format!("{stem}.kicad_sch")).unwrap_or_default();
    let mut items = vec![
        page.point("at", b.x, b.y),
        nums("size", &[units_to_mm(b.w), units_to_mm(b.h)]),
        yes_no("fields_autoplaced", true),
        node("stroke", vec![nums("width", &[0.1524]), node("type", vec![atom("solid")])]),
        node("fill", vec![nums("color", &[0.0, 0.0, 0.0, 0.0])]),
        node("uuid", vec![string(&uuid)]),
        field("Sheetname", &b.name, nums("at", &[page.x(b.x), page.y(b.y) - 0.7116, 0.0]), &["left", "bottom"], false),
        field("Sheetfile", &file, nums("at", &[page.x(b.x), page.y(b.y + b.h) + 0.5846, 0.0]), &["left", "top"], false),
    ];
    for (i, pin) in b.pins.iter().enumerate() {
        // The pin takes the direction of the port it stands for.
        let port = child.and_then(|c| c.labels.iter().find(|l| l.kind == LabelKind::Port && l.text.trim() == pin.name.trim()));
        let shape = match port.map(|l| l.dir) {
            Some(PortDir::In) => "input",
            Some(PortDir::Out) => "output",
            Some(PortDir::Bidir) => "bidirectional",
            _ => "passive",
        };
        let (x, y) = b.pin_point(pin);
        let (angle, justify) = match pin.side {
            Side::Left => (180, "left"),
            Side::Right => (0, "right"),
            Side::Top => (90, "right"),
            Side::Bottom => (270, "left"),
        };
        items.push(node(
            "pin",
            vec![
                string(&name_to_kicad(&pin.name)),
                atom(shape),
                page.at(x, y, angle),
                effects(TEXT_MM, &[justify], false),
                node("uuid", vec![string(&plan.item_uuid(sheet, &format!("{}|pin{i}", b.id)))]),
            ],
        ));
    }
    // One instance of the child per instance of this sheet, with the page number it got.
    let child_instances = child.and_then(|c| plan.instances.get(c.id.as_str()));
    let mut project_node = vec![string(&plan.project_name)];
    for parent in parent_instances {
        let child_path = format!("{}/{uuid}", parent.kicad_path);
        let page_no = child_instances.and_then(|list| list.iter().find(|i| i.kicad_path == child_path)).map_or(1, |i| i.page);
        project_node.push(node("path", vec![string(&parent.kicad_path), node("page", vec![string(&page_no.to_string())])]));
    }
    items.push(node("instances", vec![node("project", project_node)]));
    node("sheet", items)
}

// ---------------------------------------------------------------------------------------------
// Sheets of the project file
// ---------------------------------------------------------------------------------------------

/// The sheets of the project file: `[uuid, name]`, in the order of their pages.
fn sheet_list(plan: &Plan) -> Vec<serde_json::Value> {
    let mut sheets = Vec::new();
    for sheet in &plan.sheets {
        for inst in &plan.instances[sheet.id.as_str()] {
            let uuid = inst.kicad_path.rsplit('/').next().unwrap_or("");
            let name = if inst.key == "/" { "Root".to_string() } else { sheet.name.clone() };
            sheets.push((inst.page, serde_json::json!([uuid, name])));
        }
    }
    sheets.sort_by_key(|(page, _)| *page);
    sheets.into_iter().map(|(_, v)| v).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_symbol_ids() {
        assert_eq!(split_symbol_id("kicad:Device:R"), ("Device".to_string(), "R".to_string()));
        assert_eq!(split_symbol_id("builtin:R"), ("builtin".to_string(), "R".to_string()));
        assert_eq!(split_symbol_id("lcsc:C25804"), ("lcsc".to_string(), "C25804".to_string()));
        assert_eq!(split_symbol_id("loose"), ("electura".to_string(), "loose".to_string()));
        assert_eq!(split_symbol_id("kicad:Device:R~2"), ("Device".to_string(), "R_2".to_string()));
        assert_eq!(split_symbol_id("a:b:c d"), ("a".to_string(), "b_c_d".to_string()));
    }

    #[test]
    fn makes_file_names_safe() {
        assert_eq!(file_safe("Power supply", "x"), "Power supply");
        assert_eq!(file_safe("a/b:c", "x"), "a_b_c");
        assert_eq!(file_safe(" .. ", "x"), "x");
    }
}

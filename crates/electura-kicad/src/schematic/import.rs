//! KiCad schematic → Electura project.

use super::{drawing, flip_rotation, orientation_from_kicad, strictly_inside, EPS};
use crate::symbols::convert_with_styles;
use crate::text::name_from_kicad;
use crate::util::{is_blank, mm_to_units, prop_key, quadrant};
use crate::variants::{configuration, said, Further, Said, MARKS_AS_WRITTEN, SYMBOL};
use electura_core::netlist::netlist;
use electura_core::sexpr::{self, Sexpr};
use electura_core::{
    path_key, Block, BlockPin, Id, Label, LabelKind, NoConnect, Part, PortDir, Project, Sheet, Side, Symbol, Text, Wire,
};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Deepest sheet nesting followed; guards against schematics that include themselves.
const MAX_DEPTH: usize = 32;

/// The outcome of [`import_schematic`].
#[derive(Clone, Debug, PartialEq)]
pub struct ImportResult {
    pub project: Project,
    /// Human-readable notes about things that could not be imported faithfully.
    pub warnings: Vec<String>,
}

/// Import a KiCad schematic (KiCad 6 or newer).
///
/// `root_text` is the text of the root `.kicad_sch` file and `project_name` the name the
/// project gets. `read_file(relative_path)` returns the text of a sub-sheet file; the path is
/// the sheet's "Sheetfile" property resolved against the folder of the sheet that refers to it,
/// relative to the folder of the root file (`power.kicad_sch`, `sub/adc.kicad_sch`).
///
/// Every distinct file becomes one [`Sheet`], named after the file (the root sheet is `Main`);
/// every KiCad sheet symbol becomes a [`Block`] with the symbol's sheet name. A file used by
/// several sheet symbols becomes one sheet shown by several blocks, with the per-instance
/// reference designators in [`Project::instance_refs`]. Item ids are short and unique across
/// the project (`s1`, `p1`, `w1`, `l1`, `b1`, `n1` for no-connect flags, `t1` for texts,
/// `d1` for drawings). Constructs Electura has no counterpart for are reported in
/// [`ImportResult::warnings`] and skipped.
pub fn import_schematic(
    root_text: &str,
    project_name: &str,
    read_file: &dyn Fn(&str) -> Option<String>,
) -> Result<ImportResult, String> {
    let mut imp = Importer {
        read_file,
        project: Project::new(project_name),
        warnings: Vec::new(),
        counters: BTreeMap::new(),
        files: Vec::new(),
        by_path: HashMap::new(),
        legacy_refs: HashMap::new(),
        root_uuid: String::new(),
        old_marks: false,
    };
    imp.project.sheets.clear();
    let root = sexpr::parse(root_text).map_err(|e| format!("not a KiCad 6+ schematic: {e}"))?;
    if root.tag() != Some("kicad_sch") {
        return Err(format!("not a KiCad schematic (expected '(kicad_sch …', found '({} …')", root.tag().unwrap_or("?")));
    }
    imp.root_uuid = root.child_text("uuid").unwrap_or("").to_string();
    imp.read_title_block(&root);
    imp.read_legacy_instances(&root);
    let mut stack = Vec::new();
    let root_index = imp.load_sheet(&root, "", "Main", &mut stack)?;
    imp.project.root = imp.project.sheets[root_index].id.clone();
    imp.assign_references(root_index);
    super::flag::from_kicad(&mut imp.project);
    Ok(ImportResult { project: imp.project, warnings: imp.warnings })
}

/// What the importer remembers about one `.kicad_sch` file besides the [`Sheet`] it became.
struct FileData {
    parts: Vec<PartInstances>,
    /// `(sheet symbol uuid, block id, index of the child sheet)`.
    blocks: Vec<(String, Id, usize)>,
}

/// Reference designators of one symbol, per sheet instance.
struct PartInstances {
    uuid: String,
    /// `(KiCad instance path, reference)`.
    by_path: Vec<(String, String)>,
    /// What variants say about it, by the same path.
    variants: Vec<(String, Said)>,
    /// The symbol's own Reference property: used when no instance data matches.
    fallback: String,
}

struct Importer<'a> {
    read_file: &'a dyn Fn(&str) -> Option<String>,
    project: Project,
    warnings: Vec<String>,
    /// Next number per id prefix (`p`, `w`, `l` …).
    counters: BTreeMap<&'static str, u32>,
    /// Parallel to `project.sheets`.
    files: Vec<FileData>,
    /// Normalised file path → sheet index.
    by_path: HashMap<String, usize>,
    /// KiCad 6 `symbol_instances` of the root file: path (without root uuid) → reference.
    legacy_refs: HashMap<String, String>,
    root_uuid: String,
    /// The file being read says the opposite of what it means about the parts list, see [`said`].
    old_marks: bool,
}

impl Importer<'_> {
    fn next_id(&mut self, prefix: &'static str) -> Id {
        let n = self.counters.entry(prefix).or_insert(0);
        *n += 1;
        format!("{prefix}{n}")
    }

    fn warn(&mut self, message: String) {
        if !self.warnings.contains(&message) {
            self.warnings.push(message);
        }
    }

    fn read_title_block(&mut self, root: &Sexpr) {
        let Some(tb) = root.child("title_block") else { return };
        for (tag, key) in [("title", "title"), ("date", "date"), ("rev", "revision"), ("company", "company")] {
            if let Some(v) = tb.child_text(tag).filter(|v| !v.trim().is_empty()) {
                self.project.meta.insert(key.to_string(), v.to_string());
            }
        }
    }

    fn read_legacy_instances(&mut self, root: &Sexpr) {
        let Some(list) = root.child("symbol_instances") else { return };
        for p in list.children("path") {
            if let (Some(path), Some(reference)) = (p.arg_text(0), p.child_text("reference")) {
                self.legacy_refs.insert(path.to_string(), reference.to_string());
            }
        }
    }

    /// Convert one parsed schematic file into a sheet; returns its index in `project.sheets`.
    /// `path` is the file's normalised path relative to the root file (`""` for the root).
    fn load_sheet(&mut self, root: &Sexpr, path: &str, name: &str, stack: &mut Vec<String>) -> Result<usize, String> {
        let index = self.project.sheets.len();
        let sheet_id = self.next_id("s");
        self.project.sheets.push(Sheet::new(&sheet_id, name));
        self.files.push(FileData { parts: Vec::new(), blocks: Vec::new() });
        self.by_path.insert(path.to_string(), index);
        stack.push(path.to_string());

        let symbol_ids = self.import_lib_symbols(root);
        self.old_marks = root.child_f64("version").unwrap_or(0.0) < MARKS_AS_WRITTEN;
        let mut sheet = Sheet::new(&sheet_id, name);
        let mut data = FileData { parts: Vec::new(), blocks: Vec::new() };
        let mut junctions: Vec<(f64, f64)> = Vec::new();
        let mut skipped: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut refused: BTreeMap<(&'static str, String), usize> = BTreeMap::new();
        let (mut pictures, mut turned_tables) = (0, 0);
        let mut sub_sheets: Vec<&Sexpr> = Vec::new();

        for item in root.args() {
            let Some(tag) = item.tag() else { continue };
            match tag {
                "wire" | "bus" => {
                    let pts = points(item);
                    for pair in pts.windows(2) {
                        let id = self.next_id("w");
                        sheet.wires.push(Wire { id, x1: pair[0].0, y1: pair[0].1, x2: pair[1].0, y2: pair[1].1, bus: tag == "bus" });
                    }
                }
                "bus_entry" => {
                    // A bus entry is a short diagonal wire from the bus to a member wire.
                    if let (Some((x, y)), Some(size)) = (at(item), item.child("size")) {
                        let (dx, dy) = (mm_to_units(size.arg_f64(0).unwrap_or(0.0)), mm_to_units(size.arg_f64(1).unwrap_or(0.0)));
                        let id = self.next_id("w");
                        sheet.wires.push(Wire { id, x1: x, y1: y, x2: x + dx, y2: y + dy, bus: false });
                    }
                }
                "junction" => junctions.extend(at(item)),
                "no_connect" => {
                    if let Some((x, y)) = at(item) {
                        let id = self.next_id("n");
                        sheet.flags.push(NoConnect { id, x, y });
                    }
                }
                "label" | "global_label" | "hierarchical_label" => {
                    let (Some(text), Some((x, y))) = (item.arg_text(0), at(item)) else { continue };
                    let kind = match tag {
                        "label" => LabelKind::Local,
                        "global_label" => LabelKind::Global,
                        _ => LabelKind::Port,
                    };
                    let id = self.next_id("l");
                    sheet.labels.push(Label {
                        id,
                        x,
                        y,
                        rot: flip_rotation(angle(item)),
                        text: name_from_kicad(text),
                        kind,
                        dir: port_dir(item.child_text("shape")),
                    });
                }
                "text" => {
                    let Some(text) = drawing::text_from_kicad(item) else { continue };
                    sheet.texts.push(Text { id: self.next_id("t"), ..text });
                }
                _ if drawing::is_drawing(tag) => match drawing::drawing_from_kicad(item, &mut self.project.pictures) {
                    Ok(list) => {
                        turned_tables += usize::from(tag == "table" && list.len() != 1);
                        for d in list {
                            // Pictures are behind everything else, as in KiCad.
                            let back = if tag == "image" { pictures } else { sheet.drawings.len() };
                            pictures += usize::from(tag == "image");
                            sheet.drawings.insert(back, d);
                        }
                    }
                    Err(why) => *refused.entry((drawing::name_of(tag), why)).or_insert(0) += 1,
                },
                "symbol" => {
                    if let Some((part, inst)) = self.import_part(item, &symbol_ids) {
                        sheet.parts.push(part);
                        data.parts.push(inst);
                    }
                }
                // Sub-sheets are loaded after this sheet's own items, so that ids are numbered
                // sheet by sheet and do not depend on where the sheet symbols sit in the file.
                "sheet" => sub_sheets.push(item),
                "rule_area" => *skipped.entry("rule areas").or_insert(0) += 1,
                "netclass_flag" | "directive_label" => *skipped.entry("net class directives").or_insert(0) += 1,
                "bus_alias" => *skipped.entry("bus aliases").or_insert(0) += 1,
                "group" => *skipped.entry("groups").or_insert(0) += 1,
                // File bookkeeping that needs no counterpart.
                "version" | "generator" | "generator_version" | "uuid" | "paper" | "title_block" | "lib_symbols"
                | "sheet_instances" | "symbol_instances" | "embedded_fonts" | "embedded_files" => {}
                _ => *skipped.entry("other items").or_insert(0) += 1,
            }
        }
        for d in &mut sheet.drawings {
            d.id = self.next_id("d");
        }
        for (what, count) in skipped {
            self.warn(format!("Sheet '{name}': {count} {what} not imported (Electura has no counterpart yet)."));
        }
        for ((what, why), count) in refused {
            self.warn(format!("Sheet '{name}': {count} {what}{} left out: {why}.", if count == 1 { "" } else if what.ends_with('x') { "es" } else { "s" }));
        }
        if turned_tables > 0 {
            self.warn(format!("Sheet '{name}': {turned_tables} table(s) that are turned came in as one text box per cell."));
        }

        split_at_junctions(&mut sheet.wires, &junctions, &mut || self.next_id("w"));
        self.check_implicit_connections(&sheet);
        for item in sub_sheets {
            if let Some((block, uuid, child)) = self.import_block(item, path, stack)? {
                data.blocks.push((uuid, block.id.clone(), child));
                sheet.blocks.push(block);
            }
        }

        stack.pop();
        self.project.sheets[index] = sheet;
        self.files[index] = data;
        Ok(index)
    }

    /// Embedded library symbols → `project.symbols`. Returns KiCad library name → symbol id for
    /// this file (files of one project normally agree, but each carries its own copy).
    fn import_lib_symbols(&mut self, root: &Sexpr) -> HashMap<String, String> {
        let mut ids = HashMap::new();
        let Some(lib) = root.child("lib_symbols") else { return ids };
        let nodes: Vec<&Sexpr> = lib.children("symbol").collect();
        let symbols: Vec<Vec<Symbol>> = match convert_with_styles(&nodes, None) {
            Ok(s) => s,
            Err(e) => {
                self.warn(format!("Embedded symbols could not be read: {e}"));
                return ids;
            }
        };
        for (node, mut styles) in nodes.iter().zip(symbols) {
            let kicad_name = node.arg_text(0).unwrap_or("").to_string();
            // The same name with a different drawing (an outdated copy in another sheet file)
            // gets an id of its own, together with its other body styles.
            let base = styles[0].id.clone();
            let suffixes: Vec<String> = styles.iter().map(|s| s.id[base.len()..].to_string()).collect();
            let mut n = 1;
            while styles.iter().any(|s| self.project.symbols.get(&s.id).is_some_and(|known| known != s)) {
                n += 1;
                for (sym, suffix) in styles.iter_mut().zip(&suffixes) {
                    sym.id = format!("{base}~{n}{suffix}");
                }
            }
            ids.insert(kicad_name, styles[0].id.clone());
            for sym in styles {
                self.project.symbols.insert(sym.id.clone(), sym);
            }
        }
        ids
    }

    fn import_part(&mut self, item: &Sexpr, symbol_ids: &HashMap<String, String>) -> Option<(Part, PartInstances)> {
        let lib_id = item.child_text("lib_id")?;
        let (x, y) = at(item)?;
        // `lib_name` names the embedded copy when it differs from the library's symbol.
        let lib_key = item.child_text("lib_name").unwrap_or(lib_id);
        let symbol = match symbol_ids.get(lib_key).or_else(|| symbol_ids.get(lib_id)) {
            Some(id) => id.clone(),
            None => {
                self.warn(format!("Symbol '{lib_id}' is used but not embedded in the schematic file; its parts have no drawing or pins."));
                format!("kicad:{lib_id}")
            }
        };
        let mirror = item.child("mirror");
        let (rot, mirrored) = orientation_from_kicad(
            angle(item),
            mirror.is_some_and(|m| m.has_flag("x")),
            mirror.is_some_and(|m| m.has_flag("y")),
        );
        let mut part = Part {
            id: self.next_id("p"),
            symbol,
            x,
            y,
            rot,
            mirror: mirrored,
            unit: item.child_f64("unit").map_or(1, |u| u.max(1.0) as u32),
            dnp: item.child_text("dnp") == Some("yes"),
            ..Default::default()
        };
        // An alternate body style is a symbol of its own.
        let body_style = item.child_f64("body_style").or_else(|| item.child_f64("convert")).unwrap_or(1.0) as u32;
        if body_style > 1 {
            let id = format!("{}/{body_style}", part.symbol);
            if self.project.symbols.contains_key(&id) {
                part.symbol = id;
            } else {
                self.warn(format!("Symbol '{lib_id}' has no body style {body_style}, which a part uses; it is drawn with the standard body."));
            }
        }
        let lib_description = self.project.symbols.get(&part.symbol).map(|s| s.description.clone()).unwrap_or_default();
        let mut fallback = String::new();
        for p in item.children("property") {
            let (Some(key), Some(value)) = (p.arg_text(0), p.arg_text(1)) else { continue };
            match key {
                "Reference" => fallback = value.to_string(),
                "Value" => part.value = if value == "~" { String::new() } else { value.to_string() },
                // A copy of the library description adds nothing.
                "Description" | "ki_description" if value == lib_description => {}
                k if k.starts_with("ki_") => {}
                _ => {
                    if !is_blank(value) {
                        part.props.insert(prop_key(key), value.to_string());
                    }
                }
            }
        }
        let (mut by_path, mut variants) = (Vec::new(), Vec::new());
        if let Some(instances) = item.child("instances") {
            for project in instances.children("project") {
                for p in project.children("path") {
                    if let (Some(path), Some(reference)) = (p.arg_text(0), p.child_text("reference")) {
                        by_path.push((path.to_string(), reference.to_string()));
                        variants.extend(said(p, self.old_marks).into_iter().map(|v| (path.to_string(), v)));
                    }
                }
            }
        }
        // The value of a power symbol is a net name.
        if self.project.symbols.get(&part.symbol).is_some_and(|s| s.power) {
            part.value = name_from_kicad(&part.value);
        }
        part.reference = fallback.clone();
        let uuid = item.child_text("uuid").unwrap_or("").to_string();
        Some((part, PartInstances { uuid, by_path, variants, fallback }))
    }

    /// A KiCad sheet symbol → block, loading the child file when it is new.
    fn import_block(&mut self, item: &Sexpr, parent_path: &str, stack: &mut Vec<String>) -> Result<Option<(Block, String, usize)>, String> {
        let (Some((x, y)), Some(size)) = (at(item), item.child("size")) else { return Ok(None) };
        let (w, h) = (mm_to_units(size.arg_f64(0).unwrap_or(0.0)), mm_to_units(size.arg_f64(1).unwrap_or(0.0)));
        let property = |names: [&str; 2]| {
            item.children("property").find(|p| p.arg_text(0).is_some_and(|k| names.contains(&k))).and_then(|p| p.arg_text(1))
        };
        // KiCad 6 called the properties "Sheet name" and "Sheet file".
        let file = property(["Sheetfile", "Sheet file"]).unwrap_or("");
        let file_stem = file.rsplit(['/', '\\']).next().unwrap_or(file).trim_end_matches(".kicad_sch");
        let name = property(["Sheetname", "Sheet name"]).filter(|n| !n.trim().is_empty()).unwrap_or(file_stem).to_string();
        let child_path = join_path(parent_path, file);
        let block_id = self.next_id("b");

        let child = if let Some(&index) = self.by_path.get(&child_path) {
            if stack.contains(&child_path) {
                return Err(format!("sheet file '{child_path}' includes itself"));
            }
            index
        } else if stack.len() >= MAX_DEPTH {
            return Err(format!("sheets are nested more than {MAX_DEPTH} levels deep"));
        } else {
            let parsed = match (self.read_file)(&child_path) {
                None => {
                    self.warn(format!("Sub-sheet file '{child_path}' was not found; block '{name}' shows an empty sheet."));
                    None
                }
                Some(text) => match sexpr::parse(&text) {
                    Ok(root) if root.tag() == Some("kicad_sch") => Some(root),
                    Ok(_) => {
                        self.warn(format!("Sub-sheet file '{child_path}' is not a KiCad schematic; block '{name}' shows an empty sheet."));
                        None
                    }
                    Err(e) => {
                        self.warn(format!("Sub-sheet file '{child_path}' could not be read ({e}); block '{name}' shows an empty sheet."));
                        None
                    }
                },
            };
            let empty = Sexpr::List(vec![Sexpr::atom("kicad_sch")]);
            // The sheet is named after its file (the definition); the block keeps the name of
            // this particular use of it.
            let sheet_name = if file_stem.trim().is_empty() { name.as_str() } else { file_stem };
            self.load_sheet(parsed.as_ref().unwrap_or(&empty), &child_path, sheet_name, stack)?
        };

        let mut block = Block {
            id: block_id,
            x,
            y,
            w,
            h,
            name,
            sheet: self.project.sheets[child].id.clone(),
            pins: Vec::new(),
        };
        for pin in item.children("pin") {
            let (Some(pin_name), Some((px, py))) = (pin.arg_text(0), at(pin)) else { continue };
            let (side, pos) = side_of(&block, px, py, angle(pin));
            block.pins.push(BlockPin { name: name_from_kicad(pin_name), side, pos });
        }
        let uuid = item.child_text("uuid").unwrap_or("").to_string();
        Ok(Some((block, uuid, child)))
    }

    /// Warn where Electura will connect things KiCad leaves unconnected: a wire end or pin that
    /// touches the middle of a wire without a junction dot.
    fn check_implicit_connections(&mut self, sheet: &Sheet) {
        let mut spots: BTreeSet<(i64, i64)> = BTreeSet::new();
        let key = |x: f64, y: f64| ((x * 100.0).round() as i64, (y * 100.0).round() as i64);
        let wires: Vec<&Wire> = sheet.wires.iter().filter(|w| !w.bus).collect();
        let interior_hit = |x: f64, y: f64, skip: Option<&str>| {
            wires.iter().any(|w| skip != Some(w.id.as_str()) && strictly_inside(x, y, w))
        };
        for w in &wires {
            for (x, y) in [(w.x1, w.y1), (w.x2, w.y2)] {
                if interior_hit(x, y, Some(&w.id)) {
                    spots.insert(key(x, y));
                }
            }
        }
        for part in &sheet.parts {
            let Some(sym) = self.project.symbols.get(&part.symbol) else { continue };
            for pin in sym.pins.iter().filter(|p| p.unit == 0 || p.unit == part.unit) {
                let (x, y) = part.transform(pin.x, pin.y);
                if interior_hit(x, y, None) {
                    spots.insert(key(x, y));
                }
            }
        }
        if !spots.is_empty() {
            let mut places: Vec<String> = spots.iter().take(8).map(|(x, y)| format!("({}, {})", *x as f64 / 100.0, *y as f64 / 100.0)).collect();
            if spots.len() > places.len() {
                places.push("…".to_string());
            }
            self.warn(format!(
                "Sheet '{}': {} place(s) where a wire end or pin touches the middle of a wire without a junction: {}. \
                 KiCad leaves these unconnected; Electura connects them — check these nets.",
                sheet.name,
                spots.len(),
                places.join(", ")
            ));
        }
    }

    /// Walk the hierarchy and give every part its reference designator: the main `reference`
    /// from the first instance of its sheet, and `instance_refs` for sheets shown more than once.
    fn assign_references(&mut self, root_index: usize) {
        // (sheet index, KiCad uuid path, Electura block path), in hierarchy order.
        let mut visits: Vec<(usize, String, Vec<Id>)> = Vec::new();
        let mut todo = vec![(root_index, format!("/{}", self.root_uuid), Vec::<Id>::new())];
        while let Some((index, uuid_path, blocks)) = todo.pop() {
            if blocks.len() > MAX_DEPTH {
                continue;
            }
            // Children are pushed in reverse so that they are visited in drawing order.
            for (uuid, block_id, child) in self.files[index].blocks.iter().rev() {
                let mut child_blocks = blocks.clone();
                child_blocks.push(block_id.clone());
                todo.push((*child, format!("{uuid_path}/{uuid}"), child_blocks));
            }
            visits.push((index, uuid_path, blocks));
        }
        let mut count = vec![0usize; self.files.len()];
        for (index, _, _) in &visits {
            count[*index] += 1;
        }
        let root_prefix = format!("/{}", self.root_uuid);
        let mut seen = vec![false; self.files.len()];
        // Variant → component → fitted; and what variants say beyond that.
        let mut variants: BTreeMap<String, BTreeMap<String, bool>> = BTreeMap::new();
        let mut further = Further::default();
        for (index, uuid_path, blocks) in &visits {
            let first = !std::mem::replace(&mut seen[*index], true);
            // KiCad 6 keyed instances by the path without the root sheet's uuid.
            let legacy_prefix = uuid_path.strip_prefix(&root_prefix).unwrap_or("");
            let mut refs: BTreeMap<Id, String> = BTreeMap::new();
            for (pi, inst) in self.files[*index].parts.iter().enumerate() {
                let reference = inst
                    .by_path
                    .iter()
                    .find(|(p, _)| p == uuid_path)
                    .map(|(_, r)| r.clone())
                    .or_else(|| self.legacy_refs.get(&format!("{legacy_prefix}/{}", inst.uuid)).cloned())
                    .unwrap_or_else(|| inst.fallback.clone());
                let part = &mut self.project.sheets[*index].parts[pi];
                if first {
                    part.reference = reference.clone();
                }
                for (_, v) in inst.variants.iter().filter(|(p, _)| p == uuid_path) {
                    let fitted = variants.entry(v.name.clone()).or_default();
                    if let Some(dnp) = v.dnp.filter(|dnp| *dnp != part.dnp) {
                        fitted.insert(format!("{}|{}", path_key(blocks), part.id), !dnp);
                    }
                    further.add(v, format!("{}|{}", path_key(blocks), part.id), &reference);
                }
                refs.insert(part.id.clone(), reference);
            }
            if count[*index] > 1 && !refs.is_empty() {
                self.project.instance_refs.insert(path_key(blocks), refs);
            }
        }
        if !variants.is_empty() {
            // KiCad says it of every unit; one key is enough for a component.
            let others: BTreeSet<String> = netlist(&self.project).components.iter().flat_map(|c| c.sources().into_iter().skip(1)).collect();
            for (name, mut fitted) in variants {
                fitted.retain(|source, _| !others.contains(source));
                configuration(&mut self.project, &name).fitted = fitted;
            }
        }
        self.warnings.extend(further.store(&mut self.project, SYMBOL));
    }
}

// ---------------------------------------------------------------------------------------------
// Item helpers
// ---------------------------------------------------------------------------------------------

/// `(at x y …)` in schematic units.
fn at(item: &Sexpr) -> Option<(f64, f64)> {
    let n = item.child("at")?;
    Some((mm_to_units(n.arg_f64(0)?), mm_to_units(n.arg_f64(1)?)))
}

/// The angle of `(at x y angle)`, snapped to a right angle.
fn angle(item: &Sexpr) -> i32 {
    quadrant(item.child("at").and_then(|n| n.arg_f64(2)).unwrap_or(0.0))
}

fn points(item: &Sexpr) -> Vec<(f64, f64)> {
    let Some(pts) = item.child("pts") else { return Vec::new() };
    pts.children("xy").filter_map(|xy| Some((mm_to_units(xy.arg_f64(0)?), mm_to_units(xy.arg_f64(1)?)))).collect()
}

fn port_dir(shape: Option<&str>) -> PortDir {
    match shape {
        Some("input") => PortDir::In,
        Some("output") => PortDir::Out,
        Some("bidirectional") | Some("tri_state") => PortDir::Bidir,
        _ => PortDir::Passive,
    }
}

/// Which side of a block a sheet pin at `(px, py)` lies on, and how far along it.
fn side_of(block: &Block, px: f64, py: f64, pin_angle: i32) -> (Side, f64) {
    let d_left = (px - block.x).abs();
    let d_right = (px - (block.x + block.w)).abs();
    let d_top = (py - block.y).abs();
    let d_bottom = (py - (block.y + block.h)).abs();
    // KiCad's pin angle tells the side too (180 = left, 0 = right, 90 = top, 270 = bottom); it
    // breaks the tie for pins in a corner.
    let hint = match pin_angle {
        180 => Side::Left,
        0 => Side::Right,
        90 => Side::Top,
        _ => Side::Bottom,
    };
    let mut best = (hint, f64::INFINITY);
    for (side, d) in [(Side::Left, d_left), (Side::Right, d_right), (Side::Top, d_top), (Side::Bottom, d_bottom)] {
        if d < best.1 - EPS || ((d - best.1).abs() <= EPS && side == hint) {
            best = (side, d);
        }
    }
    let pos = match best.0 {
        Side::Left | Side::Right => (py - block.y).clamp(0.0, block.h.max(0.0)),
        Side::Top | Side::Bottom => (px - block.x).clamp(0.0, block.w.max(0.0)),
    };
    (best.0, crate::util::round2(pos))
}

/// Resolve `file` against the folder of `parent` (both `/`-separated, relative to the root
/// file's folder). `..` segments are folded; absolute paths are kept as they are.
fn join_path(parent: &str, file: &str) -> String {
    let file = file.replace('\\', "/");
    if file.starts_with('/') || file.split('/').next().is_some_and(|s| s.ends_with(':')) {
        return file;
    }
    let mut parts: Vec<&str> = parent.split('/').filter(|s| !s.is_empty()).collect();
    parts.pop(); // the parent's file name
    let mut out: Vec<String> = parts.iter().map(|s| s.to_string()).collect();
    for seg in file.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                if out.last().is_some_and(|s| s != "..") {
                    out.pop();
                } else {
                    out.push("..".to_string());
                }
            }
            s => out.push(s.to_string()),
        }
    }
    out.join("/")
}

/// Split every wire that passes through a junction, so that wire ends exist there: that is how
/// Electura represents the connection a KiCad junction dot makes.
fn split_at_junctions(wires: &mut Vec<Wire>, junctions: &[(f64, f64)], next_id: &mut dyn FnMut() -> Id) {
    for &(jx, jy) in junctions {
        let mut i = 0;
        while i < wires.len() {
            if strictly_inside(jx, jy, &wires[i]) {
                let tail = Wire { id: next_id(), x1: jx, y1: jy, x2: wires[i].x2, y2: wires[i].y2, bus: wires[i].bus };
                wires[i].x2 = jx;
                wires[i].y2 = jy;
                wires.push(tail);
            }
            i += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_sheet_file_paths() {
        assert_eq!(join_path("", "power.kicad_sch"), "power.kicad_sch");
        assert_eq!(join_path("sub/a.kicad_sch", "b.kicad_sch"), "sub/b.kicad_sch");
        assert_eq!(join_path("sub/a.kicad_sch", "../c.kicad_sch"), "c.kicad_sch");
        assert_eq!(join_path("a.kicad_sch", "../c.kicad_sch"), "../c.kicad_sch");
        assert_eq!(join_path("sub/a.kicad_sch", "./x\\y.kicad_sch"), "sub/x/y.kicad_sch");
        assert_eq!(join_path("sub/a.kicad_sch", "/abs/y.kicad_sch"), "/abs/y.kicad_sch");
    }

    #[test]
    fn splits_wires_at_junctions() {
        let mut wires = vec![
            Wire { id: "w1".into(), x1: 0.0, y1: 0.0, x2: 30.0, y2: 0.0, bus: false },
            Wire { id: "w2".into(), x1: 10.0, y1: -10.0, x2: 10.0, y2: 10.0, bus: false },
            Wire { id: "w3".into(), x1: 0.0, y1: 20.0, x2: 30.0, y2: 20.0, bus: false },
        ];
        let mut n = 3;
        let mut next = || {
            n += 1;
            format!("w{n}")
        };
        // Two junctions on w1 (one of them a crossing with w2), one at an end point (no split).
        split_at_junctions(&mut wires, &[(10.0, 0.0), (20.0, 0.0), (0.0, 20.0)], &mut next);
        let seg = |id: &str| wires.iter().find(|w| w.id == id).map(|w| (w.x1, w.y1, w.x2, w.y2)).unwrap();
        assert_eq!(wires.len(), 6);
        assert_eq!(seg("w1"), (0.0, 0.0, 10.0, 0.0));
        assert_eq!(seg("w2"), (10.0, -10.0, 10.0, 0.0));
        assert_eq!(seg("w4"), (10.0, 0.0, 20.0, 0.0));
        assert_eq!(seg("w5"), (10.0, 0.0, 10.0, 10.0));
        assert_eq!(seg("w6"), (20.0, 0.0, 30.0, 0.0));
        assert_eq!(seg("w3"), (0.0, 20.0, 30.0, 20.0));
    }

    #[test]
    fn finds_block_pin_sides() {
        let b = Block { x: 100.0, y: 50.0, w: 60.0, h: 40.0, ..Default::default() };
        assert_eq!(side_of(&b, 100.0, 60.0, 180), (Side::Left, 10.0));
        assert_eq!(side_of(&b, 160.0, 80.0, 0), (Side::Right, 30.0));
        assert_eq!(side_of(&b, 120.0, 50.0, 90), (Side::Top, 20.0));
        assert_eq!(side_of(&b, 150.0, 90.0, 270), (Side::Bottom, 50.0));
        // A corner: the pin's angle decides.
        assert_eq!(side_of(&b, 100.0, 50.0, 90), (Side::Top, 0.0));
        assert_eq!(side_of(&b, 100.0, 50.0, 180), (Side::Left, 0.0));
    }
}

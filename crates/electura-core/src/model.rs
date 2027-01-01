//! The Electura data model.
//!
//! Everything here is plain data that serializes to diffable JSON. The same structures are used by
//! the desktop app, the web UI (through WebAssembly), the CLI and the assistant tool surface.
//!
//! ## Units and axes
//!
//! * Schematic coordinates are in **schematic units**: 1 unit = 10 mil = 0.254 mm. Pins sit on a
//!   10-unit (100 mil) grid, the editor snaps to 5 units (50 mil).
//! * Footprint and board coordinates are in **millimetres**.
//! * In both, x grows to the right and **y grows downward** (screen convention).
//!
//! ## Placement transform
//!
//! A symbol point `p` is placed by: mirror (negate x, when `mirror` is set), then rotate clockwise
//! on screen by `rot` degrees (0, 90, 180, 270), then translate by the part position.
//! See [`Part::transform`]. The UI implements the identical transform.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub type Id = String;

pub const PROJECT_FORMAT: &str = "electura-project";
pub const PROJECT_VERSION: u32 = 1;

/// Millimetres per schematic unit.
pub const MM_PER_UNIT: f64 = 0.254;

// ---------------------------------------------------------------------------------------------
// Project
// ---------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default = "default_version")]
    pub version: u32,
    pub name: String,
    /// Id of the top-level sheet.
    pub root: Id,
    pub sheets: Vec<Sheet>,
    /// Symbols used by the project, by symbol id. A project file is self-contained: every symbol
    /// a part refers to is embedded here, so opening it never depends on installed libraries.
    #[serde(default)]
    pub symbols: BTreeMap<String, Symbol>,
    /// Footprints used by the project, by footprint id.
    #[serde(default)]
    pub footprints: BTreeMap<String, Footprint>,
    /// Reference designators for sheets that are instantiated more than once:
    /// instance path (see [`path_key`]) -> part id -> reference.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub instance_refs: BTreeMap<String, BTreeMap<Id, String>>,
    /// The board that belongs to this schematic (milestone 2).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<Board>,
    /// Further layouts of the same schematic; `board` stays the first one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layouts: Vec<Layout>,
    /// The products made from this schematic, see [`crate::config`]. Without any there is one
    /// layout, and `Part::dnp` says what is fitted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub configurations: Vec<Configuration>,
    /// What the configuration fits that this project was resolved for, by [`BoardComponent::source`].
    /// Set by [`crate::config::resolve`] only and never part of a file.
    #[serde(skip)]
    pub fitting: BTreeMap<String, bool>,
    /// Facts about the project. Well-known keys: `repository` (the repository it is linked to) and
    /// `fab` (the board house chosen for it).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub meta: BTreeMap<String, String>,
    /// The FMEDA of the project, for functional safety.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub safety: Option<crate::safety::Safety>,
    /// Sources, probes, models and settings for the simulation of the circuit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simulation: Option<crate::simulation::Simulation>,
    /// The pictures drawn on the sheets, by a name that follows from their contents. See
    /// [`crate::drawing::SheetShape::Picture`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pictures: BTreeMap<String, crate::picture::Picture>,
}

fn default_format() -> String {
    PROJECT_FORMAT.to_string()
}
fn default_version() -> u32 {
    PROJECT_VERSION
}

impl Project {
    pub fn new(name: &str) -> Project {
        Project {
            format: default_format(),
            version: PROJECT_VERSION,
            name: name.to_string(),
            root: "s1".to_string(),
            sheets: vec![Sheet::new("s1", "Main")],
            symbols: BTreeMap::new(),
            footprints: BTreeMap::new(),
            instance_refs: BTreeMap::new(),
            board: None,
            layouts: Vec::new(),
            configurations: Vec::new(),
            fitting: BTreeMap::new(),
            meta: BTreeMap::new(),
            safety: None,
            simulation: None,
            pictures: BTreeMap::new(),
        }
    }

    pub fn sheet(&self, id: &str) -> Option<&Sheet> {
        self.sheets.iter().find(|s| s.id == id)
    }

    /// The names of the pictures that are on a sheet.
    pub fn pictures_shown(&self) -> impl Iterator<Item = &str> {
        self.sheets.iter().flat_map(|s| &s.drawings).filter_map(|d| if let crate::drawing::SheetShape::Picture { picture, .. } = &d.shape { Some(picture.as_str()) } else { None })
    }

    pub fn sheet_mut(&mut self, id: &str) -> Option<&mut Sheet> {
        self.sheets.iter_mut().find(|s| s.id == id)
    }
}

/// A further layout of the schematic: its own outline, layers, rules, placement and copper.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Layout {
    pub id: Id,
    pub board: Board,
}

/// One product made from the schematic: a layout, and what is fitted on it.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Configuration {
    pub id: Id,
    pub name: String,
    /// Id of one of `Project::layouts`; the first layout, `Project::board`, when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layout: Option<Id>,
    /// By [`BoardComponent::source`], whether a component is fitted. Holds only what differs from
    /// `Part::dnp`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub fitted: BTreeMap<String, bool>,
    /// What an imported file says about a component in this configuration and Electura does not
    /// use, for the way back: format -> [`BoardComponent::source`] -> texts.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub foreign: BTreeMap<String, BTreeMap<String, Vec<String>>>,
}

/// Key of a sheet instance: `/` for the root sheet, `/b3/b9` for the sheet reached through block
/// `b3` on the root sheet and then block `b9` inside it.
pub fn path_key(blocks: &[Id]) -> String {
    if blocks.is_empty() {
        "/".to_string()
    } else {
        let mut s = String::new();
        for b in blocks {
            s.push('/');
            s.push_str(b);
        }
        s
    }
}

// ---------------------------------------------------------------------------------------------
// Schematic sheets
// ---------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Sheet {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub parts: Vec<Part>,
    #[serde(default)]
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub labels: Vec<Label>,
    /// Sub-sheet instances ("subsystems") drawn on this sheet.
    #[serde(default)]
    pub blocks: Vec<Block>,
    /// No-connect flags.
    #[serde(default)]
    pub flags: Vec<NoConnect>,
    #[serde(default)]
    pub texts: Vec<Text>,
    /// Lines, shapes, text boxes, tables and pictures without a meaning for the circuit. They are
    /// drawn behind everything else, the first one at the very back.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drawings: Vec<crate::drawing::SheetDrawing>,
}

impl Sheet {
    pub fn new(id: &str, name: &str) -> Sheet {
        Sheet { id: id.to_string(), name: name.to_string(), ..Default::default() }
    }
}

/// A placed symbol (or one unit of a multi-unit symbol).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub id: Id,
    /// Symbol id, a key of [`Project::symbols`].
    pub symbol: String,
    pub x: f64,
    pub y: f64,
    /// Clockwise rotation on screen in degrees: 0, 90, 180 or 270.
    #[serde(default)]
    pub rot: i32,
    #[serde(default)]
    pub mirror: bool,
    /// 1-based unit of a multi-unit symbol. Parts that share a reference are units of one device.
    #[serde(default = "one")]
    pub unit: u32,
    /// Reference designator, e.g. `R12`. A trailing `?` means "not annotated yet".
    #[serde(rename = "ref")]
    pub reference: String,
    #[serde(default)]
    pub value: String,
    /// Free-form properties. Well-known keys: `footprint`, `lcsc`, `mpn`, `manufacturer`,
    /// `datasheet`; for the analysis `power` (dissipation in watts), `rth` (thermal resistance in
    /// K/W) and `current` (what the part draws from its supply net, in amperes); for the simulation
    /// `model` (see [`crate::simulation`]), `modelPins` and `modelValues`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, String>,
    /// Do not populate: kept in the schematic and netlist, left out of the BOM.
    #[serde(default, skip_serializing_if = "is_false")]
    pub dnp: bool,
}

fn one() -> u32 {
    1
}
fn is_false(b: &bool) -> bool {
    !*b
}

impl Part {
    /// Map a point in symbol coordinates to sheet coordinates.
    pub fn transform(&self, x: f64, y: f64) -> (f64, f64) {
        let x = if self.mirror { -x } else { x };
        let (rx, ry) = match self.rot.rem_euclid(360) {
            90 => (-y, x),
            180 => (-x, -y),
            270 => (y, -x),
            _ => (x, y),
        };
        (self.x + rx, self.y + ry)
    }
}

/// A straight wire or bus segment. Segments connect where an end point of one lies on another;
/// segments that merely cross are not connected.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Wire {
    pub id: Id,
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bus: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum LabelKind {
    /// Names a net within one sheet instance.
    #[default]
    Local,
    /// Names a net across the whole project.
    Global,
    /// A sheet port: an input or output of the sheet, shown as a pin on every block that
    /// instantiates the sheet.
    Port,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PortDir {
    In,
    Out,
    Bidir,
    #[default]
    Passive,
}

/// A net label, global label or sheet port. A label whose text uses bus syntax (`D[0..7]` or
/// `I2C{SDA,SCL}`, see [`crate::bus`]) names a bus.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Label {
    pub id: Id,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub rot: i32,
    pub text: String,
    #[serde(default)]
    pub kind: LabelKind,
    #[serde(default)]
    pub dir: PortDir,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
}

/// An instance of a sheet drawn as a box on its parent sheet. Its pins mirror the port labels of
/// the sheet it shows.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub id: Id,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Instance name, e.g. `Power supply`.
    pub name: String,
    /// Id of the sheet this block instantiates.
    pub sheet: Id,
    #[serde(default)]
    pub pins: Vec<BlockPin>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BlockPin {
    /// Text of the port label in the child sheet.
    pub name: String,
    #[serde(default)]
    pub side: Side,
    /// Distance along the side, from the top (left/right sides) or the left (top/bottom sides).
    pub pos: f64,
}

impl Block {
    /// Connection point of a pin in sheet coordinates.
    pub fn pin_point(&self, pin: &BlockPin) -> (f64, f64) {
        match pin.side {
            Side::Left => (self.x, self.y + pin.pos),
            Side::Right => (self.x + self.w, self.y + pin.pos),
            Side::Top => (self.x + pin.pos, self.y),
            Side::Bottom => (self.x + pin.pos, self.y + self.h),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NoConnect {
    pub id: Id,
    pub x: f64,
    pub y: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Text {
    pub id: Id,
    pub x: f64,
    pub y: f64,
    pub text: String,
    /// Text height in schematic units.
    #[serde(default = "default_text_size")]
    pub size: f64,
    /// 0, or 270 for a text that reads upward.
    #[serde(default, skip_serializing_if = "is_zero_rot")]
    pub rot: i32,
    /// Where the point is: at the start, middle or end of the lines, and at the top of the first
    /// line, in the middle or at the bottom of the last.
    #[serde(default, skip_serializing_if = "is_start")]
    pub align: crate::drawing::Align,
    #[serde(default, skip_serializing_if = "is_start")]
    pub valign: crate::drawing::Align,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bold: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub italic: bool,
    /// `#rrggbb` or `#rrggbbaa`; not given: the colour of notes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// From one line to the next, in heights of the text; not given: [`Text::LINE_HEIGHT`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_height: Option<f64>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub foreign: crate::drawing::Foreign,
}

impl Text {
    pub const LINE_HEIGHT: f64 = 1.3;
}

fn is_zero_rot(rot: &i32) -> bool {
    *rot == 0
}
fn is_start(align: &crate::drawing::Align) -> bool {
    *align == crate::drawing::Align::Start
}

fn default_text_size() -> f64 {
    5.0
}

// ---------------------------------------------------------------------------------------------
// Symbols
// ---------------------------------------------------------------------------------------------

/// A schematic symbol.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Symbol {
    /// Globally unique id: `<library>:<name>`, e.g. `builtin:R`, `kicad:Device:R`, `lcsc:C25804`.
    pub id: String,
    pub name: String,
    /// Reference designator prefix, e.g. `R`, `C`, `U`.
    #[serde(default = "default_prefix")]
    pub prefix: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Space-separated search keywords.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub keywords: String,
    /// Library category shown in the picker, e.g. `Passives`, `Connectors`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub category: String,
    /// Number of units (gates) in the device. Pins and graphics with `unit == 0` belong to all.
    #[serde(default = "one")]
    pub units: u32,
    /// Power symbol (GND, +3V3 ...): its pins join the global net named by the part's value.
    #[serde(default, skip_serializing_if = "is_false")]
    pub power: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_pin_names: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_pin_numbers: bool,
    #[serde(default)]
    pub pins: Vec<Pin>,
    #[serde(default)]
    pub graphics: Vec<Graphic>,
    /// Default properties copied to a part when it is placed. Well-known keys: `value`,
    /// `footprint`, `datasheet`, `lcsc`, `mpn`, `manufacturer`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub props: BTreeMap<String, String>,
}

fn default_prefix() -> String {
    "U".to_string()
}

/// Direction from a pin's connection point toward the symbol body.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PinDir {
    /// The pin line runs to the right of the connection point (pin on the left of the body).
    #[default]
    Right,
    Left,
    Up,
    Down,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum PinType {
    Input,
    Output,
    Bidirectional,
    TriState,
    #[default]
    Passive,
    PowerIn,
    PowerOut,
    OpenCollector,
    OpenEmitter,
    /// Not internally connected.
    Nc,
    Unspecified,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Pin {
    /// Pad number or name on the footprint, e.g. `1`, `A7`.
    pub number: String,
    #[serde(default)]
    pub name: String,
    /// Connection point (where wires attach), in symbol coordinates.
    pub x: f64,
    pub y: f64,
    #[serde(default = "default_pin_length")]
    pub length: f64,
    #[serde(default)]
    pub dir: PinDir,
    #[serde(default, rename = "type")]
    pub kind: PinType,
    /// Unit the pin belongs to; 0 = every unit.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub unit: u32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hidden: bool,
    /// Draw an inversion bubble at the body end.
    #[serde(default, skip_serializing_if = "is_false")]
    pub inverted: bool,
    /// Draw a clock wedge at the body end.
    #[serde(default, skip_serializing_if = "is_false")]
    pub clock: bool,
}

fn default_pin_length() -> f64 {
    10.0
}
fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Fill {
    #[default]
    None,
    /// Filled with the symbol body colour.
    Body,
    /// Filled with the outline colour (solid).
    Solid,
}

fn fill_is_none(f: &Fill) -> bool {
    *f == Fill::None
}

/// A drawing primitive of a symbol (schematic units) or footprint (millimetres).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Graphic {
    /// Polyline; `closed` makes it a polygon.
    #[serde(rename_all = "camelCase")]
    Line {
        pts: Vec<[f64; 2]>,
        #[serde(default, skip_serializing_if = "is_false")]
        closed: bool,
        #[serde(default, skip_serializing_if = "fill_is_none")]
        fill: Fill,
        #[serde(default, skip_serializing_if = "is_zero")]
        unit: u32,
    },
    #[serde(rename_all = "camelCase")]
    Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        #[serde(default, skip_serializing_if = "fill_is_none")]
        fill: Fill,
        #[serde(default, skip_serializing_if = "is_zero")]
        unit: u32,
    },
    #[serde(rename_all = "camelCase")]
    Circle {
        cx: f64,
        cy: f64,
        r: f64,
        #[serde(default, skip_serializing_if = "fill_is_none")]
        fill: Fill,
        #[serde(default, skip_serializing_if = "is_zero")]
        unit: u32,
    },
    /// Circular arc from angle `a1` to `a2` in degrees, drawn in the direction of increasing
    /// angle. Angles are measured from the +x axis toward +y; because y points down that is
    /// clockwise on screen (the HTML canvas `arc` convention).
    #[serde(rename_all = "camelCase")]
    Arc {
        cx: f64,
        cy: f64,
        r: f64,
        a1: f64,
        a2: f64,
        #[serde(default, skip_serializing_if = "is_zero")]
        unit: u32,
    },
    #[serde(rename_all = "camelCase")]
    Text {
        x: f64,
        y: f64,
        text: String,
        #[serde(default = "default_graphic_text_size")]
        size: f64,
        /// `start`, `middle` or `end`.
        #[serde(default = "default_anchor")]
        anchor: String,
        #[serde(default, skip_serializing_if = "is_zero")]
        unit: u32,
    },
}

fn default_graphic_text_size() -> f64 {
    5.0
}
fn default_anchor() -> String {
    "middle".to_string()
}

impl Graphic {
    pub fn unit(&self) -> u32 {
        match self {
            Graphic::Line { unit, .. }
            | Graphic::Rect { unit, .. }
            | Graphic::Circle { unit, .. }
            | Graphic::Arc { unit, .. }
            | Graphic::Text { unit, .. } => *unit,
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Footprints and board (millimetres)
// ---------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Footprint {
    /// Globally unique id: `<library>:<name>`, e.g. `kicad:Resistor_SMD:R_0603_1608Metric`.
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default)]
    pub pads: Vec<Pad>,
    #[serde(default)]
    pub graphics: Vec<FootprintGraphic>,
    /// Parts of an imported file that have no counterpart here, as text by file format (`kicad`),
    /// so that they go back into a file of that format. Only the names of 3D models are read here.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub foreign: BTreeMap<String, Vec<String>>,
    /// The 3D models chosen for it; an empty list asks for the simple body. Not given: those of the
    /// imported file, else the one KiCad names like the footprint (`electura_core::solid::model`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub models: Option<Vec<FootprintModel>>,
}

/// A 3D model of a footprint. The project keeps the name of the file and not what is in it.
///
/// The model is scaled, turned about x, y and z in that order (degrees, clockwise when one looks
/// along the axis towards zero, as in KiCad) and then shifted, in millimetres with y **up** and z up
/// from the surface of the board.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct FootprintModel {
    /// A path within a folder of models, `Package_SO.3dshapes/SOIC-8_3.9x4.9mm_P1.27mm.step`.
    pub file: String,
    #[serde(default, skip_serializing_if = "is_origin")]
    pub offset: [f64; 3],
    #[serde(default, skip_serializing_if = "is_origin")]
    pub rotate: [f64; 3],
    #[serde(default = "true_size", skip_serializing_if = "is_true_size")]
    pub scale: [f64; 3],
}

impl FootprintModel {
    pub fn new(file: impl Into<String>) -> FootprintModel {
        FootprintModel { file: file.into(), offset: [0.0; 3], rotate: [0.0; 3], scale: [1.0; 3] }
    }
}

fn is_origin(v: &[f64; 3]) -> bool {
    *v == [0.0; 3]
}
fn true_size() -> [f64; 3] {
    [1.0; 3]
}
fn is_true_size(v: &[f64; 3]) -> bool {
    *v == true_size()
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PadShape {
    #[default]
    Rect,
    Round,
    Oval,
    RoundRect,
    /// Free form: the copper is the union of [`Pad::polygons`].
    Polygon,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PadKind {
    /// Surface-mount pad on one copper layer.
    #[default]
    Smd,
    /// Plated through hole.
    Through,
    /// Non-plated hole (mounting, alignment).
    Npth,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BoardSide {
    #[default]
    Top,
    Bottom,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Pad {
    pub number: String,
    #[serde(default)]
    pub shape: PadShape,
    #[serde(default)]
    pub kind: PadKind,
    /// Centre, relative to the footprint origin.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// Clockwise rotation in degrees.
    #[serde(default)]
    pub rot: f64,
    /// Drill diameter for through and NPTH pads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill: Option<f64>,
    /// Slot length for oval drills (the drill is `drill` wide and `slot` long).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<f64>,
    /// Corner radius as a fraction of the shorter side, for `roundrect`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    /// Copper side of an SMD pad, as seen with the footprint placed on the top side.
    #[serde(default)]
    pub side: BoardSide,
    /// Outlines of a `polygon` pad, relative to the pad's position and turned with it. They may
    /// overlap: the copper is everything that is inside at least one of them. `w` and `h` are
    /// the size of the box around them (see [`Pad::fit_polygons`]), and the position, where
    /// tracks snap to, should lie on the copper.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub polygons: Vec<Vec<[f64; 2]>>,
    /// Solder paste of an SMD pad. Not given: the whole pad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paste: Option<Paste>,
    /// How far the solder mask opening reaches beyond the copper, in millimetres. Not given: what
    /// the board house uses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask_margin: Option<f64>,
}

/// Solder paste on an SMD pad: `coverage` of its area, split into `cols` by `rows` windows. Large
/// pads under a chip get several windows with less than full coverage, so that the part does not
/// float on the solder. A coverage of 0 means no paste. A `polygon` pad has paste all over or none.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Paste {
    /// Fraction of the pad area, 0 to 1.
    pub coverage: f64,
    #[serde(default = "one")]
    pub cols: u32,
    #[serde(default = "one")]
    pub rows: u32,
}

impl Paste {
    pub const NONE: Paste = Paste { coverage: 0.0, cols: 1, rows: 1 };
}

impl Pad {
    /// Set `w` and `h` of a polygon pad to the size of its outlines.
    pub fn fit_polygons(&mut self) {
        let b = crate::geom::points_box(&self.polygons.concat());
        if b[0].is_finite() {
            self.w = b[2] - b[0];
            self.h = b[3] - b[1];
        }
    }

    /// Box around the copper in footprint coordinates, `[x1, y1, x2, y2]`.
    pub fn extent(&self) -> [f64; 4] {
        let (s, c) = self.rot.to_radians().sin_cos();
        if self.shape == PadShape::Polygon && !self.polygons.is_empty() {
            let pts: Vec<[f64; 2]> = self.polygons.iter().flatten().map(|p| [self.x + p[0] * c - p[1] * s, self.y + p[0] * s + p[1] * c]).collect();
            return crate::geom::points_box(&pts);
        }
        let round = matches!(self.shape, PadShape::Round | PadShape::Oval) && (self.w - self.h).abs() < 1e-9;
        let (hx, hy) = if round {
            (self.w / 2.0, self.h / 2.0)
        } else {
            ((self.w / 2.0 * c).abs() + (self.h / 2.0 * s).abs(), (self.w / 2.0 * s).abs() + (self.h / 2.0 * c).abs())
        };
        [self.x - hx, self.y - hy, self.x + hx, self.y + hy]
    }

    /// The solder paste openings `[x, y, w, h]` (centre and size) in the pad's own frame. Empty for
    /// pads without paste, and for polygon pads: their opening is the pad itself unless the
    /// coverage is 0.
    pub fn paste_windows(&self) -> Vec<[f64; 4]> {
        let paste = self.paste.unwrap_or(Paste { coverage: 1.0, cols: 1, rows: 1 });
        if self.kind != PadKind::Smd || self.shape == PadShape::Polygon || paste.coverage <= 0.0 {
            return Vec::new();
        }
        let (cols, rows) = (paste.cols.max(1), paste.rows.max(1));
        let (cw, ch) = (self.w / cols as f64, self.h / rows as f64);
        let scale = paste.coverage.min(1.0).sqrt();
        let mut out = Vec::new();
        for row in 0..rows {
            for col in 0..cols {
                out.push([(col as f64 + 0.5) * cw - self.w / 2.0, (row as f64 + 0.5) * ch - self.h / 2.0, cw * scale, ch * scale]);
            }
        }
        out
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FootprintGraphic {
    /// `silk`, `fab`, `courtyard` or `edge`.
    pub layer: String,
    /// Line width in millimetres; not given: [`FootprintGraphic::default_width`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(flatten)]
    pub shape: Graphic,
}

impl FootprintGraphic {
    /// A drawing with the usual line width of its layer.
    pub fn new(layer: &str, shape: Graphic) -> FootprintGraphic {
        FootprintGraphic { layer: layer.to_string(), width: None, shape }
    }

    /// The line width a layer is drawn with unless a drawing says otherwise.
    pub fn default_width(layer: &str) -> f64 {
        match layer {
            "silk" => 0.12,
            "fab" => 0.1,
            _ => 0.05,
        }
    }

    pub fn line_width(&self) -> f64 {
        self.width.unwrap_or_else(|| FootprintGraphic::default_width(&self.layer))
    }
}

/// A printed circuit board. The schematic's netlist is the source of truth for connectivity;
/// the board stores geometry only and refers to nets by name and to components by reference.
///
/// Board coordinates are millimetres, x to the right, y down, as seen from the top side. Copper
/// layers are indices into [`Stackup::copper`]: 0 is the top layer, the last one the bottom.
///
/// This is the shape the PCB editor, placement, routing, DRC and the electrical/thermal analysis
/// of later milestones build on; it is deliberately complete enough to compute copper geometry
/// and currents from.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Board {
    /// Name of this layout, where a project has several.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Closed board outline polygon.
    #[serde(default)]
    pub outline: Vec<[f64; 2]>,
    #[serde(default)]
    pub stackup: Stackup,
    #[serde(default)]
    pub rules: DesignRules,
    #[serde(default)]
    pub components: Vec<BoardComponent>,
    #[serde(default)]
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub vias: Vec<Via>,
    #[serde(default)]
    pub zones: Vec<Zone>,
    /// Holes in the board, as closed polygons inside the outline.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cutouts: Vec<Vec<[f64; 2]>>,
    /// Rounded and cut corners and curved sides of [`Board::outline`]. Ask [`crate::shape`] for the
    /// line that follows from both.
    #[serde(default, skip_serializing_if = "RingShape::is_plain")]
    pub outline_shape: RingShape,
    /// The same for [`Board::cutouts`], in the same order. Those past the end of the list are plain
    /// polygons.
    #[serde(default, skip_serializing_if = "plain_rings")]
    pub cutout_shapes: Vec<RingShape>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keepouts: Vec<Keepout>,
    /// Text and lines that belong to no component.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub drawings: Vec<Drawing>,
    /// Schematic components this layout leaves out on purpose, by [`BoardComponent::source`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub omitted: Vec<String>,
    /// See [`Footprint::foreign`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub foreign: BTreeMap<String, Vec<String>>,
}

/// What makes a closed polygon more than straight lines between its points. Corner `i` is at point
/// `i`; side `i` runs from there to the next point, the last one back to the first.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RingShape {
    /// Corners that are not sharp, by place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corners: Vec<Corner>,
    /// Sides that are not straight, by place.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arcs: Vec<ArcSide>,
}

impl RingShape {
    pub fn is_plain(&self) -> bool {
        self.corners.is_empty() && self.arcs.is_empty()
    }
}

fn plain_rings(rings: &[RingShape]) -> bool {
    rings.iter().all(RingShape::is_plain)
}

/// A corner with its sharp end taken off. The size is the one asked for; where it does not fit, the
/// board gets the largest that does.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Corner {
    pub at: usize,
    #[serde(flatten)]
    pub cut: CornerCut,
}

/// In millimetres.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum CornerCut {
    /// Rounded with this radius.
    Fillet(f64),
    /// A straight cut that begins and ends this far from the corner, measured along the sides.
    Chamfer(f64),
}

/// A side of a closed line, or a part of a track, that is part of a circle.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ArcSide {
    pub at: usize,
    /// How far it turns from its first point to its last, in degrees, clockwise on screen: 180 is half
    /// a circle. Negative the other way round.
    pub angle: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Stackup {
    /// Copper layers from top to bottom.
    pub copper: Vec<CopperLayer>,
    /// Total board thickness in mm.
    pub thickness: f64,
}

impl Default for Stackup {
    fn default() -> Self {
        Stackup {
            copper: vec![
                CopperLayer { name: "Top".into(), thickness_um: 35.0 },
                CopperLayer { name: "Bottom".into(), thickness_um: 35.0 },
            ],
            thickness: 1.6,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CopperLayer {
    pub name: String,
    /// Copper thickness in micrometres (35 um = 1 oz).
    pub thickness_um: f64,
}

/// Design rules shared by the DRC, the interactive router, the autorouter and placement.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DesignRules {
    pub clearance: f64,
    pub track_width: f64,
    pub min_track_width: f64,
    pub via_diameter: f64,
    pub via_drill: f64,
    pub min_drill: f64,
    pub min_annular_ring: f64,
    pub edge_clearance: f64,
    pub component_clearance: f64,
    /// Per-net-class overrides, by class name.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub classes: BTreeMap<String, NetClass>,
    /// Smallest distance between two holes, and between an unplated hole and copper.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole_clearance: Option<f64>,
    /// Smallest distance between silkscreen and the openings in the solder mask.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silk_clearance: Option<f64>,
    /// Diameter of the smallest tool that mills cut-outs. An inner corner gets at least half of it as
    /// its radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cutter: Option<f64>,
    /// Differential pairs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pairs: Vec<DiffPair>,
    /// Nets to match in length.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lengths: Vec<LengthRule>,
    /// Teardrops of the nets whose class does not say anything else; not given: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teardrops: Option<Teardrops>,
}

impl Default for DesignRules {
    fn default() -> Self {
        DesignRules {
            clearance: 0.2,
            track_width: 0.25,
            min_track_width: 0.15,
            via_diameter: 0.6,
            via_drill: 0.3,
            min_drill: 0.3,
            min_annular_ring: 0.13,
            edge_clearance: 0.3,
            component_clearance: 0.25,
            classes: BTreeMap::new(),
            hole_clearance: None,
            silk_clearance: None,
            cutter: None,
            pairs: Vec::new(),
            lengths: Vec::new(),
            teardrops: None,
        }
    }
}

/// How a track gets wider where it meets a pad or a via. The copper itself is not in the file: it
/// follows from the tracks and is made again whenever they change.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Teardrops {
    /// None for the nets of this class.
    #[serde(default, skip_serializing_if = "is_false")]
    pub off: bool,
    /// How far they reach from the pad, as a part of its smaller side, and at most in millimetres.
    pub length: f64,
    pub max_length: f64,
    /// How wide they are at the pad, in the same way.
    pub width: f64,
    pub max_width: f64,
    /// With hollow sides instead of straight ones.
    #[serde(default, skip_serializing_if = "is_false")]
    pub curved: bool,
}

impl Default for Teardrops {
    /// What KiCad gives new boards.
    fn default() -> Self {
        Teardrops { off: false, length: 0.5, max_length: 1.0, width: 1.0, max_width: 2.0, curved: false }
    }
}

/// Two nets routed side by side.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiffPair {
    pub name: String,
    /// The positive and the negative net.
    pub nets: [String; 2],
    pub width: f64,
    /// Distance between the two tracks, copper to copper.
    pub gap: f64,
}

/// Nets whose tracks are to have the same length.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LengthRule {
    pub nets: Vec<String>,
    /// The length to reach; not given: that of the longest net.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<f64>,
    pub tolerance: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NetClass {
    /// Net name patterns (`*` wildcard) that belong to the class.
    #[serde(default)]
    pub nets: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_width: Option<f64>,
    /// Expected continuous current in amperes, used by the voltage-drop and thermal analysis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<f64>,
    /// Teardrops of these nets; not given: as for the whole board.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub teardrops: Option<Teardrops>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BoardComponent {
    /// Reference designator of the schematic component.
    #[serde(rename = "ref")]
    pub reference: String,
    pub footprint: String,
    pub x: f64,
    pub y: f64,
    #[serde(default)]
    pub rot: f64,
    #[serde(default)]
    pub side: BoardSide,
    /// Locked components are never moved by automatic placement or routing.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// The schematic part this component was created for, as `<instance key>|<part id>`, so that
    /// it keeps its place when the part is renumbered.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// Not from the schematic: a mounting hole, a logo.
    #[serde(default, skip_serializing_if = "is_false")]
    pub free: bool,
    /// See [`Footprint::foreign`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub foreign: BTreeMap<String, Vec<String>>,
}

impl BoardComponent {
    /// Map a point in footprint coordinates to board coordinates. A component on the bottom side
    /// is mirrored left to right first; `rot` then turns it clockwise as seen on screen (y down).
    pub fn transform(&self, x: f64, y: f64) -> (f64, f64) {
        let x = if self.side == BoardSide::Bottom { -x } else { x };
        let (s, c) = self.rot.to_radians().sin_cos();
        (self.x + x * c - y * s, self.y + x * s + y * c)
    }

    /// Rotation on the board, in degrees clockwise on screen, of something that is turned by
    /// `rot` degrees clockwise inside the footprint (a pad, a text).
    pub fn rotation_of(&self, rot: f64) -> f64 {
        let r = if self.side == BoardSide::Bottom { -rot } else { rot };
        (r + self.rot).rem_euclid(360.0)
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    #[serde(default)]
    pub id: Id,
    pub net: String,
    /// Index into [`Stackup::copper`].
    pub layer: usize,
    pub width: f64,
    pub pts: Vec<[f64; 2]>,
    /// Parts that are not straight: `at` is the point where one begins, the next point is its end.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub arcs: Vec<ArcSide>,
    /// Locked tracks are kept as they are by the autorouter.
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// Made by the autorouter, which may replace it. Cleared when a person edits the track.
    #[serde(default, skip_serializing_if = "is_false")]
    pub auto: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Via {
    #[serde(default)]
    pub id: Id,
    pub net: String,
    pub x: f64,
    pub y: f64,
    pub diameter: f64,
    pub drill: f64,
    /// First and last copper layer the via connects.
    pub from: usize,
    pub to: usize,
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    /// Made by the autorouter; see [`Track::auto`].
    #[serde(default, skip_serializing_if = "is_false")]
    pub auto: bool,
}

/// A copper pour.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Zone {
    #[serde(default)]
    pub id: Id,
    pub net: String,
    pub layer: usize,
    pub outline: Vec<[f64; 2]>,
    /// Distance to copper of other nets; not given: what the design rules say for the net.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clearance: Option<f64>,
    /// Where zones of different nets overlap, the one with the higher number gets the copper.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub priority: u32,
    /// How pads of the net are connected; not given: the usual thermal bridges.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thermal: Option<Thermal>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
}

/// Thermal bridges between a pad and the zone around it, so that the pad can be soldered: a gap
/// `gap` wide, crossed by bridges `bridge` wide. Both 0: the pad sits in solid copper.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Thermal {
    pub gap: f64,
    pub bridge: f64,
}

/// An area of the board in which some things are not allowed: those that are `true`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Keepout {
    pub id: Id,
    /// Indices into [`Stackup::copper`]; empty means every layer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers: Vec<usize>,
    pub outline: Vec<[f64; 2]>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub tracks: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub vias: bool,
    /// Copper of zones.
    #[serde(default, skip_serializing_if = "is_false")]
    pub copper: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub components: bool,
}

/// Text or a line on the board itself, in board coordinates (millimetres).
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Drawing {
    pub id: Id,
    /// `silk-top`, `silk-bottom`, or another layer by the name the layer list uses for it.
    pub layer: String,
    /// Line width in millimetres; not given: the usual one of the layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<f64>,
    #[serde(flatten)]
    pub shape: Graphic,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transform_rotates_clockwise_on_screen() {
        let mut p = Part { x: 100.0, y: 50.0, ..Default::default() };
        assert_eq!(p.transform(10.0, 0.0), (110.0, 50.0));
        p.rot = 90;
        assert_eq!(p.transform(10.0, 0.0), (100.0, 60.0));
        p.rot = 180;
        assert_eq!(p.transform(10.0, 0.0), (90.0, 50.0));
        p.rot = 270;
        assert_eq!(p.transform(10.0, 0.0), (100.0, 40.0));
        p.rot = 0;
        p.mirror = true;
        assert_eq!(p.transform(10.0, 5.0), (90.0, 55.0));
    }

    #[test]
    fn project_round_trips_through_json() {
        let mut p = Project::new("Test");
        p.sheets[0].parts.push(Part {
            id: "p1".into(),
            symbol: "builtin:R".into(),
            reference: "R1".into(),
            value: "10k".into(),
            unit: 1,
            ..Default::default()
        });
        let json = serde_json::to_string_pretty(&p).unwrap();
        let back: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(p, back);
        assert!(json.contains("\"ref\": \"R1\""));
    }
}

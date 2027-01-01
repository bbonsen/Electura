//! From sheets to pages: the paper, the frame, the title block, and where the drawing goes.

use crate::drawing::Images;
use crate::font::width;
use crate::shape::{bounds, rect, Anchor, Base, Color, Drawing, Image, Shape};
use crate::sheet::{draw, Palette};
use electura_core::netlist::netlist;
use electura_core::picture::plain;
use electura_core::{Project, MM_PER_UNIT};
use serde::Deserialize;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Paper sizes, landscape, in millimetres. The ISO sizes come first, from small to large.
pub const PAPERS: [(&str, f64, f64); 7] =
    [("A4", 297.0, 210.0), ("A3", 420.0, 297.0), ("A2", 594.0, 420.0), ("A1", 841.0, 594.0), ("A0", 1189.0, 841.0), ("Letter", 279.4, 215.9), ("Tabloid", 431.8, 279.4)];
const ISO: usize = 5;

/// Edge of the paper to the frame, and frame to the drawing.
const MARGIN: f64 = 10.0;
const INSET: f64 = 5.0;
/// Size of the title block.
const BLOCK: [f64; 2] = [110.0, 28.0];
/// How much larger than its true size a sheet may be drawn, the largest first.
const ENLARGED: [f64; 4] = [2.0, 1.75, 1.5, 1.25];

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Options {
    /// A name from [`PAPERS`]; without one, every page gets the smallest ISO size it fits on.
    pub paper: Option<String>,
    /// Black only.
    pub mono: bool,
    /// The day of printing, as `2026-12-30` with or without a time after it. The project's own date
    /// (`meta.date`) goes before it.
    pub date: Option<String>,
    /// Only this sheet, by its instance key (`/`, `/b3`).
    pub sheet: Option<String>,
}

/// A sheet on paper, in millimetres from the top left corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    /// Instance key of the sheet.
    pub path: String,
    /// Its name, with those of the sheets it is in: `Main / Power`.
    pub title: String,
    /// Number of this page, and how many the project has.
    pub number: usize,
    pub count: usize,
    pub paper: &'static str,
    pub width: f64,
    pub height: f64,
    /// 1 for the true size, more when there was room for it, less when the sheet was reduced to fit.
    pub scale: f64,
    pub shapes: Vec<Shape>,
}

/// Lay every sheet of the project out on paper. A sheet that is used several times gives a page for
/// each use, because its parts have other references there.
pub fn pages(project: &Project, options: &Options) -> Result<Vec<Page>, String> {
    let paper = match options.paper.as_deref() {
        None | Some("") => None,
        Some(name) => {
            let known = || PAPERS.iter().map(|p| p.0).collect::<Vec<_>>().join(", ");
            Some(*PAPERS.iter().find(|p| p.0.eq_ignore_ascii_case(name)).ok_or_else(|| format!("there is no paper '{name}'; use {}", known()))?)
        }
    };
    let list = netlist(project);
    let unfitted: BTreeSet<(String, String)> = list.components.iter().filter(|c| c.dnp).flat_map(|c| c.units.iter().map(|u| (u.path.clone(), u.part.clone()))).collect();
    let root = project.sheet(&project.root).map_or("", |s| s.name.as_str());
    let colors = if options.mono { Palette::MONO } else { Palette::COLOR };
    // Only pictures that are sound get on paper.
    let sound = project.pictures.iter().filter_map(|(key, p)| p.read().ok().map(|(file, info)| (key, info, plain(&file, info.kind))));
    let images: Images = sound.enumerate().map(|(i, (key, info, file))| (key.clone(), Arc::new(Image { name: (i + 1).to_string(), info, file }))).collect();
    let mut out = Vec::new();
    for (i, inst) in list.instances.iter().enumerate() {
        if options.sheet.as_ref().is_some_and(|s| *s != inst.key) {
            continue;
        }
        let Some(sheet) = project.sheet(&inst.sheet) else { continue };
        let title = match inst.name.as_str() {
            "/" => root.to_string(),
            below => format!("{root}{}", below.replace('/', " / ")),
        };
        let drawing = draw(project, sheet, &inst.key, &unfitted, &images, &colors);
        let (paper, scale, by) = lay_out(&drawing, paper);
        let mut page = Page {
            path: inst.key.clone(),
            title,
            number: i + 1,
            count: list.instances.len(),
            paper: paper.0,
            width: paper.1,
            height: paper.2,
            scale: scale / MM_PER_UNIT,
            shapes: drawing.0.iter().map(|s| s.place(scale, by)).collect(),
        };
        let frame = frame(project, &page, options);
        page.shapes.extend(frame.0);
        out.push(page);
    }
    match &options.sheet {
        Some(s) if out.is_empty() => Err(format!("there is no sheet '{s}'")),
        _ => Ok(out),
    }
}

type Paper = (&'static str, f64, f64);

/// The paper, the scale in millimetres per schematic unit, and how far to move the drawing.
fn lay_out(drawing: &Drawing, wanted: Option<Paper>) -> (Paper, f64, [f64; 2]) {
    let Some(b) = bounds(&drawing.0) else { return (wanted.unwrap_or(PAPERS[0]), MM_PER_UNIT, [0.0, 0.0]) };
    let fit = |paper: Paper| {
        let edge = MARGIN + INSET;
        let (w, h) = (paper.1 - 2.0 * edge, paper.2 - 2.0 * edge);
        // The middle of the page, `h` high from the top.
        let middle = |scale: f64, h: f64| [edge + w / 2.0 - (b[0] + b[2]) / 2.0 * scale, edge + h / 2.0 - (b[1] + b[3]) / 2.0 * scale];
        let largest = |h: f64| {
            let most = (w / (b[2] - b[0])).min(h / (b[3] - b[1])) / MM_PER_UNIT;
            MM_PER_UNIT * ENLARGED.into_iter().find(|s| *s <= most).unwrap_or(most.min(1.0))
        };
        let corner = [paper.1 - MARGIN - BLOCK[0] - 2.0, paper.2 - MARGIN - BLOCK[1] - 2.0];
        let free = |scale: f64, by: [f64; 2]| !drawing.0.iter().map(|s| s.place(scale, by).bounds()).any(|s| s[2] > corner[0] && s[3] > corner[1]);
        // Over the whole page where that leaves the title block free, else above the block.
        let (all, above) = (largest(h), h - BLOCK[1] + INSET - 2.0);
        match middle(all, h) {
            by if free(all, by) => (paper, all, by),
            _ => (paper, largest(above), middle(largest(above), above)),
        }
    };
    match wanted {
        Some(paper) => fit(paper),
        None => {
            let tries: Vec<_> = PAPERS[..ISO].iter().map(|p| fit(*p)).collect();
            *tries.iter().find(|t| t.1 >= MM_PER_UNIT).unwrap_or(&tries[ISO - 1])
        }
    }
}

/// A text no wider than `room`: smaller first, then shortened.
fn squeezed(text: &str, size: f64, room: f64, bold: bool) -> (String, f64) {
    let text = text.replace(['\n', '\r', '\t'], " ");
    let size = (size * room / width(&text, size, bold).max(1e-9)).clamp(size * 0.6, size);
    if width(&text, size, bold) <= room + 1e-6 {
        return (text, size);
    }
    let mut short: Vec<char> = text.chars().collect();
    while !short.is_empty() {
        short.pop();
        let s = format!("{}…", short.iter().collect::<String>().trim_end());
        if width(&s, size, bold) <= room {
            return (s, size);
        }
    }
    (String::new(), size)
}

fn frame(project: &Project, page: &Page, options: &Options) -> Drawing {
    let ink = if options.mono { Color::BLACK } else { Color(0x1f, 0x29, 0x37) };
    let soft = if options.mono { Color::BLACK } else { Color(0x6b, 0x72, 0x80) };
    let mut d = Drawing::default();
    d.path(rect(MARGIN, MARGIN, page.width - 2.0 * MARGIN, page.height - 2.0 * MARGIN), None, Some((ink, 0.35)));
    let (x, y) = (page.width - MARGIN - BLOCK[0], page.height - MARGIN - BLOCK[1]);
    let right = x + BLOCK[0];
    d.path(rect(x, y, BLOCK[0], BLOCK[1]), Some(Color::WHITE), Some((ink, 0.35)));
    let meta = |key: &str| project.meta.get(key).map_or("", |s| s.trim());

    // A cell is a small caption with the text below it.
    let mut cell = |x: f64, y: f64, w: f64, caption: &str, text: &str, size: f64, bold: bool| {
        d.text([x + 2.0, y + 1.3], caption, 1.9, Anchor::Start, Base::Top, false, false, soft);
        let (text, size) = squeezed(text, size, w - 4.0, bold);
        d.text([x + 2.0, y + 4.2 + (size - 2.8) * 0.4], &text, size, Anchor::Start, Base::Top, bold, false, ink);
    };
    let title = if meta("title").is_empty() { project.name.as_str() } else { meta("title") };
    cell(x, y, BLOCK[0], if meta("company").is_empty() { "Title" } else { meta("company") }, title, 4.6, true);
    cell(x, y + 11.0, 78.0, "Sheet", &page.title, 3.0, false);
    cell(x + 78.0, y + 11.0, 32.0, "Page", &format!("{} of {}", page.number, page.count), 3.0, false);
    let day = options.date.as_deref().map_or("", |s| s.split('T').next().unwrap_or(""));
    let date = if meta("date").is_empty() { day } else { meta("date") };
    let size = if (page.scale - 1.0).abs() < 1e-3 { page.paper.to_string() } else { format!("{}, {:.0} %", page.paper, page.scale * 100.0) };
    for (from, w, caption, text) in [(0.0, 30.0, "Date", date), (30.0, 24.0, "Revision", meta("revision")), (54.0, 24.0, "Size", &size), (78.0, 32.0, "Drawn with", "Electura")] {
        cell(x + from, y + 19.5, w, caption, text, 2.8, false);
    }
    for (a, b) in [([x, y + 11.0], [right, y + 11.0]), ([x, y + 19.5], [right, y + 19.5]), ([x + 30.0, y + 19.5], [x + 30.0, y + BLOCK[1]]), ([x + 54.0, y + 19.5], [x + 54.0, y + BLOCK[1]]), ([x + 78.0, y + 11.0], [x + 78.0, y + BLOCK[1]])] {
        d.line(&[a, b], ink, 0.2);
    }
    d
}

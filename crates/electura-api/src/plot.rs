//! Sheets on paper: SVG and PDF. A PDF travels as base64; the host tells the date.

use crate::args::{opt, project};
use crate::{Area, Command};
use electura_core::Project;
use electura_fab::{base64, set::file_name};
use electura_plot::{pages, pdf, svg, Options, Page, PAPERS};
use serde_json::{json, Value};

pub const AREA: Area = Area {
    commands: &[
        Command { name: "plot.papers", about: "The paper sizes a sheet can be plotted on, landscape, in millimetres.", run: |_| Ok(PAPERS.iter().map(|(name, w, h)| json!({ "name": name, "width": w, "height": h })).collect()) },
        Command { name: "plot.svg", about: "Sheets with a title block as SVG: {project, options?: {paper?, mono?, date?, sheet?}, config?} -> a page for every use of a sheet.", run: as_svg },
        Command { name: "plot.pdf", about: "The same as one PDF: {project, options?, config?} -> {name, data in base64, pages, notes}.", run: as_pdf },
    ],
    jobs: &[],
};

fn plotted(args: &Value) -> Result<(Project, Options, Vec<Page>), String> {
    let project = project(args)?;
    let options: Options = opt(args, "options")?.unwrap_or_default();
    let pages = pages(&project, &options)?;
    Ok((project, options, pages))
}

fn about(p: &Page) -> Value {
    json!({ "path": p.path, "title": p.title, "number": p.number, "count": p.count, "paper": p.paper, "width": p.width, "height": p.height, "scale": p.scale })
}

fn as_svg(args: &Value) -> Result<Value, String> {
    let (project, _, pages) = plotted(args)?;
    let pages = pages.iter().map(|p| {
        let mut page = about(p);
        let sheet = p.title.rsplit(" / ").next().unwrap_or("");
        page["name"] = json!(format!("{}-{}-{}.svg", file_name(&project.name), p.number, file_name(sheet)));
        page["svg"] = json!(svg::write(p));
        page
    });
    Ok(json!({ "pages": pages.collect::<Vec<_>>() }))
}

fn as_pdf(args: &Value) -> Result<Value, String> {
    let (project, options, pages) = plotted(args)?;
    let file = pdf::write(&pages, &project.name, options.date.as_deref());
    let mut notes = Vec::new();
    if !file.missing.is_empty() {
        let letters: Vec<String> = file.missing.iter().map(char::to_string).collect();
        notes.push(format!("The PDF shows '?' for characters its fonts do not have: {}. The SVG has them.", letters.join(" ")));
    }
    Ok(json!({
        "name": format!("{}.pdf", file_name(&project.name)),
        "data": base64::encode(&file.data),
        "pages": pages.iter().map(about).collect::<Vec<_>>(),
        "notes": notes,
    }))
}

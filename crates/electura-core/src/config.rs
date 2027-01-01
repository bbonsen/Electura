//! Board configurations: one schematic, several products.
//!
//! A [`Configuration`] uses one layout and says which components are fitted. [`resolve`] turns a
//! project and a configuration into a project with one board and one choice of what is fitted, so
//! that checks, placement, routing and fabrication need not know that there are others. Whoever
//! changes the board of such a project hands it to [`store`] afterwards.
//!
//! The schematic is the same in every configuration. Fitting goes by component and not by part,
//! because a sheet that is used twice has its parts once and its components twice; that is why it
//! travels in [`Project::fitting`] and not in `Part::dnp`.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use crate::board::{sync, SyncReport};
use crate::model::*;
use crate::netlist::{netlist, Component};

fn find<'a>(project: &'a Project, config: &str) -> Result<&'a Configuration, String> {
    project.configurations.iter().find(|c| c.id == config).ok_or_else(|| format!("the project has no configuration '{config}'"))
}

/// Where the layout of a configuration stands in `Project::layouts`; `None` for the first layout,
/// which is `Project::board`.
fn layout_of(project: &Project, config: &str) -> Result<Option<usize>, String> {
    let config = find(project, config)?;
    let Some(id) = &config.layout else { return Ok(None) };
    let at = project.layouts.iter().position(|l| l.id == *id);
    at.map(Some).ok_or_else(|| format!("configuration '{}' uses layout '{id}', which the project does not have", config.name))
}

/// The project as one configuration sees it: `board` is the layout it uses and `fitting` what it
/// fits. The chosen layout is no longer among `layouts`, so that it is there only once.
///
/// This is for working with, not for saving: the file is written from the result of [`store`].
pub fn resolve(project: &Project, config: &str) -> Result<Project, String> {
    let at = layout_of(project, config)?;
    let mut out = project.clone();
    out.fitting = find(project, config)?.fitted.clone();
    if let Some(i) = at {
        out.board = Some(out.layouts.remove(i).board);
    }
    Ok(out)
}

/// Undo [`resolve`]: put the board of `changed` back into the place of the layout that `config`
/// uses in `original`, the project that was resolved. Everything else is as it is in `changed`.
pub fn store(original: &Project, config: &str, mut changed: Project) -> Result<Project, String> {
    changed.fitting.clear();
    if let Some(i) = layout_of(original, config)? {
        let id = original.layouts[i].id.clone();
        let board = changed.board.take().ok_or_else(|| format!("layout '{id}' has lost its board"))?;
        changed.board = original.board.clone();
        changed.layouts.insert(i.min(changed.layouts.len()), Layout { id, board });
    }
    Ok(changed)
}

// ---------------------------------------------------------------------------------------------
// Configurations and layouts as a whole. Commands name the first layout, which has no id, `FIRST`.

/// How the first layout, `Project::board`, is named where an id of a layout is asked for.
pub const FIRST: &str = "";

/// Supplies footprints that are not in the project, see [`crate::board::sync`].
pub type Footprints<'a> = &'a dyn Fn(&str) -> Option<Footprint>;

/// What a configuration does with a component.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Use {
    Fitted,
    /// It keeps its pads and tracks, and is missing from the parts list and the placement file.
    NotFitted,
    /// The layout has no place for it.
    LeftOut,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigurationInfo {
    pub id: Id,
    pub name: String,
    /// The layout it uses, [`FIRST`] for the first one.
    pub layout: Id,
    /// The project does not have that layout.
    pub lost: bool,
    pub fitted: usize,
    pub not_fitted: usize,
    pub left_out: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayoutInfo {
    pub id: Id,
    pub name: String,
    /// Width and height of the outline in mm; nothing without an outline.
    pub size: Option<[f64; 2]>,
    pub layers: usize,
    pub components: usize,
    /// Ids of the configurations that use it.
    pub used_by: Vec<Id>,
    /// What bringing it in step with the schematic would change; nothing when it is in step.
    pub behind: Option<SyncReport>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentRow {
    /// The key it has in `fitted` and `omitted`.
    pub source: String,
    #[serde(rename = "ref")]
    pub reference: String,
    pub value: String,
    pub footprint: String,
    /// What the part itself says, for a project without configurations.
    pub fitted: bool,
    /// One for each configuration, in their order.
    pub uses: Vec<Use>,
}

/// All components against all configurations, and the layouts.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub configurations: Vec<ConfigurationInfo>,
    /// The first layout first. Empty while the project has no board.
    pub layouts: Vec<LayoutInfo>,
    pub components: Vec<ComponentRow>,
}

fn layout<'a>(project: &'a Project, id: &str) -> Option<&'a Board> {
    match id {
        FIRST => project.board.as_ref(),
        id => project.layouts.iter().find(|l| l.id == id).map(|l| &l.board),
    }
}

fn need_layout(project: &Project, id: &str) -> Result<(), String> {
    layout(project, id).map(|_| ()).ok_or_else(|| match id {
        FIRST => "The project has no board yet. Create it first.".to_string(),
        id => format!("the project has no layout '{id}'"),
    })
}

/// The name of a layout, also of one that has none.
pub fn layout_name(project: &Project, id: &str) -> String {
    let own = layout(project, id).and_then(|b| b.name.as_deref()).map(str::trim).filter(|n| !n.is_empty());
    own.unwrap_or(if id == FIRST { "Main" } else { id }).to_string()
}

/// The ids of all layouts there are, the first one first.
pub fn layouts(project: &Project) -> Vec<Id> {
    project.board.iter().map(|_| FIRST.to_string()).chain(project.layouts.iter().map(|l| l.id.clone())).collect()
}

/// Work on the project with a layout in the place of the first one.
fn with_layout<T>(project: &mut Project, id: &str, work: impl FnOnce(&mut Project) -> T) -> Result<T, String> {
    need_layout(project, id)?;
    let Some(at) = project.layouts.iter().position(|l| l.id == id) else { return Ok(work(project)) };
    let first = project.board.replace(std::mem::take(&mut project.layouts[at].board));
    let result = work(project);
    project.layouts[at].board = std::mem::replace(&mut project.board, first).unwrap_or_default();
    Ok(result)
}

/// The components of the schematic as it is, without a word from any layout or configuration.
fn components(project: &Project) -> Vec<Component> {
    let plain = Project { board: None, fitting: BTreeMap::new(), ..project.clone() };
    netlist(&plain).components.into_iter().filter(|c| !c.reference.starts_with('#')).collect()
}

/// The components with these references or sources.
fn named<'a>(all: &'a [Component], wanted: &[String]) -> Result<Vec<&'a Component>, String> {
    let one = |w: &String| all.iter().find(|c| c.reference == *w || c.sources().contains(w)).ok_or_else(|| format!("the schematic has no component '{w}'"));
    wanted.iter().map(one).collect()
}

pub fn overview(project: &Project, footprints: Footprints) -> Overview {
    let all = components(project);
    let uses = |c: &Configuration, comp: &Component| {
        let sources = comp.sources();
        if layout(project, c.layout.as_deref().unwrap_or(FIRST)).is_some_and(|b| b.leaves_out(comp)) {
            Use::LeftOut
        } else if sources.iter().find_map(|s| c.fitted.get(s)).copied().unwrap_or(!comp.dnp) {
            Use::Fitted
        } else {
            Use::NotFitted
        }
    };
    let rows: Vec<ComponentRow> = all
        .iter()
        .map(|c| ComponentRow {
            source: c.sources().into_iter().next().unwrap_or_default(),
            reference: c.reference.clone(),
            value: c.value.clone(),
            footprint: c.footprint.clone(),
            fitted: !c.dnp,
            uses: project.configurations.iter().map(|k| uses(k, c)).collect(),
        })
        .collect();
    let configurations = project.configurations.iter().enumerate().map(|(i, c)| {
        let count = |u: Use| rows.iter().filter(|r| r.uses[i] == u).count();
        ConfigurationInfo {
            id: c.id.clone(),
            name: c.name.clone(),
            layout: c.layout.clone().unwrap_or_default(),
            lost: c.layout.as_deref().is_some_and(|id| layout(project, id).is_none()),
            fitted: count(Use::Fitted),
            not_fitted: count(Use::NotFitted),
            left_out: count(Use::LeftOut),
        }
    });
    let configurations = configurations.collect();
    let mut trial = project.clone();
    let layouts = layouts(project).into_iter().filter_map(|id| {
        let behind = with_layout(&mut trial, &id, |p| sync(p, footprints)).ok()?;
        let board = layout(project, &id)?;
        let b = crate::shape::bounds(board);
        Some(LayoutInfo {
            name: layout_name(project, &id),
            size: (board.outline.len() > 2).then(|| [b[2] - b[0], b[3] - b[1]]),
            layers: board.stackup.copper.len(),
            components: board.components.len(),
            used_by: project.configurations.iter().filter(|c| c.layout.as_deref().unwrap_or(FIRST) == id).map(|c| c.id.clone()).collect(),
            behind: Some(behind).filter(|r| !(r.added.is_empty() && r.removed.is_empty() && r.changed.is_empty())),
            id,
        })
    });
    Overview { configurations, layouts: layouts.collect(), components: rows }
}

fn new_id(prefix: &str, taken: impl Fn(&str) -> bool) -> Id {
    (1..).map(|n| format!("{prefix}{n}")).find(|id| !taken(id)).unwrap_or_default()
}

/// A name as it goes into the project: there is one, and no other of the same kind has it.
fn new_name<'a>(name: &str, what: &str, others: impl IntoIterator<Item = &'a str>) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(format!("A {what} needs a name."));
    }
    match others.into_iter().any(|o| o.to_lowercase() == name.to_lowercase()) {
        true => Err(format!("There is a {what} called {name} already.")),
        false => Ok(name.to_string()),
    }
}

fn own_layout(id: &str) -> Option<Id> {
    (id != FIRST).then(|| id.to_string())
}

/// Add a configuration. `like` is one to take the fitting from, and the layout when none is given.
///
/// A project without configurations is one product already. With the first one added, that product
/// becomes a configuration as well, "Standard", so that it is not lost sight of.
pub fn add(project: &mut Project, name: &str, layout: Option<&str>, like: Option<&str>) -> Result<Id, String> {
    let like = like.map(|id| find(project, id).cloned()).transpose()?;
    let layout = layout.map(str::to_string).or_else(|| like.as_ref().and_then(|c| c.layout.clone())).unwrap_or_default();
    if layout != FIRST {
        need_layout(project, &layout)?;
    }
    let name = new_name(name, "configuration", project.configurations.iter().map(|c| c.name.as_str()))?;
    if project.configurations.is_empty() {
        let first = if name.eq_ignore_ascii_case("standard") { "Main" } else { "Standard" };
        project.configurations.push(Configuration { id: "c1".into(), name: first.into(), ..Default::default() });
    }
    let id = new_id("c", |id| project.configurations.iter().any(|c| c.id == id));
    let (fitted, foreign) = like.map(|c| (c.fitted, c.foreign)).unwrap_or_default();
    project.configurations.push(Configuration { id: id.clone(), name, layout: own_layout(&layout), fitted, foreign });
    Ok(id)
}

/// Give a configuration another name or another layout.
pub fn change(project: &mut Project, config: &str, name: Option<&str>, layout: Option<&str>) -> Result<(), String> {
    find(project, config)?;
    let others = project.configurations.iter().filter(|c| c.id != config).map(|c| c.name.as_str());
    let name = name.map(|n| new_name(n, "configuration", others)).transpose()?;
    if let Some(id) = layout.filter(|id| *id != FIRST) {
        need_layout(project, id)?;
    }
    for c in project.configurations.iter_mut().filter(|c| c.id == config) {
        if let Some(name) = &name {
            c.name = name.clone();
        }
        if let Some(id) = layout {
            c.layout = own_layout(id);
        }
    }
    Ok(())
}

/// Take a configuration away. Its layout stays.
pub fn remove(project: &mut Project, config: &str) -> Result<(), String> {
    find(project, config)?;
    project.configurations.retain(|c| c.id != config);
    Ok(())
}

/// Add a layout: a copy of `from`, or without it an empty one, with the layers and rules of the
/// first layout and every component waiting below the outline.
pub fn add_layout(project: &mut Project, name: &str, from: Option<&str>, footprints: Footprints) -> Result<Id, String> {
    need_layout(project, from.unwrap_or(FIRST))?;
    let names: Vec<String> = layouts(project).iter().map(|id| layout_name(project, id)).collect();
    let name = new_name(name, "layout", names.iter().map(String::as_str))?;
    let source = layout(project, from.unwrap_or(FIRST)).cloned().unwrap_or_default();
    let board = match from {
        Some(_) => Board { name: Some(name), ..source },
        None => Board { name: Some(name), stackup: source.stackup, rules: source.rules, ..Default::default() },
    };
    let id = new_id("l", |id| project.layouts.iter().any(|l| l.id == id));
    project.layouts.push(Layout { id: id.clone(), board });
    if from.is_none() {
        with_layout(project, &id, |p| sync(p, footprints))?;
    }
    Ok(id)
}

pub fn rename_layout(project: &mut Project, id: &str, name: &str) -> Result<(), String> {
    need_layout(project, id)?;
    let names: Vec<String> = layouts(project).iter().filter(|l| *l != id).map(|l| layout_name(project, l)).collect();
    let name = new_name(name, "layout", names.iter().map(String::as_str))?;
    with_layout(project, id, |p| {
        if let Some(b) = &mut p.board {
            b.name = Some(name);
        }
    })
}

/// Take away a layout no configuration uses. When it is the first one, the next takes its place.
pub fn remove_layout(project: &mut Project, id: &str) -> Result<(), String> {
    need_layout(project, id)?;
    if let Some(c) = project.configurations.iter().find(|c| c.layout.as_deref().unwrap_or(FIRST) == id) {
        return Err(format!("The configuration {} uses this layout. Give it another one first.", c.name));
    }
    if layouts(project).len() < 2 {
        return Err("This is the only layout.".into());
    }
    if id != FIRST {
        project.layouts.retain(|l| l.id != id);
        return Ok(());
    }
    let next = project.layouts.remove(0);
    project.board = Some(next.board);
    for c in project.configurations.iter_mut().filter(|c| c.layout.as_ref() == Some(&next.id)) {
        c.layout = None;
    }
    Ok(())
}

/// Say of components, by reference or source, whether a configuration fits them.
pub fn fit(project: &mut Project, config: &str, wanted: &[String], fitted: bool) -> Result<(), String> {
    let board = find(project, config)?.layout.clone().unwrap_or_default();
    let all = components(project);
    let chosen = named(&all, wanted)?;
    if fitted {
        if let Some(c) = chosen.iter().find(|c| layout(project, &board).is_some_and(|b| b.leaves_out(c))) {
            return Err(format!("The layout {} leaves {} out. Take it in again first.", layout_name(project, &board), c.reference));
        }
    }
    for k in project.configurations.iter_mut().filter(|k| k.id == config) {
        for c in &chosen {
            let sources = c.sources();
            k.fitted.retain(|s, _| !sources.contains(s));
            // Only what differs from the part's own mark is kept.
            if fitted == c.dnp {
                k.fitted.extend(sources.into_iter().next().map(|s| (s, fitted)));
            }
        }
    }
    Ok(())
}

/// Leave components, by reference or source, out of a layout, or take them in again. One that is left
/// out goes from the layout at once; its tracks stay. One that is taken in again waits below the
/// outline, as after [`crate::board::sync`].
pub fn leave_out(project: &mut Project, id: &str, wanted: &[String], out: bool, footprints: Footprints) -> Result<(), String> {
    need_layout(project, id)?;
    let all = components(project);
    let chosen = named(&all, wanted)?;
    with_layout(project, id, |p| {
        let Some(board) = &mut p.board else { return };
        for c in chosen {
            let sources = c.sources();
            board.omitted.retain(|s| !sources.contains(s));
            if out {
                board.omitted.extend(sources.first().cloned());
                board.components.retain(|b| b.free || !(sources.contains(&b.source) || b.source.is_empty() && b.reference == c.reference));
            }
        }
        if !out {
            sync(p, footprints);
        }
    })
}

/// Bring every layout in step with the schematic, each on its own, and forget what configurations
/// and layouts say about components that are gone. Gives what changed, by layout.
pub fn sync_all(project: &mut Project, footprints: Footprints) -> Vec<(Id, SyncReport)> {
    let known: BTreeSet<String> = components(project).iter().flat_map(Component::sources).collect();
    // Another program may say something about symbols that are no components, such as supplies.
    let parts: BTreeSet<&str> = project.sheets.iter().flat_map(|s| &s.parts).map(|p| p.id.as_str()).collect();
    for c in &mut project.configurations {
        c.fitted.retain(|s, _| known.contains(s));
        for kept in c.foreign.values_mut() {
            kept.retain(|s, _| known.contains(s) || s.rsplit_once('|').is_none_or(|(_, id)| parts.contains(id)));
        }
    }
    for b in project.board.iter_mut().chain(project.layouts.iter_mut().map(|l| &mut l.board)) {
        b.omitted.retain(|s| known.contains(s));
    }
    layouts(project).into_iter().filter_map(|id| with_layout(project, &id, |p| sync(p, footprints)).ok().map(|r| (id, r))).collect()
}

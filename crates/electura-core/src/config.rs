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

use crate::model::*;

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

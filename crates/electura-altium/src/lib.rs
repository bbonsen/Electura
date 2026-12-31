//! Altium Designer files (.PrjPcb, .SchDoc, .PcbDoc, .SchLib, .PcbLib) as Electura projects.
//!
//! The formats are not published by Altium. What is known of them here comes from the
//! documentation of the KiCad project, from vadmium's python-altium notes (WTFPL), and from
//! AltiumSharp (issus, MIT) and altium_js (gsuberland, MIT); no code was taken from any of them.
//! The container is described by Microsoft in [MS-CFB].

mod board;
pub mod cfb;
mod export;
mod inflate;
mod library;
mod notes;
mod project;
mod record;
mod schematic;
mod text;

use electura_core::{Footprint, Project, Symbol};

/// A file of a design, by its path in the folder of the design.
#[derive(Clone, Copy, Debug)]
pub struct File<'a> {
    pub name: &'a str,
    pub data: &'a [u8],
}

#[derive(Clone, Debug, PartialEq)]
pub struct ImportResult {
    pub project: Project,
    /// What could not be carried over as it was, in words for the user.
    pub warnings: Vec<String>,
}

/// Import a design: any number of sheets (.SchDoc) and a board (.PcbDoc), with the project file
/// (.PrjPcb) that says which of them belong together and how their nets are joined. Without a
/// project file everything in `files` is taken as one design. Files of other kinds are passed over.
///
/// `root` is the one of `files` to start from: a project; a sheet, which brings those that its sheet
/// symbols show; or a board alone. The project is named after it, or after the first file.
pub fn import_project(files: &[File], root: Option<&str>) -> Result<ImportResult, String> {
    project::import(files, root)
}

/// The symbols or the footprints of a library.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub symbols: Vec<Symbol>,
    pub footprints: Vec<Footprint>,
    pub warnings: Vec<String>,
}

/// Read a library of symbols (.SchLib) or of footprints (.PcbLib).
pub fn import_library(file: &File) -> Result<Library, String> {
    library::import(file)
}

pub use export::Exported;

/// Write a project as files of Altium Designer. `find` gives footprints that the project does not
/// have itself.
pub fn export_project(project: &Project, find: &dyn Fn(&str) -> Option<Footprint>) -> Exported {
    export::project(project, find)
}

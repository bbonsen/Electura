//! Sheets on paper. Every use of every sheet becomes a page with a frame and a title block, drawn the
//! way the schematic editor draws it (`ui/src/render.js`), on white.
//!
//! [`pages`] turns a project into pages, made of paths and text in millimetres; [`svg::write`] and
//! [`pdf::write`] put them in a file. A sheet gets the smallest ISO paper it fits on at its true size,
//! where ten units of the editor are 2.54 mm, and is enlarged there in steps, to twice the size at
//! most: at its true size the text is little over a millimetre high. On a paper that was asked for it
//! is reduced when it has to be.

mod drawing;
mod font;
mod page;
pub mod pdf;
mod shape;
mod sheet;
pub mod svg;

pub use page::{pages, Options, Page, PAPERS};
pub use shape::{Anchor, Color, Image, Seg, Shape};

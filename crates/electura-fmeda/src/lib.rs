//! FMEDA: failure modes, effects and diagnostic analysis of a design, for ISO 26262 and IEC 61508.
//!
//! [`draft()`] fills in what the parts list allows, a person decides what each failure does, and
//! [`calculate`] works out the metrics. What is not known stays open and is a finding; it never
//! counts as zero. The formulas are in `calc.rs`, the data in `classes.rs`.

mod calc;
mod check;
pub mod classes;
mod classify;
mod draft;
mod report;
mod table;
mod xlsx;

pub use calc::{calculate, Contributor, Fmeda, GoalResult, Metric, ModeResult, PartResult, Split, Verdict};
pub use check::Issue;
pub use classify::classify;
pub use draft::{confirm, draft, judge, DraftOptions, Drafted, Judgement};
pub use report::{csv, workbook};
pub use table::{import, Imported};

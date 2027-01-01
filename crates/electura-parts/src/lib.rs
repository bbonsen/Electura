//! Part suppliers behind one interface, and what the parts of a design cost.
//!
//! Every source says how it is asked and reads what it answers ([`source::Source`]); a part looks the
//! same whichever source it is from ([`Found`]). [`cost`] works out from such parts what a number of
//! boards costs, and [`fit`] which symbols and footprints of a library could belong to one. [`team`] is the
//! library of approved parts of a company, and what in a design is not in it.
//!
//! The crate has no network access and never sees a key. The host sends the requests, and
//! [`source::Access`] tells it which key goes where.

pub mod cost;
pub mod fit;
pub mod list;
pub mod part;
pub mod source;
pub mod team;

pub use part::{Found, PriceStep};

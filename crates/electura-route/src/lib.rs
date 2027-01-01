//! Routing by hand, with help: a track that pushes others aside as it is drawn, goes around what is
//! locked, and never comes closer to anything than the rules allow. Also dragging of what is there,
//! both tracks of a differential pair at once, and making a track longer until it is as long as others.
//!
//! - [`Session`]: something being drawn or dragged. It keeps the board in a form made for looking up
//!   what is near, so that a step of the pointer costs a few milliseconds.
//!
//! Every distance is measured the way the design rule check does it (`electura_core::drc`), and what
//! is shown was checked as a whole before: outlines and ways are only offers.

mod build;
mod curve;
mod drag;
mod figure;
mod pair;
mod path;
mod push;
mod round;
mod session;
mod tune;
mod world;

pub use build::Patch;
pub use curve::Limited;
pub use figure::{Posture, P};
pub use round::{round, Round};
pub use session::{Begin, Blocked, How, Mode, Session, Step};
pub use tune::Wish;
pub use world::Named;

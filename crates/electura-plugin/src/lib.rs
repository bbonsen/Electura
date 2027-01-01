//! Plugins for Electura.
//!
//! A plugin is one WebAssembly file with its description ([`Manifest`]) inside. Electura runs it in a
//! web worker, in the desktop app and in the browser alike. This crate is what the hosts have in
//! common, without files, network or clock:
//!
//! * [`manifest`]: what a plugin adds and what it may do, and the question the user is asked;
//! * [`module`]: the file, read and made safe to run: one import, limited memory;
//! * [`reply`]: what a plugin gives back, checked against what it may do;
//! * [`guest`]: the other side, for plugins written in Rust.
//!
//! # How a plugin is talked to
//!
//! Text goes through the plugin's memory, as JSON in UTF-8, in the way Electura's own core is called.
//! The plugin exports its `memory` and
//!
//! * `el_alloc(len) -> ptr`: room for `len` bytes;
//! * `el_call(ptr, len) -> ptr`: answer the request there, which now belongs to the plugin. The answer
//!   starts with its length in bytes as a little-endian `u32`. It has to stay in place until the next call.
//!
//! It imports one function at most, `electura.host(ptr, len) -> ptr`: run a command of Electura,
//! `{"cmd", "args"}`, and get `{"ok"}` or `{"error"}`, written in the same form into room that
//! `el_alloc` gave. That is all a plugin can reach. What goes beyond the design (network, files) is
//! asked for in the answer as `next`; the host does it, when the plugin may, and calls again with what
//! came of it.

pub mod guest;
pub mod manifest;
pub mod module;
pub mod reply;

pub use manifest::{Manifest, May};

/// The version of what is described here. A plugin names the one it was made for.
pub const PROTOCOL: u32 = 1;

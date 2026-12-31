//! `hub-pipe` — what Hub and the programs of this workspace say to each other (ADR-0075).
//!
//! Hub writes to the standard input of a program and reads its standard output. Each line is a
//! notification of JSON-RPC 2.0, so nobody waits for an answer. The standard error is for the
//! log. `README.md` of this crate has all messages.
//!
//! Hub's side is [`line`], [`read`] and [`quit`], as `hub-supervisor` carries the lines. The side of a
//! program is [`Pipe`].

#![forbid(unsafe_code)]

mod app;
pub mod comic;
pub mod compositor;
pub mod files;
mod message;
pub mod music;
pub mod photo;

pub use app::{Heard, Pipe};
pub use message::{PROTOCOL, line, quit, read};

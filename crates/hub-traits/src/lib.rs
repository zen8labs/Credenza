//! `hub-traits` — the platform **ports** for the frontend core (ADR-0013).
//!
//! This crate is the hexagon's boundary: it declares the interfaces the
//! frontend application core needs from *any* platform, and nothing else. The
//! dependency arrow always points here — `hub-core` depends only on
//! `hub-traits`, and the domain crates (e.g. `hub-players`) on the two, while adapters
//! (`hub-desktop` today; `hub-web`/handheld targets later) implement these
//! ports. A new target is a new adapter crate, not a change to the core.
//!
//! The ports mirror what the launcher model (ADR-0012) actually needs:
//!
//! | Port                      | Direction      | Implemented by | Consumed by |
//! |---------------------------|----------------|----------------|-------------|
//! | [`Clock`]                 | core → platform | adapter        | core        |
//! | [`InputSource`]           | core → platform | adapter        | core        |
//! | [`Supervisor`]            | core → platform | adapter        | adapter     |
//! | [`FileSystem`]            | core → platform | adapter        | core        |
//! | [`Renderer`]              | core → platform | adapter        | core        |
//!
//! Everything here is **pure and dependency-light**: only `std` and `thiserror`
//! (a derive macro, not a platform). There is no dependency on any concrete
//! platform crate — no Slint, SDL, `winit` or `wgpu`. A port
//! that needed one of those would belong in an adapter, not here.
//!
//! Domain *types* (the library model, the view/frame model, resume points)
//! belong to `hub-core`, not to the ports. Where a port must name such a type,
//! it does so through an associated type (see [`Renderer::Frame`]) so that
//! `hub-traits` never has to depend on the core.

#![forbid(unsafe_code)]

pub mod answers;
pub mod clock;
pub mod cue;
pub mod fs;
pub mod http;
pub mod input;
pub mod process;
pub mod render;

pub use answers::{Answers, KeptAnswer};
pub use clock::{Clock, Timestamp};
pub use cue::Cue;
pub use fs::{DirEntry, FileSystem, ReadSeek, Stamp, StorageError};
pub use http::{Downloads, HttpClient, HttpError, HttpResponse};
pub use input::{Control, Device, Gamepad, InputSource, Key, NavInput, Pressed, Target, Way};
pub use process::{Ended, LaunchError, LaunchPlan, Report, Reporter, Running, Scripts, Supervisor};
pub use render::Renderer;

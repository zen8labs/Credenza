//! `hub-players` — the players that Hub hands content to, a module for each (ADR-0044):
//!
//! | Content | Player |
//! |---|---|
//! | Games | [`retroarch`], the one that comes with Hub, or an [`emulator`] |
//! | Games for the PC | Themselves, see [`pc`] |
//! | Videos | [`mpv`] |
//! | Music | [`music`], the `music-player` |
//! | Comics | [`comic`], the `comic-reader` |
//! | Photos | [`photo`], the `photo-viewer` |
//!
//! [`compositor`] shows the player of a game in a part of the screen.
//! [`files`] is no player, but the `file-explorer`, which is started like one.
//!
//! Each knows what to start for an item, as a [`LaunchPlan`](hub_traits::LaunchPlan), and
//! understands what its player says. Nothing here starts a process: that is up to
//! `hub-supervisor`, and letting go of input and sound to the adapter.

#![forbid(unsafe_code)]

pub mod bios;
pub mod checksum;
pub mod comic;
pub mod compositor;
pub mod download;
pub mod emulator;
pub mod files;
pub mod graphics;
pub mod mpv;
pub mod music;
pub mod output;
pub mod pc;
pub mod photo;
pub mod retroarch;

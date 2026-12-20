//! UI lifetime only. Setup, removal and CLI processes share the executable
//! but never register a running desktop session.
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
pub(crate) use macos::{Instance, active_at, at, current, register};
#[cfg(windows)]
pub(crate) use windows::{Instance, active_at, at, current, register};

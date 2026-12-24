//! Versioned, data-only extensions. File contents never select executable code.
mod action;
mod registry;
mod source;
#[cfg(test)]
mod tests;
use anyhow::{Result, ensure};
pub use registry::*;
pub use source::load;

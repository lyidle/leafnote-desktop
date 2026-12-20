//! Error messages shown before the editor binary has been unpacked.
#[path = "common.rs"]
mod common;
include!(concat!(env!("OUT_DIR"), "/launch_catalog.rs"));

pub fn tr(key: &'static str) -> &'static str {
    common::lookup(key, common::preferred())
}

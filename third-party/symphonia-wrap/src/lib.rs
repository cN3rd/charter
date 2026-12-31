//! A facade over `symphonia`, built once as an optimised shared library so dev builds decode at
//! usable speed. See this crate's README.
#![expect(
    clippy::pub_use,
    reason = "re-exporting symphonia unchanged is this crate's whole purpose"
)]

pub use symphonia::*;

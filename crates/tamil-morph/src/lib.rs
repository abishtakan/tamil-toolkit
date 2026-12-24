//! Foundations for literary Tamil morphology, lemmatization, and case analysis.
//!
//! The standalone Rust stemmer is available in every feature configuration.
#![forbid(unsafe_code)]

#[cfg(feature = "analyze")]
mod analyze;
#[doc(hidden)]
pub mod clitic;
#[cfg(feature = "compound")]
mod compound;
mod fast_tamil;
#[cfg(feature = "generate")]
mod generate;
#[doc(hidden)]
pub mod lexicon_bridge;
#[cfg(feature = "analyze")]
mod nominal;
mod stem;
pub mod tables;
mod types;
#[cfg(feature = "analyze")]
mod verbal;
#[cfg(feature = "analyze")]
pub use analyze::morph_analyze;
#[cfg(feature = "compound")]
pub use compound::morph_split_compound;
#[cfg(feature = "generate")]
pub use generate::morph_generate;
pub use stem::morph_stem;
pub use types::*;

/// The cross-runtime morphology suite is active.
pub const STATUS: &str = "active";

/// Runs the README examples as doctests.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
struct ReadmeDoctests;

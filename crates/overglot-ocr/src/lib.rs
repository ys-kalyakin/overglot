//! Local subtitle OCR.
//!
//! Implements the PP-OCRv6 engine behind the `OcrEngine` contract from
//! `overglot-core`, plus model management and text normalization.
#![forbid(unsafe_code)]

pub mod engine;
pub mod lexicon;
pub mod models;
pub mod text;

// The build-script lexicon logic is unit-tested from this crate.
#[cfg(test)]
#[path = "../build/lexicon.rs"]
mod build_lexicon;

/// Crate name used by startup diagnostics and tests.
pub const NAME: &str = "overglot-ocr";

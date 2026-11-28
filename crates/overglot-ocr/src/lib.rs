//! Local subtitle OCR.
//!
//! Implements the PP-OCRv6 engine behind the `OcrEngine` contract from
//! `overglot-core`, plus model management, lexicon installation, and text
//! normalization.
#![forbid(unsafe_code)]

pub mod engine;
pub mod lexicon;
pub mod lexicon_install;
pub mod models;
pub mod text;

/// Crate name used by startup diagnostics and tests.
pub const NAME: &str = "overglot-ocr";

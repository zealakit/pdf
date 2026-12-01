#![deny(clippy::unwrap_used, clippy::expect_used)]
#![forbid(unsafe_code)]

//! Unified pure-Rust PDF processing and rendering suite (`zealakit-pdf`).

pub use pdf_common as common;
pub use pdf_common::error::{PdfDomain, PdfWasmError};

#[cfg(feature = "core")]
pub use pdf_core_wasm as core;

#[cfg(feature = "render")]
pub use pdf_render_wasm as render;

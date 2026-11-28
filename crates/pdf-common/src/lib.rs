#![deny(clippy::unwrap_used, clippy::expect_used)]

pub mod affine;
pub mod cycle_guard;
pub mod decompression_guard;
pub mod error;
pub mod limits;
pub mod wasm_abi;

pub use affine::{css_px_to_pdf_pt, page_css_size, pdf_pt_to_css_px, PdfPoint, PdfRectPt};
pub use cycle_guard::ObjGraphGuard;
pub use decompression_guard::BoundedWriter;
pub use error::{PdfDomain, PdfWasmError};
pub use limits::{
    DEFAULT_MAX_INPUT_BYTES, DEFAULT_MAX_OBJECT_DEPTH, DEFAULT_MAX_PAGE_COUNT,
    DEFAULT_MAX_STREAM_BYTES, DEFAULT_MAX_TOTAL_DECOMPRESSED_BYTES, MAX_CANVAS_AREA_PX,
};

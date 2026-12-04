#![deny(clippy::unwrap_used, clippy::expect_used)]

pub mod encode;
pub mod rasterizer;

use pdf_common::error::{PdfDomain, PdfWasmError};
use pdf_common::wasm_abi::{with_input_bytes, write_err, write_ok};
use serde_json::json;

pub use pdf_common::wasm_abi::{
    alloc_bytes, dealloc_bytes, result_header_ptr, shrink_last_output,
};

#[no_mangle]
pub extern "C" fn pdf_render_page(
    pdf_ptr: u32,
    pdf_len: u32,
    page_index: u32,
    opts_ptr: u32,
    opts_len: u32,
) -> u32 {
    let opts: rasterizer::RenderOpts = match with_input_bytes(opts_ptr, opts_len, |raw| {
        if raw.is_empty() {
            Ok(rasterizer::RenderOpts::default())
        } else {
            serde_json::from_slice(raw).map_err(|e| {
                PdfWasmError::new(
                    "PDF1006_INVALID_TOOL_ARGS",
                    PdfDomain::Render,
                    true,
                    format!("Invalid render options JSON: {e}"),
                    json!({}),
                )
            })
        }
    }) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };

    with_input_bytes(pdf_ptr, pdf_len, |bytes| {
        match rasterizer::render_pdf_page(bytes, page_index as usize, &opts) {
            Ok((out, meta)) => write_ok(out, serde_json::to_vec(&meta).unwrap_or_default()),
            Err(e) => write_err(&e),
        }
    })
}

#![deny(clippy::unwrap_used, clippy::expect_used)]

pub mod decrypt;
pub mod inspect;
pub mod parser;
pub mod store;

use pdf_common::error::{PdfDomain, PdfWasmError};
use pdf_common::limits::{
    DEFAULT_MAX_INPUT_BYTES, DEFAULT_MAX_OBJECT_DEPTH, DEFAULT_MAX_PAGE_COUNT,
    DEFAULT_MAX_STREAM_BYTES, DEFAULT_MAX_TOTAL_DECOMPRESSED_BYTES,
};
use pdf_common::wasm_abi::{with_input_bytes, write_err, write_ok};
use serde::Deserialize;
use serde_json::json;

pub use pdf_common::wasm_abi::{alloc_bytes, dealloc_bytes, result_header_ptr};

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenSafetyLimits {
    pub max_input_bytes: Option<usize>,
    pub max_page_count: Option<usize>,
    pub max_stream_bytes: Option<usize>,
    pub max_total_decompressed_bytes: Option<usize>,
    pub max_object_depth: Option<usize>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenOptions {
    pub password: Option<String>,
    pub limits: Option<OpenSafetyLimits>,
}

#[derive(Debug, Clone, Copy)]
pub struct ResolvedLimits {
    pub max_input_bytes: usize,
    pub max_page_count: usize,
    pub max_stream_bytes: usize,
    pub max_total_decompressed_bytes: usize,
    pub max_object_depth: usize,
}

impl Default for ResolvedLimits {
    fn default() -> Self {
        Self {
            max_input_bytes: DEFAULT_MAX_INPUT_BYTES,
            max_page_count: DEFAULT_MAX_PAGE_COUNT,
            max_stream_bytes: DEFAULT_MAX_STREAM_BYTES,
            max_total_decompressed_bytes: DEFAULT_MAX_TOTAL_DECOMPRESSED_BYTES,
            max_object_depth: DEFAULT_MAX_OBJECT_DEPTH,
        }
    }
}

impl From<&OpenOptions> for ResolvedLimits {
    fn from(opts: &OpenOptions) -> Self {
        let mut d = Self::default();
        if let Some(ref l) = opts.limits {
            if let Some(v) = l.max_input_bytes {
                d.max_input_bytes = v;
            }
            if let Some(v) = l.max_page_count {
                d.max_page_count = v;
            }
            if let Some(v) = l.max_stream_bytes {
                d.max_stream_bytes = v;
            }
            if let Some(v) = l.max_total_decompressed_bytes {
                d.max_total_decompressed_bytes = v;
            }
            if let Some(v) = l.max_object_depth {
                d.max_object_depth = v;
            }
        }
        d
    }
}

pub fn open_document(bytes: &[u8], opts: &OpenOptions) -> Result<u32, PdfWasmError> {
    let limits = ResolvedLimits::from(opts);
    let (document, security) =
        parser::parse_pdf_document(bytes, opts.password.as_deref(), &limits)?;
    let ctx = store::PdfDocContext {
        raw_bytes: bytes.to_vec(),
        document,
        security,
    };
    Ok(store::insert_handle(ctx))
}

#[no_mangle]
pub extern "C" fn pdf_open(ptr: u32, len: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts_res: Result<OpenOptions, PdfWasmError> = with_input_bytes(opts_ptr, opts_len, |raw| {
        if raw.is_empty() {
            Ok(OpenOptions::default())
        } else {
            serde_json::from_slice(raw).map_err(|e| {
                PdfWasmError::new(
                    "PDF1006_INVALID_TOOL_ARGS",
                    PdfDomain::Runtime,
                    true,
                    format!("Invalid open options JSON: {e}"),
                    json!({}),
                )
            })
        }
    });

    let opts = match opts_res {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };

    with_input_bytes(ptr, len, |bytes| match open_document(bytes, &opts) {
        Ok(handle_id) => {
            let page_count = store::with_handle(handle_id, |ctx| Ok(ctx.document.pages.len()))
                .unwrap_or(0);
            let meta = serde_json::to_vec(&json!({
                "handleId": handle_id,
                "pageCount": page_count
            }))
            .unwrap_or_default();
            write_ok(Vec::new(), meta)
        }
        Err(e) => write_err(&e),
    })
}

#[no_mangle]
pub extern "C" fn pdf_close(handle_id: u32) -> u32 {
    match store::remove_handle(handle_id) {
        Ok(()) => write_ok(Vec::new(), b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_inspect(handle_id: u32) -> u32 {
    let res = store::with_handle(handle_id, inspect::inspect_document);
    match res {
        Ok(inspection) => {
            let meta = serde_json::to_vec(&inspection).unwrap_or_default();
            write_ok(Vec::new(), meta)
        }
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_extract_outline(handle_id: u32) -> u32 {
    let res = store::with_handle(handle_id, inspect::extract_outline);
    match res {
        Ok(nodes) => {
            let meta = serde_json::to_vec(&nodes).unwrap_or_default();
            write_ok(Vec::new(), meta)
        }
        Err(e) => write_err(&e),
    }
}

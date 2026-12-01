#![deny(clippy::unwrap_used, clippy::expect_used)]

pub mod archival;
pub mod cms;
pub mod decrypt;
pub mod diff;
pub mod edits;
pub mod export_ir;
pub mod fonts;
pub mod forms;
pub mod generate;
pub mod html;
pub mod incremental;
pub mod inspect;
pub mod latex;
pub mod manipulate;
pub mod ocg;
pub mod ocr;
pub mod optimize;
pub mod pagination;
pub mod parser;
pub mod pdf_to_html;
pub mod pdf_to_latex;
pub mod pdf_to_md;
pub mod redact;
pub mod store;
pub mod tables;
pub mod text;

use pdf_common::error::{PdfDomain, PdfWasmError};
use pdf_common::limits::{
    DEFAULT_MAX_INPUT_BYTES, DEFAULT_MAX_OBJECT_DEPTH, DEFAULT_MAX_PAGE_COUNT,
    DEFAULT_MAX_STREAM_BYTES, DEFAULT_MAX_TOTAL_DECOMPRESSED_BYTES,
};
use pdf_common::wasm_abi::{with_input_bytes, write_err, write_ok};
use serde::de::DeserializeOwned;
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
    pub allow_encrypted_inspect: Option<bool>,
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
    let (document, security) = parser::parse_pdf_document_with_opts(
        bytes,
        opts.password.as_deref(),
        opts.allow_encrypted_inspect.unwrap_or(false),
        &limits,
    )?;
    let ctx = store::PdfDocContext {
        raw_bytes: bytes.to_vec(),
        document,
        security,
    };
    Ok(store::insert_handle(ctx))
}

fn parse_opts_json<T: DeserializeOwned + Default>(
    opts_ptr: u32,
    opts_len: u32,
) -> Result<T, PdfWasmError> {
    with_input_bytes(opts_ptr, opts_len, |raw| {
        if raw.is_empty() {
            Ok(T::default())
        } else {
            serde_json::from_slice(raw).map_err(|e| {
                PdfWasmError::new(
                    "PDF1006_INVALID_TOOL_ARGS",
                    PdfDomain::Runtime,
                    true,
                    format!("Invalid options JSON: {e}"),
                    json!({}),
                )
            })
        }
    })
}

fn parse_opts_required<T: DeserializeOwned>(opts_ptr: u32, opts_len: u32) -> Result<T, PdfWasmError> {
    with_input_bytes(opts_ptr, opts_len, |raw| {
        serde_json::from_slice(raw).map_err(|e| {
            PdfWasmError::new(
                "PDF1006_INVALID_TOOL_ARGS",
                PdfDomain::Runtime,
                true,
                format!("Invalid options JSON: {e}"),
                json!({}),
            )
        })
    })
}

#[no_mangle]
pub extern "C" fn pdf_open(ptr: u32, len: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_json::<OpenOptions>(opts_ptr, opts_len) {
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
    match store::with_handle(handle_id, inspect::inspect_document) {
        Ok(v) => write_ok(Vec::new(), serde_json::to_vec(&v).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_extract_outline(handle_id: u32) -> u32 {
    match store::with_handle(handle_id, inspect::extract_outline) {
        Ok(v) => write_ok(Vec::new(), serde_json::to_vec(&v).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_extract_text(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_json::<text::ExtractTextOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| text::extract_text(ctx, &opts)) {
        Ok(v) => write_ok(Vec::new(), serde_json::to_vec(&v).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_search(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_required::<text::SearchTextOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| text::search_text(ctx, &opts)) {
        Ok(v) => write_ok(Vec::new(), serde_json::to_vec(&v).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_extract_tables(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_json::<tables::ExtractTablesOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| tables::extract_tables(ctx, &opts)) {
        Ok(v) => write_ok(Vec::new(), serde_json::to_vec(&v).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_split(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_required::<manipulate::SplitOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| manipulate::split_pdf(ctx, &opts)) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_merge(
    handles_ptr: u32,
    handles_len: u32,
    opts_ptr: u32,
    opts_len: u32,
) -> u32 {
    let handle_ids: Vec<u32> = match parse_opts_required(handles_ptr, handles_len) {
        Ok(h) => h,
        Err(e) => return write_err(&e),
    };
    let opts: manipulate::MergeOpts = match parse_opts_json(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    let mut contexts_res = Vec::with_capacity(handle_ids.len());
    // Collect merged bytes inside nested handle access
    fn run_merge(
        ids: &[u32],
        acc: &mut Vec<*const store::PdfDocContext>,
        opts: &manipulate::MergeOpts,
    ) -> Result<Vec<u8>, PdfWasmError> {
        if let Some((&first, rest)) = ids.split_first() {
            store::with_handle(first, |ctx| {
                acc.push(ctx as *const store::PdfDocContext);
                run_merge(rest, acc, opts)
            })
        } else {
            // SAFETY: Each `PdfDocContext` pointer is borrowed for the duration of its enclosing `with_handle` RefCell borrow on this single thread.
            let refs: Vec<&store::PdfDocContext> =
                acc.iter().map(|&p| unsafe { &*p }).collect();
            manipulate::merge_pdfs(&refs, opts)
        }
    }
    match run_merge(&handle_ids, &mut contexts_res, &opts) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_reorder(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_required::<manipulate::ReorderOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| manipulate::reorder_pages(ctx, &opts)) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_rotate(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_required::<manipulate::RotateOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| manipulate::rotate_pages(ctx, &opts)) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_insert_blank(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_required::<manipulate::InsertBlankOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| manipulate::insert_blank_pages(ctx, &opts)) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_delete_pages(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_required::<manipulate::DeletePagesOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| manipulate::delete_pages(ctx, &opts)) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_get_fields(handle_id: u32) -> u32 {
    match store::with_handle(handle_id, forms::get_form_fields) {
        Ok(fields) => write_ok(Vec::new(), serde_json::to_vec(&fields).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_get_annotations(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_json::<inspect::PageFilterOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| inspect::get_annotations(ctx, &opts)) {
        Ok(anns) => write_ok(Vec::new(), serde_json::to_vec(&anns).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_get_page_images(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_json::<inspect::PageFilterOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| inspect::get_page_images(ctx, &opts)) {
        Ok(imgs) => write_ok(Vec::new(), serde_json::to_vec(&imgs).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_fill_form(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_required::<forms::FillFormOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| forms::fill_form(ctx, &opts)) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_apply_edits(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_required::<edits::ApplyEditsOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| edits::apply_edits_and_export(ctx, &opts)) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_generate(spec_ptr: u32, spec_len: u32) -> u32 {
    let spec = match parse_opts_required::<generate::GeneratePdfInput>(spec_ptr, spec_len) {
        Ok(s) => s,
        Err(e) => return write_err(&e),
    };
    match generate::generate_pdf_report(&spec) {
        Ok((bytes, meta)) => write_ok(bytes, serde_json::to_vec(&meta).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_convert_html(spec_ptr: u32, spec_len: u32) -> u32 {
    let spec = match parse_opts_required::<html::HtmlConvertInput>(spec_ptr, spec_len) {
        Ok(s) => s,
        Err(e) => return write_err(&e),
    };
    match html::convert_html_to_pdf(&spec) {
        Ok((bytes, meta)) => write_ok(bytes, serde_json::to_vec(&meta).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_diff_pdfs(
    base_handle_id: u32,
    revised_handle_id: u32,
    opts_ptr: u32,
    opts_len: u32,
) -> u32 {
    let opts = match parse_opts_json::<diff::DiffPdfOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_two_handles(base_handle_id, revised_handle_id, |base, rev| {
        diff::diff_pdfs(base, rev, &opts)
    }) {
        Ok(res) => write_ok(Vec::new(), serde_json::to_vec(&res).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_optimize_pdf(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_json::<optimize::OptimizePdfOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| optimize::optimize_pdf(ctx, &opts)) {
        Ok((bytes, meta)) => write_ok(bytes, serde_json::to_vec(&meta).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_sign_prepare(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_required::<cms::PrepareSignOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| cms::prepare_pades_sign(ctx, &opts)) {
        Ok((bytes, meta)) => write_ok(bytes, serde_json::to_vec(&meta).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_sign_finalize(
    pdf_ptr: u32,
    pdf_len: u32,
    opts_ptr: u32,
    opts_len: u32,
) -> u32 {
    let opts = match parse_opts_required::<cms::FinalizeSignOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    let pdf_bytes = with_input_bytes(pdf_ptr, pdf_len, |raw| Ok(raw.to_vec()));
    match pdf_bytes.and_then(|bytes| cms::finalize_pades_sign(bytes, &opts)) {
        Ok(out) => write_ok(out, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_verify_signatures_inspect(handle_id: u32) -> u32 {
    match store::with_handle(handle_id, |ctx| Ok(cms::extract_signatures_for_verify(ctx))) {
        Ok(items) => write_ok(Vec::new(), serde_json::to_vec(&items).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_embed_ocr(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_required::<ocr::EmbedOcrOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| ocr::embed_ocr_text_layer(ctx, &opts)) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_get_layers(handle_id: u32) -> u32 {
    match store::with_handle(handle_id, |ctx| Ok(ocg::get_layers(ctx))) {
        Ok(layers) => write_ok(Vec::new(), serde_json::to_vec(&layers).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_validate_archival(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    #[derive(Default, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct ArchivalOpts {
        profile: Option<String>,
    }
    let opts = match parse_opts_json::<ArchivalOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| {
        Ok(archival::validate_pdf_archival(ctx, opts.profile.as_deref()))
    }) {
        Ok(report) => write_ok(Vec::new(), serde_json::to_vec(&report).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_convert_pdf_a(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_json::<archival::ConvertPdfAOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| archival::convert_to_pdf_a(ctx, &opts)) {
        Ok((bytes, report)) => write_ok(bytes, serde_json::to_vec(&report).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_export_html(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_json::<pdf_to_html::PdfToHtmlOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| pdf_to_html::export_pdf_to_html(ctx, &opts)) {
        Ok((packed_assets, meta)) => {
            write_ok(packed_assets, serde_json::to_vec(&meta).unwrap_or_default())
        }
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_export_markdown(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_json::<pdf_to_md::PdfToMarkdownOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| pdf_to_md::export_pdf_to_markdown(ctx, &opts)) {
        Ok((packed_assets, meta)) => {
            write_ok(packed_assets, serde_json::to_vec(&meta).unwrap_or_default())
        }
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_authenticate(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    #[derive(Default, Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct AuthOpts {
        password: Option<String>,
    }
    let opts = match parse_opts_json::<AuthOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle_mut(handle_id, |ctx| {
        let limits = ctx.document.limits;
        let (document, security) = parser::parse_pdf_document_with_opts(
            &ctx.raw_bytes,
            opts.password.as_deref(),
            false,
            &limits,
        )?;
        ctx.document = document;
        ctx.security = security;
        inspect::inspect_document(ctx)
    }) {
        Ok(info) => write_ok(Vec::new(), serde_json::to_vec(&info).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_reload(
    handle_id: u32,
    ptr: u32,
    len: u32,
    opts_ptr: u32,
    opts_len: u32,
) -> u32 {
    let opts = match parse_opts_json::<OpenOptions>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    let limits = ResolvedLimits::from(&opts);
    with_input_bytes(ptr, len, |bytes| {
        let (document, security) = parser::parse_pdf_document_with_opts(
            bytes,
            opts.password.as_deref(),
            opts.allow_encrypted_inspect.unwrap_or(false),
            &limits,
        )?;
        let page_count = document.pages.len();
        store::with_handle_mut(handle_id, |ctx| {
            ctx.raw_bytes = bytes.to_vec();
            ctx.document = document;
            ctx.security = security;
            Ok(())
        })?;
        let meta = serde_json::to_vec(&json!({
            "handleId": handle_id,
            "pageCount": page_count
        }))
        .unwrap_or_default();
        Ok((Vec::new(), meta))
    })
    .map_or_else(
        |e| write_err(&e),
        |(out_bytes, meta)| write_ok(out_bytes, meta),
    )
}

#[no_mangle]
pub extern "C" fn pdf_get_page_boxes(handle_id: u32, page_index: u32) -> u32 {
    match store::with_handle(handle_id, |ctx| inspect::get_page_boxes(ctx, page_index as usize)) {
        Ok(boxes) => write_ok(Vec::new(), serde_json::to_vec(&boxes).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_set_metadata(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_json::<manipulate::SetMetadataOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| manipulate::set_metadata(ctx, &opts)) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_create_form_fields(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_required::<forms::CreateFormFieldsOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| forms::create_form_fields(ctx, &opts)) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_set_encryption(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_required::<decrypt::SetEncryptionOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| decrypt::set_pdf_encryption(ctx, &opts)) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_remove_encryption(handle_id: u32) -> u32 {
    match store::with_handle(handle_id, decrypt::remove_pdf_encryption) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_embed_pdf_pages(
    target_handle_id: u32,
    source_handle_id: u32,
    opts_ptr: u32,
    opts_len: u32,
) -> u32 {
    let opts = match parse_opts_required::<manipulate::EmbedPdfPagesOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_two_handles(target_handle_id, source_handle_id, |target_ctx, source_ctx| {
        manipulate::embed_pdf_pages(target_ctx, source_ctx, &opts)
    }) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_measure_text(
    font_ptr: u32,
    font_len: u32,
    opts_ptr: u32,
    opts_len: u32,
) -> u32 {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct MeasureTextOpts {
        text: String,
        font_size_pt: f64,
    }
    let opts = match parse_opts_required::<MeasureTextOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    let res = if font_len > 0 {
        with_input_bytes(font_ptr, font_len, |font_bytes| {
            fonts::measure_text_metrics(&opts.text, Some(font_bytes), opts.font_size_pt)
        })
    } else {
        fonts::measure_text_metrics(&opts.text, None, opts.font_size_pt)
    };
    match res {
        Ok(metrics) => write_ok(Vec::new(), serde_json::to_vec(&metrics).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_append_dss(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_json::<cms::AppendDssOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| cms::append_dss_incremental(ctx, &opts)) {
        Ok(bytes) => write_ok(bytes, b"{}".to_vec()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_doc_timestamp_prepare(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_json::<cms::PrepareDocTimestampOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| {
        cms::prepare_doc_timestamp_incremental(ctx, &opts)
    }) {
        Ok((bytes, meta)) => write_ok(bytes, serde_json::to_vec(&meta).unwrap_or_default()),
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_doc_timestamp_finalize(
    ptr: u32,
    len: u32,
    opts_ptr: u32,
    opts_len: u32,
) -> u32 {
    let opts = match parse_opts_required::<cms::FinalizeDocTimestampOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    with_input_bytes(ptr, len, |bytes| {
        cms::finalize_doc_timestamp(bytes.to_vec(), &opts)
    })
    .map_or_else(
        |e| write_err(&e),
        |out| write_ok(out, b"{}".to_vec()),
    )
}

#[no_mangle]
pub extern "C" fn pdf_export_latex(handle_id: u32, opts_ptr: u32, opts_len: u32) -> u32 {
    let opts = match parse_opts_json::<pdf_to_latex::PdfToLatexOpts>(opts_ptr, opts_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match store::with_handle(handle_id, |ctx| pdf_to_latex::export_pdf_to_latex(ctx, &opts)) {
        Ok((packed_assets, meta)) => {
            write_ok(packed_assets, serde_json::to_vec(&meta).unwrap_or_default())
        }
        Err(e) => write_err(&e),
    }
}

#[no_mangle]
pub extern "C" fn pdf_convert_latex(spec_ptr: u32, spec_len: u32) -> u32 {
    let opts = match parse_opts_required::<latex::LatexConvertInput>(spec_ptr, spec_len) {
        Ok(o) => o,
        Err(e) => return write_err(&e),
    };
    match latex::convert_latex_to_pdf(&opts) {
        Ok((pdf_bytes, meta)) => {
            write_ok(pdf_bytes, serde_json::to_vec(&meta).unwrap_or_default())
        }
        Err(e) => write_err(&e),
    }
}

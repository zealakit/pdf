use serde::Serialize;
use serde_json::json;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PdfDomain {
    Runtime,
    Parse,
    Extract,
    Manipulate,
    Render,
    Ui,
}

#[derive(Debug, Clone, Serialize)]
pub struct PdfWasmError {
    pub code: &'static str,
    pub domain: PdfDomain,
    pub recoverable: bool,
    pub message: String,
    pub details: serde_json::Value,
}

impl PdfWasmError {
    pub fn new(
        code: &'static str,
        domain: PdfDomain,
        recoverable: bool,
        message: impl Into<String>,
        details: serde_json::Value,
    ) -> Self {
        Self {
            code,
            domain,
            recoverable,
            message: message.into(),
            details,
        }
    }

    pub fn empty_or_truncated(byte_length: usize) -> Self {
        Self::new(
            "PDF1001_EMPTY_OR_TRUNCATED",
            PdfDomain::Runtime,
            false,
            "Input PDF payload is empty or truncated.",
            json!({ "byteLength": byte_length }),
        )
    }

    pub fn input_too_large(byte_length: u64, max_bytes: u64) -> Self {
        Self::new(
            "PDF1002_INPUT_TOO_LARGE",
            PdfDomain::Runtime,
            true,
            format!("PDF byteLength {byte_length} exceeds {max_bytes}."),
            json!({ "byteLength": byte_length, "maxInputBytes": max_bytes }),
        )
    }

    pub fn page_limit_exceeded(page_count: usize, max_pages: usize) -> Self {
        Self::new(
            "PDF1003_PAGE_LIMIT_EXCEEDED",
            PdfDomain::Runtime,
            true,
            format!("Page count {page_count} exceeds {max_pages}."),
            json!({ "pageCount": page_count, "maxPageCount": max_pages }),
        )
    }

    pub fn decompression_bomb(bytes_read: usize, limit: usize) -> Self {
        Self::new(
            "PDF1007_DECOMPRESSION_BOMB",
            PdfDomain::Runtime,
            false,
            format!("Decompressed stream exceeded limit ({bytes_read} > {limit})."),
            json!({ "bytesRead": bytes_read, "limit": limit }),
        )
    }

    pub fn password_required(version: &str) -> Self {
        Self::new(
            "PDF2001_PASSWORD_REQUIRED",
            PdfDomain::Parse,
            true,
            "Encrypted PDF requires a password.",
            json!({ "version": version }),
        )
    }

    pub fn invalid_password(algorithm: &str) -> Self {
        Self::new(
            "PDF2002_INVALID_PASSWORD",
            PdfDomain::Parse,
            true,
            "Provided PDF password is incorrect.",
            json!({ "algorithm": algorithm }),
        )
    }

    pub fn corrupt_xref() -> Self {
        Self::new(
            "PDF2004_CORRUPT_XREF",
            PdfDomain::Parse,
            false,
            "PDF xref table and linear object recovery failed.",
            json!({}),
        )
    }

    pub fn invalid_header() -> Self {
        Self::new(
            "PDF2005_INVALID_HEADER",
            PdfDomain::Parse,
            false,
            "Missing %PDF- header within first 1024 bytes.",
            json!({}),
        )
    }

    pub fn signer_failed(provider: &str, reason: &str) -> Self {
        Self::new(
            "PDF4013_SIGNER_FAILED",
            PdfDomain::Manipulate,
            true,
            format!("Signer '{provider}' failed: {reason}"),
            json!({ "provider": provider, "reason": reason }),
        )
    }

    pub fn timestamp_failed(reason: &str) -> Self {
        Self::new(
            "PDF4014_TIMESTAMP_FAILED",
            PdfDomain::Manipulate,
            true,
            format!("Timestamp authority failed: {reason}"),
            json!({ "reason": reason }),
        )
    }

    pub fn revocation_failed(reason: &str) -> Self {
        Self::new(
            "PDF4015_REVOCATION_FAILED",
            PdfDomain::Manipulate,
            true,
            format!("Revocation / validation data fetch failed: {reason}"),
            json!({ "reason": reason }),
        )
    }

    pub fn cert_chain_invalid(reason: &str) -> Self {
        Self::new(
            "PDF4016_CERT_CHAIN_INVALID",
            PdfDomain::Manipulate,
            true,
            format!("Invalid certificate chain: {reason}"),
            json!({ "reason": reason }),
        )
    }

    pub fn latex_syntax_error(reason: &str, line: usize, column: usize) -> Self {
        Self::new(
            "PDF4017_LATEX_SYNTAX_ERROR",
            PdfDomain::Parse,
            true,
            format!("LaTeX syntax error at line {line}, column {column}: {reason}"),
            json!({ "reason": reason, "line": line, "column": column }),
        )
    }

    pub fn latex_unsupported_feature(feature: &str, line: usize, column: usize) -> Self {
        Self::new(
            "PDF4018_LATEX_UNSUPPORTED_FEATURE",
            PdfDomain::Manipulate,
            true,
            format!("Unsupported or restricted LaTeX feature '{feature}' at line {line}, column {column}"),
            json!({ "feature": feature, "line": line, "column": column }),
        )
    }

    pub fn latex_compile_failed(reason: &str, line: usize, column: usize) -> Self {
        Self::new(
            "PDF4019_LATEX_COMPILE_FAILED",
            PdfDomain::Manipulate,
            true,
            format!("LaTeX compilation failed at line {line}, column {column}: {reason}"),
            json!({ "reason": reason, "line": line, "column": column }),
        )
    }

    pub fn circular_reference(obj_num: u32, gen_num: u16) -> Self {
        Self::new(
            "PDF2007_CIRCULAR_REFERENCE",
            PdfDomain::Parse,
            false,
            format!("Circular reference or max depth exceeded at object {obj_num} {gen_num}."),
            json!({ "objectId": format!("{obj_num} {gen_num} R") }),
        )
    }

    pub fn page_out_of_range(page_index: usize, page_count: usize) -> Self {
        Self::new(
            "PDF3001_PAGE_OUT_OF_RANGE",
            PdfDomain::Extract,
            true,
            format!("Page index {page_index} out of range (0..{page_count})."),
            json!({ "pageIndex": page_index, "pageCount": page_count }),
        )
    }

    pub fn generate_spec_invalid(field: &str) -> Self {
        Self::new(
            "PDF4004_GENERATE_SPEC_INVALID",
            PdfDomain::Manipulate,
            true,
            format!("Invalid generatePdf spec field: {field}"),
            json!({ "field": field }),
        )
    }

    pub fn incremental_redaction_unsupported(redaction_count: usize) -> Self {
        Self::new(
            "PDF4005_INCREMENTAL_REDACTION_UNSUPPORTED",
            PdfDomain::Manipulate,
            true,
            "Redactions cannot be applied with saveMode \"incremental\"; use \"rewrite\" or \"auto\".",
            json!({ "redactionCount": redaction_count }),
        )
    }

    pub fn incremental_save_unsupported(reason: &str, field: Option<&str>) -> Self {
        Self::new(
            "PDF4006_INCREMENTAL_SAVE_UNSUPPORTED",
            PdfDomain::Manipulate,
            true,
            format!("Incremental save is unsupported for this operation: {reason}"),
            json!({ "reason": reason, "field": field }),
        )
    }

    pub fn dom_unavailable(runtime: &str) -> Self {
        Self::new(
            "PDF4007_DOM_UNAVAILABLE",
            PdfDomain::Manipulate,
            true,
            format!("DOM element input requires a browser DOM environment (unavailable in {runtime})."),
            json!({ "runtime": runtime }),
        )
    }

    pub fn asset_load_failed(url: &str, reason: &str) -> Self {
        Self::new(
            "PDF4008_ASSET_LOAD_FAILED",
            PdfDomain::Manipulate,
            true,
            format!("Failed to load HTML asset \"{url}\": {reason}"),
            json!({ "url": url, "reason": reason }),
        )
    }

    pub fn signature_size_exceeded(actual_bytes: usize, placeholder_bytes: usize) -> Self {
        Self::new(
            "PDF4009_SIGNATURE_SIZE_EXCEEDED",
            PdfDomain::Manipulate,
            true,
            format!(
                "CMS SignedData ({actual_bytes} bytes) exceeded reserved placeholder ({placeholder_bytes} bytes)."
            ),
            json!({ "actualBytes": actual_bytes, "placeholderBytes": placeholder_bytes }),
        )
    }

    pub fn signature_invalid(field_name: &str, reason: &str) -> Self {
        Self::new(
            "PDF4010_SIGNATURE_INVALID",
            PdfDomain::Manipulate,
            true,
            format!("Cryptographic signature \"{field_name}\" is invalid: {reason}"),
            json!({ "fieldName": field_name, "reason": reason }),
        )
    }

    pub fn ocr_alignment_invalid(page_index: usize, reason: &str) -> Self {
        Self::new(
            "PDF4011_OCR_ALIGNMENT_INVALID",
            PdfDomain::Manipulate,
            true,
            format!("Invalid OCR box coordinates on page {page_index}: {reason}"),
            json!({ "pageIndex": page_index, "reason": reason }),
        )
    }

    pub fn archival_violation(code: &str, count: usize, first_message: &str) -> Self {
        Self::new(
            "PDF4012_ARCHIVAL_VIOLATION",
            PdfDomain::Manipulate,
            true,
            format!("PDF/A-2b archival violation ({code}): {first_message}"),
            json!({ "code": code, "count": count, "firstMessage": first_message }),
        )
    }

    pub fn render_failed(page_index: usize, detail: &str) -> Self {
        Self::new(
            "PDF5001_RENDER_FAILED",
            PdfDomain::Render,
            true,
            format!("Render failed on page {page_index}: {detail}"),
            json!({ "pageIndex": page_index }),
        )
    }

    pub fn canvas_area_exceeded(width_px: u64, height_px: u64) -> Self {
        Self::new(
            "PDF5002_CANVAS_AREA_EXCEEDED",
            PdfDomain::Render,
            true,
            format!("Target canvas area {width_px}x{height_px} exceeds 12M px²."),
            json!({ "widthPx": width_px, "heightPx": height_px }),
        )
    }
}

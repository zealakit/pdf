use std::collections::BTreeMap;

use pdf_common::error::PdfWasmError;
use serde::Deserialize;

use crate::edits::MetadataPatchInput;
use crate::pagination::{
    generate_pdf_with_meta, GeneratePdfMeta, PdfListItemInput, PdfPaginationPolicyInput,
    PdfTableColumnInput, PdfTextRunInput,
};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarginsPt {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Default for MarginsPt {
    fn default() -> Self {
        Self {
            top: 48.0,
            right: 48.0,
            bottom: 48.0,
            left: 48.0,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyValueItem {
    pub key: String,
    pub value: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PdfBlockInput {
    #[serde(rename_all = "camelCase")]
    Heading {
        level: u8,
        text: String,
        runs: Option<Vec<PdfTextRunInput>>,
        align: Option<String>,
        keep_with_next: Option<bool>,
        pagination: Option<PdfPaginationPolicyInput>,
    },
    #[serde(rename_all = "camelCase")]
    Paragraph {
        text: String,
        runs: Option<Vec<PdfTextRunInput>>,
        font_size_pt: Option<f64>,
        align: Option<String>,
        pagination: Option<PdfPaginationPolicyInput>,
    },
    #[serde(rename_all = "camelCase")]
    Blockquote {
        text: Option<String>,
        runs: Option<Vec<PdfTextRunInput>>,
        border_color: Option<String>,
        background_color: Option<String>,
        pagination: Option<PdfPaginationPolicyInput>,
    },
    #[serde(rename_all = "camelCase")]
    CodeBlock {
        code: String,
        language: Option<String>,
        background_color: Option<String>,
        pagination: Option<PdfPaginationPolicyInput>,
    },
    #[serde(rename_all = "camelCase")]
    List {
        ordered: bool,
        start: Option<usize>,
        items: Vec<PdfListItemInput>,
        pagination: Option<PdfPaginationPolicyInput>,
    },
    #[serde(rename_all = "camelCase")]
    HorizontalRule {
        color: Option<String>,
        thickness_pt: Option<f64>,
    },
    #[serde(rename_all = "camelCase")]
    Box {
        padding_pt: Option<f64>,
        border_width_pt: Option<f64>,
        border_color: Option<String>,
        border_radius_pt: Option<f64>,
        background_color: Option<String>,
        children: Vec<PdfBlockInput>,
        pagination: Option<PdfPaginationPolicyInput>,
    },
    #[serde(rename_all = "camelCase")]
    KeyValue {
        items: Vec<KeyValueItem>,
        pagination: Option<PdfPaginationPolicyInput>,
    },
    #[serde(rename_all = "camelCase")]
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
        columns: Option<Vec<PdfTableColumnInput>>,
        rich_rows: Option<Vec<Vec<serde_json::Value>>>,
        repeat_header: Option<bool>,
        wide_table_strategy: Option<String>,
        pinned_column_count: Option<usize>,
        pagination: Option<PdfPaginationPolicyInput>,
    },
    #[serde(rename_all = "camelCase")]
    Image {
        #[serde(default)]
        bytes: Option<Vec<u8>>,
        #[serde(default)]
        bytes_offset: usize,
        #[serde(default)]
        bytes_len: usize,
        width_pt: f64,
        height_pt: Option<f64>,
        alt_text: Option<String>,
        pagination: Option<PdfPaginationPolicyInput>,
    },
    PageBreak,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratePdfInput {
    pub title: Option<String>,
    pub metadata: Option<MetadataPatchInput>,
    pub page_size: Option<serde_json::Value>,
    pub orientation: Option<String>,
    pub margins_pt: Option<MarginsPt>,
    pub header_text: Option<String>,
    pub footer_text: Option<String>,
    pub pagination: Option<PdfPaginationPolicyInput>,
    pub blocks: Vec<PdfBlockInput>,
    pub fonts: Option<BTreeMap<String, Vec<u8>>>,
}

pub fn generate_pdf(spec: &GeneratePdfInput) -> Result<Vec<u8>, PdfWasmError> {
    let (bytes, _) = generate_pdf_with_meta(spec, Vec::new())?;
    Ok(bytes)
}

pub fn generate_pdf_report(spec: &GeneratePdfInput) -> Result<(Vec<u8>, GeneratePdfMeta), PdfWasmError> {
    generate_pdf_with_meta(spec, Vec::new())
}

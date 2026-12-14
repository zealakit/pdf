#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt::Write as _;

use pdf_common::error::PdfWasmError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::export_ir::{
    build_export_ir, is_safe_export_url, BuildIrOpts, ExportBlock, ExportImageMode, ExportRun,
    PdfExportAssetMeta, PdfExportWarning, DEFAULT_MAX_INLINE_DATA_URL_BYTES,
    DEFAULT_MAX_TOTAL_ASSET_BYTES,
};
use crate::store::PdfDocContext;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfToMarkdownOpts {
    pub pages: Option<Vec<usize>>,
    pub start_page: Option<usize>,
    pub end_page: Option<usize>,
    pub include_frontmatter: Option<bool>,
    pub include_page_markers: Option<bool>,
    pub page_marker_format: Option<String>,
    pub normalize_nfc: Option<bool>,
    pub dehyphenate: Option<bool>,
    pub strip_headers_footers: Option<bool>,
    pub use_outline_headings: Option<bool>,
    pub base_heading_level: Option<u8>,
    pub detect_code_blocks: Option<bool>,
    pub image_mode: Option<String>,
    pub asset_path_prefix: Option<String>,
    pub max_total_asset_bytes: Option<usize>,
    pub max_inline_data_url_bytes: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfMarkdownPageOut {
    pub page_index: usize,
    pub markdown: String,
    pub word_count: usize,
    pub heading_count: usize,
    pub table_count: usize,
    pub image_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfToMarkdownResultMeta {
    pub markdown: String,
    pub frontmatter: Option<BTreeMap<String, Value>>,
    pub page_count: usize,
    pub pages: Vec<PdfMarkdownPageOut>,
    pub assets: Vec<PdfExportAssetMeta>,
    pub warnings: Vec<PdfExportWarning>,
}

fn escape_md_inline(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' => {
                out.push('\\');
                out.push(ch);
            }
            c => out.push(c),
        }
    }
    out
}

fn escape_md_prose_line_start(line: &str) -> String {
    let trimmed = line.trim_start();
    let indent_len = line.len().saturating_sub(trimmed.len());
    let indent = &line[..indent_len];
    if trimmed.starts_with('#') || trimmed.starts_with('>') {
        return format!("{indent}\\{trimmed}");
    }
    if trimmed.starts_with("- ") || trimmed.starts_with("* ") || trimmed.starts_with("+ ") {
        return format!("{indent}\\{trimmed}");
    }
    let bytes = trimmed.as_bytes();
    let mut digits = 0usize;
    while digits < bytes.len() && bytes[digits].is_ascii_digit() && digits < 4 {
        digits += 1;
    }
    if digits > 0 && digits + 1 < bytes.len() && bytes[digits] == b'.' && bytes[digits + 1] == b' '
    {
        return format!(
            "{indent}{}\\. {}",
            &trimmed[..digits],
            &trimmed[digits + 2..]
        );
    }
    line.to_string()
}

fn render_inline_runs_md(runs: &[ExportRun]) -> String {
    let mut out = String::new();
    for r in runs {
        let trimmed = r.text.trim();
        if trimmed.is_empty() {
            out.push_str(&r.text);
            continue;
        }
        let lead_len = r.text.len() - r.text.trim_start().len();
        let trail_start = r.text.trim_end().len();
        let lead = &r.text[..lead_len];
        let trail = &r.text[trail_start..];
        let mut inner = if r.monospace {
            let max_ticks = max_backtick_run(trimmed);
            let fence = "`".repeat(max_ticks + 1);
            format!("{fence}{trimmed}{fence}")
        } else {
            escape_md_inline(trimmed)
        };
        if !r.monospace {
            if r.italic {
                inner = format!("*{inner}*");
            }
            if r.bold {
                inner = format!("**{inner}**");
            }
        }
        if let Some(ref href) = r.link_href {
            if is_safe_export_url(href) {
                let escaped_inner = inner.replace(']', "\\]");
                let escaped_href = href
                    .replace('(', "%28")
                    .replace(')', "%29")
                    .replace(' ', "%20");
                inner = format!("[{escaped_inner}]({escaped_href})");
            }
        }
        out.push_str(lead);
        out.push_str(&inner);
        out.push_str(trail);
    }
    out
}

fn max_backtick_run(text: &str) -> usize {
    let mut max_run = 0usize;
    let mut cur = 0usize;
    for ch in text.chars() {
        if ch == '`' {
            cur += 1;
            max_run = max_run.max(cur);
        } else {
            cur = 0;
        }
    }
    max_run
}

fn escape_yaml_scalar(s: &str) -> String {
    let escaped = s
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace(['\r', '\n'], " ");
    format!("\"{escaped}\"")
}

pub fn export_pdf_to_markdown(
    ctx: &PdfDocContext,
    opts: &PdfToMarkdownOpts,
) -> Result<(Vec<u8>, PdfToMarkdownResultMeta), PdfWasmError> {
    let include_frontmatter = opts.include_frontmatter.unwrap_or(false);
    let include_page_markers = opts.include_page_markers.unwrap_or(true);
    let marker_fmt = opts.page_marker_format.as_deref().unwrap_or("comment");
    let base_heading_level = opts.base_heading_level.unwrap_or(1).clamp(1, 3);
    let image_mode =
        ExportImageMode::parse(opts.image_mode.as_deref(), ExportImageMode::Placeholder);
    let asset_prefix = opts.asset_path_prefix.as_deref().unwrap_or("assets/");

    let ir = build_export_ir(
        ctx,
        &BuildIrOpts {
            pages: opts.pages.as_deref(),
            start_page: opts.start_page,
            end_page: opts.end_page,
            normalize_nfc: opts.normalize_nfc.unwrap_or(true),
            dehyphenate: opts.dehyphenate.unwrap_or(true),
            strip_headers_footers: opts.strip_headers_footers.unwrap_or(true),
            use_outline_headings: opts.use_outline_headings.unwrap_or(true),
            base_heading_level,
            detect_code_blocks: opts.detect_code_blocks.unwrap_or(true),
            image_mode,
            asset_path_prefix: asset_prefix,
            max_total_asset_bytes: opts
                .max_total_asset_bytes
                .unwrap_or(DEFAULT_MAX_TOTAL_ASSET_BYTES),
            max_inline_data_url_bytes: opts
                .max_inline_data_url_bytes
                .unwrap_or(DEFAULT_MAX_INLINE_DATA_URL_BYTES),
        },
    )?;

    let frontmatter = if include_frontmatter {
        let mut fm = BTreeMap::new();
        if let Some(ref title) = ir.title {
            fm.insert("title".to_string(), json!(title));
        }
        if let Some(ref author) = ir.author {
            fm.insert("author".to_string(), json!(author));
        }
        fm.insert("pageCount".to_string(), json!(ir.total_page_count));
        Some(fm)
    } else {
        None
    };

    let mut doc_parts: Vec<String> = Vec::new();
    if let Some(ref fm) = frontmatter {
        let mut yaml = String::from("---\n");
        if let Some(Value::String(t)) = fm.get("title") {
            let _ = writeln!(yaml, "title: {}", escape_yaml_scalar(t));
        }
        if let Some(Value::String(a)) = fm.get("author") {
            let _ = writeln!(yaml, "author: {}", escape_yaml_scalar(a));
        }
        let _ = writeln!(yaml, "pageCount: {}", ir.total_page_count);
        yaml.push_str("---");
        doc_parts.push(yaml);
    }

    let mut page_outs = Vec::with_capacity(ir.pages.len());

    for (pos, page) in ir.pages.iter().enumerate() {
        let mut sections: Vec<String> = Vec::new();
        let mut heading_count = 0usize;
        let mut table_count = 0usize;
        let mut image_count = 0usize;

        for block in &page.blocks {
            match block {
                ExportBlock::Heading { level, runs, .. } => {
                    heading_count += 1;
                    let hashes = "#".repeat((*level).clamp(1, 6) as usize);
                    sections.push(format!("{hashes} {}", render_inline_runs_md(runs).trim()));
                }
                ExportBlock::Paragraph { runs, .. } => {
                    let rendered = render_inline_runs_md(runs);
                    let safe = escape_md_prose_line_start(rendered.trim());
                    if !safe.is_empty() {
                        sections.push(safe);
                    }
                }
                ExportBlock::List { ordered, items, .. } => {
                    let mut list_lines = Vec::with_capacity(items.len());
                    for (i, (indent, runs)) in items.iter().enumerate() {
                        let pad = "  ".repeat(*indent as usize);
                        let marker = if *ordered {
                            format!("{}. ", i + 1)
                        } else {
                            "- ".to_string()
                        };
                        list_lines.push(format!(
                            "{pad}{marker}{}",
                            render_inline_runs_md(runs).trim()
                        ));
                    }
                    sections.push(list_lines.join("\n"));
                }
                ExportBlock::CodeBlock { text, .. } => {
                    let ticks = "`".repeat(max_backtick_run(text).max(2) + 1);
                    sections.push(format!("{ticks}\n{text}\n{ticks}"));
                }
                ExportBlock::Table { table } => {
                    table_count += 1;
                    let mut grid = vec![vec![""; table.col_count]; table.row_count];
                    for cell in &table.cells {
                        if cell.row < table.row_count && cell.col < table.col_count {
                            grid[cell.row][cell.col] = cell.text.as_str();
                        }
                    }
                    let mut lines = Vec::with_capacity(table.row_count + 1);
                    for (r, row) in grid.iter().enumerate() {
                        let mut cols = Vec::with_capacity(table.col_count);
                        for cell_txt in row {
                            let clean = cell_txt
                                .replace(['\r', '\n'], " ")
                                .replace('|', "\\|")
                                .replace('<', "&lt;")
                                .replace('>', "&gt;");
                            cols.push(clean.trim().to_string());
                        }
                        lines.push(format!("| {} |", cols.join(" | ")));
                        if r == 0 {
                            let sep = vec!["---"; table.col_count].join(" | ");
                            lines.push(format!("| {sep} |"));
                        }
                    }
                    sections.push(lines.join("\n"));
                }
                ExportBlock::Image { image } => {
                    image_count += 1;
                    let safe_alt = image
                        .alt
                        .replace(['\r', '\n'], " ")
                        .replace('[', "\\[")
                        .replace(']', "\\]");
                    if let Some(ref src) = image.src {
                        let safe_src = src
                            .replace(['\r', '\n'], "")
                            .replace('(', "%28")
                            .replace(')', "%29");
                        sections.push(format!("![{safe_alt}]({safe_src})"));
                    } else if image.placeholder {
                        sections.push(format!("![{safe_alt}]()"));
                    }
                }
            }
        }

        let page_md = sections.join("\n\n");
        let word_count = page_md.split_whitespace().count();

        let mut chunk = String::new();
        if include_page_markers && marker_fmt != "none" {
            if marker_fmt == "hr" {
                if pos > 0 {
                    chunk.push_str("---\n\n");
                }
            } else {
                let _ = writeln!(chunk, "<!-- page: {} -->", page.page_index + 1);
                if !page_md.is_empty() {
                    chunk.push('\n');
                }
            }
        }
        chunk.push_str(&page_md);
        doc_parts.push(chunk);

        page_outs.push(PdfMarkdownPageOut {
            page_index: page.page_index,
            markdown: page_md,
            word_count,
            heading_count,
            table_count,
            image_count,
        });
    }

    let mut packed_bytes = Vec::new();
    let mut asset_metas = Vec::with_capacity(ir.assets.len());
    for (meta, bytes) in ir.assets {
        packed_bytes.extend_from_slice(&bytes);
        asset_metas.push(meta);
    }

    Ok((
        packed_bytes,
        PdfToMarkdownResultMeta {
            markdown: doc_parts.join("\n\n"),
            frontmatter,
            page_count: page_outs.len(),
            pages: page_outs,
            assets: asset_metas,
            warnings: ir.warnings,
        },
    ))
}

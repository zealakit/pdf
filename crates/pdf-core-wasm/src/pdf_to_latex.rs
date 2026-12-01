#![forbid(unsafe_code)]

use std::fmt::Write as _;

use pdf_common::error::PdfWasmError;
use serde::{Deserialize, Serialize};

use crate::export_ir::{
    build_export_ir, is_safe_export_url, BuildIrOpts, ExportBlock, ExportImageMode, ExportRun,
    PdfExportAssetMeta, PdfExportWarning, DEFAULT_MAX_INLINE_DATA_URL_BYTES,
    DEFAULT_MAX_TOTAL_ASSET_BYTES,
};
use crate::store::PdfDocContext;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfToLatexOpts {
    pub pages: Option<Vec<usize>>,
    pub start_page: Option<usize>,
    pub end_page: Option<usize>,
    pub include_preamble: Option<bool>,
    pub document_class: Option<String>,
    pub packages: Option<Vec<String>>,
    pub table_style: Option<String>,
    pub normalize_nfc: Option<bool>,
    pub dehyphenate: Option<bool>,
    pub strip_headers_footers: Option<bool>,
    pub use_outline_headings: Option<bool>,
    pub detect_code_blocks: Option<bool>,
    pub escape_special_chars: Option<bool>,
    pub image_mode: Option<String>,
    pub asset_path_prefix: Option<String>,
    pub max_total_asset_bytes: Option<usize>,
    pub max_inline_data_url_bytes: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfLatexPageOut {
    pub page_index: usize,
    pub latex: String,
    pub word_count: usize,
    pub heading_count: usize,
    pub table_count: usize,
    pub image_count: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfToLatexResultMeta {
    pub latex: String,
    pub preamble: String,
    pub body: String,
    pub page_count: usize,
    pub pages: Vec<PdfLatexPageOut>,
    pub assets: Vec<PdfExportAssetMeta>,
    pub warnings: Vec<PdfExportWarning>,
    pub is_best_effort_reflow: bool,
}

pub fn escape_latex_text(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\textbackslash{}"),
            '%' => out.push_str("\\%"),
            '$' => out.push_str("\\$"),
            '&' => out.push_str("\\&"),
            '#' => out.push_str("\\#"),
            '_' => out.push_str("\\_"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            '~' => out.push_str("\\textasciitilde{}"),
            '^' => out.push_str("\\textasciicircum{}"),
            c => out.push(c),
        }
    }
    out
}

fn sanitize_package_name(name: &str) -> Option<String> {
    let clean = name.trim();
    if !clean.is_empty()
        && clean.len() <= 32
        && clean
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        Some(clean.to_string())
    } else {
        None
    }
}

fn render_inline_runs_latex(runs: &[ExportRun], escape_chars: bool) -> String {
    let mut out = String::new();
    for r in runs {
        let trimmed = r.text.trim();
        if trimmed.is_empty() {
            out.push_str(&r.text);
            continue;
        }
        let lead_len = r.text.len().saturating_sub(r.text.trim_start().len());
        let trail_start = r.text.trim_end().len();
        let lead = &r.text[..lead_len];
        let trail = &r.text[trail_start..];
        let escaped = if escape_chars {
            escape_latex_text(trimmed)
        } else {
            trimmed.to_string()
        };
        let mut inner = if r.monospace {
            format!("\\texttt{{{escaped}}}")
        } else {
            escaped
        };
        if !r.monospace {
            if r.italic {
                inner = format!("\\textit{{{inner}}}");
            }
            if r.bold {
                inner = format!("\\textbf{{{inner}}}");
            }
        }
        if let Some(ref href) = r.link_href {
            if is_safe_export_url(href) {
                let safe_url = if escape_chars {
                    href.replace('%', "\\%").replace('#', "\\#").replace('{', "\\{").replace('}', "\\}")
                } else {
                    href.clone()
                };
                inner = format!("\\href{{{safe_url}}}{{{inner}}}");
            }
        }
        out.push_str(lead);
        out.push_str(&inner);
        out.push_str(trail);
    }
    out
}

fn sanitize_verbatim_body(text: &str) -> String {
    text.replace("\\end{verbatim}", "\\end{verbatim }")
}

pub fn export_pdf_to_latex(
    ctx: &PdfDocContext,
    opts: &PdfToLatexOpts,
) -> Result<(Vec<u8>, PdfToLatexResultMeta), PdfWasmError> {
    let include_preamble = opts.include_preamble.unwrap_or(true);
    let doc_class = match opts.document_class.as_deref() {
        Some("report") => "report",
        Some("book") => "book",
        _ => "article",
    };
    let table_style = match opts.table_style.as_deref() {
        Some("tabular") => "tabular",
        _ => "booktabs",
    };
    let escape_chars = opts.escape_special_chars.unwrap_or(true);
    let image_mode =
        ExportImageMode::parse(opts.image_mode.as_deref(), ExportImageMode::Placeholder);
    let asset_prefix = opts.asset_path_prefix.as_deref().unwrap_or("assets/");

    let mut ir = build_export_ir(
        ctx,
        &BuildIrOpts {
            pages: opts.pages.as_deref(),
            start_page: opts.start_page,
            end_page: opts.end_page,
            normalize_nfc: opts.normalize_nfc.unwrap_or(true),
            dehyphenate: opts.dehyphenate.unwrap_or(true),
            strip_headers_footers: opts.strip_headers_footers.unwrap_or(true),
            use_outline_headings: opts.use_outline_headings.unwrap_or(true),
            base_heading_level: 1,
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

    ir.warnings.push(PdfExportWarning {
        code: "best-effort-layout-reflow",
        page_index: ir.pages.first().map(|p| p.page_index).unwrap_or(0),
        message: "PDF-to-LaTeX performs best-effort structural reflow rather than exact source round-tripping.".to_string(),
    });

    let mut preamble = String::new();
    let _ = writeln!(preamble, "\\documentclass{{{doc_class}}}");
    preamble.push_str("\\usepackage[utf8]{inputenc}\n");
    preamble.push_str("\\usepackage[T1]{fontenc}\n");
    if table_style == "booktabs" {
        preamble.push_str("\\usepackage{booktabs}\n");
    }
    preamble.push_str("\\usepackage{graphicx}\n");
    preamble.push_str("\\usepackage{hyperref}\n");
    if let Some(ref extra_pkgs) = opts.packages {
        for pkg in extra_pkgs {
            if let Some(clean) = sanitize_package_name(pkg) {
                if !matches!(
                    clean.as_str(),
                    "inputenc" | "fontenc" | "booktabs" | "graphicx" | "hyperref"
                ) {
                    let _ = writeln!(preamble, "\\usepackage{{{clean}}}");
                }
            }
        }
    }
    if let Some(ref title) = ir.title {
        let _ = writeln!(preamble, "\\title{{{}}}", escape_latex_text(title));
    }
    if let Some(ref author) = ir.author {
        let _ = writeln!(preamble, "\\author{{{}}}", escape_latex_text(author));
    }

    let mut body_parts: Vec<String> = Vec::with_capacity(ir.pages.len());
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
                    let text = render_inline_runs_latex(runs, escape_chars);
                    let trimmed = text.trim();
                    let cmd = match level {
                        1 => "\\section",
                        2 => "\\subsection",
                        3 => "\\subsubsection",
                        _ => "\\paragraph",
                    };
                    sections.push(format!("{cmd}{{{trimmed}}}"));
                }
                ExportBlock::Paragraph { runs, .. } => {
                    let rendered = render_inline_runs_latex(runs, escape_chars);
                    let trimmed = rendered.trim();
                    if !trimmed.is_empty() {
                        sections.push(trimmed.to_string());
                    }
                }
                ExportBlock::List { ordered, items, .. } => {
                    let env = if *ordered { "enumerate" } else { "itemize" };
                    let mut list_buf = format!("\\begin{{{env}}}\n");
                    for (_indent, runs) in items {
                        let line = render_inline_runs_latex(runs, escape_chars);
                        let _ = writeln!(list_buf, "  \\item {}", line.trim());
                    }
                    list_buf.push_str(&format!("\\end{{{env}}}"));
                    sections.push(list_buf);
                }
                ExportBlock::CodeBlock { text, .. } => {
                    let safe_code = sanitize_verbatim_body(text);
                    sections.push(format!("\\begin{{verbatim}}\n{safe_code}\n\\end{{verbatim}}"));
                }
                ExportBlock::Table { table } => {
                    table_count += 1;
                    let col_spec = "l".repeat(table.col_count.max(1));
                    let mut tbl = format!("\\begin{{tabular}}{{{col_spec}}}\n");
                    if table_style == "booktabs" {
                        tbl.push_str("\\toprule\n");
                    } else {
                        tbl.push_str("\\hline\n");
                    }
                    for r in 0..table.row_count {
                        let mut cols = Vec::with_capacity(table.col_count);
                        for c in 0..table.col_count {
                            let cell_txt = table
                                .cells
                                .iter()
                                .find(|cell| cell.row == r && cell.col == c)
                                .map(|cell| cell.text.as_str())
                                .unwrap_or("");
                            let clean = cell_txt.replace(['\r', '\n'], " ");
                            let formatted = if escape_chars {
                                escape_latex_text(clean.trim())
                            } else {
                                clean.trim().to_string()
                            };
                            cols.push(formatted);
                        }
                        let _ = writeln!(tbl, "{} \\\\", cols.join(" & "));
                        if r == 0 && table.row_count > 1 {
                            if table_style == "booktabs" {
                                tbl.push_str("\\midrule\n");
                            } else {
                                tbl.push_str("\\hline\n");
                            }
                        }
                    }
                    if table_style == "booktabs" {
                        tbl.push_str("\\bottomrule\n");
                    } else {
                        tbl.push_str("\\hline\n");
                    }
                    tbl.push_str("\\end{tabular}");
                    sections.push(tbl);
                }
                ExportBlock::Image { image } => {
                    image_count += 1;
                    if let Some(ref src) = image.src {
                        if !src.starts_with("data:") {
                            sections.push(format!(
                                "\\includegraphics[width=0.8\\linewidth]{{{}}}",
                                escape_latex_text(src)
                            ));
                        } else {
                            sections.push(format!(
                                "% Embedded image {} ({}x{} px)",
                                image.asset_id, image.width_px, image.height_px
                            ));
                        }
                    } else if image.placeholder {
                        sections.push(format!(
                            "% [Image placeholder: {}]",
                            escape_latex_text(&image.alt)
                        ));
                    }
                }
            }
        }

        let page_latex = sections.join("\n\n");
        let word_count = page_latex.split_whitespace().count();

        let mut chunk = format!("% Page {}\n", page.page_index + 1);
        if pos > 0 && !page_latex.is_empty() {
            chunk.push_str("\\newpage\n");
        }
        chunk.push_str(&page_latex);
        body_parts.push(chunk);

        page_outs.push(PdfLatexPageOut {
            page_index: page.page_index,
            latex: page_latex,
            word_count,
            heading_count,
            table_count,
            image_count,
        });
    }

    let body = body_parts.join("\n\n");
    let latex = if include_preamble {
        let mut full = preamble.clone();
        full.push_str("\\begin{document}\n");
        if ir.title.is_some() {
            full.push_str("\\maketitle\n\n");
        }
        full.push_str(&body);
        if !body.ends_with('\n') {
            full.push('\n');
        }
        full.push_str("\\end{document}\n");
        full
    } else {
        body.clone()
    };

    let mut packed_bytes = Vec::new();
    let mut asset_metas = Vec::with_capacity(ir.assets.len());
    for (meta, bytes) in ir.assets {
        packed_bytes.extend_from_slice(&bytes);
        asset_metas.push(meta);
    }

    Ok((
        packed_bytes,
        PdfToLatexResultMeta {
            latex,
            preamble: preamble.trim_end().to_string(),
            body,
            page_count: page_outs.len(),
            pages: page_outs,
            assets: asset_metas,
            warnings: ir.warnings,
            is_best_effort_reflow: true,
        },
    ))
}

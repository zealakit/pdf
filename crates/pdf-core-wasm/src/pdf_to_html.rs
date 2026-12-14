#![forbid(unsafe_code)]

use std::fmt::Write as _;

use pdf_common::error::{PdfDomain, PdfWasmError};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::export_ir::{
    build_export_ir, is_safe_export_url, pdf_rect_to_css_top_left, BuildIrOpts, ExportBlock,
    ExportImageMode, ExportRun, PdfExportAssetMeta, PdfExportWarning,
    DEFAULT_MAX_INLINE_DATA_URL_BYTES, DEFAULT_MAX_TOTAL_ASSET_BYTES,
};
use crate::store::PdfDocContext;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfToHtmlOpts {
    pub pages: Option<Vec<usize>>,
    pub start_page: Option<usize>,
    pub end_page: Option<usize>,
    pub mode: Option<String>,
    pub standalone: Option<bool>,
    pub title: Option<String>,
    pub include_styles: Option<bool>,
    pub class_prefix: Option<String>,
    pub normalize_nfc: Option<bool>,
    pub dehyphenate: Option<bool>,
    pub strip_headers_footers: Option<bool>,
    pub use_outline_headings: Option<bool>,
    pub clip_to_crop_box: Option<bool>,
    pub image_mode: Option<String>,
    pub asset_path_prefix: Option<String>,
    pub max_total_asset_bytes: Option<usize>,
    pub max_inline_data_url_bytes: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfHtmlPageOut {
    pub page_index: usize,
    pub width_pt: f64,
    pub height_pt: f64,
    pub html: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfToHtmlResultMeta {
    pub html: String,
    pub css: String,
    pub title: Option<String>,
    pub page_count: usize,
    pub pages: Vec<PdfHtmlPageOut>,
    pub assets: Vec<PdfExportAssetMeta>,
    pub warnings: Vec<PdfExportWarning>,
}

pub fn escape_html(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

fn validate_class_prefix(raw: Option<&str>) -> Result<String, PdfWasmError> {
    let prefix = raw.unwrap_or("pdf");
    let mut chars = prefix.chars();
    let valid_first = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
    let valid_rest = prefix.len() <= 32
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if !valid_first || !valid_rest {
        return Err(PdfWasmError::new(
            "PDF1006_INVALID_TOOL_ARGS",
            PdfDomain::Runtime,
            true,
            "Invalid classPrefix; expected /^[a-zA-Z][a-zA-Z0-9_-]{0,31}$/.",
            json!({ "field": "classPrefix" }),
        ));
    }
    Ok(prefix.to_string())
}

fn sanitize_font_token(raw: &str) -> String {
    let clean: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .take(48)
        .collect();
    if clean.trim().is_empty() {
        "sans-serif".to_string()
    } else {
        clean
    }
}

fn sanitize_hex_color(raw: &str) -> &str {
    if raw.len() == 7
        && raw.starts_with('#')
        && raw[1..].chars().all(|c| c.is_ascii_hexdigit())
    {
        raw
    } else {
        "#000000"
    }
}

fn render_inline_runs_html(runs: &[ExportRun]) -> String {
    let mut out = String::new();
    for r in runs {
        let mut inner = escape_html(&r.text);
        if r.monospace {
            inner = format!("<code>{inner}</code>");
        }
        if r.italic {
            inner = format!("<em>{inner}</em>");
        }
        if r.bold {
            inner = format!("<strong>{inner}</strong>");
        }
        if let Some(ref href) = r.link_href {
            if is_safe_export_url(href) {
                let esc_href = escape_html(href);
                if href.starts_with("http://") || href.starts_with("https://") {
                    inner = format!(
                        "<a href=\"{esc_href}\" rel=\"noopener noreferrer\">{inner}</a>"
                    );
                } else {
                    inner = format!("<a href=\"{esc_href}\">{inner}</a>");
                }
            }
        }
        out.push_str(&inner);
    }
    out
}

fn build_scoped_css(prefix: &str, is_layout: bool) -> String {
    if is_layout {
        format!(
            ".{p}-document{{display:flex;flex-direction:column;gap:16px;font-family:system-ui,-apple-system,sans-serif;}}\
.{p}-page{{position:relative;background:#ffffff;color:#111111;margin:0 auto;box-shadow:0 1px 4px rgba(0,0,0,0.12);}}\
.{p}-run{{position:absolute;white-space:pre;line-height:1.15;}}\
.{p}-run a{{color:inherit;text-decoration:underline;}}\
.{p}-img{{position:absolute;object-fit:contain;}}\
.{p}-img-placeholder{{position:absolute;display:flex;align-items:center;justify-content:center;border:1px dashed #94a3b8;font-size:10px;color:#475569;background:#f8fafc;}}",
            p = prefix
        )
    } else {
        format!(
            ".{p}-document{{max-width:72ch;margin:0 auto;line-height:1.6;font-family:system-ui,-apple-system,sans-serif;color:#111827;}}\
.{p}-page{{margin-bottom:2rem;}}\
.{p}-document table{{border-collapse:collapse;width:100%;margin:1rem 0;}}\
.{p}-document th,.{p}-document td{{border:1px solid #d1d5db;padding:6px 10px;text-align:left;}}\
.{p}-document pre{{background:#f3f4f6;padding:12px;border-radius:6px;overflow-x:auto;}}\
.{p}-document figure{{margin:1rem 0;}}\
.{p}-document img{{max-width:100%;height:auto;}}\
.{p}-img-placeholder{{padding:12px;border:1px dashed #94a3b8;color:#475569;font-size:0.875rem;}}",
            p = prefix
        )
    }
}

pub fn export_pdf_to_html(
    ctx: &PdfDocContext,
    opts: &PdfToHtmlOpts,
) -> Result<(Vec<u8>, PdfToHtmlResultMeta), PdfWasmError> {
    let prefix = validate_class_prefix(opts.class_prefix.as_deref())?;
    let is_layout = matches!(opts.mode.as_deref(), Some("layout"));
    let standalone = opts.standalone.unwrap_or(false);
    let include_styles = opts.include_styles.unwrap_or(true);
    let clip_to_crop_box = opts.clip_to_crop_box.unwrap_or(true);
    let image_mode = ExportImageMode::parse(opts.image_mode.as_deref(), ExportImageMode::Extract);
    let asset_prefix = opts.asset_path_prefix.as_deref().unwrap_or("assets/");

    let ir = build_export_ir(
        ctx,
        &BuildIrOpts {
            pages: opts.pages.as_deref(),
            start_page: opts.start_page,
            end_page: opts.end_page,
            normalize_nfc: opts.normalize_nfc.unwrap_or(true),
            dehyphenate: opts.dehyphenate.unwrap_or(true),
            strip_headers_footers: opts.strip_headers_footers.unwrap_or(false),
            use_outline_headings: opts.use_outline_headings.unwrap_or(true),
            base_heading_level: 1,
            detect_code_blocks: true,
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

    let css = if include_styles {
        build_scoped_css(&prefix, is_layout)
    } else {
        String::new()
    };

    let mut page_results = Vec::with_capacity(ir.pages.len());
    let mut article_inner = String::new();

    for page in &ir.pages {
        let mut p_html = String::new();
        if is_layout {
            let overflow = if clip_to_crop_box {
                "overflow:hidden;"
            } else {
                ""
            };
            let _ = write!(
                p_html,
                "<section id=\"page-{num}\" class=\"{p}-page\" data-page-index=\"{idx}\" data-rotation=\"{rot}\" style=\"position:relative;width:{w:.2}pt;height:{h:.2}pt;{ov}\">",
                num = page.page_index + 1,
                p = prefix,
                idx = page.page_index,
                rot = page.rotation,
                w = page.width_pt,
                h = page.height_pt,
                ov = overflow,
            );
            for img in &page.layout_images {
                let (left, top, width, height) =
                    pdf_rect_to_css_top_left(&img.rect_pt, &page.crop_box, page.rotation);
                if let Some(ref src) = img.src {
                    let _ = write!(
                        p_html,
                        "<img class=\"{p}-img\" src=\"{src}\" alt=\"{alt}\" style=\"left:{l:.2}pt;top:{t:.2}pt;width:{w:.2}pt;height:{h:.2}pt;\" />",
                        p = prefix,
                        src = escape_html(src),
                        alt = escape_html(&img.alt),
                        l = left,
                        t = top,
                        w = width,
                        h = height,
                    );
                } else {
                    let _ = write!(
                        p_html,
                        "<div class=\"{p}-img-placeholder\" style=\"left:{l:.2}pt;top:{t:.2}pt;width:{w:.2}pt;height:{h:.2}pt;\">{alt}</div>",
                        p = prefix,
                        l = left,
                        t = top,
                        w = width,
                        h = height,
                        alt = escape_html(&img.alt),
                    );
                }
            }
            for r in &page.layout_runs {
                let (left, top, _, _) =
                    pdf_rect_to_css_top_left(&r.rect_pt, &page.crop_box, page.rotation);
                let font = sanitize_font_token(&r.font_name);
                let color = sanitize_hex_color(&r.color_hex);
                let fw = if r.bold { "font-weight:700;" } else { "" };
                let fs = if r.italic { "font-style:italic;" } else { "" };
                let mut text_html = escape_html(&r.text);
                if let Some(ref href) = r.link_href {
                    if is_safe_export_url(href) {
                        text_html = format!(
                            "<a href=\"{}\" rel=\"noopener noreferrer\">{}</a>",
                            escape_html(href),
                            text_html
                        );
                    }
                }
                let _ = write!(
                    p_html,
                    "<span class=\"{p}-run\" style=\"left:{l:.2}pt;top:{t:.2}pt;font-size:{sz:.2}pt;font-family:{ff},sans-serif;color:{col};{fw}{fs}\">{txt}</span>",
                    p = prefix,
                    l = left,
                    t = top,
                    sz = r.font_size_pt,
                    ff = font,
                    col = color,
                    fw = fw,
                    fs = fs,
                    txt = text_html,
                );
            }
            p_html.push_str("</section>");
        } else {
            let _ = write!(
                p_html,
                "<section id=\"page-{num}\" class=\"{p}-page\" data-page-index=\"{idx}\">",
                num = page.page_index + 1,
                p = prefix,
                idx = page.page_index,
            );
            for block in &page.blocks {
                match block {
                    ExportBlock::Heading { level, runs, .. } => {
                        let lvl = (*level).clamp(1, 6);
                        let _ = write!(
                            p_html,
                            "<h{lvl}>{}</h{lvl}>",
                            render_inline_runs_html(runs)
                        );
                    }
                    ExportBlock::Paragraph { runs, .. } => {
                        let _ = write!(p_html, "<p>{}</p>", render_inline_runs_html(runs));
                    }
                    ExportBlock::List { ordered, items, .. } => {
                        let tag = if *ordered { "ol" } else { "ul" };
                        let _ = write!(p_html, "<{tag}>");
                        for (_, item_runs) in items {
                            let _ = write!(p_html, "<li>{}</li>", render_inline_runs_html(item_runs));
                        }
                        let _ = write!(p_html, "</{tag}>");
                    }
                    ExportBlock::CodeBlock { text, .. } => {
                        let _ = write!(p_html, "<pre><code>{}</code></pre>", escape_html(text));
                    }
                    ExportBlock::Table { table } => {
                        p_html.push_str("<table>");
                        let mut grid = vec![vec![""; table.col_count]; table.row_count];
                        for cell in &table.cells {
                            if cell.row < table.row_count && cell.col < table.col_count {
                                grid[cell.row][cell.col] = cell.text.as_str();
                            }
                        }
                        for (r, row) in grid.iter().enumerate() {
                            if r == 0 {
                                p_html.push_str("<thead><tr>");
                            } else {
                                if r == 1 {
                                    p_html.push_str("<tbody>");
                                }
                                p_html.push_str("<tr>");
                            }
                            for cell_txt in row {
                                let tag = if r == 0 { "th" } else { "td" };
                                let _ = write!(p_html, "<{tag}>{}</{tag}>", escape_html(cell_txt));
                            }
                            if r == 0 {
                                p_html.push_str("</tr></thead>");
                            } else {
                                p_html.push_str("</tr>");
                            }
                        }
                        if table.row_count > 1 {
                            p_html.push_str("</tbody>");
                        }
                        p_html.push_str("</table>");
                    }
                    ExportBlock::Image { image } => {
                        if let Some(ref src) = image.src {
                            let _ = write!(
                                p_html,
                                "<figure><img src=\"{src}\" alt=\"{alt}\" width=\"{w}\" height=\"{h}\" /></figure>",
                                src = escape_html(src),
                                alt = escape_html(&image.alt),
                                w = image.width_px,
                                h = image.height_px,
                            );
                        } else if image.placeholder {
                            let _ = write!(
                                p_html,
                                "<div class=\"{p}-img-placeholder\">{}</div>",
                                escape_html(&image.alt),
                                p = prefix,
                            );
                        }
                    }
                }
            }
            p_html.push_str("</section>");
        }

        article_inner.push_str(&p_html);
        page_results.push(PdfHtmlPageOut {
            page_index: page.page_index,
            width_pt: page.width_pt,
            height_pt: page.height_pt,
            html: p_html,
        });
    }

    let mode_attr = if is_layout { "layout" } else { "semantic" };
    let body_fragment = format!(
        "<article class=\"{prefix}-document\" data-pdf-export=\"{mode_attr}\">{article_inner}</article>"
    );

    let title_resolved = opts.title.clone().or(ir.title);
    let final_html = if standalone {
        let title_str = title_resolved.as_deref().unwrap_or("PDF Document");
        let style_tag = if css.is_empty() {
            String::new()
        } else {
            format!("<style>{css}</style>")
        };
        format!(
            "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\" /><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\" /><title>{}</title>{style_tag}</head><body>{body_fragment}</body></html>",
            escape_html(title_str)
        )
    } else {
        body_fragment
    };

    let mut packed_bytes = Vec::new();
    let mut asset_metas = Vec::with_capacity(ir.assets.len());
    for (meta, bytes) in ir.assets {
        packed_bytes.extend_from_slice(&bytes);
        asset_metas.push(meta);
    }

    Ok((
        packed_bytes,
        PdfToHtmlResultMeta {
            html: final_html,
            css,
            title: title_resolved,
            page_count: page_results.len(),
            pages: page_results,
            assets: asset_metas,
            warnings: ir.warnings,
        },
    ))
}

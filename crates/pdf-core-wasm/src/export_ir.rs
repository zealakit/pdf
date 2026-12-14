#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use flate2::write::ZlibEncoder;
use flate2::Compression;
use pdf_common::error::PdfWasmError;
use serde::Serialize;

use crate::decrypt::require_permission;
use crate::inspect::{
    extract_outline, get_page_images, inspect_document, PdfOutlineNode, PdfRectPt,
};
use crate::parser::{decode_pdf_text_string, decode_stream_bounded, PdfObject};
use crate::store::PdfDocContext;
use crate::tables::{extract_tables, ExtractTablesOpts, PdfTable};
use crate::text::{extract_styled_page_spans, resolve_page_indices, StyledSpan};

pub const DEFAULT_MAX_TOTAL_ASSET_BYTES: usize = 67_108_864;
pub const DEFAULT_MAX_INLINE_DATA_URL_BYTES: usize = 2_097_152;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportImageMode {
    Extract,
    Placeholder,
    DataUrl,
    None,
}

impl ExportImageMode {
    pub fn parse(raw: Option<&str>, default: Self) -> Self {
        match raw {
            Some("extract") => Self::Extract,
            Some("placeholder") => Self::Placeholder,
            Some("data-url") => Self::DataUrl,
            Some("none") => Self::None,
            _ => default,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfExportWarning {
    pub code: &'static str,
    pub page_index: usize,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfExportAssetMeta {
    pub asset_id: String,
    pub page_index: usize,
    pub file_name: String,
    pub mime_type: String,
    pub width_px: usize,
    pub height_px: usize,
    pub byte_length: usize,
}

#[derive(Debug, Clone)]
pub struct ExportImageBlock {
    pub asset_id: String,
    pub alt: String,
    pub src: Option<String>,
    pub rect_pt: PdfRectPt,
    pub width_px: usize,
    pub height_px: usize,
    pub placeholder: bool,
}

#[derive(Debug, Clone)]
pub struct ExportRun {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub monospace: bool,
    pub font_size_pt: f64,
    pub font_name: String,
    pub color_hex: String,
    pub link_href: Option<String>,
    pub rect_pt: PdfRectPt,
}

#[derive(Debug, Clone)]
pub enum ExportBlock {
    Heading {
        level: u8,
        runs: Vec<ExportRun>,
        rect_pt: PdfRectPt,
    },
    Paragraph {
        runs: Vec<ExportRun>,
        rect_pt: PdfRectPt,
    },
    List {
        ordered: bool,
        items: Vec<(u8, Vec<ExportRun>)>,
        rect_pt: PdfRectPt,
    },
    CodeBlock {
        text: String,
        rect_pt: PdfRectPt,
    },
    Table {
        table: PdfTable,
    },
    Image {
        image: ExportImageBlock,
    },
}

#[derive(Debug, Clone)]
pub struct ExportPage {
    pub page_index: usize,
    pub width_pt: f64,
    pub height_pt: f64,
    pub rotation: u16,
    pub crop_box: PdfRectPt,
    pub blocks: Vec<ExportBlock>,
    pub layout_runs: Vec<ExportRun>,
    pub layout_images: Vec<ExportImageBlock>,
}

#[derive(Debug, Clone)]
pub struct ExportIrDoc {
    pub title: Option<String>,
    pub author: Option<String>,
    pub total_page_count: usize,
    pub pages: Vec<ExportPage>,
    pub assets: Vec<(PdfExportAssetMeta, Vec<u8>)>,
    pub warnings: Vec<PdfExportWarning>,
}

pub struct BuildIrOpts<'a> {
    pub pages: Option<&'a [usize]>,
    pub start_page: Option<usize>,
    pub end_page: Option<usize>,
    pub normalize_nfc: bool,
    pub dehyphenate: bool,
    pub strip_headers_footers: bool,
    pub use_outline_headings: bool,
    pub base_heading_level: u8,
    pub detect_code_blocks: bool,
    pub image_mode: ExportImageMode,
    pub asset_path_prefix: &'a str,
    pub max_total_asset_bytes: usize,
    pub max_inline_data_url_bytes: usize,
}

pub fn is_safe_export_url(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    if let Some(rest) = trimmed.strip_prefix("#page-") {
        return !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit());
    }
    if trimmed.chars().any(|c| c.is_control()) {
        return false;
    }
    let Some((scheme, rest)) = trimmed.split_once(':') else {
        return false;
    };
    if rest.is_empty() {
        return false;
    }
    matches!(
        scheme.to_ascii_lowercase().as_str(),
        "https" | "http" | "mailto" | "tel"
    )
}

#[derive(Clone)]
struct PageLink {
    rect_pt: PdfRectPt,
    href: String,
    unsafe_stripped: bool,
}

fn collect_page_links(ctx: &PdfDocContext, page_idx: usize) -> Vec<PageLink> {
    let model = &ctx.document;
    let page = &model.pages[page_idx];
    let Some(page_dict) = model
        .get_obj(page.obj_id)
        .and_then(|o| model.resolve_dict(o))
    else {
        return Vec::new();
    };
    let Some(annots) = page_dict
        .get("Annots")
        .and_then(|o| model.resolve(o).as_array())
    else {
        return Vec::new();
    };

    let mut page_id_map: BTreeMap<(u32, u16), usize> = BTreeMap::new();
    for (i, p) in model.pages.iter().enumerate() {
        page_id_map.insert(p.obj_id, i);
    }

    let mut links = Vec::new();
    for aobj in annots {
        let Some(adict) = model.resolve_dict(aobj) else {
            continue;
        };
        if adict.get("Subtype").and_then(PdfObject::as_name) != Some("Link") {
            continue;
        }
        let Some(rect_arr) = adict.get("Rect").and_then(PdfObject::as_array) else {
            continue;
        };
        if rect_arr.len() < 4 {
            continue;
        }
        let x1 = rect_arr[0].as_f64().unwrap_or(0.0);
        let y1 = rect_arr[1].as_f64().unwrap_or(0.0);
        let x2 = rect_arr[2].as_f64().unwrap_or(0.0);
        let y2 = rect_arr[3].as_f64().unwrap_or(0.0);
        let rect_pt = PdfRectPt {
            x: x1.min(x2),
            y: y1.min(y2),
            width: (x2 - x1).abs(),
            height: (y2 - y1).abs(),
        };

        let mut raw_href: Option<String> = None;
        if let Some(action) = adict.get("A").and_then(|o| model.resolve_dict(o)) {
            let s_type = action.get("S").and_then(PdfObject::as_name);
            if s_type == Some("URI") {
                raw_href = action
                    .get("URI")
                    .and_then(|o| model.resolve(o).as_bytes())
                    .map(decode_pdf_text_string);
            } else if s_type == Some("GoTo") {
                if let Some(d_arr) = action.get("D").and_then(|o| model.resolve(o).as_array()) {
                    if let Some(target_id) = d_arr.first().and_then(PdfObject::as_ref) {
                        if let Some(&target_idx) = page_id_map.get(&target_id) {
                            raw_href = Some(format!("#page-{}", target_idx + 1));
                        }
                    }
                }
            }
        } else if let Some(d_arr) = adict.get("Dest").and_then(|o| model.resolve(o).as_array()) {
            if let Some(target_id) = d_arr.first().and_then(PdfObject::as_ref) {
                if let Some(&target_idx) = page_id_map.get(&target_id) {
                    raw_href = Some(format!("#page-{}", target_idx + 1));
                }
            }
        }

        if let Some(href) = raw_href {
            let safe = is_safe_export_url(&href);
            links.push(PageLink {
                rect_pt,
                href: if safe { href } else { String::new() },
                unsafe_stripped: !safe,
            });
        }
    }
    links
}

fn rect_contains_center(outer: &PdfRectPt, inner: &PdfRectPt) -> bool {
    let cx = inner.x + inner.width * 0.5;
    let cy = inner.y + inner.height * 0.5;
    cx >= outer.x - 1.5
        && cx <= outer.x + outer.width + 1.5
        && cy >= outer.y - 1.5
        && cy <= outer.y + outer.height + 1.5
}

fn is_genuine_table(table: &PdfTable, page_width_pt: f64) -> bool {
    if table.row_count < 2 || table.col_count < 2 || table.col_count > 16 {
        return false;
    }
    let non_empty = table.cells.iter().filter(|c| !c.text.trim().is_empty()).count();
    let total = table.cells.len().max(1);
    let fill_ratio = (non_empty as f64) / (total as f64);
    if fill_ratio < 0.4 {
        return false;
    }
    let max_cell_len = table
        .cells
        .iter()
        .map(|c| c.text.chars().count())
        .max()
        .unwrap_or(0);
    // Avoid swallowing 2-column prose pages into a fake 2-column table
    if table.col_count == 2 && max_cell_len > 90 && table.bbox_pt.width > page_width_pt * 0.75 {
        return false;
    }
    true
}

fn normalize_boilerplate_key(s: &str) -> String {
    s.trim()
        .chars()
        .map(|c| if c.is_ascii_digit() { '#' } else { c })
        .collect()
}

const MAX_XY_CUT_DEPTH: usize = 64;

fn sort_styled_by_lines(mut spans: Vec<StyledSpan>) -> Vec<StyledSpan> {
    spans.sort_by(|a, b| {
        b.rect_pt
            .y
            .total_cmp(&a.rect_pt.y)
            .then_with(|| a.rect_pt.x.total_cmp(&b.rect_pt.x))
    });
    let mut out = Vec::with_capacity(spans.len());
    let mut line_start = 0usize;
    while line_start < spans.len() {
        let anchor_y = spans[line_start].rect_pt.y;
        let mut anchor_fs = spans[line_start].font_size_pt;
        let mut line_end = line_start + 1;
        while line_end < spans.len() {
            let tol = 0.35 * anchor_fs.max(spans[line_end].font_size_pt);
            if (anchor_y - spans[line_end].rect_pt.y).abs() <= tol {
                anchor_fs = anchor_fs.max(spans[line_end].font_size_pt);
                line_end += 1;
            } else {
                break;
            }
        }
        spans[line_start..line_end].sort_by(|a, b| a.rect_pt.x.total_cmp(&b.rect_pt.x));
        out.extend(spans[line_start..line_end].iter().cloned());
        line_start = line_end;
    }
    out
}

fn xy_cut_styled(mut spans: Vec<StyledSpan>, depth: usize) -> Vec<StyledSpan> {
    if spans.len() <= 1 {
        return spans;
    }
    if depth < MAX_XY_CUT_DEPTH {
        spans.sort_by(|a, b| a.rect_pt.x.total_cmp(&b.rect_pt.x));
        let mut max_right = spans[0].rect_pt.x + spans[0].rect_pt.width;
        for i in 1..spans.len() {
            let gap = spans[i].rect_pt.x - max_right;
            if gap >= 12.0 {
                let right_part = spans.split_off(i);
                let mut left_sorted = xy_cut_styled(spans, depth + 1);
                let right_sorted = xy_cut_styled(right_part, depth + 1);
                left_sorted.extend(right_sorted);
                return left_sorted;
            }
            let r = spans[i].rect_pt.x + spans[i].rect_pt.width;
            if r > max_right {
                max_right = r;
            }
        }
    }
    sort_styled_by_lines(spans)
}

fn collect_outline_titles(nodes: &[PdfOutlineNode], out: &mut BTreeMap<usize, Vec<String>>) {
    for n in nodes {
        if let Some(pidx) = n.page_index {
            let t = n.title.trim().to_string();
            if !t.is_empty() {
                out.entry(pidx).or_default().push(t);
            }
        }
        collect_outline_titles(&n.children, out);
    }
}

/// Transform a PDF point rect (bottom-left origin) into top-left CSS coordinates inside `crop_box`, honoring `rotation` (`[PDF-UI-01]`).
pub fn pdf_rect_to_css_top_left(
    rect: &PdfRectPt,
    crop: &PdfRectPt,
    rotation: u16,
) -> (f64, f64, f64, f64) {
    let cw = crop.width.max(1.0);
    let ch = crop.height.max(1.0);
    let (page_w, page_h) = match rotation {
        90 | 270 => (ch, cw),
        _ => (cw, ch),
    };
    let u0 = (rect.x - crop.x) / cw;
    let v0 = (rect.y - crop.y) / ch;
    let u1 = (rect.x + rect.width - crop.x) / cw;
    let v1 = (rect.y + rect.height - crop.y) / ch;

    let map_pt = |u: f64, v: f64| -> (f64, f64) {
        let (nx, ny) = match rotation {
            90 => (1.0 - v, 1.0 - u),
            180 => (1.0 - u, v),
            270 => (v, u),
            _ => (u, 1.0 - v),
        };
        (nx * page_w, ny * page_h)
    };

    let (x_a, y_a) = map_pt(u0, v0);
    let (x_b, y_b) = map_pt(u1, v1);
    let left = x_a.min(x_b);
    let top = y_a.min(y_b);
    let width = (x_b - x_a).abs().max(1.0);
    let height = (y_b - y_a).abs().max(1.0);
    (left, top, width, height)
}

fn crc32_ieee(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

fn push_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(tag);
    out.extend_from_slice(payload);
    let mut crc_buf = Vec::with_capacity(4 + payload.len());
    crc_buf.extend_from_slice(tag);
    crc_buf.extend_from_slice(payload);
    out.extend_from_slice(&crc32_ieee(&crc_buf).to_be_bytes());
}

fn encode_png_rgb_or_gray(width: u32, height: u32, channels: u8, pixels: &[u8]) -> Option<Vec<u8>> {
    let stride = (width as usize).checked_mul(channels as usize)?;
    let expected = stride.checked_mul(height as usize)?;
    if pixels.len() < expected || (channels != 1 && channels != 3 && channels != 4) {
        return None;
    }
    let color_type = match channels {
        1 => 0u8,
        3 => 2u8,
        4 => 6u8,
        _ => return None,
    };
    let mut raw = Vec::with_capacity((stride + 1) * (height as usize));
    for row in 0..(height as usize) {
        raw.push(0); // Filter type 0 (None)
        let start = row * stride;
        raw.extend_from_slice(&pixels[start..start + stride]);
    }
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(&raw).ok()?;
    let idat = encoder.finish().ok()?;

    let mut png = Vec::with_capacity(64 + idat.len());
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8);
    ihdr.push(color_type);
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);
    push_png_chunk(&mut png, b"IHDR", &ihdr);
    push_png_chunk(&mut png, b"IDAT", &idat);
    push_png_chunk(&mut png, b"IEND", &[]);
    Some(png)
}

const BASE64_TABLE: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encode_base64(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = chunk.get(1).copied().unwrap_or(0) as u32;
        let b2 = chunk.get(2).copied().unwrap_or(0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(BASE64_TABLE[((n >> 18) & 63) as usize] as char);
        out.push(BASE64_TABLE[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            BASE64_TABLE[((n >> 6) & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            BASE64_TABLE[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

fn extract_image_bytes(
    ctx: &PdfDocContext,
    page_idx: usize,
    xobj_name: &str,
    total_decompressed: &mut usize,
) -> Option<(String, Vec<u8>)> {
    let model = &ctx.document;
    let page = &model.pages[page_idx];
    let page_dict = model.get_obj(page.obj_id).and_then(|o| model.resolve_dict(o))?;
    let xobjs = page_dict
        .get("Resources")
        .and_then(|o| model.resolve_dict(o))?
        .get("XObject")
        .and_then(|o| model.resolve_dict(o))?;
    let xobj = xobjs.get(xobj_name)?;
    let PdfObject::Stream { dict: xdict, data } = model.resolve(xobj) else {
        return None;
    };
    let filter_name = match xdict.get("Filter") {
        Some(PdfObject::Name(n)) => Some(n.as_str()),
        Some(PdfObject::Array(a)) => a.last().and_then(PdfObject::as_name),
        _ => None,
    };
    let xid = xobj.as_ref().unwrap_or((0, 0));
    if filter_name == Some("DCTDecode") {
        let raw_jpeg = decode_stream_bounded(
            xdict,
            data,
            xid,
            &ctx.security,
            false,
            &model.limits,
            total_decompressed,
        )
        .ok()?;
        return Some(("image/jpeg".to_string(), raw_jpeg));
    }

    let decoded = decode_stream_bounded(
        xdict,
        data,
        xid,
        &ctx.security,
        false,
        &model.limits,
        total_decompressed,
    )
    .ok()?;
    let w = xdict.get("Width").and_then(PdfObject::as_i64)? as u32;
    let h = xdict.get("Height").and_then(PdfObject::as_i64)? as u32;
    let bpc = xdict.get("BitsPerComponent").and_then(PdfObject::as_i64).unwrap_or(8);
    if bpc != 8 || w == 0 || h == 0 {
        return None;
    }
    let cs = match xdict.get("ColorSpace") {
        Some(PdfObject::Name(n)) => n.as_str(),
        Some(PdfObject::Array(a)) => a.first().and_then(PdfObject::as_name).unwrap_or("DeviceRGB"),
        _ => "DeviceRGB",
    };
    match cs {
        "DeviceGray" => encode_png_rgb_or_gray(w, h, 1, &decoded).map(|p| ("image/png".to_string(), p)),
        "DeviceRGB" => encode_png_rgb_or_gray(w, h, 3, &decoded).map(|p| ("image/png".to_string(), p)),
        "DeviceCMYK" => {
            let px_count = (w as usize).saturating_mul(h as usize);
            if decoded.len() < px_count.saturating_mul(4) {
                return None;
            }
            let mut rgb = Vec::with_capacity(px_count * 3);
            for chunk in decoded[..px_count * 4].as_chunks::<4>().0 {
                let c = f64::from(chunk[0]) / 255.0;
                let m = f64::from(chunk[1]) / 255.0;
                let y = f64::from(chunk[2]) / 255.0;
                let k = f64::from(chunk[3]) / 255.0;
                rgb.push(((1.0 - c) * (1.0 - k) * 255.0).round() as u8);
                rgb.push(((1.0 - m) * (1.0 - k) * 255.0).round() as u8);
                rgb.push(((1.0 - y) * (1.0 - k) * 255.0).round() as u8);
            }
            encode_png_rgb_or_gray(w, h, 3, &rgb).map(|p| ("image/png".to_string(), p))
        }
        _ => None,
    }
}

fn parse_list_prefix(line_text: &str) -> Option<(bool, String)> {
    let trimmed = line_text.trim_start();
    for bullet in ["• ", "- ", "* ", "– ", "— "] {
        if let Some(rest) = trimmed.strip_prefix(bullet) {
            return Some((false, rest.to_string()));
        }
    }
    let bytes = trimmed.as_bytes();
    let mut digits = 0usize;
    while digits < bytes.len() && bytes[digits].is_ascii_digit() && digits < 4 {
        digits += 1;
    }
    if digits > 0
        && digits + 1 < bytes.len()
        && (bytes[digits] == b'.' || bytes[digits] == b')')
        && bytes[digits + 1] == b' '
    {
        return Some((true, trimmed[digits + 2..].to_string()));
    }
    None
}

fn trim_run_prefix(runs: &[ExportRun], strip_chars: usize) -> Vec<ExportRun> {
    let mut remaining = strip_chars;
    let mut out = Vec::new();
    for r in runs {
        if remaining == 0 {
            out.push(r.clone());
            continue;
        }
        let count = r.text.chars().count();
        if count <= remaining {
            remaining -= count;
        } else {
            let sliced: String = r.text.chars().skip(remaining).collect();
            remaining = 0;
            let mut cloned = r.clone();
            cloned.text = sliced;
            out.push(cloned);
        }
    }
    out
}

pub fn build_export_ir(
    ctx: &PdfDocContext,
    opts: &BuildIrOpts<'_>,
) -> Result<ExportIrDoc, PdfWasmError> {
    require_permission(&ctx.security, |p| p.can_copy, "exportDocument")?;
    let page_indices = resolve_page_indices(
        ctx.document.pages.len(),
        opts.pages,
        opts.start_page,
        opts.end_page,
    )?;

    let inspection = inspect_document(ctx)?;
    let outline = if opts.use_outline_headings {
        extract_outline(ctx).unwrap_or_default()
    } else {
        Vec::new()
    };
    let mut outline_titles = BTreeMap::new();
    collect_outline_titles(&outline, &mut outline_titles);

    let all_tables = extract_tables(
        ctx,
        &ExtractTablesOpts {
            pages: Some(page_indices.clone()),
            csv_formula_guard: Some(false),
        },
    )
    .unwrap_or_default();

    let mut total_decompressed = 0usize;
    let mut warnings = Vec::new();
    type PageRawEntry = (usize, Vec<StyledSpan>, Vec<PageLink>, Vec<PdfTable>);
    let mut page_raw: Vec<PageRawEntry> = Vec::with_capacity(page_indices.len());
    let mut all_font_sizes: Vec<f64> = Vec::new();

    for &pidx in &page_indices {
        let page_heur = inspection.pages.get(pidx);
        if page_heur.is_some_and(|h| h.is_likely_scanned && h.char_count < 20) {
            warnings.push(PdfExportWarning {
                code: "scanned-page-no-text",
                page_index: pidx,
                message: format!(
                    "Page {} appears scanned with little or no extractable text; consider running embedOcrTextLayer.",
                    pidx + 1
                ),
            });
        }
        let spans = extract_styled_page_spans(
            ctx,
            pidx,
            opts.normalize_nfc,
            &mut total_decompressed,
        )?;
        for sp in &spans {
            all_font_sizes.push(sp.font_size_pt);
        }
        let links = collect_page_links(ctx, pidx);
        for lk in &links {
            if lk.unsafe_stripped {
                warnings.push(PdfExportWarning {
                    code: "unsafe-link-stripped",
                    page_index: pidx,
                    message: "Stripped unsafe hyperlink URI scheme during export.".to_string(),
                });
            }
        }
        let pw = page_heur.map(|h| h.width_pt).unwrap_or(595.0);
        let page_tables: Vec<PdfTable> = all_tables
            .iter()
            .filter(|t| t.page_index == pidx && is_genuine_table(t, pw))
            .cloned()
            .collect();

        page_raw.push((pidx, spans, links, page_tables));
    }

    all_font_sizes.sort_by(f64::total_cmp);
    let body_font_size = if all_font_sizes.is_empty() {
        12.0
    } else {
        all_font_sizes[all_font_sizes.len() / 2]
    };

    // Detect repeating boilerplate headers/footers across >= 3 sampled pages
    let mut boilerplate_keys: BTreeSet<String> = BTreeSet::new();
    if opts.strip_headers_footers && page_raw.len() >= 3 {
        let mut counts: BTreeMap<String, usize> = BTreeMap::new();
        for (pidx, spans, _, _) in &page_raw {
            let crop = inspection
                .pages
                .get(*pidx)
                .map(|h| h.crop_box.clone())
                .unwrap_or(PdfRectPt {
                    x: 0.0,
                    y: 0.0,
                    width: 595.0,
                    height: 842.0,
                });
            let top_band = crop.y + crop.height * 0.90;
            let bot_band = crop.y + crop.height * 0.10;
            let mut page_seen: BTreeSet<String> = BTreeSet::new();
            let mut band_lines: BTreeMap<i64, String> = BTreeMap::new();
            for sp in spans {
                if sp.rect_pt.y >= top_band || sp.rect_pt.y <= bot_band {
                    let y_key = (sp.rect_pt.y / 4.0).round() as i64;
                    let entry = band_lines.entry(y_key).or_default();
                    if !entry.is_empty() {
                        entry.push(' ');
                    }
                    entry.push_str(sp.text.trim());
                }
            }
            for (_, text) in band_lines {
                let norm = normalize_boilerplate_key(&text);
                if norm.chars().count() >= 3 && page_seen.insert(norm.clone()) {
                    *counts.entry(norm).or_insert(0) += 1;
                }
            }
        }
        let threshold = ((page_raw.len() as f64) * 0.6).ceil() as usize;
        for (key, cnt) in counts {
            if cnt >= 3 && cnt >= threshold {
                boilerplate_keys.insert(key);
            }
        }
    }

    let mut pages_out = Vec::with_capacity(page_raw.len());
    let mut assets_out: Vec<(PdfExportAssetMeta, Vec<u8>)> = Vec::new();
    let mut total_asset_bytes = 0usize;
    let mut asset_limit_warned = false;

    for (pidx, spans, links, page_tables) in page_raw {
        let page_heur = inspection.pages.get(pidx);
        let crop_box = page_heur
            .map(|h| h.crop_box.clone())
            .unwrap_or(PdfRectPt {
                x: 0.0,
                y: 0.0,
                width: 595.0,
                height: 842.0,
            });
        let rotation = page_heur.map(|h| h.rotation).unwrap_or(0);
        let (width_pt, height_pt) = match rotation {
            90 | 270 => (crop_box.height, crop_box.width),
            _ => (crop_box.width, crop_box.height),
        };

        let ordered = xy_cut_styled(spans, 0);
        let top_band = crop_box.y + crop_box.height * 0.90;
        let bot_band = crop_box.y + crop_box.height * 0.10;

        // Convert spans -> ExportRun, attaching links & building layout_runs
        let mut layout_runs: Vec<ExportRun> = Vec::with_capacity(ordered.len());
        let mut body_runs: Vec<ExportRun> = Vec::with_capacity(ordered.len());
        for sp in ordered {
            let href = links
                .iter()
                .find(|l| !l.href.is_empty() && rect_contains_center(&l.rect_pt, &sp.rect_pt))
                .map(|l| l.href.clone());
            let run = ExportRun {
                text: sp.text,
                bold: sp.bold,
                italic: sp.italic,
                monospace: sp.monospace,
                font_size_pt: sp.font_size_pt,
                font_name: sp.font_name,
                color_hex: sp.color_hex,
                link_href: href,
                rect_pt: sp.rect_pt,
            };
            layout_runs.push(run.clone());
            let inside_table = page_tables
                .iter()
                .any(|t| rect_contains_center(&t.bbox_pt, &run.rect_pt));
            if !inside_table {
                body_runs.push(run);
            }
        }

        // Group body_runs into visual lines (inserting spaces on X-gaps between adjacent runs)
        let mut lines: Vec<Vec<ExportRun>> = Vec::new();
        for run in body_runs {
            if let Some(last_line) = lines.last_mut() {
                let prev = &last_line[0];
                let tol = 0.35 * prev.font_size_pt.max(run.font_size_pt);
                let prev_right = last_line
                    .last()
                    .map(|r| r.rect_pt.x + r.rect_pt.width)
                    .unwrap_or(0.0);
                let gap = run.rect_pt.x - prev_right;
                if (prev.rect_pt.y - run.rect_pt.y).abs() <= tol && gap.abs() < 80.0 {
                    if let Some(last_r) = last_line.last_mut() {
                        if gap > last_r.font_size_pt * 0.18
                            && !last_r.text.ends_with(' ')
                            && !run.text.starts_with(' ')
                        {
                            last_r.text.push(' ');
                        }
                    }
                    last_line.push(run);
                    continue;
                }
            }
            lines.push(vec![run]);
        }

        // Filter repeating headers/footers from body lines
        if !boilerplate_keys.is_empty() {
            lines.retain(|line| {
                let y = line[0].rect_pt.y;
                if y < top_band && y > bot_band {
                    return true;
                }
                let joined: String = line
                    .iter()
                    .map(|r| r.text.trim())
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join(" ");
                !boilerplate_keys.contains(&normalize_boilerplate_key(&joined))
            });
        }

        // Cluster lines into semantic ExportBlock items
        let mut blocks: Vec<(f64, ExportBlock)> = Vec::new();
        let page_outlines = outline_titles.get(&pidx).map(Vec::as_slice).unwrap_or(&[]);
        let mut idx = 0usize;
        while idx < lines.len() {
            let line = &lines[idx];
            let line_y = line[0].rect_pt.y;
            let line_x = line[0].rect_pt.x;
            let line_text: String = line
                .iter()
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>()
                .join(" ")
                .trim()
                .to_string();
            if line_text.is_empty() {
                idx += 1;
                continue;
            }
            let max_fs = line
                .iter()
                .map(|r| r.font_size_pt)
                .fold(0.0f64, f64::max);
            let all_bold = line.iter().all(|r| r.bold);
            let mono_count = line.iter().filter(|r| r.monospace).count();

            // 1. Code block detection
            if opts.detect_code_blocks && mono_count * 5 >= line.len() * 4 {
                let mut code_lines = vec![line_text];
                let rect = line[0].rect_pt.clone();
                idx += 1;
                while idx < lines.len() {
                    let next = &lines[idx];
                    let mc = next.iter().filter(|r| r.monospace).count();
                    if mc * 5 >= next.len() * 4 {
                        let txt: String = next.iter().map(|r| r.text.as_str()).collect::<Vec<_>>().join(" ");
                        code_lines.push(txt);
                        idx += 1;
                    } else {
                        break;
                    }
                }
                blocks.push((
                    line_y,
                    ExportBlock::CodeBlock {
                        text: code_lines.join("\n"),
                        rect_pt: rect,
                    },
                ));
                continue;
            }

            // 2. Heading detection
            let outline_hit = page_outlines
                .iter()
                .any(|ot| ot.eq_ignore_ascii_case(&line_text) || line_text.starts_with(ot));
            let ratio = max_fs / body_font_size.max(1.0);
            let detected_level = if outline_hit || ratio >= 1.75 {
                Some(1u8)
            } else if ratio >= 1.40 {
                Some(2u8)
            } else if ratio >= 1.18 {
                Some(3u8)
            } else if all_bold && line_text.chars().count() <= 80 && ratio >= 1.02 {
                Some(4u8)
            } else {
                None
            };
            if let Some(raw_lvl) = detected_level {
                let lvl = raw_lvl
                    .saturating_add(opts.base_heading_level.saturating_sub(1))
                    .clamp(1, 6);
                let rect = line[0].rect_pt.clone();
                blocks.push((
                    line_y,
                    ExportBlock::Heading {
                        level: lvl,
                        runs: line.clone(),
                        rect_pt: rect,
                    },
                ));
                idx += 1;
                continue;
            }

            // 3. List detection
            if let Some((ordered, _)) = parse_list_prefix(&line_text) {
                let rect = line[0].rect_pt.clone();
                let base_x = line_x;
                let mut items: Vec<(u8, Vec<ExportRun>)> = Vec::new();
                while idx < lines.len() {
                    let cur_line = &lines[idx];
                    let cur_txt: String = cur_line
                        .iter()
                        .map(|r| r.text.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                        .trim()
                        .to_string();
                    if let Some((cur_ord, _)) = parse_list_prefix(&cur_txt) {
                        if cur_ord == ordered {
                            let indent = (((cur_line[0].rect_pt.x - base_x).max(0.0)) / 14.0)
                                .round()
                                .clamp(0.0, 3.0) as u8;
                            let prefix_len = cur_txt.chars().count().saturating_sub(
                                parse_list_prefix(&cur_txt)
                                    .map(|(_, r)| r.chars().count())
                                    .unwrap_or(0),
                            );
                            items.push((indent, trim_run_prefix(cur_line, prefix_len)));
                            idx += 1;
                            continue;
                        }
                    }
                    break;
                }
                blocks.push((
                    line_y,
                    ExportBlock::List {
                        ordered,
                        items,
                        rect_pt: rect,
                    },
                ));
                continue;
            }

            // 4. Paragraph clustering + de-hyphenation
            let rect = line[0].rect_pt.clone();
            let mut para_runs = line.clone();
            let mut prev_y = line_y;
            idx += 1;
            while idx < lines.len() {
                let next_line = &lines[idx];
                let next_y = next_line[0].rect_pt.y;
                let next_fs = next_line.iter().map(|r| r.font_size_pt).fold(0.0f64, f64::max);
                let next_txt: String = next_line
                    .iter()
                    .map(|r| r.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
                    .trim()
                    .to_string();
                let next_ratio = next_fs / body_font_size.max(1.0);
                if (prev_y - next_y).abs() > max_fs.max(next_fs) * 1.65
                    || next_ratio >= 1.18
                    || parse_list_prefix(&next_txt).is_some()
                    || (next_line[0].rect_pt.x - line_x).abs() > 24.0
                {
                    break;
                }
                let dehyph = opts.dehyphenate
                    && para_runs
                        .last()
                        .is_some_and(|r| r.text.trim_end().ends_with('-'))
                    && next_line
                        .first()
                        .and_then(|r| r.text.trim_start().chars().next())
                        .is_some_and(|c| c.is_alphabetic());
                if dehyph {
                    if let Some(last_r) = para_runs.last_mut() {
                        let trimmed = last_r.text.trim_end();
                        last_r.text = trimmed[..trimmed.len().saturating_sub(1)].to_string();
                    }
                } else if let Some(last_r) = para_runs.last_mut() {
                    if !last_r.text.ends_with(' ') {
                        last_r.text.push(' ');
                    }
                }
                para_runs.extend(next_line.clone());
                prev_y = next_y;
                idx += 1;
            }
            blocks.push((
                line_y,
                ExportBlock::Paragraph {
                    runs: para_runs,
                    rect_pt: rect,
                },
            ));
        }

        // Insert exact-once Tables at their Y coordinate
        for table in page_tables {
            let ty = table.bbox_pt.y + table.bbox_pt.height;
            blocks.push((ty, ExportBlock::Table { table }));
        }

        // Extract / reference Images
        let mut layout_images = Vec::new();
        if opts.image_mode != ExportImageMode::None {
            let page_imgs = get_page_images(
                ctx,
                &crate::inspect::PageFilterOpts {
                    pages: Some(vec![pidx]),
                },
            )
            .unwrap_or_default();
            for (img_idx, img_info) in page_imgs.iter().enumerate() {
                let mut src = None;
                let mut is_placeholder = true;
                if matches!(
                    opts.image_mode,
                    ExportImageMode::Extract | ExportImageMode::DataUrl
                ) {
                    if let Some((mime_type, img_bytes)) =
                        extract_image_bytes(ctx, pidx, &img_info.name, &mut total_decompressed)
                    {
                        let ext = if mime_type == "image/jpeg" { "jpg" } else { "png" };
                        let file_name = format!("p{}-img{}.{ext}", pidx + 1, img_idx + 1);
                        if opts.image_mode == ExportImageMode::Extract {
                            if total_asset_bytes + img_bytes.len() <= opts.max_total_asset_bytes {
                                total_asset_bytes += img_bytes.len();
                                src = Some(format!("{}{file_name}", opts.asset_path_prefix));
                                is_placeholder = false;
                                assets_out.push((
                                    PdfExportAssetMeta {
                                        asset_id: img_info.image_id.clone(),
                                        page_index: pidx,
                                        file_name,
                                        mime_type,
                                        width_px: img_info.width_px,
                                        height_px: img_info.height_px,
                                        byte_length: img_bytes.len(),
                                    },
                                    img_bytes,
                                ));
                            } else if !asset_limit_warned {
                                asset_limit_warned = true;
                                warnings.push(PdfExportWarning {
                                    code: "asset-limit-reached",
                                    page_index: pidx,
                                    message: "Cumulative extracted asset limit reached; remaining images emitted as placeholders.".to_string(),
                                });
                            }
                        } else if opts.image_mode == ExportImageMode::DataUrl {
                            if img_bytes.len() <= opts.max_inline_data_url_bytes {
                                let b64 = encode_base64(&img_bytes);
                                src = Some(format!("data:{mime_type};base64,{b64}"));
                                is_placeholder = false;
                            } else if !asset_limit_warned {
                                asset_limit_warned = true;
                                warnings.push(PdfExportWarning {
                                    code: "asset-limit-reached",
                                    page_index: pidx,
                                    message: "Image exceeded maxInlineDataUrlBytes; emitted as placeholder.".to_string(),
                                });
                            }
                        }
                    }
                }
                let img_block = ExportImageBlock {
                    asset_id: img_info.image_id.clone(),
                    alt: format!("Figure p{}-img{}", pidx + 1, img_idx + 1),
                    src,
                    rect_pt: img_info.rect_pt.clone(),
                    width_px: img_info.width_px,
                    height_px: img_info.height_px,
                    placeholder: is_placeholder,
                };
                let iy = img_info.rect_pt.y + img_info.rect_pt.height;
                layout_images.push(img_block.clone());
                blocks.push((iy, ExportBlock::Image { image: img_block }));
            }
        }

        // Sort blocks descending by Y (top-to-bottom in PDF coordinates)
        blocks.sort_by(|(ya, _), (yb, _)| yb.total_cmp(ya));
        pages_out.push(ExportPage {
            page_index: pidx,
            width_pt,
            height_pt,
            rotation,
            crop_box,
            blocks: blocks.into_iter().map(|(_, b)| b).collect(),
            layout_runs,
            layout_images,
        });
    }

    Ok(ExportIrDoc {
        title: inspection.metadata.title,
        author: inspection.metadata.author,
        total_page_count: inspection.page_count,
        pages: pages_out,
        assets: assets_out,
        warnings,
    })
}

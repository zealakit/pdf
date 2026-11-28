use std::collections::{BTreeMap, BTreeSet};

use pdf_common::error::PdfWasmError;
use serde::Deserialize;

use crate::fonts::{
    check_glyph_coverage_and_subset, encode_text_as_hex_gids, measure_text_pt, resolve_font_bytes,
};
use crate::manipulate::serialize_pdf;
use crate::parser::{PdfObjId, PdfObject};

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
    Heading {
        level: u8,
        text: String,
    },
    Paragraph {
        text: String,
        font_size_pt: Option<f64>,
    },
    KeyValue {
        items: Vec<KeyValueItem>,
    },
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
        repeat_header: Option<bool>,
    },
    Image {
        bytes_offset: usize,
        bytes_len: usize,
        width_pt: f64,
        height_pt: Option<f64>,
    },
    PageBreak,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeneratePdfInput {
    pub title: Option<String>,
    pub page_size: Option<serde_json::Value>,
    pub orientation: Option<String>,
    pub margins_pt: Option<MarginsPt>,
    pub header_text: Option<String>,
    pub footer_text: Option<String>,
    pub blocks: Vec<PdfBlockInput>,
    pub fonts: Option<BTreeMap<String, Vec<u8>>>,
}

fn resolve_page_dims(
    page_size: Option<&serde_json::Value>,
    orientation: Option<&str>,
) -> Result<(f64, f64), PdfWasmError> {
    let (mut w, mut h) = match page_size {
        None => (595.28, 841.89), // A4
        Some(serde_json::Value::String(s)) => match s.as_str() {
            "A4" => (595.28, 841.89),
            "Letter" => (612.0, 792.0),
            _ => return Err(PdfWasmError::generate_spec_invalid("pageSize")),
        },
        Some(serde_json::Value::Object(map)) => {
            let cw = map
                .get("widthPt")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            let ch = map
                .get("heightPt")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0);
            if cw <= 0.0 || ch <= 0.0 {
                return Err(PdfWasmError::generate_spec_invalid("pageSize"));
            }
            (cw, ch)
        }
        _ => return Err(PdfWasmError::generate_spec_invalid("pageSize")),
    };
    if orientation == Some("landscape") {
        core::mem::swap(&mut w, &mut h);
    }
    Ok((w, h))
}

fn wrap_lines(
    text: &str,
    font_size: f64,
    max_width: f64,
    char_to_gid: &BTreeMap<char, u16>,
    widths: &BTreeMap<u16, u16>,
) -> Vec<String> {
    let mut lines = Vec::new();
    for para in text.split('\n') {
        let mut current = String::new();
        for word in para.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            if measure_text_pt(&candidate, font_size, char_to_gid, widths) <= max_width
                || current.is_empty()
            {
                current = candidate;
            } else {
                lines.push(current);
                current = word.to_string();
            }
        }
        if !current.is_empty() || para.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

pub fn generate_pdf(spec: &GeneratePdfInput) -> Result<Vec<u8>, PdfWasmError> {
    if spec.blocks.len() > 5000 {
        return Err(PdfWasmError::generate_spec_invalid("blocks"));
    }
    let (page_w, page_h) =
        resolve_page_dims(spec.page_size.as_ref(), spec.orientation.as_deref())?;
    let margins = spec.margins_pt.clone().unwrap_or_default();
    let content_w = page_w - margins.left - margins.right;
    let content_h = page_h - margins.top - margins.bottom;
    if content_w <= 0.0 || content_h <= 0.0 {
        return Err(PdfWasmError::generate_spec_invalid("marginsPt"));
    }

    let mut needed_chars = BTreeSet::new();
    needed_chars.insert(' ');
    for d in '0'..='9' {
        needed_chars.insert(d);
    }
    if let Some(ref hdr) = spec.header_text {
        for ch in hdr.chars() {
            needed_chars.insert(ch);
        }
    }
    if let Some(ref ftr) = spec.footer_text {
        for ch in ftr.chars() {
            needed_chars.insert(ch);
        }
    }
    for block in &spec.blocks {
        match block {
            PdfBlockInput::Heading { text, .. } | PdfBlockInput::Paragraph { text, .. } => {
                for ch in text.chars() {
                    needed_chars.insert(ch);
                }
            }
            PdfBlockInput::KeyValue { items } => {
                for kv in items {
                    for ch in kv.key.chars().chain(": ".chars()).chain(kv.value.chars()) {
                        needed_chars.insert(ch);
                    }
                }
            }
            PdfBlockInput::Table { headers, rows, .. } => {
                for h in headers {
                    for ch in h.chars() {
                        needed_chars.insert(ch);
                    }
                }
                for row in rows {
                    for cell in row {
                        for ch in cell.chars() {
                            needed_chars.insert(ch);
                        }
                    }
                }
            }
            PdfBlockInput::Image {
                bytes_len,
                width_pt,
                ..
            } => {
                if *bytes_len == 0 || *width_pt <= 0.0 {
                    return Err(PdfWasmError::generate_spec_invalid("image"));
                }
            }
            PdfBlockInput::PageBreak => {}
        }
    }

    let mut objects: BTreeMap<PdfObjId, PdfObject> = BTreeMap::new();
    let mut next_id = 3u32; // 1=Catalog, 2=Pages

    let empty_fonts = BTreeMap::new();
    let custom_fonts = spec.fonts.as_ref().unwrap_or(&empty_fonts);
    let font_bytes = resolve_font_bytes(custom_fonts, "default");
    let subset_font = check_glyph_coverage_and_subset(
        font_bytes,
        "default",
        &needed_chars,
        &mut objects,
        &mut next_id,
    )?;

    let mut page_streams: Vec<String> = vec![String::new()];
    let mut heading_bookmarks: Vec<(String, usize, f64)> = Vec::new();
    let top_y = page_h - margins.top;
    let bottom_y = margins.bottom;
    let mut cursor_y = top_y;

    let ensure_space = |needed: f64, cur_y: &mut f64, pages: &mut Vec<String>| {
        if *cur_y - needed < bottom_y {
            pages.push(String::new());
            *cur_y = top_y;
        }
    };

    for block in &spec.blocks {
        match block {
            PdfBlockInput::PageBreak => {
                page_streams.push(String::new());
                cursor_y = top_y;
            }
            PdfBlockInput::Heading { level, text } => {
                let sz = match level {
                    1 => 20.0,
                    2 => 16.0,
                    _ => 13.0,
                };
                let lh = sz * 1.4;
                ensure_space(lh, &mut cursor_y, &mut page_streams);
                let page_idx = page_streams.len() - 1;
                heading_bookmarks.push((text.clone(), page_idx, cursor_y));
                let hex = encode_text_as_hex_gids(text, &subset_font.char_to_gid);
                if let Some(cur) = page_streams.last_mut() {
                    cur.push_str(&format!(
                        "BT /F1 {sz:.1} Tf {:.2} {:.2} Td {hex} Tj ET\n",
                        margins.left,
                        cursor_y - sz
                    ));
                }
                cursor_y -= lh + 4.0;
            }
            PdfBlockInput::Paragraph { text, font_size_pt } => {
                let sz = font_size_pt.unwrap_or(11.0);
                let lh = sz * 1.35;
                let lines = wrap_lines(
                    text,
                    sz,
                    content_w,
                    &subset_font.char_to_gid,
                    &subset_font.glyph_widths_1000,
                );
                for line in lines {
                    ensure_space(lh, &mut cursor_y, &mut page_streams);
                    let hex = encode_text_as_hex_gids(&line, &subset_font.char_to_gid);
                    if let Some(cur) = page_streams.last_mut() {
                        cur.push_str(&format!(
                            "BT /F1 {sz:.1} Tf {:.2} {:.2} Td {hex} Tj ET\n",
                            margins.left,
                            cursor_y - sz
                        ));
                    }
                    cursor_y -= lh;
                }
                cursor_y -= 4.0;
            }
            PdfBlockInput::KeyValue { items } => {
                let sz = 10.5;
                let lh = 15.0;
                for kv in items {
                    ensure_space(lh, &mut cursor_y, &mut page_streams);
                    let line = format!("{}: {}", kv.key, kv.value);
                    let hex = encode_text_as_hex_gids(&line, &subset_font.char_to_gid);
                    if let Some(cur) = page_streams.last_mut() {
                        cur.push_str(&format!(
                            "BT /F1 {sz:.1} Tf {:.2} {:.2} Td {hex} Tj ET\n",
                            margins.left,
                            cursor_y - sz
                        ));
                    }
                    cursor_y -= lh;
                }
                cursor_y -= 4.0;
            }
            PdfBlockInput::Table {
                headers,
                rows,
                repeat_header,
            } => {
                let repeat_hdr = repeat_header.unwrap_or(true);
                let col_count = headers
                    .len()
                    .max(rows.iter().map(Vec::len).max().unwrap_or(1))
                    .max(1);
                let col_w = content_w / (col_count as f64);
                let row_h = 18.0;
                let draw_row = |cells: &[String], y: f64, dst: &mut String| {
                    for (cidx, cell) in cells.iter().enumerate() {
                        let cx = margins.left + (cidx as f64) * col_w;
                        let hex = encode_text_as_hex_gids(cell, &subset_font.char_to_gid);
                        dst.push_str(&format!(
                            "BT /F1 10 Tf {:.2} {:.2} Td {hex} Tj ET\n",
                            cx + 2.0,
                            y - 13.0
                        ));
                    }
                };
                if !headers.is_empty() {
                    ensure_space(row_h, &mut cursor_y, &mut page_streams);
                    if let Some(cur) = page_streams.last_mut() {
                        draw_row(headers, cursor_y, cur);
                    }
                    cursor_y -= row_h;
                }
                for row in rows {
                    if cursor_y - row_h < bottom_y {
                        page_streams.push(String::new());
                        cursor_y = top_y;
                        if repeat_hdr && !headers.is_empty() {
                            if let Some(cur) = page_streams.last_mut() {
                                draw_row(headers, cursor_y, cur);
                            }
                            cursor_y -= row_h;
                        }
                    }
                    if let Some(cur) = page_streams.last_mut() {
                        draw_row(row, cursor_y, cur);
                    }
                    cursor_y -= row_h;
                }
                cursor_y -= 6.0;
            }
            PdfBlockInput::Image { width_pt, height_pt, .. } => {
                let ih = height_pt.unwrap_or(*width_pt * 0.6);
                ensure_space(ih, &mut cursor_y, &mut page_streams);
                cursor_y -= ih + 6.0;
            }
        }
    }

    let total_pages = page_streams.len();
    let mut page_ids = Vec::with_capacity(total_pages);

    for (idx, mut body) in page_streams.into_iter().enumerate() {
        let page_num_str = (idx + 1).to_string();
        let total_str = total_pages.to_string();
        if let Some(ref hdr) = spec.header_text {
            let rendered = hdr
                .replace("{{page}}", &page_num_str)
                .replace("{{totalPages}}", &total_str);
            let hex = encode_text_as_hex_gids(&rendered, &subset_font.char_to_gid);
            body.push_str(&format!(
                "BT /F1 9 Tf {:.2} {:.2} Td {hex} Tj ET\n",
                margins.left,
                page_h - margins.top + 14.0
            ));
        }
        if let Some(ref ftr) = spec.footer_text {
            let rendered = ftr
                .replace("{{page}}", &page_num_str)
                .replace("{{totalPages}}", &total_str);
            let hex = encode_text_as_hex_gids(&rendered, &subset_font.char_to_gid);
            body.push_str(&format!(
                "BT /F1 9 Tf {:.2} {:.2} Td {hex} Tj ET\n",
                margins.left,
                margins.bottom - 18.0
            ));
        }

        let content_id = (next_id, 0);
        next_id += 1;
        objects.insert(
            content_id,
            PdfObject::Stream {
                dict: BTreeMap::new(),
                data: body.into_bytes(),
            },
        );

        let page_id = (next_id, 0);
        next_id += 1;
        let mut pdict = BTreeMap::new();
        pdict.insert("Type".to_string(), PdfObject::Name("Page".to_string()));
        pdict.insert("Parent".to_string(), PdfObject::Ref(2, 0));
        pdict.insert(
            "MediaBox".to_string(),
            PdfObject::Array(vec![
                PdfObject::Int(0),
                PdfObject::Int(0),
                PdfObject::Real(page_w),
                PdfObject::Real(page_h),
            ]),
        );
        pdict.insert("Contents".to_string(), PdfObject::Ref(content_id.0, 0));
        let mut font_res = BTreeMap::new();
        font_res.insert(
            "F1".to_string(),
            PdfObject::Ref(subset_font.font_obj_id.0, subset_font.font_obj_id.1),
        );
        let mut res_dict = BTreeMap::new();
        res_dict.insert("Font".to_string(), PdfObject::Dict(font_res));
        pdict.insert("Resources".to_string(), PdfObject::Dict(res_dict));
        objects.insert(page_id, PdfObject::Dict(pdict));
        page_ids.push(page_id);
    }

    let kids: Vec<PdfObject> = page_ids
        .iter()
        .map(|&(o, g)| PdfObject::Ref(o, g))
        .collect();
    let mut pages_dict = BTreeMap::new();
    pages_dict.insert("Type".to_string(), PdfObject::Name("Pages".to_string()));
    pages_dict.insert("Kids".to_string(), PdfObject::Array(kids));
    pages_dict.insert("Count".to_string(), PdfObject::Int(total_pages as i64));
    objects.insert((2, 0), PdfObject::Dict(pages_dict));

    let mut cat_dict = BTreeMap::new();
    cat_dict.insert("Type".to_string(), PdfObject::Name("Catalog".to_string()));
    cat_dict.insert("Pages".to_string(), PdfObject::Ref(2, 0));

    if !heading_bookmarks.is_empty() {
        let outlines_id = (next_id, 0);
        next_id += 1;
        let first_item_id = next_id;
        let count = heading_bookmarks.len();
        for (i, (title, pidx, y_pt)) in heading_bookmarks.into_iter().enumerate() {
            let item_id = (first_item_id + i as u32, 0);
            let target = page_ids[pidx];
            let mut item = BTreeMap::new();
            item.insert("Title".to_string(), PdfObject::Str(title.into_bytes()));
            item.insert("Parent".to_string(), PdfObject::Ref(outlines_id.0, 0));
            item.insert(
                "Dest".to_string(),
                PdfObject::Array(vec![
                    PdfObject::Ref(target.0, target.1),
                    PdfObject::Name("XYZ".to_string()),
                    PdfObject::Int(0),
                    PdfObject::Real(y_pt),
                    PdfObject::Null,
                ]),
            );
            if i + 1 < count {
                item.insert("Next".to_string(), PdfObject::Ref(item_id.0 + 1, 0));
            }
            if i > 0 {
                item.insert("Prev".to_string(), PdfObject::Ref(item_id.0 - 1, 0));
            }
            objects.insert(item_id, PdfObject::Dict(item));
        }
        let mut outlines_dict = BTreeMap::new();
        outlines_dict.insert("Type".to_string(), PdfObject::Name("Outlines".to_string()));
        outlines_dict.insert("First".to_string(), PdfObject::Ref(first_item_id, 0));
        outlines_dict.insert(
            "Last".to_string(),
            PdfObject::Ref(first_item_id + count as u32 - 1, 0),
        );
        outlines_dict.insert("Count".to_string(), PdfObject::Int(count as i64));
        objects.insert(outlines_id, PdfObject::Dict(outlines_dict));
        cat_dict.insert("Outlines".to_string(), PdfObject::Ref(outlines_id.0, 0));
        let _ = next_id + count as u32;
    }

    objects.insert((1, 0), PdfObject::Dict(cat_dict));
    let mut trailer = BTreeMap::new();
    trailer.insert("Root".to_string(), PdfObject::Ref(1, 0));

    if let Some(ref title) = spec.title {
        let info_id = (objects.keys().map(|(o, _)| *o).max().unwrap_or(2) + 1, 0);
        let mut info = BTreeMap::new();
        info.insert("Title".to_string(), PdfObject::Str(title.as_bytes().to_vec()));
        objects.insert(info_id, PdfObject::Dict(info));
        trailer.insert("Info".to_string(), PdfObject::Ref(info_id.0, 0));
    }

    Ok(serialize_pdf(&objects, &trailer))
}

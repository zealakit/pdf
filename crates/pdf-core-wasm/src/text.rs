use std::collections::BTreeMap;

use pdf_common::error::PdfWasmError;
use serde::{Deserialize, Serialize};
use unicode_normalization::UnicodeNormalization;

use crate::decrypt::require_permission;
use crate::inspect::PdfRectPt;
use crate::parser::{decode_pdf_text_string, decode_stream_bounded, Lexer, PdfDict, PdfObject};
use crate::store::PdfDocContext;

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractTextOpts {
    pub pages: Option<Vec<usize>>,
    pub start_page: Option<usize>,
    pub end_page: Option<usize>,
    pub include_spans: Option<bool>,
    pub normalize_nfc: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfTextSpan {
    pub text: String,
    pub rect_pt: PdfRectPt,
    pub font_size_pt: f64,
    pub char_offset_start: usize,
    pub char_offset_end: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfPageText {
    pub page_index: usize,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spans: Option<Vec<PdfTextSpan>>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchTextOpts {
    pub query: String,
    pub pages: Option<Vec<usize>>,
    pub case_sensitive: Option<bool>,
    pub diacritic_insensitive: Option<bool>,
    pub whole_word: Option<bool>,
    pub max_matches: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfSearchMatch {
    pub page_index: usize,
    pub match_index: usize,
    pub snippet: String,
    pub rects_pt: Vec<PdfRectPt>,
}

pub fn resolve_page_indices(
    page_count: usize,
    pages: Option<&[usize]>,
    start_page: Option<usize>,
    end_page: Option<usize>,
) -> Result<Vec<usize>, PdfWasmError> {
    if let Some(list) = pages {
        for &p in list {
            if p >= page_count {
                return Err(PdfWasmError::page_out_of_range(p, page_count));
            }
        }
        return Ok(list.to_vec());
    }
    if start_page.is_some() || end_page.is_some() {
        let s = start_page.unwrap_or(0);
        let e = end_page.unwrap_or(page_count.saturating_sub(1));
        if s >= page_count {
            return Err(PdfWasmError::page_out_of_range(s, page_count));
        }
        if e >= page_count || e < s {
            return Err(PdfWasmError::page_out_of_range(e, page_count));
        }
        return Ok((s..=e).collect());
    }
    Ok((0..page_count).collect())
}

#[derive(Default, Clone)]
struct FontMap {
    to_unicode: BTreeMap<u32, String>,
    is_two_byte: bool,
    is_mac_roman: bool,
}

fn decode_mac_roman_byte(b: u8) -> &'static str {
    match b {
        0xA5 => "•",
        0xD0 => "–",
        0xD1 => "—",
        0xD2 => "“",
        0xD3 => "”",
        0xD4 => "‘",
        0xD5 => "’",
        0xDE => "fi",
        0xDF => "fl",
        _ => "",
    }
}

impl FontMap {
    fn decode_bytes(&self, bytes: &[u8]) -> String {
        if self.to_unicode.is_empty() {
            if self.is_mac_roman {
                let mut out = String::with_capacity(bytes.len());
                for &b in bytes {
                    let mapped = decode_mac_roman_byte(b);
                    if !mapped.is_empty() {
                        out.push_str(mapped);
                    } else {
                        out.push(char::from(b));
                    }
                }
                return out;
            }
            return decode_pdf_text_string(bytes);
        }
        let mut out = String::new();
        if self.is_two_byte && bytes.len() >= 2 {
            for pair in bytes.as_chunks::<2>().0 {
                let code = u32::from(u16::from_be_bytes([pair[0], pair[1]]));
                if let Some(mapped) = self.to_unicode.get(&code) {
                    out.push_str(mapped);
                } else if let Some(ch) = char::from_u32(code) {
                    out.push(ch);
                }
            }
            return out;
        }
        for &b in bytes {
            let code = u32::from(b);
            if let Some(mapped) = self.to_unicode.get(&code) {
                out.push_str(mapped);
            } else {
                out.push(char::from(b));
            }
        }
        out
    }
}

fn parse_tounicode_cmap(cmap: &[u8]) -> FontMap {
    let text = String::from_utf8_lossy(cmap);
    let mut map = BTreeMap::new();
    let mut is_two_byte = false;
    let lines: Vec<&str> = text.lines().collect();
    let mut i = 0usize;
    while i < lines.len() {
        let line = lines[i].trim();
        if line.ends_with("beginbfchar") {
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("endbfchar") {
                let parts: Vec<&str> = lines[i].split_whitespace().collect();
                if parts.len() >= 2 {
                    if let (Some(src), Some(dst)) = (parse_hex_u32(parts[0]), parse_hex_utf16(parts[1])) {
                        if parts[0].trim_matches(|c| c == '<' || c == '>').len() > 2 {
                            is_two_byte = true;
                        }
                        map.insert(src, dst);
                    }
                }
                i += 1;
            }
        } else if line.ends_with("beginbfrange") {
            i += 1;
            while i < lines.len() && !lines[i].trim().starts_with("endbfrange") {
                let parts: Vec<&str> = lines[i].split_whitespace().collect();
                if parts.len() >= 3 {
                    if let (Some(start), Some(end), Some(dst)) = (
                        parse_hex_u32(parts[0]),
                        parse_hex_u32(parts[1]),
                        parse_hex_utf16(parts[2]),
                    ) {
                        if parts[0].trim_matches(|c| c == '<' || c == '>').len() > 2 {
                            is_two_byte = true;
                        }
                        if let Some(first_ch) = dst.chars().next() {
                            for offset in 0..=(end.saturating_sub(start)).min(512) {
                                if let Some(ch) = char::from_u32((first_ch as u32) + offset) {
                                    map.insert(start + offset, ch.to_string());
                                }
                            }
                        }
                    }
                }
                i += 1;
            }
        }
        i += 1;
    }
    FontMap {
        to_unicode: map,
        is_two_byte,
        is_mac_roman: false,
    }
}

fn parse_hex_u32(tok: &str) -> Option<u32> {
    let clean = tok.trim().trim_start_matches('<').trim_end_matches('>');
    u32::from_str_radix(clean, 16).ok()
}

fn parse_hex_utf16(tok: &str) -> Option<String> {
    let clean = tok.trim().trim_start_matches('<').trim_end_matches('>');
    if clean.len() < 2 || !clean.len().is_multiple_of(2) {
        return None;
    }
    let mut bytes = Vec::with_capacity(clean.len() / 2);
    let chars: Vec<char> = clean.chars().collect();
    for pair in chars.as_chunks::<2>().0 {
        let s: String = pair.iter().collect();
        bytes.push(u8::from_str_radix(&s, 16).ok()?);
    }
    if bytes.len() >= 2 && bytes.len().is_multiple_of(2) {
        let mut units = Vec::with_capacity(bytes.len() / 2);
        for pair in bytes.as_chunks::<2>().0 {
            units.push(u16::from_be_bytes([pair[0], pair[1]]));
        }
        Some(String::from_utf16_lossy(&units))
    } else {
        Some(decode_pdf_text_string(&bytes))
    }
}

fn build_page_font_maps(
    ctx: &PdfDocContext,
    page_dict: &PdfDict,
    total_decompressed: &mut usize,
) -> Result<BTreeMap<String, FontMap>, PdfWasmError> {
    let model = &ctx.document;
    let mut maps = BTreeMap::new();
    let Some(fonts) = page_dict
        .get("Resources")
        .and_then(|o| model.resolve_dict(o))
        .and_then(|r| r.get("Font"))
        .and_then(|o| model.resolve_dict(o))
    else {
        return Ok(maps);
    };

    for (name, fobj) in fonts {
        if let Some(fdict) = model.resolve_dict(fobj) {
            if let Some(tu_obj) = fdict.get("ToUnicode") {
                if let PdfObject::Stream { dict: sdict, data } = model.resolve(tu_obj) {
                    let cid = tu_obj.as_ref().unwrap_or((0, 0));
                    let decoded = decode_stream_bounded(
                        sdict,
                        data,
                        cid,
                        &ctx.security,
                        false,
                        &model.limits,
                        total_decompressed,
                    )?;
                    maps.insert(name.clone(), parse_tounicode_cmap(&decoded));
                    continue;
                }
            }
            if fdict.get("Encoding").and_then(PdfObject::as_name) == Some("Identity-H") {
                maps.insert(
                    name.clone(),
                    FontMap {
                        to_unicode: BTreeMap::new(),
                        is_two_byte: true,
                        is_mac_roman: false,
                    },
                );
            } else if fdict.get("Encoding").and_then(PdfObject::as_name)
                == Some("MacRomanEncoding")
            {
                maps.insert(
                    name.clone(),
                    FontMap {
                        to_unicode: BTreeMap::new(),
                        is_two_byte: false,
                        is_mac_roman: true,
                    },
                );
            }
        }
    }
    Ok(maps)
}

#[derive(Clone)]
struct RawSpan {
    text: String,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    font_size: f64,
}

fn collect_page_raw_spans(
    ctx: &PdfDocContext,
    page_idx: usize,
    total_decompressed: &mut usize,
) -> Result<Vec<RawSpan>, PdfWasmError> {
    let model = &ctx.document;
    let page = &model.pages[page_idx];
    let page_dict = model
        .get_obj(page.obj_id)
        .and_then(|o| model.resolve_dict(o));
    let font_maps = if let Some(pd) = page_dict {
        build_page_font_maps(ctx, pd, total_decompressed)?
    } else {
        BTreeMap::new()
    };

    let mut spans = Vec::new();
    let mut xobj_forms: BTreeMap<String, (BTreeMap<String, FontMap>, Vec<u8>)> = BTreeMap::new();
    if let Some(xobjs) = page_dict
        .and_then(|pd| pd.get("Resources"))
        .and_then(|o| model.resolve_dict(o))
        .and_then(|r| r.get("XObject"))
        .and_then(|o| model.resolve_dict(o))
    {
        for (name, xobj) in xobjs {
            if let PdfObject::Stream { dict: xdict, data } = model.resolve(xobj) {
                if xdict.get("Subtype").and_then(PdfObject::as_name) == Some("Form") {
                    let xid = xobj.as_ref().unwrap_or((0, 0));
                    if let Ok(decoded) = decode_stream_bounded(
                        xdict,
                        data,
                        xid,
                        &ctx.security,
                        false,
                        &model.limits,
                        total_decompressed,
                    ) {
                        let sub_fonts = build_page_font_maps(ctx, xdict, total_decompressed)
                            .unwrap_or_default();
                        xobj_forms.insert(name.clone(), (sub_fonts, decoded));
                    }
                }
            }
        }
    }
    for (cid, sdict, raw_stream) in &page.contents {
        let decoded = decode_stream_bounded(
            sdict,
            raw_stream,
            *cid,
            &ctx.security,
            false,
            &model.limits,
            total_decompressed,
        )?;
        parse_text_operators(&decoded, &font_maps, &xobj_forms, &mut spans, 0);
    }
    Ok(spans)
}

fn mat_mul_f64(a: [f64; 6], b: [f64; 6]) -> [f64; 6] {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn parse_text_operators(
    stream: &[u8],
    font_maps: &BTreeMap<String, FontMap>,
    xobj_forms: &BTreeMap<String, (BTreeMap<String, FontMap>, Vec<u8>)>,
    out: &mut Vec<RawSpan>,
    depth: usize,
) {
    if depth > 8 {
        return;
    }
    let mut lex = Lexer::new(stream, 0);
    let mut operands: Vec<PdfObject> = Vec::new();
    let mut ctm = [1.0f64, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut ctm_stack: Vec<[f64; 6]> = Vec::new();
    let mut tm = [1.0f64, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut tlm = [1.0f64, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut leading = 12.0f64;
    let mut font_size = 12.0f64;
    let mut current_font = String::new();

    while let Some(obj) = lex.parse_object(0) {
        if let PdfObject::Name(ref op) = obj {
            match op.as_str() {
                "q" => {
                    ctm_stack.push(ctm);
                    operands.clear();
                    continue;
                }
                "Q" => {
                    if let Some(prev) = ctm_stack.pop() {
                        ctm = prev;
                    }
                    operands.clear();
                    continue;
                }
                "cm" => {
                    if operands.len() >= 6 {
                        let base = operands.len() - 6;
                        let m = [
                            operands[base].as_f64().unwrap_or(1.0),
                            operands[base + 1].as_f64().unwrap_or(0.0),
                            operands[base + 2].as_f64().unwrap_or(0.0),
                            operands[base + 3].as_f64().unwrap_or(1.0),
                            operands[base + 4].as_f64().unwrap_or(0.0),
                            operands[base + 5].as_f64().unwrap_or(0.0),
                        ];
                        ctm = mat_mul_f64(m, ctm);
                    }
                    operands.clear();
                    continue;
                }
                "BT" => {
                    tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                    tlm = tm;
                    operands.clear();
                    continue;
                }
                "ET" => {
                    operands.clear();
                    continue;
                }
                "Tf" => {
                    if operands.len() >= 2 {
                        if let Some(fname) = operands[operands.len() - 2].as_name() {
                            current_font = fname.to_string();
                        }
                        if let Some(sz) = operands[operands.len() - 1].as_f64() {
                            font_size = sz.abs().max(0.01);
                        }
                    }
                    operands.clear();
                    continue;
                }
                "TL" => {
                    if let Some(l) = operands.last().and_then(PdfObject::as_f64) {
                        leading = l;
                    }
                    operands.clear();
                    continue;
                }
                "Td" | "TD" => {
                    if operands.len() >= 2 {
                        let dx = operands[operands.len() - 2].as_f64().unwrap_or(0.0);
                        let dy = operands[operands.len() - 1].as_f64().unwrap_or(0.0);
                        if op == "TD" {
                            leading = -dy;
                        }
                        tlm = mat_mul_f64([1.0, 0.0, 0.0, 1.0, dx, dy], tlm);
                        tm = tlm;
                    }
                    operands.clear();
                    continue;
                }
                "Tm" => {
                    if operands.len() >= 6 {
                        let base = operands.len() - 6;
                        tm = [
                            operands[base].as_f64().unwrap_or(1.0),
                            operands[base + 1].as_f64().unwrap_or(0.0),
                            operands[base + 2].as_f64().unwrap_or(0.0),
                            operands[base + 3].as_f64().unwrap_or(1.0),
                            operands[base + 4].as_f64().unwrap_or(0.0),
                            operands[base + 5].as_f64().unwrap_or(0.0),
                        ];
                        tlm = tm;
                    }
                    operands.clear();
                    continue;
                }
                "T*" => {
                    tlm = mat_mul_f64([1.0, 0.0, 0.0, 1.0, 0.0, -leading], tlm);
                    tm = tlm;
                    operands.clear();
                    continue;
                }
                "Tj" | "'" | "\"" => {
                    if op == "'" || op == "\"" {
                        tlm = mat_mul_f64([1.0, 0.0, 0.0, 1.0, 0.0, -leading], tlm);
                        tm = tlm;
                    }
                    if let Some(PdfObject::Str(bytes)) = operands.last() {
                        let text = decode_with_font(bytes, font_maps.get(&current_font));
                        if !text.is_empty() {
                            let eff = mat_mul_f64(tm, ctm);
                            let scale_y = eff[2].hypot(eff[3]).max(eff[0].hypot(eff[1])).max(0.01);
                            let eff_fs = (font_size * scale_y).max(1.0);
                            let w = (text.chars().count() as f64) * eff_fs * 0.5;
                            out.push(RawSpan {
                                text,
                                x: eff[4],
                                y: eff[5],
                                w,
                                h: eff_fs,
                                font_size: eff_fs,
                            });
                            let adv_local = (w / scale_y.max(0.01)).max(0.0);
                            tm = mat_mul_f64([1.0, 0.0, 0.0, 1.0, adv_local, 0.0], tm);
                        }
                    }
                    operands.clear();
                    continue;
                }
                "TJ" => {
                    if let Some(PdfObject::Array(arr)) = operands.last() {
                        let mut combined = String::new();
                        for item in arr {
                            match item {
                                PdfObject::Str(bytes) => {
                                    combined.push_str(&decode_with_font(
                                        bytes,
                                        font_maps.get(&current_font),
                                    ));
                                }
                                PdfObject::Int(adj) if *adj <= -150 && !combined.ends_with(' ') => {
                                    combined.push(' ');
                                }
                                _ => {}
                            }
                        }
                        if !combined.is_empty() {
                            let eff = mat_mul_f64(tm, ctm);
                            let scale_y = eff[2].hypot(eff[3]).max(eff[0].hypot(eff[1])).max(0.01);
                            let eff_fs = (font_size * scale_y).max(1.0);
                            let w = (combined.chars().count() as f64) * eff_fs * 0.5;
                            out.push(RawSpan {
                                text: combined,
                                x: eff[4],
                                y: eff[5],
                                w,
                                h: eff_fs,
                                font_size: eff_fs,
                            });
                            let adv_local = (w / scale_y.max(0.01)).max(0.0);
                            tm = mat_mul_f64([1.0, 0.0, 0.0, 1.0, adv_local, 0.0], tm);
                        }
                    }
                    operands.clear();
                    continue;
                }
                "Do" => {
                    if let Some(PdfObject::Name(xname)) = operands.last() {
                        if let Some((sub_fonts, sub_stream)) = xobj_forms.get(xname) {
                            let merged_fonts = if sub_fonts.is_empty() {
                                font_maps
                            } else {
                                sub_fonts
                            };
                            parse_text_operators(sub_stream, merged_fonts, xobj_forms, out, depth + 1);
                        }
                    }
                    operands.clear();
                    continue;
                }
                "rg" | "RG" | "g" | "G" | "re" | "m" | "l" | "S" | "f" | "W" | "n" | "gs" => {
                    operands.clear();
                    continue;
                }
                _ => {}
            }
        }
        operands.push(obj);
        if operands.len() > 64 {
            operands.drain(..32);
        }
    }
}

fn decode_with_font(bytes: &[u8], font: Option<&FontMap>) -> String {
    match font {
        Some(f) => f.decode_bytes(bytes),
        None => decode_pdf_text_string(bytes),
    }
}

const MAX_XY_CUT_DEPTH: usize = 64;

fn sort_spans_by_lines(mut spans: Vec<RawSpan>) -> Vec<RawSpan> {
    spans.sort_by(|a, b| b.y.total_cmp(&a.y).then_with(|| a.x.total_cmp(&b.x)));
    let mut out = Vec::with_capacity(spans.len());
    let mut line_start = 0usize;
    while line_start < spans.len() {
        let anchor_y = spans[line_start].y;
        let mut anchor_fs = spans[line_start].font_size;
        let mut line_end = line_start + 1;
        while line_end < spans.len() {
            let tol = 0.35 * anchor_fs.max(spans[line_end].font_size);
            if (anchor_y - spans[line_end].y).abs() <= tol {
                anchor_fs = anchor_fs.max(spans[line_end].font_size);
                line_end += 1;
            } else {
                break;
            }
        }
        spans[line_start..line_end].sort_by(|a, b| a.x.total_cmp(&b.x));
        out.extend(spans[line_start..line_end].iter().cloned());
        line_start = line_end;
    }
    out
}

fn xy_cut_sort(mut spans: Vec<RawSpan>, depth: usize) -> Vec<RawSpan> {
    if spans.len() <= 1 {
        return spans;
    }
    if depth < MAX_XY_CUT_DEPTH {
        // Try X-cut (vertical gutter >= 12 pt)
        spans.sort_by(|a, b| a.x.total_cmp(&b.x));
        let mut max_right = spans[0].x + spans[0].w;
        for i in 1..spans.len() {
            let gap = spans[i].x - max_right;
            if gap >= 12.0 {
                let right_part = spans.split_off(i);
                let mut left_sorted = xy_cut_sort(spans, depth + 1);
                let right_sorted = xy_cut_sort(right_part, depth + 1);
                left_sorted.extend(right_sorted);
                return left_sorted;
            }
            let r = spans[i].x + spans[i].w;
            if r > max_right {
                max_right = r;
            }
        }
    }

    sort_spans_by_lines(spans)
}

pub fn extract_text(
    ctx: &PdfDocContext,
    opts: &ExtractTextOpts,
) -> Result<Vec<PdfPageText>, PdfWasmError> {
    require_permission(&ctx.security, |p| p.can_copy, "extractText")?;
    let page_indices = resolve_page_indices(
        ctx.document.pages.len(),
        opts.pages.as_deref(),
        opts.start_page,
        opts.end_page,
    )?;
    let normalize_nfc = opts.normalize_nfc.unwrap_or(true);
    let include_spans = opts.include_spans.unwrap_or(false);
    let mut total_decompressed = 0usize;
    let mut results = Vec::with_capacity(page_indices.len());

    for page_idx in page_indices {
        let raw_spans = collect_page_raw_spans(ctx, page_idx, &mut total_decompressed)?;
        let ordered = xy_cut_sort(raw_spans, 0);

        let mut page_text = String::new();
        let mut char_len = 0usize;
        let mut out_spans = Vec::with_capacity(ordered.len());
        let mut prev_y: Option<f64> = None;

        for sp in ordered {
            let norm: String = if normalize_nfc {
                sp.text.nfc().collect()
            } else {
                sp.text
            };
            if norm.is_empty() {
                continue;
            }
            if let Some(py) = prev_y {
                let sep = if (py - sp.y).abs() > 0.35 * sp.font_size {
                    "\n"
                } else {
                    " "
                };
                if !page_text.ends_with([' ', '\n']) {
                    page_text.push_str(sep);
                    char_len += 1;
                }
            }
            let start = char_len;
            let norm_chars = norm.chars().count();
            page_text.push_str(&norm);
            char_len += norm_chars;
            let end = char_len;
            prev_y = Some(sp.y);

            if include_spans {
                out_spans.push(PdfTextSpan {
                    text: norm,
                    rect_pt: PdfRectPt {
                        x: sp.x,
                        y: sp.y,
                        width: sp.w,
                        height: sp.h,
                    },
                    font_size_pt: sp.font_size,
                    char_offset_start: start,
                    char_offset_end: end,
                });
            }
        }

        results.push(PdfPageText {
            page_index: page_idx,
            text: page_text,
            spans: if include_spans { Some(out_spans) } else { None },
        });
    }

    Ok(results)
}

fn fold_text(input: &str, case_sensitive: bool, diacritic_insensitive: bool) -> (String, Vec<usize>) {
    let mut out = String::new();
    let mut char_map = Vec::new();
    for (orig_idx, ch) in input.chars().enumerate() {
        let iter_chars: Vec<char> = if diacritic_insensitive {
            let mapped = match ch {
                'đ' => 'd',
                'Đ' => 'D',
                other => other,
            };
            mapped
                .nfkd()
                .filter(|c| !('\u{0300}'..='\u{036F}').contains(c))
                .collect()
        } else {
            vec![ch]
        };
        for c in iter_chars {
            if case_sensitive {
                out.push(c);
                char_map.push(orig_idx);
            } else {
                for lc in c.to_lowercase() {
                    out.push(lc);
                    char_map.push(orig_idx);
                }
            }
        }
    }
    (out, char_map)
}

pub fn search_text(
    ctx: &PdfDocContext,
    opts: &SearchTextOpts,
) -> Result<Vec<PdfSearchMatch>, PdfWasmError> {
    if opts.query.is_empty() {
        return Ok(Vec::new());
    }
    let case_sensitive = opts.case_sensitive.unwrap_or(false);
    let diacritic_insensitive = opts.diacritic_insensitive.unwrap_or(false);
    let whole_word = opts.whole_word.unwrap_or(false);
    let max_matches = opts.max_matches.unwrap_or(500);

    let (folded_query, _) = fold_text(&opts.query, case_sensitive, diacritic_insensitive);
    if folded_query.is_empty() {
        return Ok(Vec::new());
    }

    let pages = extract_text(
        ctx,
        &ExtractTextOpts {
            pages: opts.pages.clone(),
            start_page: None,
            end_page: None,
            include_spans: Some(true),
            normalize_nfc: Some(true),
        },
    )?;

    let mut matches = Vec::new();
    for page in pages {
        let (folded_page, char_map) = fold_text(&page.text, case_sensitive, diacritic_insensitive);
        let spans = page.spans.as_deref().unwrap_or(&[]);
        let page_chars: Vec<char> = page.text.chars().collect();
        let mut search_from = 0usize;
        let mut match_idx = 0usize;
        let mut last_byte = 0usize;
        let mut last_char = 0usize;

        while let Some(rel_byte) = folded_page[search_from..].find(&folded_query) {
            let byte_start = search_from + rel_byte;
            let byte_end = byte_start + folded_query.len();
            let fold_char_start = last_char + folded_page[last_byte..byte_start].chars().count();
            let fold_char_end =
                fold_char_start + folded_page[byte_start..byte_end].chars().count();
            last_byte = byte_end;
            last_char = fold_char_end;
            let orig_start = char_map.get(fold_char_start).copied().unwrap_or(0);
            let orig_end = char_map
                .get(fold_char_end.saturating_sub(1))
                .copied()
                .map(|i| i + 1)
                .unwrap_or(orig_start);

            let word_ok = if whole_word {
                let left_ok = orig_start == 0
                    || !page_chars
                        .get(orig_start - 1)
                        .is_some_and(|c| c.is_alphanumeric());
                let right_ok = !page_chars
                    .get(orig_end)
                    .is_some_and(|c| c.is_alphanumeric());
                left_ok && right_ok
            } else {
                true
            };

            if word_ok {
                let snip_start = orig_start.saturating_sub(24);
                let snip_end = (orig_end + 24).min(page_chars.len());
                let snippet: String = page_chars[snip_start..snip_end].iter().collect();
                let rects_pt: Vec<PdfRectPt> = spans
                    .iter()
                    .filter(|s| s.char_offset_end > orig_start && s.char_offset_start < orig_end)
                    .map(|s| s.rect_pt.clone())
                    .collect();

                matches.push(PdfSearchMatch {
                    page_index: page.page_index,
                    match_index: match_idx,
                    snippet,
                    rects_pt,
                });
                match_idx += 1;
                if matches.len() >= max_matches {
                    return Ok(matches);
                }
            }
            search_from = byte_end.max(byte_start + 1);
        }
    }

    Ok(matches)
}

#[derive(Debug, Clone)]
pub(crate) struct StyledSpan {
    pub text: String,
    pub rect_pt: PdfRectPt,
    pub font_size_pt: f64,
    pub font_name: String,
    pub bold: bool,
    pub italic: bool,
    pub monospace: bool,
    pub color_hex: String,
}

#[derive(Default, Clone)]
struct FontStyleInfo {
    family: String,
    bold: bool,
    italic: bool,
    monospace: bool,
}

fn build_page_font_styles(
    ctx: &PdfDocContext,
    page_dict: &PdfDict,
) -> BTreeMap<String, FontStyleInfo> {
    let model = &ctx.document;
    let mut styles = BTreeMap::new();
    let Some(fonts) = page_dict
        .get("Resources")
        .and_then(|o| model.resolve_dict(o))
        .and_then(|r| r.get("Font"))
        .and_then(|o| model.resolve_dict(o))
    else {
        return styles;
    };

    for (name, fobj) in fonts {
        let Some(fdict) = model.resolve_dict(fobj) else {
            continue;
        };
        let base_font = fdict
            .get("BaseFont")
            .and_then(PdfObject::as_name)
            .unwrap_or("sans-serif");
        let clean_name = base_font
            .split_once('+')
            .map(|(_, r)| r)
            .unwrap_or(base_font)
            .to_string();
        let lower = clean_name.to_ascii_lowercase();
        let mut bold = lower.contains("bold")
            || lower.contains("black")
            || lower.contains("heavy")
            || lower.contains("demi")
            || lower.contains("semibold");
        let mut italic = lower.contains("italic") || lower.contains("oblique");
        let mut monospace = lower.contains("courier")
            || lower.contains("mono")
            || lower.contains("consolas")
            || lower.contains("menlo")
            || lower.contains("code");

        if let Some(desc) = fdict
            .get("FontDescriptor")
            .and_then(|o| model.resolve_dict(o))
        {
            if let Some(flags) = desc.get("Flags").and_then(PdfObject::as_i64) {
                if (flags & 1) != 0 {
                    monospace = true;
                }
                if (flags & (1 << 6)) != 0 {
                    italic = true;
                }
            }
            if let Some(weight) = desc.get("FontWeight").and_then(PdfObject::as_i64) {
                if weight >= 600 {
                    bold = true;
                }
            }
        }

        styles.insert(
            name.clone(),
            FontStyleInfo {
                family: clean_name,
                bold,
                italic,
                monospace,
            },
        );
    }
    styles
}

fn cmyk_to_hex(c: f64, m: f64, y: f64, k: f64) -> String {
    let r = (1.0 - c.clamp(0.0, 1.0)) * (1.0 - k.clamp(0.0, 1.0));
    let g = (1.0 - m.clamp(0.0, 1.0)) * (1.0 - k.clamp(0.0, 1.0));
    let b = (1.0 - y.clamp(0.0, 1.0)) * (1.0 - k.clamp(0.0, 1.0));
    rgb_to_hex(r, g, b)
}

fn rgb_to_hex(r: f64, g: f64, b: f64) -> String {
    let ri = (r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let gi = (g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let bi = (b.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{ri:02x}{gi:02x}{bi:02x}")
}

type XObjFormEntry = (
    BTreeMap<String, FontMap>,
    BTreeMap<String, FontStyleInfo>,
    Vec<u8>,
);

#[allow(clippy::too_many_arguments)]
fn parse_styled_text_operators(
    stream: &[u8],
    font_maps: &BTreeMap<String, FontMap>,
    font_styles: &BTreeMap<String, FontStyleInfo>,
    xobj_forms: &BTreeMap<String, XObjFormEntry>,
    out: &mut Vec<StyledSpan>,
    depth: usize,
) {
    if depth > 8 {
        return;
    }
    let mut lex = Lexer::new(stream, 0);
    let mut operands: Vec<PdfObject> = Vec::new();
    let mut ctm_stack: Vec<([f64; 6], String)> =
        vec![([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], "#000000".to_string())];
    let mut tm: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut tlm: [f64; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
    let mut leading = 12.0f64;
    let mut font_size = 12.0f64;
    let mut current_font = String::new();

    let push_span = |text: String,
                     tm_cur: [f64; 6],
                     fs: f64,
                     font_key: &str,
                     ctm: [f64; 6],
                     color_hex: &str,
                     out: &mut Vec<StyledSpan>| {
        if text.is_empty() {
            return;
        }
        let tm_scale_x = tm_cur[0].hypot(tm_cur[1]).max(0.01);
        let tm_scale_y = tm_cur[2].hypot(tm_cur[3]).max(0.01);
        let ctm_scale_x = ctm[0].hypot(ctm[1]).max(0.01);
        let ctm_scale_y = ctm[2].hypot(ctm[3]).max(0.01);
        let eff_fs = (fs * tm_scale_y * ctm_scale_y).max(1.0);
        let w = (text.chars().count() as f64) * fs * 0.5 * tm_scale_x * ctm_scale_x;
        let gx = ctm[0] * tm_cur[4] + ctm[2] * tm_cur[5] + ctm[4];
        let gy = ctm[1] * tm_cur[4] + ctm[3] * tm_cur[5] + ctm[5];
        let st = font_styles.get(font_key).cloned().unwrap_or_default();
        out.push(StyledSpan {
            text,
            rect_pt: PdfRectPt {
                x: gx,
                y: gy,
                width: w,
                height: eff_fs,
            },
            font_size_pt: eff_fs,
            font_name: if st.family.is_empty() {
                "sans-serif".to_string()
            } else {
                st.family
            },
            bold: st.bold,
            italic: st.italic,
            monospace: st.monospace,
            color_hex: color_hex.to_string(),
        });
    };

    while let Some(obj) = lex.parse_object(0) {
        if let PdfObject::Name(ref op) = obj {
            match op.as_str() {
                "q" => {
                    let top = ctm_stack
                        .last()
                        .cloned()
                        .unwrap_or(([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], "#000000".to_string()));
                    ctm_stack.push(top);
                    operands.clear();
                    continue;
                }
                "Q" => {
                    if ctm_stack.len() > 1 {
                        ctm_stack.pop();
                    }
                    operands.clear();
                    continue;
                }
                "cm" if operands.len() >= 6 => {
                    let n = operands.len();
                    let a = operands[n - 6].as_f64().unwrap_or(1.0);
                    let b = operands[n - 5].as_f64().unwrap_or(0.0);
                    let c = operands[n - 4].as_f64().unwrap_or(0.0);
                    let d = operands[n - 3].as_f64().unwrap_or(1.0);
                    let e = operands[n - 2].as_f64().unwrap_or(0.0);
                    let f = operands[n - 1].as_f64().unwrap_or(0.0);
                    if let Some((cur, _)) = ctm_stack.last_mut() {
                        *cur = [
                            a * cur[0] + b * cur[2],
                            a * cur[1] + b * cur[3],
                            c * cur[0] + d * cur[2],
                            c * cur[1] + d * cur[3],
                            e * cur[0] + f * cur[2] + cur[4],
                            e * cur[1] + f * cur[3] + cur[5],
                        ];
                    }
                    operands.clear();
                    continue;
                }
                "rg" | "RG" if operands.len() >= 3 => {
                    let n = operands.len();
                    let r = operands[n - 3].as_f64().unwrap_or(0.0);
                    let g = operands[n - 2].as_f64().unwrap_or(0.0);
                    let b = operands[n - 1].as_f64().unwrap_or(0.0);
                    if let Some((_, col)) = ctm_stack.last_mut() {
                        *col = rgb_to_hex(r, g, b);
                    }
                    operands.clear();
                    continue;
                }
                "g" | "G" if !operands.is_empty() => {
                    let v = operands.last().and_then(PdfObject::as_f64).unwrap_or(0.0);
                    if let Some((_, col)) = ctm_stack.last_mut() {
                        *col = rgb_to_hex(v, v, v);
                    }
                    operands.clear();
                    continue;
                }
                "k" | "K" if operands.len() >= 4 => {
                    let n = operands.len();
                    let c = operands[n - 4].as_f64().unwrap_or(0.0);
                    let m = operands[n - 3].as_f64().unwrap_or(0.0);
                    let y = operands[n - 2].as_f64().unwrap_or(0.0);
                    let k = operands[n - 1].as_f64().unwrap_or(0.0);
                    if let Some((_, col)) = ctm_stack.last_mut() {
                        *col = cmyk_to_hex(c, m, y, k);
                    }
                    operands.clear();
                    continue;
                }
                "BT" => {
                    tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                    tlm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                    operands.clear();
                    continue;
                }
                "ET" => {
                    operands.clear();
                    continue;
                }
                "Tf" => {
                    if operands.len() >= 2 {
                        if let Some(fname) = operands[operands.len() - 2].as_name() {
                            current_font = fname.to_string();
                        }
                        if let Some(sz) = operands[operands.len() - 1].as_f64() {
                            font_size = sz.abs().max(0.1);
                        }
                    }
                    operands.clear();
                    continue;
                }
                "TL" => {
                    if let Some(l) = operands.last().and_then(PdfObject::as_f64) {
                        leading = l;
                    }
                    operands.clear();
                    continue;
                }
                "Td" | "TD" => {
                    if operands.len() >= 2 {
                        let dx = operands[operands.len() - 2].as_f64().unwrap_or(0.0);
                        let dy = operands[operands.len() - 1].as_f64().unwrap_or(0.0);
                        if op == "TD" {
                            leading = -dy;
                        }
                        tlm[4] += dx * tlm[0] + dy * tlm[2];
                        tlm[5] += dx * tlm[1] + dy * tlm[3];
                        tm = tlm;
                    }
                    operands.clear();
                    continue;
                }
                "Tm" => {
                    if operands.len() >= 6 {
                        let n = operands.len();
                        let a = operands[n - 6].as_f64().unwrap_or(1.0);
                        let b = operands[n - 5].as_f64().unwrap_or(0.0);
                        let c = operands[n - 4].as_f64().unwrap_or(0.0);
                        let d = operands[n - 3].as_f64().unwrap_or(1.0);
                        let e = operands[n - 2].as_f64().unwrap_or(0.0);
                        let f = operands[n - 1].as_f64().unwrap_or(0.0);
                        tlm = [a, b, c, d, e, f];
                        tm = tlm;
                    }
                    operands.clear();
                    continue;
                }
                "T*" => {
                    let dy = -leading;
                    tlm[4] += dy * tlm[2];
                    tlm[5] += dy * tlm[3];
                    tm = tlm;
                    operands.clear();
                    continue;
                }
                "Tj" | "'" | "\"" => {
                    if op == "'" || op == "\"" {
                        let dy = -leading;
                        tlm[4] += dy * tlm[2];
                        tlm[5] += dy * tlm[3];
                        tm = tlm;
                    }
                    if let Some(PdfObject::Str(bytes)) = operands.last() {
                        let text = decode_with_font(bytes, font_maps.get(&current_font));
                        let (ctm, col) = ctm_stack
                            .last()
                            .cloned()
                            .unwrap_or(([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], "#000000".to_string()));
                        let adv = (text.chars().count() as f64) * font_size * 0.5;
                        push_span(text, tm, font_size, &current_font, ctm, &col, out);
                        tm[4] += adv * tm[0];
                        tm[5] += adv * tm[1];
                    }
                    operands.clear();
                    continue;
                }
                "TJ" => {
                    if let Some(PdfObject::Array(arr)) = operands.last() {
                        let mut combined = String::new();
                        for item in arr {
                            match item {
                                PdfObject::Str(bytes) => {
                                    combined.push_str(&decode_with_font(
                                        bytes,
                                        font_maps.get(&current_font),
                                    ));
                                }
                                PdfObject::Int(adj) if *adj <= -150 && !combined.ends_with(' ') => {
                                    combined.push(' ');
                                }
                                _ => {}
                            }
                        }
                        let (ctm, col) = ctm_stack
                            .last()
                            .cloned()
                            .unwrap_or(([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], "#000000".to_string()));
                        let adv = (combined.chars().count() as f64) * font_size * 0.5;
                        push_span(combined, tm, font_size, &current_font, ctm, &col, out);
                        tm[4] += adv * tm[0];
                        tm[5] += adv * tm[1];
                    }
                    operands.clear();
                    continue;
                }
                "Do" => {
                    if let Some(PdfObject::Name(xname)) = operands.last() {
                        if let Some((sub_fonts, sub_styles, sub_stream)) = xobj_forms.get(xname) {
                            let merged_fonts = if sub_fonts.is_empty() { font_maps } else { sub_fonts };
                            let merged_styles = if sub_styles.is_empty() { font_styles } else { sub_styles };
                            parse_styled_text_operators(
                                sub_stream,
                                merged_fonts,
                                merged_styles,
                                xobj_forms,
                                out,
                                depth + 1,
                            );
                        }
                    }
                    operands.clear();
                    continue;
                }
                "re" | "m" | "l" | "S" | "f" | "W" | "n" | "gs" => {
                    operands.clear();
                    continue;
                }
                _ => {}
            }
        }
        operands.push(obj);
        if operands.len() > 64 {
            operands.drain(..32);
        }
    }
}

pub(crate) fn extract_styled_page_spans(
    ctx: &PdfDocContext,
    page_idx: usize,
    normalize_nfc: bool,
    total_decompressed: &mut usize,
) -> Result<Vec<StyledSpan>, PdfWasmError> {
    let model = &ctx.document;
    let page = &model.pages[page_idx];
    let page_dict = model
        .get_obj(page.obj_id)
        .and_then(|o| model.resolve_dict(o));
    let font_maps = if let Some(pd) = page_dict {
        build_page_font_maps(ctx, pd, total_decompressed)?
    } else {
        BTreeMap::new()
    };
    let font_styles = if let Some(pd) = page_dict {
        build_page_font_styles(ctx, pd)
    } else {
        BTreeMap::new()
    };

    let mut xobj_forms = BTreeMap::new();
    if let Some(xobjs) = page_dict
        .and_then(|pd| pd.get("Resources"))
        .and_then(|o| model.resolve_dict(o))
        .and_then(|r| r.get("XObject"))
        .and_then(|o| model.resolve_dict(o))
    {
        for (name, xobj) in xobjs {
            if let PdfObject::Stream { dict: xdict, data } = model.resolve(xobj) {
                if xdict.get("Subtype").and_then(PdfObject::as_name) == Some("Form") {
                    let xid = xobj.as_ref().unwrap_or((0, 0));
                    if let Ok(decoded) = decode_stream_bounded(
                        xdict,
                        data,
                        xid,
                        &ctx.security,
                        false,
                        &model.limits,
                        total_decompressed,
                    ) {
                        let sub_fonts = build_page_font_maps(ctx, xdict, total_decompressed)
                            .unwrap_or_default();
                        let sub_styles = build_page_font_styles(ctx, xdict);
                        xobj_forms.insert(name.clone(), (sub_fonts, sub_styles, decoded));
                    }
                }
            }
        }
    }

    let mut spans = Vec::new();
    for (cid, sdict, raw_stream) in &page.contents {
        let decoded = decode_stream_bounded(
            sdict,
            raw_stream,
            *cid,
            &ctx.security,
            false,
            &model.limits,
            total_decompressed,
        )?;
        parse_styled_text_operators(
            &decoded,
            &font_maps,
            &font_styles,
            &xobj_forms,
            &mut spans,
            0,
        );
    }

    for sp in &mut spans {
        let expanded = sp
            .text
            .replace('\u{FB00}', "ff")
            .replace('\u{FB01}', "fi")
            .replace('\u{FB02}', "fl")
            .replace('\u{FB03}', "ffi")
            .replace('\u{FB04}', "ffl");
        sp.text = if normalize_nfc {
            expanded.nfc().collect()
        } else {
            expanded
        };
    }
    spans.retain(|s| !s.text.is_empty());
    Ok(spans)
}

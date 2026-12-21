use core::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use pdf_common::error::PdfWasmError;
use pdf_core_wasm::fonts::EMBEDDED_FONT_BYTES;
use pdf_core_wasm::inspect::PdfRectPt;
use pdf_core_wasm::ocg::resolve_hidden_oc_keys_for_page;
use pdf_core_wasm::parser::{
    decode_pdf_text_string, decode_stream_bounded, Lexer, PdfBox, PdfDict, PdfDocumentModel,
    PdfObject,
};
use pdf_core_wasm::{OpenOptions, OpenSafetyLimits, ResolvedLimits};
use serde::{Deserialize, Serialize};
use tiny_skia::{
    Color, FillRule, FilterQuality, IntSize, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke,
    Transform,
};
use ttf_parser::{Face, OutlineBuilder};
use zune_jpeg::JpegDecoder;

use crate::encode::{check_canvas_area, encode_rgba_output};

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderOpts {
    pub password: Option<String>,
    pub scale: Option<f64>,
    pub dpi: Option<f64>,
    pub max_dimension: Option<u32>,
    pub format: Option<String>,
    pub quality: Option<u8>,
    pub background: Option<String>,
    pub render_annotations: Option<bool>,
    pub clip_rect_pt: Option<PdfRectPt>,
    pub hidden_layer_ids: Option<Vec<String>>,
    pub visible_layer_ids: Option<Vec<String>>,
    pub limits: Option<OpenSafetyLimits>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RenderMeta {
    pub page_index: usize,
    pub width_px: u32,
    pub height_px: u32,
    pub format: &'static str,
    pub mime_type: &'static str,
}

#[derive(Default, Clone)]
struct FontCMap {
    to_unicode: BTreeMap<u32, String>,
    is_two_byte: bool,
}

impl FontCMap {
    fn decode_bytes(&self, bytes: &[u8]) -> String {
        if self.to_unicode.is_empty() {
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

fn parse_hex_u32(tok: &str) -> Option<u32> {
    let clean = tok.trim().trim_start_matches('<').trim_end_matches('>');
    u32::from_str_radix(clean, 16).ok()
}

fn parse_hex_utf16(tok: &str) -> Option<String> {
    let clean = tok
        .trim()
        .trim_matches(|c| c == '[' || c == ']')
        .trim_start_matches('<')
        .trim_end_matches('>');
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

fn parse_tounicode_cmap(cmap: &[u8]) -> FontCMap {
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
                    if let (Some(src), Some(dst)) =
                        (parse_hex_u32(parts[0]), parse_hex_utf16(parts[1]))
                    {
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
                    if let (Some(start), Some(end)) =
                        (parse_hex_u32(parts[0]), parse_hex_u32(parts[1]))
                    {
                        if parts[0].trim_matches(|c| c == '<' || c == '>').len() > 2 {
                            is_two_byte = true;
                        }
                        if parts[2].starts_with('[') {
                            let count = end.saturating_sub(start).min(512);
                            for (offset, item) in parts[2..].iter().enumerate() {
                                if offset as u32 > count {
                                    break;
                                }
                                if let Some(dst) = parse_hex_utf16(item) {
                                    map.insert(start + offset as u32, dst);
                                }
                            }
                        } else if let Some(dst) = parse_hex_utf16(parts[2]) {
                            if let Some(first_ch) = dst.chars().next() {
                                for offset in 0..=(end.saturating_sub(start)).min(512) {
                                    if let Some(ch) = char::from_u32((first_ch as u32) + offset) {
                                        map.insert(start + offset, ch.to_string());
                                    }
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
    FontCMap {
        to_unicode: map,
        is_two_byte,
    }
}

enum XObjResource {
    Form {
        fonts: BTreeMap<String, FontCMap>,
        xobjs: BTreeMap<String, Rc<XObjResource>>,
        stream: Vec<u8>,
    },
    Image {
        width: u32,
        height: u32,
        pixmap: Option<Pixmap>,
    },
}

struct SkiaOutline<'a> {
    pb: &'a mut PathBuilder,
}

impl OutlineBuilder for SkiaOutline<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.pb.move_to(x, y);
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.pb.line_to(x, y);
    }

    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.pb.quad_to(x1, y1, x, y);
    }

    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.pb.cubic_to(x1, y1, x2, y2, x, y);
    }

    fn close(&mut self) {
        self.pb.close();
    }
}

fn intersect_boxes(a: PdfBox, b: PdfBox) -> PdfBox {
    let x0 = a.x.max(b.x);
    let y0 = a.y.max(b.y);
    let x1 = (a.x + a.width).min(b.x + b.width);
    let y1 = (a.y + a.height).min(b.y + b.height);
    PdfBox {
        x: x0,
        y: y0,
        width: (x1 - x0).max(1.0),
        height: (y1 - y0).max(1.0),
    }
}

fn parse_bg_color(bg: Option<&str>) -> Color {
    match bg {
        Some("transparent") => Color::TRANSPARENT,
        Some(hex) if hex.starts_with('#') && hex.len() >= 7 && hex.is_ascii() => {
            let r = u8::from_str_radix(&hex[1..3], 16).unwrap_or(255);
            let g = u8::from_str_radix(&hex[3..5], 16).unwrap_or(255);
            let b = u8::from_str_radix(&hex[5..7], 16).unwrap_or(255);
            Color::from_rgba8(r, g, b, 255)
        }
        _ => Color::WHITE,
    }
}

fn glyph_name_to_str(name: &str) -> Option<&'static str> {
    match name {
        "fi" => Some("fi"),
        "fl" => Some("fl"),
        "ff" => Some("ff"),
        "ffi" => Some("ffi"),
        "ffl" => Some("ffl"),
        "ft" => Some("ft"),
        "st" => Some("st"),
        "space" | "nbspace" => Some(" "),
        "endash" => Some("\u{2013}"),
        "emdash" => Some("\u{2014}"),
        "hyphen" => Some("-"),
        "minus" => Some("\u{2212}"),
        "bullet" => Some("\u{2022}"),
        "quoteleft" => Some("\u{2018}"),
        "quoteright" => Some("\u{2019}"),
        "quotesinglbase" => Some("\u{201A}"),
        "quotedblleft" => Some("\u{201C}"),
        "quotedblright" => Some("\u{201D}"),
        "quotedblbase" => Some("\u{201E}"),
        "guilsinglleft" => Some("\u{2039}"),
        "guilsinglright" => Some("\u{203A}"),
        "guillemotleft" => Some("\u{00AB}"),
        "guillemotright" => Some("\u{00BB}"),
        "ellipsis" => Some("\u{2026}"),
        "dagger" => Some("\u{2020}"),
        "daggerdbl" => Some("\u{2021}"),
        "perthousand" => Some("\u{2030}"),
        "trademark" => Some("\u{2122}"),
        "copyright" => Some("\u{00A9}"),
        "registered" => Some("\u{00AE}"),
        "Euro" => Some("\u{20AC}"),
        "fraction" => Some("\u{2044}"),
        "OE" => Some("\u{0152}"),
        "oe" => Some("\u{0153}"),
        "Scaron" => Some("\u{0160}"),
        "scaron" => Some("\u{0161}"),
        "Zcaron" => Some("\u{017D}"),
        "zcaron" => Some("\u{017E}"),
        "Ydieresis" => Some("\u{0178}"),
        "Lslash" => Some("\u{0141}"),
        "lslash" => Some("\u{0142}"),
        "dotlessi" => Some("\u{0131}"),
        "florin" => Some("\u{0192}"),
        _ => None,
    }
}

fn apply_base_encoding(base: &str, map: &mut BTreeMap<u32, String>) {
    match base {
        "MacRomanEncoding" => {
            const MAC_HIGH: [(u32, &str); 4] = [
                (0xD2, "\u{201C}"),
                (0xD3, "\u{201D}"),
                (0xD4, "\u{2018}"),
                (0xD5, "\u{2019}"),
            ];
            for (code, ch) in MAC_HIGH {
                map.entry(code).or_insert_with(|| ch.to_owned());
            }
            map.entry(0xD0).or_insert_with(|| "\u{2013}".to_owned());
            map.entry(0xD1).or_insert_with(|| "\u{2014}".to_owned());
            map.entry(0xDE).or_insert_with(|| "fi".to_owned());
            map.entry(0xDF).or_insert_with(|| "fl".to_owned());
            map.entry(0xA5).or_insert_with(|| "\u{2022}".to_owned());
            map.entry(0xC9).or_insert_with(|| "\u{2026}".to_owned());
            map.entry(0xAA).or_insert_with(|| "\u{2122}".to_owned());
            map.entry(0xDB).or_insert_with(|| "\u{20AC}".to_owned());
        }
        "StandardEncoding" => {
            map.entry(0xAE).or_insert_with(|| "fi".to_owned());
            map.entry(0xAF).or_insert_with(|| "fl".to_owned());
            map.entry(0xB1).or_insert_with(|| "\u{2013}".to_owned());
            map.entry(0xD0).or_insert_with(|| "\u{2014}".to_owned());
            map.entry(0xB7).or_insert_with(|| "\u{2022}".to_owned());
            map.entry(0xBC).or_insert_with(|| "\u{2026}".to_owned());
            map.entry(0xAA).or_insert_with(|| "\u{201C}".to_owned());
            map.entry(0xBA).or_insert_with(|| "\u{201D}".to_owned());
            map.entry(0x60).or_insert_with(|| "\u{2018}".to_owned());
            map.entry(0x27).or_insert_with(|| "\u{2019}".to_owned());
        }
        "WinAnsiEncoding" => {
            const WIN_HIGH: [(u32, &str); 18] = [
                (0x80, "\u{20AC}"),
                (0x82, "\u{201A}"),
                (0x83, "\u{0192}"),
                (0x84, "\u{201E}"),
                (0x85, "\u{2026}"),
                (0x86, "\u{2020}"),
                (0x87, "\u{2021}"),
                (0x89, "\u{2030}"),
                (0x8A, "\u{0160}"),
                (0x8B, "\u{2039}"),
                (0x8C, "\u{0152}"),
                (0x8E, "\u{017D}"),
                (0x91, "\u{2018}"),
                (0x92, "\u{2019}"),
                (0x93, "\u{201C}"),
                (0x94, "\u{201D}"),
                (0x95, "\u{2022}"),
                (0x96, "\u{2013}"),
            ];
            for (code, ch) in WIN_HIGH {
                map.entry(code).or_insert_with(|| ch.to_owned());
            }
            map.entry(0x97).or_insert_with(|| "\u{2014}".to_owned());
            map.entry(0x99).or_insert_with(|| "\u{2122}".to_owned());
            map.entry(0x9A).or_insert_with(|| "\u{0161}".to_owned());
            map.entry(0x9B).or_insert_with(|| "\u{203A}".to_owned());
            map.entry(0x9C).or_insert_with(|| "\u{0153}".to_owned());
            map.entry(0x9E).or_insert_with(|| "\u{017E}".to_owned());
            map.entry(0x9F).or_insert_with(|| "\u{0178}".to_owned());
        }
        _ => {}
    }
}

fn collect_font_cmaps(
    doc: &PdfDocumentModel,
    sec: &pdf_core_wasm::decrypt::SecurityContext,
    res_dict: &PdfDict,
    limits: &ResolvedLimits,
    total_decompressed: &mut usize,
) -> BTreeMap<String, FontCMap> {
    let mut maps = BTreeMap::new();
    let Some(fonts) = res_dict.get("Font").and_then(|o| doc.resolve_dict(o)) else {
        return maps;
    };
    for (name, fobj) in fonts {
        if let Some(fdict) = doc.resolve_dict(fobj) {
            let mut cmap = FontCMap::default();
            if let Some(tu_obj) = fdict.get("ToUnicode") {
                if let PdfObject::Stream { dict: sdict, data } = doc.resolve(tu_obj) {
                    let cid = tu_obj.as_ref().unwrap_or((0, 0));
                    if let Ok(decoded) = decode_stream_bounded(
                        sdict,
                        data,
                        cid,
                        sec,
                        false,
                        limits,
                        total_decompressed,
                    ) {
                        cmap = parse_tounicode_cmap(&decoded);
                    }
                }
            }
            if let Some(enc_obj) = fdict.get("Encoding") {
                if let Some(enc_name) = enc_obj.as_name() {
                    if enc_name == "Identity-H" {
                        cmap.is_two_byte = true;
                    } else {
                        apply_base_encoding(enc_name, &mut cmap.to_unicode);
                    }
                } else if let Some(enc_dict) = doc.resolve_dict(enc_obj) {
                    if let Some(base) = enc_dict.get("BaseEncoding").and_then(PdfObject::as_name) {
                        apply_base_encoding(base, &mut cmap.to_unicode);
                    }
                    if let Some(diffs) = enc_dict
                        .get("Differences")
                        .and_then(|o| doc.resolve(o).as_array())
                    {
                        let mut code: u32 = 0;
                        for item in diffs {
                            match doc.resolve(item) {
                                PdfObject::Int(n) => {
                                    code = u32::try_from(*n).unwrap_or(0);
                                }
                                PdfObject::Name(gname) => {
                                    if let Some(mapped) = glyph_name_to_str(gname) {
                                        cmap.to_unicode
                                            .entry(code)
                                            .or_insert_with(|| mapped.to_owned());
                                    } else if gname.len() == 1 {
                                        cmap.to_unicode
                                            .entry(code)
                                            .or_insert_with(|| gname.clone());
                                    }
                                    code = code.saturating_add(1);
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
            if cmap.is_two_byte || !cmap.to_unicode.is_empty() {
                maps.insert(name.clone(), cmap);
            }
        }
    }
    maps
}

fn decode_image_xobject(
    _doc: &PdfDocumentModel,
    sec: &pdf_core_wasm::decrypt::SecurityContext,
    dict: &PdfDict,
    raw_data: &[u8],
    obj_id: (u32, u16),
    limits: &ResolvedLimits,
    total_decompressed: &mut usize,
) -> Result<Option<XObjResource>, PdfWasmError> {
    let Some(w) = dict.get("Width").and_then(PdfObject::as_i64).and_then(|v| u32::try_from(v).ok()) else {
        return Ok(None);
    };
    let Some(h) = dict.get("Height").and_then(PdfObject::as_i64).and_then(|v| u32::try_from(v).ok()) else {
        return Ok(None);
    };
    let Some(px_count) = (w as usize).checked_mul(h as usize) else {
        return Err(PdfWasmError::decompression_bomb(usize::MAX, limits.max_total_decompressed_bytes));
    };
    if w == 0
        || h == 0
        || w as usize > pdf_common::limits::DEFAULT_MAX_IMAGE_DIM
        || h as usize > pdf_common::limits::DEFAULT_MAX_IMAGE_DIM
        || px_count > pdf_common::limits::DEFAULT_MAX_IMAGE_PIXELS
    {
        return Err(PdfWasmError::decompression_bomb(
            px_count.saturating_mul(4),
            limits.max_total_decompressed_bytes,
        ));
    }
    let Some(rgba_len) = px_count.checked_mul(4) else {
        return Err(PdfWasmError::decompression_bomb(usize::MAX, limits.max_total_decompressed_bytes));
    };

    let filter_name = dict.get("Filter").and_then(PdfObject::as_name).or_else(|| {
        dict.get("Filter")
            .and_then(PdfObject::as_array)
            .and_then(|arr| arr.last())
            .and_then(PdfObject::as_name)
    });

    if filter_name == Some("DCTDecode") {
        let decrypted_buf;
        let jpeg_bytes = if sec.is_encrypted {
            decrypted_buf = pdf_core_wasm::decrypt::decrypt_bytes(sec, obj_id.0, obj_id.1, raw_data);
            &decrypted_buf[..]
        } else {
            raw_data
        };
        let jpeg_opts = zune_jpeg::zune_core::options::DecoderOptions::default()
            .set_max_width(pdf_common::limits::DEFAULT_MAX_IMAGE_DIM)
            .set_max_height(pdf_common::limits::DEFAULT_MAX_IMAGE_DIM);
        let mut decoder = JpegDecoder::new_with_options(
            zune_jpeg::zune_core::bytestream::ZCursor::new(jpeg_bytes),
            jpeg_opts,
        );
        if decoder.decode_headers().is_err() {
            return Ok(None);
        }
        let Some(info) = decoder.info() else {
            return Ok(None);
        };
        let iw = u32::from(info.width);
        let ih = u32::from(info.height);
        let Some(px_total) = (iw as usize).checked_mul(ih as usize) else {
            return Err(PdfWasmError::decompression_bomb(usize::MAX, limits.max_total_decompressed_bytes));
        };
        if iw == 0
            || ih == 0
            || px_total > pdf_common::limits::DEFAULT_MAX_IMAGE_PIXELS
        {
            return Err(PdfWasmError::decompression_bomb(
                px_total.saturating_mul(4),
                limits.max_total_decompressed_bytes,
            ));
        }
        let Some(dct_rgba_len) = px_total.checked_mul(4) else {
            return Err(PdfWasmError::decompression_bomb(usize::MAX, limits.max_total_decompressed_bytes));
        };
        *total_decompressed = total_decompressed.saturating_add(dct_rgba_len);
        if *total_decompressed > limits.max_total_decompressed_bytes {
            return Err(PdfWasmError::decompression_bomb(
                *total_decompressed,
                limits.max_total_decompressed_bytes,
            ));
        }
        if let Ok(pixels) = decoder.decode() {
            let comps = pixels.len() / px_total.max(1);
            let mut rgba = vec![255u8; dct_rgba_len];
            for i in 0..px_total {
                let dst = i * 4;
                if comps >= 3 {
                    rgba[dst] = pixels[i * comps];
                    rgba[dst + 1] = pixels[i * comps + 1];
                    rgba[dst + 2] = pixels[i * comps + 2];
                } else if comps == 1 {
                    let v = pixels[i];
                    rgba[dst] = v;
                    rgba[dst + 1] = v;
                    rgba[dst + 2] = v;
                }
            }
            let pixmap = IntSize::from_wh(iw, ih).and_then(|sz| Pixmap::from_vec(rgba, sz));
            return Ok(Some(XObjResource::Image {
                width: iw,
                height: ih,
                pixmap,
            }));
        }
        return Ok(None);
    }

    *total_decompressed = total_decompressed.saturating_add(rgba_len);
    if *total_decompressed > limits.max_total_decompressed_bytes {
        return Err(PdfWasmError::decompression_bomb(
            *total_decompressed,
            limits.max_total_decompressed_bytes,
        ));
    }
    let decoded = decode_stream_bounded(dict, raw_data, obj_id, sec, false, limits, total_decompressed)?;
    let cs = dict.get("ColorSpace").and_then(PdfObject::as_name);
    let mut rgba = vec![255u8; rgba_len];
    if cs == Some("DeviceGray") || decoded.len() == px_count {
        for i in 0..px_count.min(decoded.len()) {
            let v = decoded[i];
            rgba[i * 4] = v;
            rgba[i * 4 + 1] = v;
            rgba[i * 4 + 2] = v;
        }
    } else if cs == Some("DeviceCMYK") && decoded.len() >= px_count * 4 {
        for i in 0..px_count {
            let c = f32::from(decoded[i * 4]) / 255.0;
            let m = f32::from(decoded[i * 4 + 1]) / 255.0;
            let y = f32::from(decoded[i * 4 + 2]) / 255.0;
            let k = f32::from(decoded[i * 4 + 3]) / 255.0;
            rgba[i * 4] = ((1.0 - c) * (1.0 - k) * 255.0).round() as u8;
            rgba[i * 4 + 1] = ((1.0 - m) * (1.0 - k) * 255.0).round() as u8;
            rgba[i * 4 + 2] = ((1.0 - y) * (1.0 - k) * 255.0).round() as u8;
        }
    } else if decoded.len() >= px_count * 4 {
        rgba.copy_from_slice(&decoded[..px_count * 4]);
    } else if decoded.len() >= px_count * 3 {
        for i in 0..px_count {
            rgba[i * 4] = decoded[i * 3];
            rgba[i * 4 + 1] = decoded[i * 3 + 1];
            rgba[i * 4 + 2] = decoded[i * 3 + 2];
        }
    } else {
        return Ok(None);
    }
    let pixmap = IntSize::from_wh(w, h).and_then(|sz| Pixmap::from_vec(rgba, sz));
    Ok(Some(XObjResource::Image {
        width: w,
        height: h,
        pixmap,
    }))
}

fn collect_xobjects(
    doc: &PdfDocumentModel,
    sec: &pdf_core_wasm::decrypt::SecurityContext,
    res_dict: &PdfDict,
    limits: &ResolvedLimits,
    total_decompressed: &mut usize,
    depth: usize,
    memo: &mut BTreeMap<(u32, u16), Rc<XObjResource>>,
) -> Result<BTreeMap<String, Rc<XObjResource>>, PdfWasmError> {
    let mut out = BTreeMap::new();
    if depth >= 4 {
        return Ok(out);
    }
    let Some(xobjs) = res_dict.get("XObject").and_then(|o| doc.resolve_dict(o)) else {
        return Ok(out);
    };
    for (name, xobj) in xobjs {
        let xid = xobj.as_ref().unwrap_or((0, 0));
        if xid != (0, 0) {
            if let Some(cached) = memo.get(&xid) {
                out.insert(name.clone(), Rc::clone(cached));
                continue;
            }
        }
        if let PdfObject::Stream { dict: xdict, data } = doc.resolve(xobj) {
            match xdict.get("Subtype").and_then(PdfObject::as_name) {
                Some("Form") => {
                    if let Ok(decoded) = decode_stream_bounded(
                        xdict,
                        data,
                        xid,
                        sec,
                        false,
                        limits,
                        total_decompressed,
                    ) {
                        let sub_res = xdict
                            .get("Resources")
                            .and_then(|o| doc.resolve_dict(o));
                        let sub_res_ref = sub_res.as_ref().unwrap_or(&xdict);
                        let fonts =
                            collect_font_cmaps(doc, sec, sub_res_ref, limits, total_decompressed);
                        let sub_xobjs = collect_xobjects(
                            doc,
                            sec,
                            sub_res_ref,
                            limits,
                            total_decompressed,
                            depth + 1,
                            memo,
                        )?;
                        let res = Rc::new(XObjResource::Form {
                            fonts,
                            xobjs: sub_xobjs,
                            stream: decoded,
                        });
                        if xid != (0, 0) {
                            memo.insert(xid, Rc::clone(&res));
                        }
                        out.insert(name.clone(), res);
                    }
                }
                Some("Image") => {
                    if let Some(img) = decode_image_xobject(
                        doc,
                        sec,
                        xdict,
                        data,
                        xid,
                        limits,
                        total_decompressed,
                    )? {
                        let res = Rc::new(img);
                        if xid != (0, 0) {
                            memo.insert(xid, Rc::clone(&res));
                        }
                        out.insert(name.clone(), res);
                    }
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

struct CachedRenderDoc {
    raw_bytes: Vec<u8>,
    password: Option<String>,
    max_input_bytes: usize,
    max_page_count: usize,
    max_stream_bytes: usize,
    max_total_decompressed_bytes: usize,
    max_object_depth: usize,
    doc: Rc<PdfDocumentModel>,
    sec: Rc<pdf_core_wasm::decrypt::SecurityContext>,
}

thread_local! {
    static RENDER_DOC_CACHE: RefCell<Vec<CachedRenderDoc>> = const { RefCell::new(Vec::new()) };
}

fn get_or_parse_render_doc(
    pdf_bytes: &[u8],
    password: Option<&str>,
    limits: &ResolvedLimits,
) -> Result<(Rc<PdfDocumentModel>, Rc<pdf_core_wasm::decrypt::SecurityContext>), PdfWasmError> {
    let hit = RENDER_DOC_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(pos) = cache.iter().position(|entry| {
            entry.raw_bytes.len() == pdf_bytes.len()
                && entry.password.as_deref() == password
                && entry.max_input_bytes == limits.max_input_bytes
                && entry.max_page_count == limits.max_page_count
                && entry.max_stream_bytes == limits.max_stream_bytes
                && entry.max_total_decompressed_bytes == limits.max_total_decompressed_bytes
                && entry.max_object_depth == limits.max_object_depth
                && entry.raw_bytes == pdf_bytes
        }) {
            let entry = cache.remove(pos);
            let res = (Rc::clone(&entry.doc), Rc::clone(&entry.sec));
            cache.push(entry);
            Some(res)
        } else {
            None
        }
    });
    if let Some(res) = hit {
        return Ok(res);
    }

    let (doc, sec) = pdf_core_wasm::parser::parse_pdf_document(pdf_bytes, password, limits)?;
    let doc_rc = Rc::new(doc);
    let sec_rc = Rc::new(sec);
    RENDER_DOC_CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if cache.len() >= 4 {
            cache.remove(0);
        }
        cache.push(CachedRenderDoc {
            raw_bytes: pdf_bytes.to_vec(),
            password: password.map(str::to_string),
            max_input_bytes: limits.max_input_bytes,
            max_page_count: limits.max_page_count,
            max_stream_bytes: limits.max_stream_bytes,
            max_total_decompressed_bytes: limits.max_total_decompressed_bytes,
            max_object_depth: limits.max_object_depth,
            doc: Rc::clone(&doc_rc),
            sec: Rc::clone(&sec_rc),
        });
    });
    Ok((doc_rc, sec_rc))
}

pub fn render_pdf_page(
    pdf_bytes: &[u8],
    page_index: usize,
    opts: &RenderOpts,
) -> Result<(Vec<u8>, RenderMeta), PdfWasmError> {
    let limits = ResolvedLimits::from(&OpenOptions {
        password: opts.password.clone(),
        allow_encrypted_inspect: None,
        limits: opts.limits.as_ref().map(|l| OpenSafetyLimits {
            max_input_bytes: l.max_input_bytes,
            max_page_count: l.max_page_count,
            max_stream_bytes: l.max_stream_bytes,
            max_total_decompressed_bytes: l.max_total_decompressed_bytes,
            max_object_depth: l.max_object_depth,
        }),
    });
    let (doc, sec) = get_or_parse_render_doc(pdf_bytes, opts.password.as_deref(), &limits)?;
    if page_index >= doc.pages.len() {
        return Err(PdfWasmError::page_out_of_range(page_index, doc.pages.len()));
    }
    let page = &doc.pages[page_index];

    let visible_box = intersect_boxes(page.crop_box, page.media_box);
    let (rot_w, rot_h) = if page.rotation == 90 || page.rotation == 270 {
        (visible_box.height, visible_box.width)
    } else {
        (visible_box.width, visible_box.height)
    };

    let target_rect = if let Some(ref clip) = opts.clip_rect_pt {
        PdfBox {
            x: clip.x,
            y: clip.y,
            width: clip.width.max(1.0),
            height: clip.height.max(1.0),
        }
    } else {
        PdfBox {
            x: visible_box.x,
            y: visible_box.y,
            width: rot_w,
            height: rot_h,
        }
    };

    let effective_dpi = opts.dpi.unwrap_or_else(|| opts.scale.unwrap_or(1.0) * 72.0);
    let mut px_scale = (effective_dpi / 72.0).max(0.01);
    let mut width_px = (target_rect.width * px_scale).round().max(1.0) as u32;
    let mut height_px = (target_rect.height * px_scale).round().max(1.0) as u32;

    if let Some(max_dim) = opts.max_dimension {
        let max_side = width_px.max(height_px);
        if max_side > max_dim && max_dim > 0 {
            let ratio = f64::from(max_dim) / f64::from(max_side);
            px_scale *= ratio;
            width_px = (f64::from(width_px) * ratio).round().max(1.0) as u32;
            height_px = (f64::from(height_px) * ratio).round().max(1.0) as u32;
        }
    }

    check_canvas_area(width_px, height_px)?;

    let mut pixmap = Pixmap::new(width_px, height_px)
        .ok_or_else(|| PdfWasmError::render_failed(page_index, "Pixmap allocation failed"))?;
    pixmap.fill(parse_bg_color(opts.background.as_deref()));

    // Transform PDF user space (origin bottom-left) -> top-left pixel space, honoring page /Rotate
    let s = px_scale as f32;
    let vx = visible_box.x as f32;
    let vy = visible_box.y as f32;
    let vw = visible_box.width as f32;
    let vh = visible_box.height as f32;
    let cx = (target_rect.x - visible_box.x) as f32;
    let cy = (target_rect.y - visible_box.y) as f32;
    let ch = target_rect.height as f32;
    let xform = match page.rotation {
        90 => Transform::from_row(0.0, s, s, 0.0, (-vy - cx) * s, (-vx - cy) * s),
        180 => Transform::from_row(-s, 0.0, 0.0, s, (vx + vw - cx) * s, (-vy - cy) * s),
        270 => Transform::from_row(0.0, -s, -s, 0.0, (vy + vh - cx) * s, (vx + vw - cy) * s),
        _ => Transform::from_row(
            s,
            0.0,
            0.0,
            -s,
            (-vx - cx) * s,
            (vy + cy + ch) * s,
        ),
    };

    let hidden_oc_keys = resolve_hidden_oc_keys_for_page(
        &doc,
        page_index,
        opts.hidden_layer_ids.as_deref(),
        opts.visible_layer_ids.as_deref(),
    );

    let mut total_decompressed = 0usize;
    let page_dict = doc.get_obj(page.obj_id).and_then(|o| doc.resolve_dict(o));
    let res_dict = page_dict
        .as_ref()
        .and_then(|pd| pd.get("Resources"))
        .and_then(|o| doc.resolve_dict(o));
    let font_cmaps = res_dict
        .as_ref()
        .map(|rd| collect_font_cmaps(&doc, &sec, rd, &limits, &mut total_decompressed))
        .unwrap_or_default();
    let mut xobj_memo = BTreeMap::new();
    let xobjs = match res_dict.as_ref() {
        Some(rd) => collect_xobjects(
            &doc,
            &sec,
            rd,
            &limits,
            &mut total_decompressed,
            0,
            &mut xobj_memo,
        )?,
        None => BTreeMap::new(),
    };
    let face = Face::parse(EMBEDDED_FONT_BYTES, 0).ok();

    for (cid, sdict, raw_stream) in &page.contents {
        let decoded = decode_stream_bounded(
            sdict,
            raw_stream,
            *cid,
            &sec,
            false,
            &limits,
            &mut total_decompressed,
        )?;
        paint_content_stream(
            &decoded,
            xform,
            &hidden_oc_keys,
            &font_cmaps,
            &xobjs,
            face.as_ref(),
            &mut pixmap,
            0,
        );
    }

    if opts.render_annotations.unwrap_or(true) {
        if let Some(pdict) = page_dict {
            if let Some(annots) = pdict.get("Annots").and_then(|o| doc.resolve(o).as_array()) {
                for a in annots {
                    if let Some(adict) = doc.resolve_dict(a) {
                        let subtype = adict.get("Subtype").and_then(PdfObject::as_name);
                        if let Some(rect) = adict.get("Rect").and_then(|o| doc.resolve(o).as_array())
                        {
                            if rect.len() >= 4 {
                                let x0 = rect[0].as_f64().unwrap_or(0.0) as f32;
                                let y0 = rect[1].as_f64().unwrap_or(0.0) as f32;
                                let x1 = rect[2].as_f64().unwrap_or(0.0) as f32;
                                let y1 = rect[3].as_f64().unwrap_or(0.0) as f32;
                                let min_x = x0.min(x1);
                                let min_y = y0.min(y1);
                                let max_x = x0.max(x1);
                                let max_y = y0.max(y1);
                                if subtype == Some("Text") {
                                    // Draw a crisp sticky-note pin badge (20x20 pt)
                                    let bw = (max_x - min_x).clamp(16.0, 22.0);
                                    let bh = (max_y - min_y).clamp(16.0, 22.0);
                                    if let Some(r) = tiny_skia::Rect::from_xywh(min_x, min_y, bw, bh) {
                                        let mut pb = PathBuilder::new();
                                        pb.push_rect(r);
                                        if let Some(path) = pb.finish() {
                                            let mut fill = Paint::default();
                                            fill.set_color(Color::from_rgba8(250, 204, 21, 235));
                                            pixmap.fill_path(&path, &fill, FillRule::Winding, xform, None);
                                            let mut stroke_paint = Paint::default();
                                            stroke_paint.set_color(Color::from_rgba8(161, 98, 7, 255));
                                            pixmap.stroke_path(
                                                &path,
                                                &stroke_paint,
                                                &Stroke { width: 1.5, ..Default::default() },
                                                xform,
                                                None,
                                            );
                                        }
                                    }
                                    // Draw horizontal note lines inside badge
                                    let mut lpb = PathBuilder::new();
                                    lpb.move_to(min_x + 4.0, min_y + bh * 0.65);
                                    lpb.line_to(min_x + bw - 4.0, min_y + bh * 0.65);
                                    lpb.move_to(min_x + 4.0, min_y + bh * 0.38);
                                    lpb.line_to(min_x + bw - 6.0, min_y + bh * 0.38);
                                    if let Some(lpath) = lpb.finish() {
                                        let mut lpaint = Paint::default();
                                        lpaint.set_color(Color::from_rgba8(113, 63, 18, 255));
                                        pixmap.stroke_path(
                                            &lpath,
                                            &lpaint,
                                            &Stroke { width: 1.4, ..Default::default() },
                                            xform,
                                            None,
                                        );
                                    }
                                } else if let Some(r) = tiny_skia::Rect::from_ltrb(min_x, min_y, max_x, max_y) {
                                    let mut pb = PathBuilder::new();
                                    pb.push_rect(r);
                                    if let Some(path) = pb.finish() {
                                        let mut paint = Paint::default();
                                        if subtype == Some("Stamp") {
                                            paint.set_color(Color::from_rgba8(59, 130, 246, 56));
                                            pixmap.fill_path(&path, &paint, FillRule::Winding, xform, None);
                                            let mut sp = Paint::default();
                                            sp.set_color(Color::from_rgba8(37, 99, 235, 220));
                                            pixmap.stroke_path(&path, &sp, &Stroke { width: 1.5, ..Default::default() }, xform, None);
                                        } else {
                                            paint.set_color(Color::from_rgba8(255, 235, 59, 96));
                                            pixmap.fill_path(&path, &paint, FillRule::Winding, xform, None);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let fmt = opts.format.as_deref().unwrap_or("raw-rgba");
    let quality = opts.quality.unwrap_or(85);
    let (out_bytes, out_fmt, mime_type) =
        encode_rgba_output(pixmap.data(), width_px, height_px, fmt, quality, page_index)?;

    Ok((
        out_bytes,
        RenderMeta {
            page_index,
            width_px,
            height_px,
            format: out_fmt,
            mime_type,
        },
    ))
}

#[derive(Clone)]
struct GState {
    ctm: Transform,
    fill_color: Color,
    stroke_color: Color,
    line_width: f32,
}

#[derive(Clone)]
struct TextState {
    tm: [f32; 6],
    tlm: [f32; 6],
    font_name: String,
    font_size: f32,
    leading: f32,
    char_spacing: f32,
    word_spacing: f32,
    horiz_scale: f32,
}

impl Default for TextState {
    fn default() -> Self {
        Self {
            tm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            tlm: [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            font_name: String::new(),
            font_size: 12.0,
            leading: 14.0,
            char_spacing: 0.0,
            word_spacing: 0.0,
            horiz_scale: 1.0,
        }
    }
}

fn mat_mul(a: [f32; 6], b: [f32; 6]) -> [f32; 6] {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn draw_text_string(
    text: &str,
    ts: &mut TextState,
    face: &Face<'_>,
    ctm_xform: Transform,
    fill_color: Color,
    pixmap: &mut Pixmap,
) {
    let upem = f32::from(face.units_per_em()).max(1.0);
    let glyph_scale = ts.font_size / upem;
    let mut paint = Paint::default();
    paint.set_color(fill_color);

    let expanded: String = text
        .chars()
        .flat_map(|c| match c {
            '\u{FB00}' => vec!['f', 'f'],
            '\u{FB01}' => vec!['f', 'i'],
            '\u{FB02}' => vec!['f', 'l'],
            '\u{FB03}' => vec!['f', 'f', 'i'],
            '\u{FB04}' => vec!['f', 'f', 'l'],
            '\u{FB05}' => vec!['f', 't'],
            '\u{FB06}' => vec!['s', 't'],
            _ if c < ' ' && c != '\t' => vec![],
            _ => vec![c],
        })
        .collect();

    for ch in expanded.chars() {
        let gid = face.glyph_index(ch).or_else(|| face.glyph_index('?'));
        if let Some(gid) = gid {
            let mut pb = PathBuilder::new();
            {
                let mut builder = SkiaOutline { pb: &mut pb };
                face.outline_glyph(gid, &mut builder);
            }
            if let Some(path) = pb.finish() {
                let text_xform = Transform::from_row(
                    ts.tm[0] * glyph_scale * ts.horiz_scale,
                    ts.tm[1] * glyph_scale,
                    ts.tm[2] * glyph_scale * ts.horiz_scale,
                    ts.tm[3] * glyph_scale,
                    ts.tm[4],
                    ts.tm[5],
                );
                let total_xform = ctm_xform.pre_concat(text_xform);
                pixmap.fill_path(&path, &paint, FillRule::Winding, total_xform, None);
            }
            let adv = f32::from(face.glyph_hor_advance(gid).unwrap_or(500));
            let dx = ((adv / upem) * ts.font_size + ts.char_spacing
                + if ch == ' ' { ts.word_spacing } else { 0.0 })
                * ts.horiz_scale;
            ts.tm[4] += dx * ts.tm[0];
            ts.tm[5] += dx * ts.tm[1];
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_content_stream(
    stream: &[u8],
    base_xform: Transform,
    hidden_oc_keys: &BTreeSet<String>,
    font_cmaps: &BTreeMap<String, FontCMap>,
    xobjs: &BTreeMap<String, Rc<XObjResource>>,
    face: Option<&Face<'_>>,
    pixmap: &mut Pixmap,
    depth: usize,
) {
    if depth >= 4 {
        return;
    }
    let mut lex = Lexer::new(stream, 0);
    let mut operands: Vec<PdfObject> = Vec::new();
    let mut pb = PathBuilder::new();
    let mut gstack: Vec<GState> = Vec::new();
    let mut gs = GState {
        ctm: Transform::identity(),
        fill_color: Color::BLACK,
        stroke_color: Color::BLACK,
        line_width: 1.0,
    };
    let mut ts = TextState::default();
    let mut in_text = false;
    let mut oc_hidden_stack: Vec<bool> = Vec::new();
    let mut cur_x = 0.0f32;
    let mut cur_y = 0.0f32;

    while let Some(obj) = lex.parse_object(0) {
        if let PdfObject::Name(ref op) = obj {
            let is_hidden = oc_hidden_stack.iter().any(|&h| h);
            let active_xform = base_xform.pre_concat(gs.ctm);
            match op.as_str() {
                "q" => {
                    if gstack.len() < 64 {
                        gstack.push(gs.clone());
                    }
                    operands.clear();
                    continue;
                }
                "Q" => {
                    if let Some(prev) = gstack.pop() {
                        gs = prev;
                    }
                    operands.clear();
                    continue;
                }
                "cm" if operands.len() >= 6 => {
                    let n = operands.len();
                    let m = Transform::from_row(
                        operands[n - 6].as_f64().unwrap_or(1.0) as f32,
                        operands[n - 5].as_f64().unwrap_or(0.0) as f32,
                        operands[n - 4].as_f64().unwrap_or(0.0) as f32,
                        operands[n - 3].as_f64().unwrap_or(1.0) as f32,
                        operands[n - 2].as_f64().unwrap_or(0.0) as f32,
                        operands[n - 1].as_f64().unwrap_or(0.0) as f32,
                    );
                    gs.ctm = gs.ctm.pre_concat(m);
                    operands.clear();
                    continue;
                }
                "BDC" if operands.len() >= 2 => {
                    let hidden = matches!(
                        (&operands[operands.len() - 2], &operands[operands.len() - 1]),
                        (PdfObject::Name(tag), PdfObject::Name(key))
                            if tag == "OC" && hidden_oc_keys.contains(key)
                    );
                    if oc_hidden_stack.len() < 128 {
                        oc_hidden_stack.push(hidden);
                    }
                    operands.clear();
                    continue;
                }
                "BMC" => {
                    if oc_hidden_stack.len() < 128 {
                        oc_hidden_stack.push(false);
                    }
                    operands.clear();
                    continue;
                }
                "EMC" => {
                    oc_hidden_stack.pop();
                    operands.clear();
                    continue;
                }
                "g" if !operands.is_empty() => {
                    let v = operands[operands.len() - 1]
                        .as_f64()
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0) as f32;
                    gs.fill_color = Color::from_rgba(v, v, v, 1.0).unwrap_or(Color::BLACK);
                    operands.clear();
                    continue;
                }
                "G" if !operands.is_empty() => {
                    let v = operands[operands.len() - 1]
                        .as_f64()
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0) as f32;
                    gs.stroke_color = Color::from_rgba(v, v, v, 1.0).unwrap_or(Color::BLACK);
                    operands.clear();
                    continue;
                }
                "sc" | "scn" if !operands.is_empty() => {
                    let nums: Vec<f32> = operands.iter().filter_map(PdfObject::as_f64).map(|v| v.clamp(0.0, 1.0) as f32).collect();
                    if nums.len() >= 4 {
                        let n = nums.len();
                        let (c, m, y, k) = (nums[n - 4], nums[n - 3], nums[n - 2], nums[n - 1]);
                        gs.fill_color = Color::from_rgba((1.0 - c) * (1.0 - k), (1.0 - m) * (1.0 - k), (1.0 - y) * (1.0 - k), 1.0).unwrap_or(Color::BLACK);
                    } else if nums.len() == 3 {
                        gs.fill_color = Color::from_rgba(nums[0], nums[1], nums[2], 1.0).unwrap_or(Color::BLACK);
                    } else if nums.len() == 1 {
                        gs.fill_color = Color::from_rgba(nums[0], nums[0], nums[0], 1.0).unwrap_or(Color::BLACK);
                    }
                    operands.clear();
                    continue;
                }
                "SC" | "SCN" if !operands.is_empty() => {
                    let nums: Vec<f32> = operands.iter().filter_map(PdfObject::as_f64).map(|v| v.clamp(0.0, 1.0) as f32).collect();
                    if nums.len() >= 4 {
                        let n = nums.len();
                        let (c, m, y, k) = (nums[n - 4], nums[n - 3], nums[n - 2], nums[n - 1]);
                        gs.stroke_color = Color::from_rgba((1.0 - c) * (1.0 - k), (1.0 - m) * (1.0 - k), (1.0 - y) * (1.0 - k), 1.0).unwrap_or(Color::BLACK);
                    } else if nums.len() == 3 {
                        gs.stroke_color = Color::from_rgba(nums[0], nums[1], nums[2], 1.0).unwrap_or(Color::BLACK);
                    } else if nums.len() == 1 {
                        gs.stroke_color = Color::from_rgba(nums[0], nums[0], nums[0], 1.0).unwrap_or(Color::BLACK);
                    }
                    operands.clear();
                    continue;
                }
                "k" if operands.len() >= 4 => {
                    let n = operands.len();
                    let c = operands[n - 4].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    let m = operands[n - 3].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    let y = operands[n - 2].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    let k = operands[n - 1].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    gs.fill_color = Color::from_rgba(
                        (1.0 - c) * (1.0 - k),
                        (1.0 - m) * (1.0 - k),
                        (1.0 - y) * (1.0 - k),
                        1.0,
                    )
                    .unwrap_or(Color::BLACK);
                    operands.clear();
                    continue;
                }
                "K" if operands.len() >= 4 => {
                    let n = operands.len();
                    let c = operands[n - 4].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    let m = operands[n - 3].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    let y = operands[n - 2].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    let k = operands[n - 1].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    gs.stroke_color = Color::from_rgba(
                        (1.0 - c) * (1.0 - k),
                        (1.0 - m) * (1.0 - k),
                        (1.0 - y) * (1.0 - k),
                        1.0,
                    )
                    .unwrap_or(Color::BLACK);
                    operands.clear();
                    continue;
                }
                "rg" if operands.len() >= 3 => {
                    let r = operands[operands.len() - 3]
                        .as_f64()
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0) as f32;
                    let g = operands[operands.len() - 2]
                        .as_f64()
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0) as f32;
                    let b = operands[operands.len() - 1]
                        .as_f64()
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0) as f32;
                    gs.fill_color = Color::from_rgba(r, g, b, 1.0).unwrap_or(Color::BLACK);
                    operands.clear();
                    continue;
                }
                "RG" if operands.len() >= 3 => {
                    let r = operands[operands.len() - 3]
                        .as_f64()
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0) as f32;
                    let g = operands[operands.len() - 2]
                        .as_f64()
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0) as f32;
                    let b = operands[operands.len() - 1]
                        .as_f64()
                        .unwrap_or(0.0)
                        .clamp(0.0, 1.0) as f32;
                    gs.stroke_color = Color::from_rgba(r, g, b, 1.0).unwrap_or(Color::BLACK);
                    operands.clear();
                    continue;
                }
                "w" if !operands.is_empty() => {
                    gs.line_width = operands[operands.len() - 1].as_f64().unwrap_or(1.0) as f32;
                    operands.clear();
                    continue;
                }
                "m" if operands.len() >= 2 => {
                    let x = operands[operands.len() - 2].as_f64().unwrap_or(0.0) as f32;
                    let y = operands[operands.len() - 1].as_f64().unwrap_or(0.0) as f32;
                    pb.move_to(x, y);
                    cur_x = x;
                    cur_y = y;
                    operands.clear();
                    continue;
                }
                "l" if operands.len() >= 2 => {
                    let x = operands[operands.len() - 2].as_f64().unwrap_or(0.0) as f32;
                    let y = operands[operands.len() - 1].as_f64().unwrap_or(0.0) as f32;
                    pb.line_to(x, y);
                    cur_x = x;
                    cur_y = y;
                    operands.clear();
                    continue;
                }
                "c" if operands.len() >= 6 => {
                    let n = operands.len();
                    let x1 = operands[n - 6].as_f64().unwrap_or(0.0) as f32;
                    let y1 = operands[n - 5].as_f64().unwrap_or(0.0) as f32;
                    let x2 = operands[n - 4].as_f64().unwrap_or(0.0) as f32;
                    let y2 = operands[n - 3].as_f64().unwrap_or(0.0) as f32;
                    let x3 = operands[n - 2].as_f64().unwrap_or(0.0) as f32;
                    let y3 = operands[n - 1].as_f64().unwrap_or(0.0) as f32;
                    pb.cubic_to(x1, y1, x2, y2, x3, y3);
                    cur_x = x3;
                    cur_y = y3;
                    operands.clear();
                    continue;
                }
                "v" if operands.len() >= 4 => {
                    let n = operands.len();
                    let x2 = operands[n - 4].as_f64().unwrap_or(0.0) as f32;
                    let y2 = operands[n - 3].as_f64().unwrap_or(0.0) as f32;
                    let x3 = operands[n - 2].as_f64().unwrap_or(0.0) as f32;
                    let y3 = operands[n - 1].as_f64().unwrap_or(0.0) as f32;
                    pb.cubic_to(cur_x, cur_y, x2, y2, x3, y3);
                    cur_x = x3;
                    cur_y = y3;
                    operands.clear();
                    continue;
                }
                "y" if operands.len() >= 4 => {
                    let n = operands.len();
                    let x1 = operands[n - 4].as_f64().unwrap_or(0.0) as f32;
                    let y1 = operands[n - 3].as_f64().unwrap_or(0.0) as f32;
                    let x3 = operands[n - 2].as_f64().unwrap_or(0.0) as f32;
                    let y3 = operands[n - 1].as_f64().unwrap_or(0.0) as f32;
                    pb.cubic_to(x1, y1, x3, y3, x3, y3);
                    cur_x = x3;
                    cur_y = y3;
                    operands.clear();
                    continue;
                }
                "h" => {
                    pb.close();
                    operands.clear();
                    continue;
                }
                "re" if operands.len() >= 4 => {
                    let x = operands[operands.len() - 4].as_f64().unwrap_or(0.0) as f32;
                    let y = operands[operands.len() - 3].as_f64().unwrap_or(0.0) as f32;
                    let w = operands[operands.len() - 2].as_f64().unwrap_or(0.0) as f32;
                    let h = operands[operands.len() - 1].as_f64().unwrap_or(0.0) as f32;
                    if let Some(r) =
                        tiny_skia::Rect::from_xywh(x, y, w.abs().max(0.1), h.abs().max(0.1))
                    {
                        pb.push_rect(r);
                    }
                    cur_x = x;
                    cur_y = y;
                    operands.clear();
                    continue;
                }
                "S" | "s" => {
                    if op == "s" {
                        pb.close();
                    }
                    if let Some(path) = core::mem::take(&mut pb).finish() {
                        if !is_hidden {
                            let mut paint = Paint::default();
                            paint.set_color(gs.stroke_color);
                            let stroke = Stroke {
                                width: gs.line_width.max(0.5),
                                ..Default::default()
                            };
                            pixmap.stroke_path(&path, &paint, &stroke, active_xform, None);
                        }
                    }
                    operands.clear();
                    continue;
                }
                "f" | "F" | "f*" => {
                    if let Some(path) = core::mem::take(&mut pb).finish() {
                        if !is_hidden {
                            let mut paint = Paint::default();
                            paint.set_color(gs.fill_color);
                            let rule = if op == "f*" {
                                FillRule::EvenOdd
                            } else {
                                FillRule::Winding
                            };
                            pixmap.fill_path(&path, &paint, rule, active_xform, None);
                        }
                    }
                    operands.clear();
                    continue;
                }
                "B" | "B*" | "b" | "b*" => {
                    if op == "b" || op == "b*" {
                        pb.close();
                    }
                    if let Some(path) = core::mem::take(&mut pb).finish() {
                        if !is_hidden {
                            let rule = if op.ends_with('*') {
                                FillRule::EvenOdd
                            } else {
                                FillRule::Winding
                            };
                            let mut fpaint = Paint::default();
                            fpaint.set_color(gs.fill_color);
                            pixmap.fill_path(&path, &fpaint, rule, active_xform, None);
                            let mut spaint = Paint::default();
                            spaint.set_color(gs.stroke_color);
                            pixmap.stroke_path(
                                &path,
                                &spaint,
                                &Stroke {
                                    width: gs.line_width.max(0.5),
                                    ..Default::default()
                                },
                                active_xform,
                                None,
                            );
                        }
                    }
                    operands.clear();
                    continue;
                }
                "n" => {
                    pb = PathBuilder::new();
                    operands.clear();
                    continue;
                }
                "BT" => {
                    in_text = true;
                    ts.tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                    ts.tlm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                    operands.clear();
                    continue;
                }
                "ET" => {
                    in_text = false;
                    operands.clear();
                    continue;
                }
                "Tf" if operands.len() >= 2 => {
                    if let Some(fname) = operands[operands.len() - 2].as_name() {
                        ts.font_name = fname.to_string();
                    }
                    ts.font_size = operands[operands.len() - 1]
                        .as_f64()
                        .unwrap_or(12.0)
                        .abs()
                        .max(0.1) as f32;
                    operands.clear();
                    continue;
                }
                "TL" if !operands.is_empty() => {
                    ts.leading = operands[operands.len() - 1].as_f64().unwrap_or(14.0) as f32;
                    operands.clear();
                    continue;
                }
                "Tc" if !operands.is_empty() => {
                    ts.char_spacing = operands[operands.len() - 1].as_f64().unwrap_or(0.0) as f32;
                    operands.clear();
                    continue;
                }
                "Tw" if !operands.is_empty() => {
                    ts.word_spacing = operands[operands.len() - 1].as_f64().unwrap_or(0.0) as f32;
                    operands.clear();
                    continue;
                }
                "Tz" if !operands.is_empty() => {
                    ts.horiz_scale =
                        (operands[operands.len() - 1].as_f64().unwrap_or(100.0) / 100.0) as f32;
                    operands.clear();
                    continue;
                }
                "Td" | "TD" if in_text && operands.len() >= 2 => {
                    let tx = operands[operands.len() - 2].as_f64().unwrap_or(0.0) as f32;
                    let ty = operands[operands.len() - 1].as_f64().unwrap_or(0.0) as f32;
                    if op == "TD" {
                        ts.leading = -ty;
                    }
                    ts.tlm = mat_mul([1.0, 0.0, 0.0, 1.0, tx, ty], ts.tlm);
                    ts.tm = ts.tlm;
                    operands.clear();
                    continue;
                }
                "Tm" if in_text && operands.len() >= 6 => {
                    let n = operands.len();
                    ts.tm = [
                        operands[n - 6].as_f64().unwrap_or(1.0) as f32,
                        operands[n - 5].as_f64().unwrap_or(0.0) as f32,
                        operands[n - 4].as_f64().unwrap_or(0.0) as f32,
                        operands[n - 3].as_f64().unwrap_or(1.0) as f32,
                        operands[n - 2].as_f64().unwrap_or(0.0) as f32,
                        operands[n - 1].as_f64().unwrap_or(0.0) as f32,
                    ];
                    ts.tlm = ts.tm;
                    operands.clear();
                    continue;
                }
                "T*" if in_text => {
                    ts.tlm = mat_mul([1.0, 0.0, 0.0, 1.0, 0.0, -ts.leading], ts.tlm);
                    ts.tm = ts.tlm;
                    operands.clear();
                    continue;
                }
                "Tj" | "'" | "\"" if in_text && !operands.is_empty() => {
                    if op == "'" || op == "\"" {
                        ts.tlm = mat_mul([1.0, 0.0, 0.0, 1.0, 0.0, -ts.leading], ts.tlm);
                        ts.tm = ts.tlm;
                    }
                    if let Some(raw) = operands[operands.len() - 1].as_bytes() {
                        let decoded = font_cmaps
                            .get(&ts.font_name)
                            .map(|cm| cm.decode_bytes(raw))
                            .unwrap_or_else(|| decode_pdf_text_string(raw));
                        if !is_hidden {
                            if let Some(f) = face {
                                draw_text_string(
                                    &decoded,
                                    &mut ts,
                                    f,
                                    active_xform,
                                    gs.fill_color,
                                    pixmap,
                                );
                            }
                        }
                    }
                    operands.clear();
                    continue;
                }
                "TJ" if in_text && !operands.is_empty() => {
                    if let Some(arr) = operands[operands.len() - 1].as_array() {
                        let cmap = font_cmaps.get(&ts.font_name);
                        for item in arr {
                            match item {
                                PdfObject::Str(raw) => {
                                    let decoded = cmap
                                        .map(|cm| cm.decode_bytes(raw))
                                        .unwrap_or_else(|| decode_pdf_text_string(raw));
                                    if !is_hidden {
                                        if let Some(f) = face {
                                            draw_text_string(
                                                &decoded,
                                                &mut ts,
                                                f,
                                                active_xform,
                                                gs.fill_color,
                                                pixmap,
                                            );
                                        }
                                    }
                                }
                                PdfObject::Int(k) => {
                                    let dx = -(*k as f32 / 1000.0) * ts.font_size * ts.horiz_scale;
                                    ts.tm[4] += dx * ts.tm[0];
                                    ts.tm[5] += dx * ts.tm[1];
                                }
                                PdfObject::Real(k) => {
                                    let dx = -(*k as f32 / 1000.0) * ts.font_size * ts.horiz_scale;
                                    ts.tm[4] += dx * ts.tm[0];
                                    ts.tm[5] += dx * ts.tm[1];
                                }
                                _ => {}
                            }
                        }
                    }
                    operands.clear();
                    continue;
                }
                "Do" if !operands.is_empty() => {
                    if let Some(name) = operands[operands.len() - 1].as_name() {
                        if !is_hidden {
                            if let Some(xobj) = xobjs.get(name) {
                                match xobj.as_ref() {
                                    XObjResource::Form {
                                        fonts,
                                        xobjs: sub_x,
                                        stream: sub_s,
                                    } => {
                                        paint_content_stream(
                                            sub_s,
                                            active_xform,
                                            hidden_oc_keys,
                                            fonts,
                                            sub_x,
                                            face,
                                            pixmap,
                                            depth + 1,
                                        );
                                    }
                                    XObjResource::Image {
                                        width,
                                        height,
                                        pixmap: Some(img_pm),
                                    } => {
                                        let unit_xform = active_xform.pre_concat(
                                            Transform::from_row(
                                                1.0 / (*width as f32),
                                                0.0,
                                                0.0,
                                                -1.0 / (*height as f32),
                                                0.0,
                                                1.0,
                                            ),
                                        );
                                        pixmap.draw_pixmap(
                                            0,
                                            0,
                                            img_pm.as_ref(),
                                            &PixmapPaint {
                                                quality: FilterQuality::Bilinear,
                                                ..Default::default()
                                            },
                                            unit_xform,
                                            None,
                                        );
                                    }
                                    XObjResource::Image { pixmap: None, .. } => {}
                                }
                            }
                        }
                    }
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

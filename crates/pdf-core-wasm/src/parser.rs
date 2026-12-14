use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;

use flate2::read::ZlibDecoder;
use pdf_common::cycle_guard::ObjGraphGuard;
use pdf_common::decompression_guard::BoundedWriter;
use pdf_common::error::PdfWasmError;

use crate::decrypt::{
    authenticate_security, authenticate_security_deferred, decrypt_bytes, SecurityContext,
};
use crate::ResolvedLimits;

pub type PdfObjId = (u32, u16);
pub type PdfDict = BTreeMap<String, PdfObject>;

#[derive(Debug, Clone)]
pub enum PdfObject {
    Null,
    Bool(bool),
    Int(i64),
    Real(f64),
    Name(String),
    Str(Vec<u8>),
    Array(Vec<PdfObject>),
    Dict(PdfDict),
    Stream { dict: PdfDict, data: Vec<u8> },
    Ref(u32, u16),
}

impl PdfObject {
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(v) => Some(*v),
            Self::Real(v) => Some(*v as i64),
            _ => None,
        }
    }

    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Real(v) => Some(*v),
            Self::Int(v) => Some(*v as f64),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(v) => Some(*v),
            _ => None,
        }
    }

    pub fn as_name(&self) -> Option<&str> {
        match self {
            Self::Name(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            Self::Str(b) => Some(b.as_slice()),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[PdfObject]> {
        match self {
            Self::Array(a) => Some(a.as_slice()),
            _ => None,
        }
    }

    pub fn as_dict(&self) -> Option<&PdfDict> {
        match self {
            Self::Dict(d) => Some(d),
            Self::Stream { dict, .. } => Some(dict),
            _ => None,
        }
    }

    pub fn as_ref(&self) -> Option<PdfObjId> {
        match self {
            Self::Ref(o, g) => Some((*o, *g)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PdfBox {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Default for PdfBox {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            width: 612.0,
            height: 792.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ParsedPageRef {
    pub obj_id: PdfObjId,
    pub media_box: PdfBox,
    pub crop_box: PdfBox,
    pub bleed_box: Option<PdfBox>,
    pub trim_box: Option<PdfBox>,
    pub art_box: Option<PdfBox>,
    pub rotation: u16,
    pub contents: Vec<(PdfObjId, PdfDict, Vec<u8>)>,
    pub image_xobject_names: BTreeSet<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum XrefFormat {
    Table,
    Stream,
    None,
}

#[derive(Debug, Clone)]
pub struct PdfDocumentModel {
    pub version: String,
    pub objects: BTreeMap<PdfObjId, PdfObject>,
    pub trailer: PdfDict,
    pub repaired: bool,
    pub startxref_offset: Option<usize>,
    pub xref_format: XrefFormat,
    pub encrypt_obj_id: Option<PdfObjId>,
    pub pages: Vec<ParsedPageRef>,
    pub limits: ResolvedLimits,
    pub byte_length: usize,
}

impl PdfDocumentModel {
    pub fn resolve<'a>(&'a self, obj: &'a PdfObject) -> &'a PdfObject {
        let mut cur = obj;
        for _ in 0..16 {
            if let PdfObject::Ref(o, g) = cur {
                if let Some(next) = self.objects.get(&(*o, *g)) {
                    cur = next;
                    continue;
                }
            }
            break;
        }
        cur
    }

    pub fn get_obj(&self, id: PdfObjId) -> Option<&PdfObject> {
        self.objects.get(&id)
    }

    pub fn resolve_dict<'a>(&'a self, obj: &'a PdfObject) -> Option<&'a PdfDict> {
        self.resolve(obj).as_dict()
    }
}

fn is_ws(b: u8) -> bool {
    matches!(b, 0 | 9 | 10 | 12 | 13 | 32)
}

fn is_delim(b: u8) -> bool {
    matches!(b, b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%')
}

pub struct Lexer<'a> {
    pub data: &'a [u8],
    pub pos: usize,
}

impl<'a> Lexer<'a> {
    pub fn new(data: &'a [u8], pos: usize) -> Self {
        Self { data, pos }
    }

    pub fn skip_ws_and_comments(&mut self) {
        while self.pos < self.data.len() {
            let b = self.data[self.pos];
            if is_ws(b) {
                self.pos += 1;
            } else if b == b'%' {
                while self.pos < self.data.len()
                    && self.data[self.pos] != b'\n'
                    && self.data[self.pos] != b'\r'
                {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    fn read_token_bytes(&mut self) -> &'a [u8] {
        let start = self.pos;
        while self.pos < self.data.len() {
            let b = self.data[self.pos];
            if is_ws(b) || is_delim(b) {
                break;
            }
            self.pos += 1;
        }
        &self.data[start..self.pos]
    }

    pub fn peek_byte(&mut self) -> Option<u8> {
        self.skip_ws_and_comments();
        self.data.get(self.pos).copied()
    }

    pub fn parse_object(&mut self, depth: usize) -> Option<PdfObject> {
        if depth > 128 {
            return None;
        }
        self.skip_ws_and_comments();
        let b = *self.data.get(self.pos)?;
        match b {
            b'(' => Some(PdfObject::Str(self.parse_literal_string())),
            b'<' => {
                if self.data.get(self.pos + 1) == Some(&b'<') {
                    self.pos += 2;
                    let dict = self.parse_dict(depth + 1)?;
                    let saved = self.pos;
                    self.skip_ws_and_comments();
                    if self.data[self.pos..].starts_with(b"stream")
                        && self
                            .data
                            .get(self.pos + 6)
                            .is_some_and(|c| *c == b'\r' || *c == b'\n')
                    {
                        self.pos += 6;
                        if self.data.get(self.pos) == Some(&b'\r') {
                            self.pos += 1;
                        }
                        if self.data.get(self.pos) == Some(&b'\n') {
                            self.pos += 1;
                        }
                        let decl_len = dict
                            .get("Length")
                            .and_then(PdfObject::as_i64)
                            .and_then(|v| usize::try_from(v).ok());
                        let stream_bytes = if let Some(len) = decl_len {
                            let end = self.pos.saturating_add(len).min(self.data.len());
                            let slice = self.data[self.pos..end].to_vec();
                            self.pos = end;
                            slice
                        } else {
                            let end = find_subslice(&self.data[self.pos..], b"endstream")
                                .map(|rel| self.pos + rel)
                                .unwrap_or(self.data.len());
                            let mut end_trim = end;
                            if end_trim > self.pos && self.data[end_trim - 1] == b'\n' {
                                end_trim -= 1;
                            }
                            if end_trim > self.pos && self.data[end_trim - 1] == b'\r' {
                                end_trim -= 1;
                            }
                            let slice = self.data[self.pos..end_trim].to_vec();
                            self.pos = end;
                            slice
                        };
                        Some(PdfObject::Stream {
                            dict,
                            data: stream_bytes,
                        })
                    } else {
                        self.pos = saved;
                        Some(PdfObject::Dict(dict))
                    }
                } else {
                    Some(PdfObject::Str(self.parse_hex_string()))
                }
            }
            b'[' => {
                self.pos += 1;
                let mut items = Vec::new();
                loop {
                    self.skip_ws_and_comments();
                    if self.pos >= self.data.len() {
                        break;
                    }
                    if self.data[self.pos] == b']' {
                        self.pos += 1;
                        break;
                    }
                    if let Some(obj) = self.parse_object(depth + 1) {
                        items.push(obj);
                    } else {
                        break;
                    }
                }
                // Collapse `N G R` inside arrays
                let collapsed = collapse_refs(items);
                Some(PdfObject::Array(collapsed))
            }
            b'/' => {
                self.pos += 1;
                let raw = self.read_token_bytes();
                Some(PdfObject::Name(decode_name(raw)))
            }
            _ => {
                let tok = self.read_token_bytes();
                if tok.is_empty() {
                    return None;
                }
                match tok {
                    b"null" => Some(PdfObject::Null),
                    b"true" => Some(PdfObject::Bool(true)),
                    b"false" => Some(PdfObject::Bool(false)),
                    _ => {
                        let s = core::str::from_utf8(tok).ok()?;
                        if let Ok(i) = s.parse::<i64>() {
                            Some(PdfObject::Int(i))
                        } else if let Ok(f) = s.parse::<f64>() {
                            Some(PdfObject::Real(f))
                        } else {
                            Some(PdfObject::Name(s.to_string()))
                        }
                    }
                }
            }
        }
    }

    fn parse_dict(&mut self, depth: usize) -> Option<PdfDict> {
        let mut raw_tokens = Vec::new();
        loop {
            self.skip_ws_and_comments();
            if self.pos + 1 < self.data.len()
                && self.data[self.pos] == b'>'
                && self.data[self.pos + 1] == b'>'
            {
                self.pos += 2;
                break;
            }
            if self.pos >= self.data.len() {
                break;
            }
            if let Some(obj) = self.parse_object(depth + 1) {
                raw_tokens.push(obj);
            } else {
                break;
            }
        }
        let items = collapse_refs(raw_tokens);
        let mut dict = BTreeMap::new();
        let mut i = 0usize;
        while i + 1 < items.len() {
            if let PdfObject::Name(ref k) = items[i] {
                dict.insert(k.clone(), items[i + 1].clone());
                i += 2;
            } else {
                i += 1;
            }
        }
        Some(dict)
    }

    fn parse_literal_string(&mut self) -> Vec<u8> {
        self.pos += 1; // skip '('
        let mut out = Vec::new();
        let mut paren_depth = 1usize;
        while self.pos < self.data.len() {
            let b = self.data[self.pos];
            self.pos += 1;
            match b {
                b'(' => {
                    paren_depth += 1;
                    out.push(b'(');
                }
                b')' => {
                    paren_depth -= 1;
                    if paren_depth == 0 {
                        break;
                    }
                    out.push(b')');
                }
                b'\\' => {
                    let Some(&esc) = self.data.get(self.pos) else {
                        break;
                    };
                    self.pos += 1;
                    match esc {
                        b'n' => out.push(b'\n'),
                        b'r' => out.push(b'\r'),
                        b't' => out.push(b'\t'),
                        b'b' => out.push(0x08),
                        b'f' => out.push(0x0C),
                        b'(' => out.push(b'('),
                        b')' => out.push(b')'),
                        b'\\' => out.push(b'\\'),
                        b'\r' => {
                            if self.data.get(self.pos) == Some(&b'\n') {
                                self.pos += 1;
                            }
                        }
                        b'\n' => {}
                        b'0'..=b'7' => {
                            let mut val = esc - b'0';
                            for _ in 0..2 {
                                if let Some(&d) = self.data.get(self.pos) {
                                    if (b'0'..=b'7').contains(&d) {
                                        val = val.wrapping_mul(8).wrapping_add(d - b'0');
                                        self.pos += 1;
                                    } else {
                                        break;
                                    }
                                }
                            }
                            out.push(val);
                        }
                        other => out.push(other),
                    }
                }
                other => out.push(other),
            }
        }
        out
    }

    fn parse_hex_string(&mut self) -> Vec<u8> {
        self.pos += 1; // skip '<'
        let mut hex = Vec::new();
        while self.pos < self.data.len() {
            let b = self.data[self.pos];
            self.pos += 1;
            if b == b'>' {
                break;
            }
            if !is_ws(b) {
                hex.push(b);
            }
        }
        if hex.len() % 2 == 1 {
            hex.push(b'0');
        }
        let mut out = Vec::with_capacity(hex.len() / 2);
        for pair in hex.as_chunks::<2>().0 {
            let hi = hex_nibble(pair[0]).unwrap_or(0);
            let lo = hex_nibble(pair[1]).unwrap_or(0);
            out.push((hi << 4) | lo);
        }
        out
    }
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn decode_name(raw: &[u8]) -> String {
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'#' && i + 2 < raw.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(raw[i + 1]), hex_nibble(raw[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(raw[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn collapse_refs(items: Vec<PdfObject>) -> Vec<PdfObject> {
    let mut out = Vec::with_capacity(items.len());
    let mut i = 0usize;
    while i < items.len() {
        if i + 2 < items.len() {
            if let (PdfObject::Int(o), PdfObject::Int(g), PdfObject::Name(r)) =
                (&items[i], &items[i + 1], &items[i + 2])
            {
                if r == "R" && *o >= 0 && *g >= 0 {
                    out.push(PdfObject::Ref(*o as u32, *g as u16));
                    i += 3;
                    continue;
                }
            }
        }
        out.push(items[i].clone());
        i += 1;
    }
    out
}

pub fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

fn rfind_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

pub fn decode_pdf_text_string(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let mut units = Vec::with_capacity((bytes.len() - 2) / 2);
        for pair in bytes[2..].as_chunks::<2>().0 {
            units.push(u16::from_be_bytes([pair[0], pair[1]]));
        }
        return String::from_utf16_lossy(&units);
    }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        let ch = match b {
            0x80 => '\u{2022}',
            0x81 => '\u{2020}',
            0x82 => '\u{2021}',
            0x83 => '\u{2026}',
            0x84 => '\u{2014}',
            0x85 => '\u{2013}',
            0x86 => '\u{0192}',
            0x87 => '\u{2044}',
            0x88 => '\u{2039}',
            0x89 => '\u{203A}',
            0x8A => '\u{2212}',
            0x8B => '\u{2030}',
            0x8C => '\u{201E}',
            0x8D => '\u{201C}',
            0x8E => '\u{201D}',
            0x8F => '\u{2018}',
            0x90 => '\u{2019}',
            0x91 => '\u{201A}',
            0x92 => '\u{2122}',
            0x93 => '\u{FB01}',
            0x94 => '\u{FB02}',
            0x95 => '\u{0141}',
            0x96 => '\u{0152}',
            0x97 => '\u{0160}',
            0x98 => '\u{0178}',
            0x99 => '\u{017D}',
            0x9A => '\u{0131}',
            0x9B => '\u{0142}',
            0x9C => '\u{0153}',
            0x9D => '\u{0161}',
            0x9E => '\u{017E}',
            0xA0 => '\u{20AC}',
            other => char::from(other),
        };
        out.push(ch);
    }
    out
}

pub fn decode_stream_bounded(
    dict: &PdfDict,
    raw: &[u8],
    obj_id: PdfObjId,
    sec: &SecurityContext,
    is_encrypt_or_xref: bool,
    limits: &ResolvedLimits,
    total_decompressed: &mut usize,
) -> Result<Vec<u8>, PdfWasmError> {
    let mut data = if sec.is_encrypted && !is_encrypt_or_xref {
        decrypt_bytes(sec, obj_id.0, obj_id.1, raw)
    } else {
        raw.to_vec()
    };

    let mut filters = Vec::new();
    if let Some(f) = dict.get("Filter") {
        match f {
            PdfObject::Name(n) => filters.push(n.clone()),
            PdfObject::Array(arr) => {
                for item in arr {
                    if let Some(n) = item.as_name() {
                        filters.push(n.to_string());
                    }
                }
            }
            _ => {}
        }
    }

    for filter in filters {
        let mut writer = BoundedWriter::new(
            limits.max_stream_bytes,
            limits.max_total_decompressed_bytes,
            total_decompressed,
        );
        match filter.as_str() {
            "FlateDecode" | "Fl" => {
                let mut dec = ZlibDecoder::new(data.as_slice());
                let mut buf = [0u8; 8192];
                loop {
                    match dec.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => writer.push_bytes(&buf[..n])?,
                        Err(_) => break,
                    }
                }
                data = writer.out;
                if let Some(parms) = dict.get("DecodeParms").and_then(PdfObject::as_dict) {
                    let predictor = parms.get("Predictor").and_then(PdfObject::as_i64).unwrap_or(1);
                    if predictor >= 10 {
                        let cols = parms
                            .get("Columns")
                            .and_then(PdfObject::as_i64)
                            .and_then(|v| usize::try_from(v).ok())
                            .unwrap_or(1)
                            .max(1);
                        let colors = parms
                            .get("Colors")
                            .and_then(PdfObject::as_i64)
                            .and_then(|v| usize::try_from(v).ok())
                            .unwrap_or(1)
                            .clamp(1, 64);
                        let bpc = parms
                            .get("BitsPerComponent")
                            .and_then(PdfObject::as_i64)
                            .and_then(|v| usize::try_from(v).ok())
                            .unwrap_or(8)
                            .clamp(1, 16);
                        data = apply_png_predictor(&data, cols, colors, bpc, limits.max_total_decompressed_bytes)?;
                    }
                }
            }
            "ASCIIHexDecode" | "AHx" => {
                let mut hex = Vec::new();
                for &b in &data {
                    if b == b'>' {
                        break;
                    }
                    if !is_ws(b) {
                        hex.push(b);
                    }
                }
                if hex.len() % 2 == 1 {
                    hex.push(b'0');
                }
                for pair in hex.as_chunks::<2>().0 {
                    let byte = (hex_nibble(pair[0]).unwrap_or(0) << 4)
                        | hex_nibble(pair[1]).unwrap_or(0);
                    writer.push_bytes(&[byte])?;
                }
                data = writer.out;
            }
            "ASCII85Decode" | "A85" => {
                decode_ascii85(&data, &mut writer)?;
                data = writer.out;
            }
            "RunLengthDecode" | "RL" => {
                decode_run_length(&data, &mut writer)?;
                data = writer.out;
            }
            _ => {}
        }
    }

    Ok(data)
}

fn apply_png_predictor(
    data: &[u8],
    cols: usize,
    colors: usize,
    bpc: usize,
    max_bytes: usize,
) -> Result<Vec<u8>, PdfWasmError> {
    let bits_per_pixel = colors
        .checked_mul(bpc)
        .ok_or_else(|| PdfWasmError::decompression_bomb(usize::MAX, max_bytes))?;
    let bpp = bits_per_pixel.div_ceil(8).max(1);
    let total_bits = cols
        .checked_mul(bits_per_pixel)
        .ok_or_else(|| PdfWasmError::decompression_bomb(usize::MAX, max_bytes))?;
    let row_bytes = total_bits.div_ceil(8);
    let stride = row_bytes
        .checked_add(1)
        .ok_or_else(|| PdfWasmError::decompression_bomb(usize::MAX, max_bytes))?;
    if stride <= 1 || data.len() < stride {
        return Ok(data.to_vec());
    }
    let mut out = Vec::with_capacity(data.len());
    let mut prev_row = vec![0u8; row_bytes];
    for chunk in data.chunks(stride) {
        if chunk.len() != stride {
            break;
        }
        let filter = chunk[0];
        let src = &chunk[1..];
        let mut row = vec![0u8; row_bytes];
        for i in 0..row_bytes {
            let left = if i >= bpp { row[i - bpp] } else { 0 };
            let up = prev_row[i];
            let up_left = if i >= bpp { prev_row[i - bpp] } else { 0 };
            row[i] = match filter {
                0 => src[i],
                1 => src[i].wrapping_add(left),
                2 => src[i].wrapping_add(up),
                3 => src[i].wrapping_add(((u16::from(left) + u16::from(up)) / 2) as u8),
                4 => src[i].wrapping_add(paeth(left, up, up_left)),
                _ => src[i],
            };
        }
        out.extend_from_slice(&row);
        prev_row = row;
    }
    Ok(out)
}

fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i32::from(a) + i32::from(b) - i32::from(c);
    let pa = (p - i32::from(a)).abs();
    let pb = (p - i32::from(b)).abs();
    let pc = (p - i32::from(c)).abs();
    if pa <= pb && pa <= pc {
        a
    } else if pb <= pc {
        b
    } else {
        c
    }
}

fn decode_ascii85(data: &[u8], writer: &mut BoundedWriter<'_>) -> Result<(), PdfWasmError> {
    let mut group = [0u32; 5];
    let mut count = 0usize;
    let mut i = 0usize;
    while i < data.len() {
        let b = data[i];
        i += 1;
        if is_ws(b) {
            continue;
        }
        if b == b'~' {
            break;
        }
        if b == b'z' && count == 0 {
            writer.push_bytes(&[0, 0, 0, 0])?;
            continue;
        }
        if !(b'!'..=b'u').contains(&b) {
            continue;
        }
        group[count] = u32::from(b - b'!');
        count += 1;
        if count == 5 {
            let val = group.iter().fold(0u32, |acc, &d| acc.wrapping_mul(85).wrapping_add(d));
            writer.push_bytes(&val.to_be_bytes())?;
            count = 0;
        }
    }
    if count >= 2 {
        for slot in &mut group[count..5] {
            *slot = 84;
        }
        let val = group.iter().fold(0u32, |acc, &d| acc.wrapping_mul(85).wrapping_add(d));
        let bytes = val.to_be_bytes();
        writer.push_bytes(&bytes[..count - 1])?;
    }
    Ok(())
}

fn decode_run_length(data: &[u8], writer: &mut BoundedWriter<'_>) -> Result<(), PdfWasmError> {
    let mut i = 0usize;
    while i < data.len() {
        let len = data[i];
        i += 1;
        if len == 128 {
            break;
        }
        if len < 128 {
            let count = usize::from(len) + 1;
            let end = i.saturating_add(count).min(data.len());
            writer.push_bytes(&data[i..end])?;
            i = end;
        } else if i < data.len() {
            let count = 257 - usize::from(len);
            let val = data[i];
            i += 1;
            let chunk = vec![val; count];
            writer.push_bytes(&chunk)?;
        }
    }
    Ok(())
}

fn parse_indirect_object_at(data: &[u8], offset: usize) -> Option<(PdfObjId, PdfObject)> {
    let mut lex = Lexer::new(data, offset);
    let obj_num = lex.parse_object(0)?.as_i64()?;
    let gen_num = lex.parse_object(0)?.as_i64()?;
    let kw = lex.parse_object(0)?;
    if kw.as_name() != Some("obj") {
        return None;
    }
    let val = lex.parse_object(0)?;
    Some(((obj_num as u32, gen_num as u16), val))
}

type XrefParseOutput = (
    BTreeMap<PdfObjId, usize>,
    PdfDict,
    BTreeMap<PdfObjId, PdfObject>,
    usize,
    XrefFormat,
);

fn parse_xref_and_trailer(
    bytes: &[u8],
    limits: &ResolvedLimits,
    total_decompressed: &mut usize,
) -> Option<XrefParseOutput> {
    let tail_start = bytes.len().saturating_sub(2048);
    let sx_rel = rfind_subslice(&bytes[tail_start..], b"startxref")?;
    let mut lex = Lexer::new(bytes, tail_start + sx_rel + 9);
    let xref_offset = usize::try_from(lex.parse_object(0)?.as_i64()?).ok()?;

    let mut offsets: BTreeMap<PdfObjId, usize> = BTreeMap::new();
    let mut extra_objects: BTreeMap<PdfObjId, PdfObject> = BTreeMap::new();
    let mut root_trailer: Option<PdfDict> = None;
    let mut root_format = XrefFormat::None;
    let mut visited_offsets = BTreeSet::new();
    let mut cur_offset = Some(xref_offset);

    while let Some(off) = cur_offset {
        if off >= bytes.len() || !visited_offsets.insert(off) {
            break;
        }
        let mut l = Lexer::new(bytes, off);
        l.skip_ws_and_comments();
        if bytes[l.pos..].starts_with(b"xref") {
            if root_format == XrefFormat::None {
                root_format = XrefFormat::Table;
            }
            l.pos += 4;
            loop {
                l.skip_ws_and_comments();
                if bytes[l.pos..].starts_with(b"trailer") {
                    l.pos += 7;
                    if let Some(PdfObject::Dict(t)) = l.parse_object(0) {
                        if root_trailer.is_none() {
                            root_trailer = Some(t.clone());
                        }
                        cur_offset = t
                            .get("Prev")
                            .and_then(PdfObject::as_i64)
                            .and_then(|v| usize::try_from(v).ok());
                    } else {
                        cur_offset = None;
                    }
                    break;
                }
                let start_id = u32::try_from(l.parse_object(0)?.as_i64()?).ok()?;
                let count = u32::try_from(l.parse_object(0)?.as_i64()?).ok()?;
                for i in 0..count {
                    let obj_off = usize::try_from(l.parse_object(0)?.as_i64()?).ok()?;
                    let gen = u16::try_from(l.parse_object(0)?.as_i64()?).ok()?;
                    let kind = l.parse_object(0)?;
                    if kind.as_name() == Some("n") && obj_off > 0 {
                        if let Some(oid) = start_id.checked_add(i) {
                            offsets.entry((oid, gen)).or_insert(obj_off);
                        }
                    }
                }
            }
        } else if let Some((id, PdfObject::Stream { dict, data })) = parse_indirect_object_at(bytes, off)
        {
            if dict.get("Type").and_then(PdfObject::as_name) != Some("XRef") {
                return None;
            }
            if root_format == XrefFormat::None {
                root_format = XrefFormat::Stream;
            }
            if root_trailer.is_none() {
                root_trailer = Some(dict.clone());
            }
            extra_objects.insert(id, PdfObject::Stream { dict: dict.clone(), data: data.clone() });
            let decoded = decode_stream_bounded(
                &dict,
                &data,
                id,
                &SecurityContext::default(),
                true,
                limits,
                total_decompressed,
            )
            .ok()?;
            let w_arr = dict.get("W").and_then(PdfObject::as_array)?;
            if w_arr.len() < 3 {
                return None;
            }
            let w0 = usize::try_from(w_arr[0].as_i64()?).ok()?;
            let w1 = usize::try_from(w_arr[1].as_i64()?).ok()?;
            let w2 = usize::try_from(w_arr[2].as_i64()?).ok()?;
            let entry_len = w0.checked_add(w1)?.checked_add(w2)?;
            if entry_len == 0 {
                return None;
            }
            let size = dict
                .get("Size")
                .and_then(PdfObject::as_i64)
                .and_then(|v| u32::try_from(v).ok())
                .unwrap_or(0);
            let mut ranges = Vec::new();
            if let Some(idx_arr) = dict.get("Index").and_then(PdfObject::as_array) {
                for pair in idx_arr.as_chunks::<2>().0 {
                    if let (Some(Ok(s)), Some(Ok(c))) = (
                        pair[0].as_i64().map(u32::try_from),
                        pair[1].as_i64().map(u32::try_from),
                    ) {
                        ranges.push((s, c));
                    }
                }
            } else {
                ranges.push((0, size));
            }
            let mut cursor = 0usize;
            for (start_id, count) in ranges {
                for i in 0..count {
                    let Some(end) = cursor.checked_add(entry_len) else {
                        break;
                    };
                    if end > decoded.len() {
                        break;
                    }
                    let slice = &decoded[cursor..end];
                    cursor = end;
                    let ftype = if w0 == 0 {
                        1
                    } else {
                        read_be_uint(&slice[..w0])
                    };
                    let f1 = read_be_uint(&slice[w0..w0 + w1]);
                    let f2 = read_be_uint(&slice[w0 + w1..entry_len]);
                    if ftype == 1 && f1 > 0 {
                        if let Some(obj_id) = start_id.checked_add(i) {
                            offsets.entry((obj_id, f2 as u16)).or_insert(f1 as usize);
                        }
                    }
                }
            }
            cur_offset = dict
                .get("Prev")
                .and_then(PdfObject::as_i64)
                .and_then(|v| usize::try_from(v).ok());
        } else {
            return None;
        }
    }

    let trailer = root_trailer?;
    Some((offsets, trailer, extra_objects, xref_offset, root_format))
}

fn read_be_uint(bytes: &[u8]) -> u64 {
    let mut v = 0u64;
    for &b in bytes {
        v = (v << 8) | u64::from(b);
    }
    v
}

fn linear_object_recovery(bytes: &[u8]) -> Option<(BTreeMap<PdfObjId, PdfObject>, PdfDict)> {
    let mut objects = BTreeMap::new();
    let mut pos = 0usize;
    while pos < bytes.len() {
        let Some(rel) = find_subslice(&bytes[pos..], b"obj") else {
            break;
        };
        let obj_kw_pos = pos + rel;
        let line_start = bytes[..obj_kw_pos]
            .iter()
            .rposition(|&b| b == b'\n' || b == b'\r' || b == b'%' || b == b'>' || b == b']')
            .map(|p| p + 1)
            .unwrap_or(0);
        if let Some((id, obj)) = parse_indirect_object_at(bytes, line_start) {
            objects.insert(id, obj);
        }
        pos = obj_kw_pos + 3;
    }

    let mut root_id = None;
    let mut info_id = None;
    let mut encrypt_id = None;
    for (&id, obj) in &objects {
        if let Some(d) = obj.as_dict() {
            if d.get("Type").and_then(PdfObject::as_name) == Some("Catalog") {
                root_id = Some(id);
            }
            if d.contains_key("Title") || d.contains_key("Author") || d.contains_key("Producer") {
                info_id = Some(id);
            }
            if d.contains_key("V") && d.contains_key("O") && d.contains_key("U") {
                encrypt_id = Some(id);
            }
        }
    }
    let root = root_id?;
    let mut trailer = BTreeMap::new();
    trailer.insert("Root".to_string(), PdfObject::Ref(root.0, root.1));
    if let Some(i) = info_id {
        trailer.insert("Info".to_string(), PdfObject::Ref(i.0, i.1));
    }
    if let Some(e) = encrypt_id {
        trailer.insert("Encrypt".to_string(), PdfObject::Ref(e.0, e.1));
    }
    Some((objects, trailer))
}

fn decrypt_object_strings(obj: &mut PdfObject, id: PdfObjId, sec: &SecurityContext) {
    if !sec.is_encrypted {
        return;
    }
    match obj {
        PdfObject::Str(bytes) => {
            *bytes = decrypt_bytes(sec, id.0, id.1, bytes);
        }
        PdfObject::Array(arr) => {
            for item in arr {
                decrypt_object_strings(item, id, sec);
            }
        }
        PdfObject::Dict(dict) | PdfObject::Stream { dict, .. } => {
            for val in dict.values_mut() {
                decrypt_object_strings(val, id, sec);
            }
        }
        _ => {}
    }
}

pub fn parse_pdf_document(
    bytes: &[u8],
    password: Option<&str>,
    limits: &ResolvedLimits,
) -> Result<(PdfDocumentModel, SecurityContext), PdfWasmError> {
    parse_pdf_document_with_opts(bytes, password, false, limits)
}

pub fn parse_pdf_document_with_opts(
    bytes: &[u8],
    password: Option<&str>,
    allow_encrypted_inspect: bool,
    limits: &ResolvedLimits,
) -> Result<(PdfDocumentModel, SecurityContext), PdfWasmError> {
    if bytes.len() < 8 {
        return Err(PdfWasmError::empty_or_truncated(bytes.len()));
    }
    if bytes.len() > limits.max_input_bytes {
        return Err(PdfWasmError::input_too_large(
            bytes.len() as u64,
            limits.max_input_bytes as u64,
        ));
    }
    let header_slice = &bytes[..bytes.len().min(1024)];
    let hdr_pos = find_subslice(header_slice, b"%PDF-1.")
        .or_else(|| find_subslice(header_slice, b"%PDF-2."))
        .ok_or_else(PdfWasmError::invalid_header)?;
    let ver_end = (hdr_pos + 8).min(header_slice.len());
    let version = String::from_utf8_lossy(&header_slice[hdr_pos + 5..ver_end])
        .trim()
        .to_string();

    let mut total_decompressed = 0usize;
    let mut repaired = false;
    let mut startxref_offset = None;
    let mut xref_format = XrefFormat::None;
    let (mut objects, trailer) =
        if let Some((offsets, trailer, mut extra, sx_off, xf_fmt)) =
            parse_xref_and_trailer(bytes, limits, &mut total_decompressed)
        {
            startxref_offset = Some(sx_off);
            xref_format = xf_fmt;
            let mut objs = BTreeMap::new();
            for (id, off) in offsets {
                if let Some((parsed_id, obj)) = parse_indirect_object_at(bytes, off) {
                    objs.insert(parsed_id, obj);
                } else {
                    let _ = id;
                }
            }
            objs.append(&mut extra);
            (objs, trailer)
        } else {
            let (objs, trailer) = linear_object_recovery(bytes).ok_or_else(PdfWasmError::corrupt_xref)?;
            repaired = true;
            (objs, trailer)
        };

    // Extract ObjStm objects (when not encrypted, or after decryption)
    let encrypt_obj_id = trailer.get("Encrypt").and_then(PdfObject::as_ref);
    let security = if let Some(enc_id) = encrypt_obj_id {
        let enc_dict = objects
            .get(&enc_id)
            .and_then(PdfObject::as_dict)
            .cloned()
            .ok_or_else(PdfWasmError::corrupt_xref)?;
        let id0 = trailer
            .get("ID")
            .and_then(PdfObject::as_array)
            .and_then(|a| a.first())
            .and_then(PdfObject::as_bytes)
            .unwrap_or(&[]);
        match authenticate_security(&enc_dict, id0, password, &version) {
            Ok(sec) => sec,
            Err(err)
                if allow_encrypted_inspect
                    && password.is_none()
                    && err.code == "PDF2001_PASSWORD_REQUIRED" =>
            {
                authenticate_security_deferred(&enc_dict)
            }
            Err(err) => return Err(err),
        }
    } else {
        SecurityContext::default()
    };

    if security.is_encrypted && security.is_authenticated() {
        let obj_ids: Vec<PdfObjId> = objects.keys().copied().collect();
        for id in obj_ids {
            if Some(id) == encrypt_obj_id {
                continue;
            }
            if let Some(obj) = objects.get_mut(&id) {
                decrypt_object_strings(obj, id, &security);
            }
        }
    }

    // Expand /ObjStm streams
    let obj_stm_ids: Vec<PdfObjId> = objects
        .iter()
        .filter_map(|(&id, o)| {
            if o.as_dict().and_then(|d| d.get("Type")).and_then(PdfObject::as_name) == Some("ObjStm") {
                Some(id)
            } else {
                None
            }
        })
        .collect();
    for stm_id in obj_stm_ids {
        if let Some(PdfObject::Stream { dict, data }) = objects.get(&stm_id).cloned() {
            let decoded = decode_stream_bounded(
                &dict,
                &data,
                stm_id,
                &security,
                false,
                limits,
                &mut total_decompressed,
            )?;
            let n_raw = dict
                .get("N")
                .and_then(PdfObject::as_i64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(0);
            let first = dict
                .get("First")
                .and_then(PdfObject::as_i64)
                .and_then(|v| usize::try_from(v).ok())
                .unwrap_or(0);
            let hdr_len = first.min(decoded.len());
            let n = n_raw.min(hdr_len / 2);
            let mut hdr_lex = Lexer::new(&decoded[..hdr_len], 0);
            let mut pairs = Vec::with_capacity(n);
            for _ in 0..n {
                let Some(onum) = hdr_lex.parse_object(0).and_then(|o| o.as_i64()) else {
                    break;
                };
                let Some(off) = hdr_lex.parse_object(0).and_then(|o| o.as_i64()) else {
                    break;
                };
                if let (Ok(onum_u32), Ok(off_usize)) =
                    (u32::try_from(onum), usize::try_from(off))
                {
                    if let Some(abs_off) = first.checked_add(off_usize) {
                        pairs.push((onum_u32, abs_off));
                    }
                }
            }
            for (onum, abs_off) in pairs {
                if abs_off < decoded.len() {
                    let mut val_lex = Lexer::new(&decoded, abs_off);
                    if let Some(val) = val_lex.parse_object(0) {
                        objects.entry((onum, 0)).or_insert(val);
                    }
                }
            }
        }
    }

    let mut model = PdfDocumentModel {
        version,
        objects,
        trailer,
        repaired,
        startxref_offset,
        xref_format,
        encrypt_obj_id,
        pages: Vec::new(),
        limits: *limits,
        byte_length: bytes.len(),
    };

    let pages = collect_pages(&model)?;
    if repaired && pages.is_empty() {
        return Err(PdfWasmError::corrupt_xref());
    }
    model.pages = pages;

    Ok((model, security))
}

fn parse_box(arr: Option<&[PdfObject]>) -> Option<PdfBox> {
    let a = arr?;
    if a.len() < 4 {
        return None;
    }
    let x0 = a[0].as_f64()?;
    let y0 = a[1].as_f64()?;
    let x1 = a[2].as_f64()?;
    let y1 = a[3].as_f64()?;
    Some(PdfBox {
        x: x0.min(x1),
        y: y0.min(y1),
        width: (x1 - x0).abs(),
        height: (y1 - y0).abs(),
    })
}

fn collect_pages(model: &PdfDocumentModel) -> Result<Vec<ParsedPageRef>, PdfWasmError> {
    let root_ref = model
        .trailer
        .get("Root")
        .and_then(PdfObject::as_ref)
        .ok_or_else(PdfWasmError::corrupt_xref)?;
    let root_dict = model
        .get_obj(root_ref)
        .and_then(|o| model.resolve_dict(o))
        .ok_or_else(PdfWasmError::corrupt_xref)?;
    let pages_ref = root_dict
        .get("Pages")
        .and_then(PdfObject::as_ref)
        .ok_or_else(PdfWasmError::corrupt_xref)?;

    let mut guard = ObjGraphGuard::new(model.limits.max_object_depth);
    let mut out = Vec::new();
    walk_pages(
        model,
        pages_ref,
        0,
        PdfBox::default(),
        None,
        0,
        &mut guard,
        &mut out,
    )?;
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn walk_pages(
    model: &PdfDocumentModel,
    node_id: PdfObjId,
    depth: usize,
    inherited_media: PdfBox,
    inherited_crop: Option<PdfBox>,
    inherited_rot: u16,
    guard: &mut ObjGraphGuard,
    out: &mut Vec<ParsedPageRef>,
) -> Result<(), PdfWasmError> {
    guard.enter(node_id.0, node_id.1, depth)?;
    let dict = model
        .get_obj(node_id)
        .and_then(|o| model.resolve_dict(o))
        .ok_or_else(PdfWasmError::corrupt_xref)?;

    let media_box = parse_box(dict.get("MediaBox").and_then(|o| model.resolve(o).as_array()))
        .unwrap_or(inherited_media);
    let crop_box = parse_box(dict.get("CropBox").and_then(|o| model.resolve(o).as_array()))
        .or(inherited_crop);
    let bleed_box = parse_box(dict.get("BleedBox").and_then(|o| model.resolve(o).as_array()));
    let trim_box = parse_box(dict.get("TrimBox").and_then(|o| model.resolve(o).as_array()));
    let art_box = parse_box(dict.get("ArtBox").and_then(|o| model.resolve(o).as_array()));
    let rotation = dict
        .get("Rotate")
        .and_then(|o| model.resolve(o).as_i64())
        .map(|r| ((r.rem_euclid(360) / 90) * 90) as u16)
        .unwrap_or(inherited_rot);

    if let Some(kids) = dict.get("Kids").and_then(|o| model.resolve(o).as_array()) {
        for kid in kids {
            if let Some(kid_id) = kid.as_ref() {
                walk_pages(
                    model,
                    kid_id,
                    depth + 1,
                    media_box,
                    crop_box,
                    rotation,
                    guard,
                    out,
                )?;
            }
        }
    } else {
        if out.len() >= model.limits.max_page_count {
            return Err(PdfWasmError::page_limit_exceeded(
                out.len() + 1,
                model.limits.max_page_count,
            ));
        }
        let mut contents = Vec::new();
        if let Some(c_obj) = dict.get("Contents") {
            let push_stream = |id: PdfObjId, obj: &PdfObject, dst: &mut Vec<(PdfObjId, PdfDict, Vec<u8>)>| {
                if let PdfObject::Stream { dict: sdict, data } = obj {
                    dst.push((id, sdict.clone(), data.clone()));
                }
            };
            match model.resolve(c_obj) {
                PdfObject::Stream { .. } => {
                    let cid = c_obj.as_ref().unwrap_or(node_id);
                    push_stream(cid, model.resolve(c_obj), &mut contents);
                }
                PdfObject::Array(arr) => {
                    for item in arr {
                        let cid = item.as_ref().unwrap_or(node_id);
                        push_stream(cid, model.resolve(item), &mut contents);
                    }
                }
                _ => {}
            }
        }
        let mut image_xobject_names = BTreeSet::new();
        if let Some(xobjs) = dict
            .get("Resources")
            .and_then(|o| model.resolve_dict(o))
            .and_then(|r| r.get("XObject"))
            .and_then(|o| model.resolve_dict(o))
        {
            for (name, val) in xobjs {
                if let Some(xdict) = model.resolve_dict(val) {
                    if xdict.get("Subtype").and_then(PdfObject::as_name) == Some("Image") {
                        image_xobject_names.insert(name.clone());
                    }
                }
            }
        }
        out.push(ParsedPageRef {
            obj_id: node_id,
            media_box,
            crop_box: crop_box.unwrap_or(media_box),
            bleed_box,
            trim_box,
            art_box,
            rotation,
            contents,
            image_xobject_names,
        });
    }
    Ok(())
}

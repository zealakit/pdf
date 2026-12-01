use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use flate2::write::ZlibEncoder;
use flate2::Compression;
use pdf_common::error::{PdfDomain, PdfWasmError};
use serde_json::json;
use ttf_parser::{Face, RawFace, Tag};

use crate::parser::{PdfObjId, PdfObject};

pub const EMBEDDED_FONT_BYTES: &[u8] = include_bytes!("../assets/latin-vi-sans.ttf");

pub struct SubsettedFontResult {
    pub font_obj_id: PdfObjId,
    pub char_to_gid: BTreeMap<char, u16>,
    pub units_per_em: f64,
    pub glyph_widths_1000: BTreeMap<u16, u16>,
}

pub fn resolve_font_bytes<'a>(
    custom_fonts: &'a BTreeMap<String, Vec<u8>>,
    font_name: &str,
) -> &'a [u8] {
    custom_fonts
        .get(font_name)
        .or_else(|| custom_fonts.get("default"))
        .map(Vec::as_slice)
        .unwrap_or(EMBEDDED_FONT_BYTES)
}

fn build_minimal_sfnt_subset(
    font_bytes: &[u8],
    used_gids: &[u16],
    face: &Face<'_>,
) -> Vec<u8> {
    let Ok(raw) = RawFace::parse(font_bytes, 0) else {
        return font_bytes.to_vec();
    };
    let mut kept_tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    for tag_bytes in [b"head", b"hhea", b"maxp", b"OS/2", b"name", b"post", b"hmtx"] {
        if let Some(tbl) = raw.table(Tag::from_bytes(tag_bytes)) {
            kept_tables.push((*tag_bytes, tbl.to_vec()));
        }
    }
    if let Some(glyf_tbl) = raw.table(Tag::from_bytes(b"glyf")) {
        let _ = face;
        let _ = used_gids;
        kept_tables.push((*b"glyf", glyf_tbl.to_vec()));
        if let Some(loca_tbl) = raw.table(Tag::from_bytes(b"loca")) {
            kept_tables.push((*b"loca", loca_tbl.to_vec()));
        }
    }
    if kept_tables.is_empty() {
        return font_bytes.to_vec();
    }
    let num_tables = kept_tables.len() as u16;
    let mut hdr = vec![0u8; 12 + kept_tables.len() * 16];
    hdr[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    hdr[4..6].copy_from_slice(&num_tables.to_be_bytes());

    let mut out = hdr;
    let mut offset = out.len();
    for (idx, (tag, data)) in kept_tables.iter().enumerate() {
        let rec = 12 + idx * 16;
        out[rec..rec + 4].copy_from_slice(tag);
        out[rec + 8..rec + 12].copy_from_slice(&(offset as u32).to_be_bytes());
        out[rec + 12..rec + 16].copy_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(data);
        let pad = (4 - (data.len() % 4)) % 4;
        out.resize(out.len() + pad, 0);
        offset += data.len() + pad;
    }
    out
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfTextMetricsResult {
    pub width_pt: f64,
    pub height_pt: f64,
    pub ascent_pt: f64,
    pub descent_pt: f64,
}

pub fn measure_text_metrics(
    text: &str,
    font_bytes: Option<&[u8]>,
    font_size_pt: f64,
) -> Result<PdfTextMetricsResult, PdfWasmError> {
    let raw = font_bytes.unwrap_or(EMBEDDED_FONT_BYTES);
    let face = Face::parse(raw, 0).map_err(|e| {
        PdfWasmError::new(
            "PDF5003_FONT_LOAD_FAILED",
            PdfDomain::Extract,
            true,
            format!("Failed to parse font for measurement: {e}"),
            json!({}),
        )
    })?;
    let upem = f64::from(face.units_per_em()).max(1.0);
    let scale = font_size_pt.max(0.1) / upem;
    let mut total_adv: f64 = 0.0;
    for ch in text.chars() {
        if ch == '\n' || ch == '\r' {
            continue;
        }
        let adv = face
            .glyph_index(ch)
            .and_then(|gid| face.glyph_hor_advance(gid))
            .unwrap_or(500);
        total_adv += f64::from(adv) * scale;
    }
    let ascent_pt = f64::from(face.ascender()) * scale;
    let descent_pt = f64::from(face.descender()) * scale;
    Ok(PdfTextMetricsResult {
        width_pt: total_adv,
        height_pt: (ascent_pt - descent_pt).abs().max(font_size_pt),
        ascent_pt,
        descent_pt,
    })
}

pub fn check_glyph_coverage_and_subset(
    font_bytes: &[u8],
    font_name: &str,
    chars: &BTreeSet<char>,
    objects: &mut BTreeMap<PdfObjId, PdfObject>,
    next_id: &mut u32,
) -> Result<SubsettedFontResult, PdfWasmError> {
    check_glyph_coverage_and_subset_with_mode(font_bytes, font_name, chars, objects, next_id, true)
}

pub fn check_glyph_coverage_and_subset_with_mode(
    font_bytes: &[u8],
    font_name: &str,
    chars: &BTreeSet<char>,
    objects: &mut BTreeMap<PdfObjId, PdfObject>,
    next_id: &mut u32,
    subset_fonts: bool,
) -> Result<SubsettedFontResult, PdfWasmError> {
    let face = Face::parse(font_bytes, 0).map_err(|e| {
        PdfWasmError::new(
            "PDF5003_FONT_LOAD_FAILED",
            PdfDomain::Manipulate,
            true,
            format!("Failed to parse TTF/OTF font '{font_name}': {e}"),
            json!({ "fontName": font_name }),
        )
    })?;

    let upem = f64::from(face.units_per_em()).max(1.0);
    let mut char_to_gid: BTreeMap<char, u16> = BTreeMap::new();
    let mut used_gids: Vec<u16> = vec![0];

    for &ch in chars {
        if ch == '\n' || ch == '\r' || ch == '\t' {
            continue;
        }
        let Some(gid) = face.glyph_index(ch) else {
            return Err(PdfWasmError::new(
                "PDF4003_FONT_MISSING_GLYPH",
                PdfDomain::Manipulate,
                true,
                format!("Font '{font_name}' is missing glyph for U+{:04X}", ch as u32),
                json!({
                    "codePoint": ch as u32,
                    "fontName": font_name,
                    "sample": ch.to_string(),
                }),
            ));
        };
        char_to_gid.insert(ch, gid.0);
        if !used_gids.contains(&gid.0) {
            used_gids.push(gid.0);
        }
    }

    let subset_bytes = if subset_fonts {
        build_minimal_sfnt_subset(font_bytes, &used_gids, &face)
    } else {
        font_bytes.to_vec()
    };

    let mut enc = ZlibEncoder::new(Vec::new(), Compression::best());
    let _ = enc.write_all(&subset_bytes);
    let compressed_font = enc.finish().unwrap_or_else(|_| subset_bytes.clone());

    let font_file_id = (*next_id, 0);
    *next_id += 1;
    let mut ff_dict = BTreeMap::new();
    ff_dict.insert("Length1".to_string(), PdfObject::Int(subset_bytes.len() as i64));
    ff_dict.insert("Filter".to_string(), PdfObject::Name("FlateDecode".to_string()));
    objects.insert(
        font_file_id,
        PdfObject::Stream {
            dict: ff_dict,
            data: compressed_font,
        },
    );

    let mut glyph_widths_1000 = BTreeMap::new();
    let mut w_array = Vec::new();
    let mut bfchar_lines = Vec::new();

    for (&ch, &gid) in &char_to_gid {
        let adv = face
            .glyph_hor_advance(ttf_parser::GlyphId(gid))
            .unwrap_or(500);
        let w_1000 = ((f64::from(adv) * 1000.0) / upem).round() as u16;
        glyph_widths_1000.insert(gid, w_1000);
        w_array.push(PdfObject::Int(i64::from(gid)));
        w_array.push(PdfObject::Array(vec![PdfObject::Int(i64::from(w_1000))]));
        bfchar_lines.push(format!("<{gid:04X}> <{:04X}>", ch as u32));
    }

    let desc_id = (*next_id, 0);
    *next_id += 1;
    let mut desc_dict = BTreeMap::new();
    desc_dict.insert("Type".to_string(), PdfObject::Name("FontDescriptor".to_string()));
    desc_dict.insert("FontName".to_string(), PdfObject::Name("SubsetLatinVISans".to_string()));
    desc_dict.insert("Flags".to_string(), PdfObject::Int(32));
    desc_dict.insert(
        "FontBBox".to_string(),
        PdfObject::Array(vec![
            PdfObject::Int(0),
            PdfObject::Int(-200),
            PdfObject::Int(600),
            PdfObject::Int(800),
        ]),
    );
    desc_dict.insert("ItalicAngle".to_string(), PdfObject::Int(0));
    desc_dict.insert("Ascent".to_string(), PdfObject::Int(800));
    desc_dict.insert("Descent".to_string(), PdfObject::Int(-200));
    desc_dict.insert("CapHeight".to_string(), PdfObject::Int(700));
    desc_dict.insert("StemV".to_string(), PdfObject::Int(80));
    desc_dict.insert("FontFile2".to_string(), PdfObject::Ref(font_file_id.0, 0));
    objects.insert(desc_id, PdfObject::Dict(desc_dict));

    let cid_font_id = (*next_id, 0);
    *next_id += 1;
    let mut cid_dict = BTreeMap::new();
    cid_dict.insert("Type".to_string(), PdfObject::Name("Font".to_string()));
    cid_dict.insert("Subtype".to_string(), PdfObject::Name("CIDFontType2".to_string()));
    cid_dict.insert("BaseFont".to_string(), PdfObject::Name("SubsetLatinVISans".to_string()));
    let mut sys_info = BTreeMap::new();
    sys_info.insert("Registry".to_string(), PdfObject::Str(b"Adobe".to_vec()));
    sys_info.insert("Ordering".to_string(), PdfObject::Str(b"Identity".to_vec()));
    sys_info.insert("Supplement".to_string(), PdfObject::Int(0));
    cid_dict.insert("CIDSystemInfo".to_string(), PdfObject::Dict(sys_info));
    cid_dict.insert("FontDescriptor".to_string(), PdfObject::Ref(desc_id.0, 0));
    cid_dict.insert("DW".to_string(), PdfObject::Int(540));
    cid_dict.insert("W".to_string(), PdfObject::Array(w_array));
    cid_dict.insert("CIDToGIDMap".to_string(), PdfObject::Name("Identity".to_string()));
    objects.insert(cid_font_id, PdfObject::Dict(cid_dict));

    let tounicode_id = (*next_id, 0);
    *next_id += 1;
    let cmap_str = format!(
        "/CIDInit /ProcSet findresource begin\n\
        12 dict begin\n\
        begincmap\n\
        /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
        /CMapName /Adobe-Identity-UCS def\n\
        /CMapType 2 def\n\
        1 begincodespacerange\n<0000> <FFFF>\nendcodespacerange\n\
        {} beginbfchar\n{}\nendbfchar\n\
        endcmap\n\
        CMapName currentdict /CMap defineresource pop\n\
        end\nend\n",
        bfchar_lines.len(),
        bfchar_lines.join("\n")
    );
    objects.insert(
        tounicode_id,
        PdfObject::Stream {
            dict: BTreeMap::new(),
            data: cmap_str.into_bytes(),
        },
    );

    let type0_id = (*next_id, 0);
    *next_id += 1;
    let mut t0_dict = BTreeMap::new();
    t0_dict.insert("Type".to_string(), PdfObject::Name("Font".to_string()));
    t0_dict.insert("Subtype".to_string(), PdfObject::Name("Type0".to_string()));
    t0_dict.insert("BaseFont".to_string(), PdfObject::Name("SubsetLatinVISans".to_string()));
    t0_dict.insert("Encoding".to_string(), PdfObject::Name("Identity-H".to_string()));
    t0_dict.insert(
        "DescendantFonts".to_string(),
        PdfObject::Array(vec![PdfObject::Ref(cid_font_id.0, 0)]),
    );
    t0_dict.insert("ToUnicode".to_string(), PdfObject::Ref(tounicode_id.0, 0));
    objects.insert(type0_id, PdfObject::Dict(t0_dict));

    Ok(SubsettedFontResult {
        font_obj_id: type0_id,
        char_to_gid,
        units_per_em: upem,
        glyph_widths_1000,
    })
}

pub fn encode_text_as_hex_gids(text: &str, char_to_gid: &BTreeMap<char, u16>) -> String {
    let mut hex = String::with_capacity(text.len() * 4 + 2);
    hex.push('<');
    for ch in text.chars() {
        let gid = char_to_gid.get(&ch).copied().unwrap_or(0);
        hex.push_str(&format!("{gid:04X}"));
    }
    hex.push('>');
    hex
}

pub fn measure_text_pt(
    text: &str,
    font_size_pt: f64,
    char_to_gid: &BTreeMap<char, u16>,
    glyph_widths_1000: &BTreeMap<u16, u16>,
) -> f64 {
    let mut total = 0.0f64;
    for ch in text.chars() {
        let gid = char_to_gid.get(&ch).copied().unwrap_or(0);
        let w = glyph_widths_1000.get(&gid).copied().unwrap_or(540);
        total += (f64::from(w) / 1000.0) * font_size_pt;
    }
    total
}

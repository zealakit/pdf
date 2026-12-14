use std::collections::{BTreeMap, BTreeSet};

use pdf_common::error::PdfWasmError;
use serde::Deserialize;

use crate::decrypt::require_permission;
use crate::fonts::{
    check_glyph_coverage_and_subset_with_mode, encode_text_as_hex_gids, resolve_font_bytes,
};
use crate::forms::apply_form_values_into;
use crate::incremental::write_incremental_update;
use crate::inspect::{inspect_document, PdfRectPt};
use crate::manipulate::{gc_unreachable_objects, serialize_pdf, strip_dangerous_actions};
use crate::parser::{PdfObjId, PdfObject, XrefFormat};
use crate::redact::{apply_redactions, RedactionInput};
use crate::store::PdfDocContext;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfPoint {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PdfAnnotationInput {
    #[serde(rename_all = "camelCase")]
    Highlight {
        id: String,
        page_index: usize,
        rects_pt: Vec<PdfRectPt>,
        color: String,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Underline {
        id: String,
        page_index: usize,
        rects_pt: Vec<PdfRectPt>,
        color: String,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Strikeout {
        id: String,
        page_index: usize,
        rects_pt: Vec<PdfRectPt>,
        color: String,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Note {
        id: String,
        page_index: usize,
        point_pt: PdfPoint,
        content: String,
        author: Option<String>,
        color: String,
    },
    #[serde(rename_all = "camelCase")]
    FreeText {
        id: String,
        page_index: usize,
        rect_pt: PdfRectPt,
        text: String,
        font_size_pt: f64,
        color: String,
    },
    #[serde(rename_all = "camelCase")]
    Ink {
        id: String,
        page_index: usize,
        strokes: Vec<Vec<PdfPoint>>,
        stroke_width_pt: f64,
        color: String,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Rect {
        id: String,
        page_index: usize,
        start_pt: PdfPoint,
        end_pt: PdfPoint,
        stroke_width_pt: f64,
        stroke_color: String,
        fill_color: Option<String>,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Ellipse {
        id: String,
        page_index: usize,
        start_pt: PdfPoint,
        end_pt: PdfPoint,
        stroke_width_pt: f64,
        stroke_color: String,
        fill_color: Option<String>,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Arrow {
        id: String,
        page_index: usize,
        start_pt: PdfPoint,
        end_pt: PdfPoint,
        stroke_width_pt: f64,
        stroke_color: String,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Line {
        id: String,
        page_index: usize,
        start_pt: PdfPoint,
        end_pt: PdfPoint,
        stroke_width_pt: f64,
        stroke_color: String,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Stamp {
        id: String,
        page_index: usize,
        rect_pt: PdfRectPt,
        label: String,
        color: String,
    },
    #[serde(rename_all = "camelCase")]
    Image {
        id: String,
        page_index: usize,
        rect_pt: PdfRectPt,
        #[serde(deserialize_with = "crate::store::deserialize_bytes_or_blob")]
        image_bytes: Vec<u8>,
    },
    #[serde(rename_all = "camelCase")]
    Signature {
        id: String,
        page_index: usize,
        rect_pt: PdfRectPt,
        #[serde(default, deserialize_with = "crate::store::deserialize_opt_bytes_or_blob")]
        image_bytes: Option<Vec<u8>>,
        strokes: Option<Vec<Vec<PdfPoint>>>,
        signer_name: Option<String>,
        signed_at_iso: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    MeasureDistance {
        id: String,
        page_index: usize,
        points_pt: Vec<PdfPoint>,
        label_text: String,
        color: String,
    },
    #[serde(rename_all = "camelCase")]
    MeasureArea {
        id: String,
        page_index: usize,
        points_pt: Vec<PdfPoint>,
        label_text: String,
        color: String,
    },
}

impl PdfAnnotationInput {
    fn id(&self) -> &str {
        match self {
            Self::Highlight { id, .. }
            | Self::Underline { id, .. }
            | Self::Strikeout { id, .. }
            | Self::Note { id, .. }
            | Self::FreeText { id, .. }
            | Self::Ink { id, .. }
            | Self::Rect { id, .. }
            | Self::Ellipse { id, .. }
            | Self::Arrow { id, .. }
            | Self::Line { id, .. }
            | Self::Stamp { id, .. }
            | Self::Image { id, .. }
            | Self::Signature { id, .. }
            | Self::MeasureDistance { id, .. }
            | Self::MeasureArea { id, .. } => id,
        }
    }

    fn page_index(&self) -> usize {
        match self {
            Self::Highlight { page_index, .. }
            | Self::Underline { page_index, .. }
            | Self::Strikeout { page_index, .. }
            | Self::Note { page_index, .. }
            | Self::FreeText { page_index, .. }
            | Self::Ink { page_index, .. }
            | Self::Rect { page_index, .. }
            | Self::Ellipse { page_index, .. }
            | Self::Arrow { page_index, .. }
            | Self::Line { page_index, .. }
            | Self::Stamp { page_index, .. }
            | Self::Image { page_index, .. }
            | Self::Signature { page_index, .. }
            | Self::MeasureDistance { page_index, .. }
            | Self::MeasureArea { page_index, .. } => *page_index,
        }
    }

    fn collect_chars(&self, out: &mut BTreeSet<char>) {
        match self {
            Self::FreeText { text, .. } => {
                for ch in text.chars() {
                    out.insert(ch);
                }
            }
            Self::Stamp { label, .. } => {
                for ch in label.chars() {
                    out.insert(ch);
                }
            }
            Self::MeasureDistance { label_text, .. } | Self::MeasureArea { label_text, .. } => {
                for ch in label_text.chars() {
                    out.insert(ch);
                }
            }
            Self::Signature {
                signer_name: Some(name),
                signed_at_iso,
                ..
            } => {
                let cap = format!(
                    "Signed by {name} at {}",
                    signed_at_iso.as_deref().unwrap_or("")
                );
                for ch in cap.chars() {
                    out.insert(ch);
                }
            }
            _ => {}
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SaveModeInput {
    #[default]
    Auto,
    Rewrite,
    Incremental,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImageReplacementInput {
    pub page_index: usize,
    pub target_image_id: Option<String>,
    pub rect_pt: Option<PdfRectPt>,
    #[serde(deserialize_with = "crate::store::deserialize_bytes_or_blob")]
    pub image_bytes: Vec<u8>,
    pub mime_type: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MetadataPatchInput {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContentPatchInput {
    pub page_index: usize,
    pub rect_pt: PdfRectPt,
    pub background_color: Option<String>,
    pub replacement_text: Option<String>,
    pub font_size_pt: Option<f64>,
    pub color: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyEditsOpts {
    pub page_order: Option<Vec<usize>>,
    pub page_rotations: Option<BTreeMap<usize, i32>>,
    pub annotations: Option<Vec<PdfAnnotationInput>>,
    pub delete_annotation_ids: Option<Vec<String>>,
    pub image_replacements: Option<Vec<ImageReplacementInput>>,
    pub metadata: Option<MetadataPatchInput>,
    pub redactions: Option<Vec<RedactionInput>>,
    pub content_patches: Option<Vec<ContentPatchInput>>,
    pub form_values: Option<BTreeMap<String, serde_json::Value>>,
    pub save_mode: Option<SaveModeInput>,
    pub flatten: Option<bool>,
    pub subset_fonts: Option<bool>,
    #[serde(default, deserialize_with = "crate::store::deserialize_opt_font_map")]
    pub fonts: Option<BTreeMap<String, Vec<u8>>>,
    pub strip_dangerous_actions: Option<bool>,
}

fn parse_hex_rgb(hex: &str) -> (f64, f64, f64) {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() >= 6 && clean.is_ascii() {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(0) as f64 / 255.0;
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(0) as f64 / 255.0;
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(0) as f64 / 255.0;
        (r, g, b)
    } else {
        (0.0, 0.0, 0.0)
    }
}

pub fn build_image_xobject(bytes: &[u8]) -> Result<(PdfObject, usize, usize), PdfWasmError> {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        // JPEG SOF0/SOF2 dimension scan
        let mut i = 2usize;
        let mut w = 0usize;
        let mut h = 0usize;
        let mut found_sof = false;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            if marker == 0xC0 || marker == 0xC2 {
                h = usize::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
                w = usize::from(u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]));
                found_sof = true;
                break;
            }
            if marker == 0xD8 || marker == 0xD9 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
                i += 2;
            } else if i + 3 < bytes.len() {
                let seg_len = usize::from(u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]));
                i += 2 + seg_len.max(2);
            } else {
                break;
            }
        }
        if !found_sof
            || w == 0
            || h == 0
            || w > pdf_common::limits::DEFAULT_MAX_IMAGE_DIM
            || h > pdf_common::limits::DEFAULT_MAX_IMAGE_DIM
            || w.saturating_mul(h) > pdf_common::limits::DEFAULT_MAX_IMAGE_PIXELS
        {
            return Err(PdfWasmError::generate_spec_invalid("imageBytes"));
        }
        let mut d = BTreeMap::new();
        d.insert("Type".to_string(), PdfObject::Name("XObject".to_string()));
        d.insert("Subtype".to_string(), PdfObject::Name("Image".to_string()));
        d.insert("Width".to_string(), PdfObject::Int(w as i64));
        d.insert("Height".to_string(), PdfObject::Int(h as i64));
        d.insert("ColorSpace".to_string(), PdfObject::Name("DeviceRGB".to_string()));
        d.insert("BitsPerComponent".to_string(), PdfObject::Int(8));
        d.insert("Filter".to_string(), PdfObject::Name("DCTDecode".to_string()));
        return Ok((PdfObject::Stream { dict: d, data: bytes.to_vec() }, w, h));
    }

    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") && bytes.len() >= 33 {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]) as usize;
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]) as usize;
        if w == 0
            || h == 0
            || w > pdf_common::limits::DEFAULT_MAX_IMAGE_DIM
            || h > pdf_common::limits::DEFAULT_MAX_IMAGE_DIM
            || w.saturating_mul(h) > pdf_common::limits::DEFAULT_MAX_IMAGE_PIXELS
        {
            return Err(PdfWasmError::generate_spec_invalid("imageBytes"));
        }
        let bit_depth = bytes[24].max(1);
        let color_type = bytes[25];
        let mut idat = Vec::new();
        let mut pos = 8usize;
        while pos + 12 <= bytes.len() {
            let len = u32::from_be_bytes([bytes[pos], bytes[pos + 1], bytes[pos + 2], bytes[pos + 3]]) as usize;
            let ctype = &bytes[pos + 4..pos + 8];
            let data_start = pos + 8;
            let data_end = data_start.saturating_add(len).min(bytes.len());
            if ctype == b"IDAT" {
                if idat.len().saturating_add(data_end.saturating_sub(data_start))
                    > pdf_common::limits::DEFAULT_MAX_STREAM_BYTES
                {
                    return Err(PdfWasmError::generate_spec_invalid("imageBytes"));
                }
                idat.extend_from_slice(&bytes[data_start..data_end]);
            }
            pos = data_end + 4;
            if ctype == b"IEND" {
                break;
            }
        }
        let (colors, cs_name) = match color_type {
            0 | 4 => (1i64, "DeviceGray"),
            _ => (3i64, "DeviceRGB"),
        };
        let mut decode_parms = BTreeMap::new();
        decode_parms.insert("Predictor".to_string(), PdfObject::Int(15));
        decode_parms.insert("Colors".to_string(), PdfObject::Int(colors));
        decode_parms.insert("BitsPerComponent".to_string(), PdfObject::Int(i64::from(bit_depth)));
        decode_parms.insert("Columns".to_string(), PdfObject::Int(w.max(1) as i64));

        let mut d = BTreeMap::new();
        d.insert("Type".to_string(), PdfObject::Name("XObject".to_string()));
        d.insert("Subtype".to_string(), PdfObject::Name("Image".to_string()));
        d.insert("Width".to_string(), PdfObject::Int(w.max(1) as i64));
        d.insert("Height".to_string(), PdfObject::Int(h.max(1) as i64));
        d.insert("ColorSpace".to_string(), PdfObject::Name(cs_name.to_string()));
        d.insert("BitsPerComponent".to_string(), PdfObject::Int(i64::from(bit_depth)));
        d.insert("Filter".to_string(), PdfObject::Name("FlateDecode".to_string()));
        d.insert("DecodeParms".to_string(), PdfObject::Dict(decode_parms));
        return Ok((PdfObject::Stream { dict: d, data: idat }, w.max(1), h.max(1)));
    }

    Err(PdfWasmError::generate_spec_invalid("imageBytes"))
}

pub fn apply_edits_and_export(
    ctx: &PdfDocContext,
    opts: &ApplyEditsOpts,
) -> Result<Vec<u8>, PdfWasmError> {
    require_permission(&ctx.security, |p| p.can_annotate, "applyEditsAndExport")?;
    let model = &ctx.document;
    let page_count = model.pages.len();

    let redactions = opts.redactions.as_deref().unwrap_or(&[]);
    let content_patches = opts.content_patches.as_deref().unwrap_or(&[]);
    let image_replacements = opts.image_replacements.as_deref().unwrap_or(&[]);
    let delete_ids: BTreeSet<&str> = opts
        .delete_annotation_ids
        .as_deref()
        .unwrap_or(&[])
        .iter()
        .map(String::as_str)
        .collect();
    let flatten = opts.flatten.unwrap_or(false);
    let save_mode = opts.save_mode.unwrap_or_default();

    if !redactions.is_empty() && save_mode == SaveModeInput::Incremental {
        return Err(PdfWasmError::incremental_redaction_unsupported(redactions.len()));
    }

    let structural_reason: Option<&'static str> = if opts.page_order.is_some() {
        Some("pageOrder")
    } else if opts.page_rotations.is_some() {
        Some("pageRotations")
    } else if !content_patches.is_empty() {
        Some("contentPatches")
    } else if !image_replacements.is_empty() {
        Some("imageReplacements")
    } else if flatten {
        Some("flatten")
    } else {
        None
    };

    let has_valid_baseline_xref =
        !model.repaired && model.startxref_offset.is_some() && model.xref_format != XrefFormat::None;

    if save_mode == SaveModeInput::Incremental {
        if let Some(field) = structural_reason {
            return Err(PdfWasmError::incremental_save_unsupported(
                "structural_or_stream_mutation",
                Some(field),
            ));
        }
        if !has_valid_baseline_xref {
            return Err(PdfWasmError::incremental_save_unsupported(
                "repaired_xref_no_baseline",
                None,
            ));
        }
    }

    let has_digital_signatures = inspect_document(ctx)?.has_digital_signatures;
    let effective_incremental = match save_mode {
        SaveModeInput::Incremental => true,
        SaveModeInput::Rewrite => false,
        SaveModeInput::Auto => {
            has_digital_signatures
                && redactions.is_empty()
                && structural_reason.is_none()
                && has_valid_baseline_xref
        }
    };

    let annotations = opts.annotations.as_deref().unwrap_or(&[]);
    let mut needed_chars = BTreeSet::new();
    needed_chars.insert(' ');
    for ann in annotations {
        let pidx = ann.page_index();
        if pidx >= page_count {
            return Err(PdfWasmError::page_out_of_range(pidx, page_count));
        }
        ann.collect_chars(&mut needed_chars);
    }
    for patch in content_patches {
        if patch.page_index >= page_count {
            return Err(PdfWasmError::page_out_of_range(patch.page_index, page_count));
        }
        if let Some(ref txt) = patch.replacement_text {
            for ch in txt.chars() {
                needed_chars.insert(ch);
            }
        }
    }
    for red in redactions {
        if red.page_index >= page_count {
            return Err(PdfWasmError::page_out_of_range(red.page_index, page_count));
        }
        if let Some(ref txt) = red.overlay_text {
            for ch in txt.chars() {
                needed_chars.insert(ch);
            }
        }
    }

    let mut objects = model.objects.clone();
    let mut trailer = model.trailer.clone();
    let max_existing_id = objects.keys().map(|(o, _)| *o).max().unwrap_or(1);
    let mut next_id = max_existing_id + 1;
    let mut modified_ids: BTreeSet<PdfObjId> = BTreeSet::new();

    let empty_fonts = BTreeMap::new();
    let custom_fonts = opts.fonts.as_ref().unwrap_or(&empty_fonts);
    let font_bytes = resolve_font_bytes(custom_fonts, "default");
    let needs_font_obj = flatten || !content_patches.is_empty() || !redactions.is_empty();
    let subset_font = check_glyph_coverage_and_subset_with_mode(
        font_bytes,
        "default",
        &needed_chars,
        &mut objects,
        &mut next_id,
        opts.subset_fonts.unwrap_or(true),
    )?;
    if !needs_font_obj {
        // Avoid emitting unused subset font objects in incremental updates
        objects.remove(&subset_font.font_obj_id);
    }

    // Form field updates (signature-safe when flatten == false)
    if let Some(ref fvals) = opts.form_values {
        if !fvals.is_empty() {
            apply_form_values_into(
                ctx,
                fvals,
                flatten,
                opts.subset_fonts.unwrap_or(true),
                custom_fonts,
                &mut objects,
                &mut next_id,
                &mut modified_ids,
            )?;
        }
    }

    // Metadata updates (/Info dict)
    if let Some(ref meta) = opts.metadata {
        let info_id = match trailer.get("Info").and_then(PdfObject::as_ref) {
            Some(id) => id,
            None => {
                let id = (next_id, 0);
                next_id += 1;
                objects.insert(id, PdfObject::Dict(BTreeMap::new()));
                trailer.insert("Info".to_string(), PdfObject::Ref(id.0, id.1));
                id
            }
        };
        if let Some(PdfObject::Dict(ref mut idict)) = objects.get_mut(&info_id) {
            let mut set_str = |k: &str, v: &Option<String>| {
                if let Some(s) = v {
                    idict.insert(k.to_string(), PdfObject::Str(s.as_bytes().to_vec()));
                }
            };
            set_str("Title", &meta.title);
            set_str("Author", &meta.author);
            set_str("Subject", &meta.subject);
            set_str("Keywords", &meta.keywords);
            set_str("Creator", &meta.creator);
            set_str("Producer", &meta.producer);
            modified_ids.insert(info_id);
        }
    }

    // Delete requested existing annotations
    if !delete_ids.is_empty() {
        for (pidx, page) in model.pages.iter().enumerate() {
            let mut kept = Vec::new();
            let mut changed = false;
            if let Some(PdfObject::Dict(pd)) = objects.get(&page.obj_id) {
                if let Some(PdfObject::Array(annots)) = pd.get("Annots") {
                    for a in annots {
                        let a_ref = a.as_ref();
                        let nm = a_ref
                            .and_then(|id| objects.get(&id))
                            .and_then(PdfObject::as_dict)
                            .and_then(|d| d.get("NM"))
                            .and_then(PdfObject::as_bytes)
                            .map(|b| String::from_utf8_lossy(b).to_string());
                        let fallback_id = a_ref.map(|(o, g)| format!("existing_p{pidx}_{o}_{g}"));
                        let matched = nm.as_deref().is_some_and(|s| delete_ids.contains(s))
                            || fallback_id.as_deref().is_some_and(|s| delete_ids.contains(s));
                        if matched {
                            changed = true;
                        } else {
                            kept.push(a.clone());
                        }
                    }
                }
            }
            if changed {
                if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&page.obj_id) {
                    if kept.is_empty() {
                        pd.remove("Annots");
                    } else {
                        pd.insert("Annots".to_string(), PdfObject::Array(kept));
                    }
                    modified_ids.insert(page.obj_id);
                }
            }
        }
    }

    if let Some(ref rots) = opts.page_rotations {
        for (&pidx, &deg) in rots {
            if pidx >= page_count {
                return Err(PdfWasmError::page_out_of_range(pidx, page_count));
            }
            let pid = model.pages[pidx].obj_id;
            if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&pid) {
                pd.insert(
                    "Rotate".to_string(),
                    PdfObject::Int(i64::from(deg.rem_euclid(360))),
                );
            }
        }
    }

    let mut by_page: BTreeMap<usize, Vec<&PdfAnnotationInput>> = BTreeMap::new();
    for ann in annotations {
        by_page.entry(ann.page_index()).or_default().push(ann);
    }

    for (pidx, anns) in by_page {
        let page = &model.pages[pidx];
        if flatten {
            let mut ops = String::from("\nq\n");
            for ann in anns {
                render_annotation_ops(ann, &subset_font.char_to_gid, &mut ops);
            }
            ops.push_str("\nQ\n");

            let stream_id = (next_id, 0);
            next_id += 1;
            objects.insert(
                stream_id,
                PdfObject::Stream {
                    dict: BTreeMap::new(),
                    data: ops.into_bytes(),
                },
            );

            if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&page.obj_id) {
                pd.remove("Annots");
                let mut existing = match pd.get("Contents").cloned() {
                    Some(PdfObject::Array(a)) => a,
                    Some(other) => vec![other],
                    None => Vec::new(),
                };
                existing.push(PdfObject::Ref(stream_id.0, 0));
                pd.insert("Contents".to_string(), PdfObject::Array(existing));

                let mut res = pd
                    .get("Resources")
                    .and_then(PdfObject::as_dict)
                    .cloned()
                    .unwrap_or_default();
                let mut fonts = res
                    .get("Font")
                    .and_then(PdfObject::as_dict)
                    .cloned()
                    .unwrap_or_default();
                fonts.insert(
                    "F1".to_string(),
                    PdfObject::Ref(subset_font.font_obj_id.0, subset_font.font_obj_id.1),
                );
                res.insert("Font".to_string(), PdfObject::Dict(fonts));
                pd.insert("Resources".to_string(), PdfObject::Dict(res));
            }
        } else {
            // Map existing annotation IDs -> PdfObjId on this page for in-place upsert
            let mut existing_id_map: BTreeMap<String, PdfObjId> = BTreeMap::new();
            if let Some(PdfObject::Dict(pd)) = objects.get(&page.obj_id) {
                if let Some(PdfObject::Array(existing_arr)) = pd.get("Annots") {
                    for a in existing_arr {
                        if let Some((o, g)) = a.as_ref() {
                            existing_id_map.insert(format!("existing_p{pidx}_{o}_{g}"), (o, g));
                            if let Some(nm) = objects
                                .get(&(o, g))
                                .and_then(PdfObject::as_dict)
                                .and_then(|d| d.get("NM"))
                                .and_then(PdfObject::as_bytes)
                            {
                                existing_id_map.insert(
                                    String::from_utf8_lossy(nm).to_string(),
                                    (o, g),
                                );
                            }
                        }
                    }
                }
            }

            let mut new_annot_refs = Vec::new();
            for ann in anns {
                let adict = build_annot_dict(ann, page.obj_id);
                if let Some(&existing_obj_id) = existing_id_map.get(ann.id()) {
                    objects.insert(existing_obj_id, PdfObject::Dict(adict));
                    modified_ids.insert(existing_obj_id);
                } else {
                    let aid = (next_id, 0);
                    next_id += 1;
                    objects.insert(aid, PdfObject::Dict(adict));
                    modified_ids.insert(aid);
                    new_annot_refs.push(PdfObject::Ref(aid.0, 0));
                }
            }
            if !new_annot_refs.is_empty() {
                if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&page.obj_id) {
                    let mut existing = match pd.get("Annots").cloned() {
                        Some(PdfObject::Array(a)) => a,
                        _ => Vec::new(),
                    };
                    existing.extend(new_annot_refs);
                    pd.insert("Annots".to_string(), PdfObject::Array(existing));
                    modified_ids.insert(page.obj_id);
                }
            }
        }
    }

    // Image replacements / insertions
    for rep in image_replacements {
        if rep.page_index >= page_count {
            return Err(PdfWasmError::page_out_of_range(rep.page_index, page_count));
        }
        let page = &model.pages[rep.page_index];
        let (xobj, img_w, img_h) = build_image_xobject(&rep.image_bytes)?;
        let prefix = format!("img_p{}_", rep.page_index);
        let replaced_name = rep
            .target_image_id
            .as_deref()
            .and_then(|id| id.strip_prefix(&prefix));

        let xname = replaced_name
            .map(str::to_string)
            .unwrap_or_else(|| format!("ImRep{next_id}"));
        let img_id = (next_id, 0);
        next_id += 1;
        objects.insert(img_id, xobj);

        if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&page.obj_id) {
            let mut res = pd
                .get("Resources")
                .and_then(PdfObject::as_dict)
                .cloned()
                .unwrap_or_default();
            let mut xobjs = res
                .get("XObject")
                .and_then(PdfObject::as_dict)
                .cloned()
                .unwrap_or_default();
            xobjs.insert(xname.clone(), PdfObject::Ref(img_id.0, 0));
            res.insert("XObject".to_string(), PdfObject::Dict(xobjs));
            pd.insert("Resources".to_string(), PdfObject::Dict(res));
        }

        if let Some(ref rect) = rep.rect_pt {
            let ops = format!(
                "\nq {:.2} 0 0 {:.2} {:.2} {:.2} cm /{xname} Do Q\n",
                if rect.width > 0.0 { rect.width } else { img_w as f64 },
                if rect.height > 0.0 { rect.height } else { img_h as f64 },
                rect.x,
                rect.y
            );
            let sid = (next_id, 0);
            next_id += 1;
            objects.insert(
                sid,
                PdfObject::Stream {
                    dict: BTreeMap::new(),
                    data: ops.into_bytes(),
                },
            );
            if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&page.obj_id) {
                let mut existing = match pd.get("Contents").cloned() {
                    Some(PdfObject::Array(a)) => a,
                    Some(other) => vec![other],
                    None => Vec::new(),
                };
                existing.push(PdfObject::Ref(sid.0, 0));
                pd.insert("Contents".to_string(), PdfObject::Array(existing));
            }
        } else if replaced_name.is_none() {
            let ops = format!("\nq {img_w} 0 0 {img_h} 48 48 cm /{xname} Do Q\n");
            let sid = (next_id, 0);
            next_id += 1;
            objects.insert(
                sid,
                PdfObject::Stream {
                    dict: BTreeMap::new(),
                    data: ops.into_bytes(),
                },
            );
            if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&page.obj_id) {
                let mut existing = match pd.get("Contents").cloned() {
                    Some(PdfObject::Array(a)) => a,
                    Some(other) => vec![other],
                    None => Vec::new(),
                };
                existing.push(PdfObject::Ref(sid.0, 0));
                pd.insert("Contents".to_string(), PdfObject::Array(existing));
            }
        }
    }

    // Content patches
    for patch in content_patches {
        let page = &model.pages[patch.page_index];
        let (br, bg, bb) = parse_hex_rgb(patch.background_color.as_deref().unwrap_or("#ffffff"));
        let mut ops = format!(
            "\nq {br:.3} {bg:.3} {bb:.3} rg {:.2} {:.2} {:.2} {:.2} re f\n",
            patch.rect_pt.x, patch.rect_pt.y, patch.rect_pt.width, patch.rect_pt.height
        );
        if let Some(ref txt) = patch.replacement_text {
            let (tr, tg, tb) = parse_hex_rgb(patch.color.as_deref().unwrap_or("#000000"));
            let fs = patch.font_size_pt.unwrap_or(11.0);
            ops.push_str(&format!(
                "{tr:.3} {tg:.3} {tb:.3} rg BT /F1 {fs:.1} Tf {:.2} {:.2} Td {} Tj ET\n",
                patch.rect_pt.x + 2.0,
                patch.rect_pt.y + (patch.rect_pt.height * 0.25),
                encode_text_as_hex_gids(txt, &subset_font.char_to_gid)
            ));
        }
        ops.push_str("Q\n");
        let sid = (next_id, 0);
        next_id += 1;
        objects.insert(
            sid,
            PdfObject::Stream {
                dict: BTreeMap::new(),
                data: ops.into_bytes(),
            },
        );
        if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&page.obj_id) {
            let mut existing = match pd.get("Contents").cloned() {
                Some(PdfObject::Array(a)) => a,
                Some(other) => vec![other],
                None => Vec::new(),
            };
            existing.push(PdfObject::Ref(sid.0, 0));
            pd.insert("Contents".to_string(), PdfObject::Array(existing));

            let mut res = pd
                .get("Resources")
                .and_then(PdfObject::as_dict)
                .cloned()
                .unwrap_or_default();
            let mut fonts = res
                .get("Font")
                .and_then(PdfObject::as_dict)
                .cloned()
                .unwrap_or_default();
            fonts.insert(
                "F1".to_string(),
                PdfObject::Ref(subset_font.font_obj_id.0, subset_font.font_obj_id.1),
            );
            res.insert("Font".to_string(), PdfObject::Dict(fonts));
            pd.insert("Resources".to_string(), PdfObject::Dict(res));
        }
    }

    // True content-stream redactions
    if !redactions.is_empty() {
        apply_redactions(
            ctx,
            model,
            &mut objects,
            &mut trailer,
            redactions,
            &subset_font,
            &mut next_id,
        )?;
    }

    if let Some(ref order) = opts.page_order {
        for &idx in order {
            if idx >= page_count {
                return Err(PdfWasmError::page_out_of_range(idx, page_count));
            }
        }
        let root_id = trailer.get("Root").and_then(PdfObject::as_ref).unwrap_or((1, 0));
        if let Some(pages_id) = objects
            .get(&root_id)
            .and_then(PdfObject::as_dict)
            .and_then(|d| d.get("Pages"))
            .and_then(PdfObject::as_ref)
        {
            let kids: Vec<PdfObject> = order
                .iter()
                .map(|&i| {
                    let pid = model.pages[i].obj_id;
                    PdfObject::Ref(pid.0, pid.1)
                })
                .collect();
            if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&pages_id) {
                pd.insert("Kids".to_string(), PdfObject::Array(kids));
                pd.insert("Count".to_string(), PdfObject::Int(order.len() as i64));
            }
        }
    }

    if effective_incremental {
        let mut modified_objects: BTreeMap<PdfObjId, PdfObject> = BTreeMap::new();
        for id in modified_ids {
            if let Some(obj) = objects.get(&id) {
                modified_objects.insert(id, obj.clone());
            }
        }
        return Ok(write_incremental_update(
            &ctx.raw_bytes,
            model.startxref_offset.unwrap_or(0),
            model.xref_format,
            &modified_objects,
            &trailer,
            next_id.saturating_sub(1),
        ));
    }

    if opts.strip_dangerous_actions.unwrap_or(true) {
        strip_dangerous_actions(&mut objects, &trailer);
    }

    if !redactions.is_empty() {
        gc_unreachable_objects(&mut objects, &trailer);
    }

    Ok(serialize_pdf(&objects, &trailer))
}

fn build_annot_dict(ann: &PdfAnnotationInput, page_id: PdfObjId) -> BTreeMap<String, PdfObject> {
    let mut d = BTreeMap::new();
    d.insert("Type".to_string(), PdfObject::Name("Annot".to_string()));
    d.insert("P".to_string(), PdfObject::Ref(page_id.0, page_id.1));
    d.insert("NM".to_string(), PdfObject::Str(ann.id().as_bytes().to_vec()));
    let rect_arr = |r: &PdfRectPt| {
        PdfObject::Array(vec![
            PdfObject::Real(r.x),
            PdfObject::Real(r.y),
            PdfObject::Real(r.x + r.width),
            PdfObject::Real(r.y + r.height),
        ])
    };
    match ann {
        PdfAnnotationInput::Highlight { rects_pt, color, .. } => {
            d.insert("Subtype".to_string(), PdfObject::Name("Highlight".to_string()));
            if let Some(r) = rects_pt.first() {
                d.insert("Rect".to_string(), rect_arr(r));
            }
            let (r, g, b) = parse_hex_rgb(color);
            d.insert("C".to_string(), PdfObject::Array(vec![PdfObject::Real(r), PdfObject::Real(g), PdfObject::Real(b)]));
        }
        PdfAnnotationInput::Underline { rects_pt, .. } => {
            d.insert("Subtype".to_string(), PdfObject::Name("Underline".to_string()));
            if let Some(r) = rects_pt.first() {
                d.insert("Rect".to_string(), rect_arr(r));
            }
        }
        PdfAnnotationInput::Strikeout { rects_pt, .. } => {
            d.insert("Subtype".to_string(), PdfObject::Name("StrikeOut".to_string()));
            if let Some(r) = rects_pt.first() {
                d.insert("Rect".to_string(), rect_arr(r));
            }
        }
        PdfAnnotationInput::Note { point_pt, content, author, .. } => {
            d.insert("Subtype".to_string(), PdfObject::Name("Text".to_string()));
            d.insert(
                "Rect".to_string(),
                rect_arr(&PdfRectPt {
                    x: point_pt.x,
                    y: point_pt.y,
                    width: 24.0,
                    height: 24.0,
                }),
            );
            d.insert("Contents".to_string(), PdfObject::Str(content.as_bytes().to_vec()));
            if let Some(a) = author {
                d.insert("T".to_string(), PdfObject::Str(a.as_bytes().to_vec()));
            }
        }
        PdfAnnotationInput::FreeText { rect_pt, text, .. } => {
            d.insert("Subtype".to_string(), PdfObject::Name("FreeText".to_string()));
            d.insert("Rect".to_string(), rect_arr(rect_pt));
            d.insert("Contents".to_string(), PdfObject::Str(text.as_bytes().to_vec()));
        }
        PdfAnnotationInput::Ink { strokes, .. } => {
            d.insert("Subtype".to_string(), PdfObject::Name("Ink".to_string()));
            let mut ink_list = Vec::new();
            for s in strokes {
                let mut pts = Vec::new();
                for p in s {
                    pts.push(PdfObject::Real(p.x));
                    pts.push(PdfObject::Real(p.y));
                }
                ink_list.push(PdfObject::Array(pts));
            }
            d.insert("InkList".to_string(), PdfObject::Array(ink_list));
        }
        PdfAnnotationInput::Rect { start_pt, end_pt, .. } => {
            d.insert("Subtype".to_string(), PdfObject::Name("Square".to_string()));
            d.insert(
                "Rect".to_string(),
                rect_arr(&PdfRectPt {
                    x: start_pt.x.min(end_pt.x),
                    y: start_pt.y.min(end_pt.y),
                    width: (end_pt.x - start_pt.x).abs(),
                    height: (end_pt.y - start_pt.y).abs(),
                }),
            );
        }
        PdfAnnotationInput::Ellipse { start_pt, end_pt, .. } => {
            d.insert("Subtype".to_string(), PdfObject::Name("Circle".to_string()));
            d.insert(
                "Rect".to_string(),
                rect_arr(&PdfRectPt {
                    x: start_pt.x.min(end_pt.x),
                    y: start_pt.y.min(end_pt.y),
                    width: (end_pt.x - start_pt.x).abs(),
                    height: (end_pt.y - start_pt.y).abs(),
                }),
            );
        }
        PdfAnnotationInput::Arrow { start_pt, end_pt, .. }
        | PdfAnnotationInput::Line { start_pt, end_pt, .. } => {
            d.insert("Subtype".to_string(), PdfObject::Name("Line".to_string()));
            d.insert(
                "L".to_string(),
                PdfObject::Array(vec![
                    PdfObject::Real(start_pt.x),
                    PdfObject::Real(start_pt.y),
                    PdfObject::Real(end_pt.x),
                    PdfObject::Real(end_pt.y),
                ]),
            );
        }
        PdfAnnotationInput::Stamp { rect_pt, label, .. } => {
            d.insert("Subtype".to_string(), PdfObject::Name("Stamp".to_string()));
            d.insert("Rect".to_string(), rect_arr(rect_pt));
            d.insert("Contents".to_string(), PdfObject::Str(label.as_bytes().to_vec()));
        }
        PdfAnnotationInput::Image { rect_pt, .. } => {
            d.insert("Subtype".to_string(), PdfObject::Name("Stamp".to_string()));
            d.insert("Rect".to_string(), rect_arr(rect_pt));
        }
        PdfAnnotationInput::Signature {
            rect_pt,
            signer_name,
            signed_at_iso,
            ..
        } => {
            d.insert("Subtype".to_string(), PdfObject::Name("Widget".to_string()));
            d.insert("FT".to_string(), PdfObject::Name("Sig".to_string()));
            d.insert("Rect".to_string(), rect_arr(rect_pt));
            if let Some(name) = signer_name {
                d.insert("T".to_string(), PdfObject::Str(name.as_bytes().to_vec()));
            }
            if let Some(ts) = signed_at_iso {
                d.insert("M".to_string(), PdfObject::Str(ts.as_bytes().to_vec()));
            }
        }
        PdfAnnotationInput::MeasureDistance { label_text, .. }
        | PdfAnnotationInput::MeasureArea { label_text, .. } => {
            d.insert("Subtype".to_string(), PdfObject::Name("Line".to_string()));
            d.insert("Contents".to_string(), PdfObject::Str(label_text.as_bytes().to_vec()));
        }
    }
    d
}

fn render_annotation_ops(
    ann: &PdfAnnotationInput,
    char_to_gid: &BTreeMap<char, u16>,
    ops: &mut String,
) {
    match ann {
        PdfAnnotationInput::Highlight { rects_pt, color, .. } => {
            let (r, g, b) = parse_hex_rgb(color);
            for rect in rects_pt {
                ops.push_str(&format!(
                    "q {r:.3} {g:.3} {b:.3} rg {:.2} {:.2} {:.2} {:.2} re f Q\n",
                    rect.x, rect.y, rect.width, rect.height
                ));
            }
        }
        PdfAnnotationInput::FreeText {
            rect_pt,
            text,
            font_size_pt,
            color,
            ..
        } => {
            let (r, g, b) = parse_hex_rgb(color);
            ops.push_str(&format!(
                "q {r:.3} {g:.3} {b:.3} rg BT /F1 {font_size_pt:.1} Tf {:.2} {:.2} Td {} Tj ET Q\n",
                rect_pt.x,
                rect_pt.y,
                encode_text_as_hex_gids(text, char_to_gid)
            ));
        }
        PdfAnnotationInput::Ink {
            strokes,
            stroke_width_pt,
            color,
            ..
        } => {
            let (r, g, b) = parse_hex_rgb(color);
            ops.push_str(&format!("q {stroke_width_pt:.2} w {r:.3} {g:.3} {b:.3} RG "));
            for stroke in strokes {
                if let Some((first, rest)) = stroke.split_first() {
                    ops.push_str(&format!("{:.2} {:.2} m ", first.x, first.y));
                    for pt in rest {
                        ops.push_str(&format!("{:.2} {:.2} l ", pt.x, pt.y));
                    }
                    ops.push_str("S ");
                }
            }
            ops.push_str("Q\n");
        }
        PdfAnnotationInput::Signature {
            rect_pt,
            strokes,
            signer_name,
            signed_at_iso,
            ..
        } => {
            ops.push_str("q 1.5 w 0 0 0 RG ");
            if let Some(strks) = strokes {
                for stroke in strks {
                    if let Some((first, rest)) = stroke.split_first() {
                        ops.push_str(&format!("{:.2} {:.2} m ", first.x, first.y));
                        for pt in rest {
                            ops.push_str(&format!("{:.2} {:.2} l ", pt.x, pt.y));
                        }
                        ops.push_str("S ");
                    }
                }
            }
            if let Some(name) = signer_name {
                let cap = format!(
                    "Signed by {name} at {}",
                    signed_at_iso.as_deref().unwrap_or("")
                );
                ops.push_str(&format!(
                    "BT /F1 8 Tf {:.2} {:.2} Td {} Tj ET ",
                    rect_pt.x,
                    rect_pt.y - 10.0,
                    encode_text_as_hex_gids(&cap, char_to_gid)
                ));
            }
            ops.push_str("Q\n");
        }
        _ => {}
    }
}

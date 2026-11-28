use std::collections::{BTreeMap, BTreeSet};

use pdf_common::error::PdfWasmError;
use serde::Deserialize;

use crate::fonts::{
    check_glyph_coverage_and_subset, encode_text_as_hex_gids, measure_text_pt, EMBEDDED_FONT_BYTES,
};
use crate::inspect::PdfRectPt;
use crate::manipulate::serialize_pdf;
use crate::parser::{decode_stream_bounded, PdfObjId, PdfObject};
use crate::store::PdfDocContext;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrWordBox {
    pub text: String,
    pub rect_pt: PdfRectPt,
    pub confidence: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OcrPageOverlay {
    pub page_index: usize,
    pub words: Vec<OcrWordBox>,
    pub source_image_width_px: Option<u32>,
    pub source_image_height_px: Option<u32>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbedOcrOpts {
    pub pages: Vec<OcrPageOverlay>,
    pub overwrite_existing: Option<bool>,
    pub preserve_signatures: Option<bool>,
    pub font_family: Option<String>,
}

pub fn embed_ocr_text_layer(
    ctx: &PdfDocContext,
    opts: &EmbedOcrOpts,
) -> Result<Vec<u8>, PdfWasmError> {
    if opts.pages.is_empty() {
        return Err(PdfWasmError::ocr_alignment_invalid(0, "pages array is empty"));
    }

    let mut chars: BTreeSet<char> = BTreeSet::new();
    for page_ov in &opts.pages {
        let page = ctx
            .document
            .pages
            .get(page_ov.page_index)
            .ok_or_else(|| {
                PdfWasmError::page_out_of_range(page_ov.page_index, ctx.document.pages.len())
            })?;

        let max_w = page.media_box.width + 2.0;
        let max_h = page.media_box.height + 2.0;

        for word in &page_ov.words {
            if word.rect_pt.width <= 0.0 || word.rect_pt.height <= 0.0 {
                return Err(PdfWasmError::ocr_alignment_invalid(
                    page_ov.page_index,
                    "OCR word box width and height must be positive",
                ));
            }
            if word.rect_pt.x < page.media_box.x - 2.0
                || word.rect_pt.y < page.media_box.y - 2.0
                || word.rect_pt.x > page.media_box.x + max_w
                || word.rect_pt.y > page.media_box.y + max_h
            {
                return Err(PdfWasmError::ocr_alignment_invalid(
                    page_ov.page_index,
                    "OCR word box coordinates fall outside page MediaBox",
                ));
            }
            for ch in word.text.chars() {
                chars.insert(ch);
            }
        }
    }

    if chars.is_empty() {
        chars.insert(' ');
    }

    let mut doc = ctx.document.clone();
    let mut next_id = doc.objects.keys().map(|k| k.0).max().unwrap_or(0) + 1;
    let font_name = opts.font_family.as_deref().unwrap_or("OcrSans");
    let subset = check_glyph_coverage_and_subset(
        EMBEDDED_FONT_BYTES,
        font_name,
        &chars,
        &mut doc.objects,
        &mut next_id,
    )?;

    let overwrite = opts.overwrite_existing.unwrap_or(true);
    let mut total_decompressed = 0usize;

    for page_ov in &opts.pages {
        let page = &doc.pages[page_ov.page_index];
        let page_id = page.obj_id;

        if !overwrite {
            let mut has_ocr = false;
            if let Some(PdfObject::Dict(pd)) = doc.get_obj(page_id) {
                if let Some(c_ref) = pd.get("Contents").and_then(PdfObject::as_ref) {
                    if let Some(PdfObject::Stream { dict, data }) = doc.get_obj(c_ref) {
                        if let Ok(raw) = decode_stream_bounded(
                            dict,
                            data,
                            c_ref,
                            &ctx.security,
                            false,
                            &crate::ResolvedLimits::default(),
                            &mut total_decompressed,
                        ) {
                            if raw.windows(8).any(|w| w == b"/OcrText") {
                                has_ocr = true;
                            }
                        }
                    }
                }
            }
            if has_ocr {
                continue;
            }
        }

        let mut ops = String::from("q\n/OcrText BMC\nBT\n3 Tr\n");
        for word in &page_ov.words {
            if word.text.trim().is_empty() {
                continue;
            }
            let font_size = (word.rect_pt.height * 0.85).max(1.0);
            let measured = measure_text_pt(
                &word.text,
                font_size,
                &subset.char_to_gid,
                &subset.glyph_widths_1000,
            )
            .max(0.1);
            let tz = ((word.rect_pt.width / measured) * 100.0).clamp(20.0, 500.0);
            let hex = encode_text_as_hex_gids(&word.text, &subset.char_to_gid);
            ops.push_str(&format!(
                "/F_OCR {:.2} Tf\n{:.2} Tz\n1 0 0 1 {:.2} {:.2} Tm\n{} Tj\n",
                font_size, tz, word.rect_pt.x, word.rect_pt.y, hex
            ));
        }
        ops.push_str("ET\nEMC\nQ\n");

        let ocr_stream_id: PdfObjId = (next_id, 0);
        next_id += 1;
        let stream_bytes = ops.into_bytes();
        let mut s_dict = BTreeMap::new();
        s_dict.insert(
            "Length".to_string(),
            PdfObject::Int(stream_bytes.len() as i64),
        );
        doc.objects.insert(
            ocr_stream_id,
            PdfObject::Stream {
                dict: s_dict,
                data: stream_bytes,
            },
        );

        let existing_contents = match doc.objects.get(&page_id) {
            Some(PdfObject::Dict(pd)) => pd.get("Contents").cloned(),
            _ => None,
        };
        let new_contents = match existing_contents {
            Some(PdfObject::Array(mut arr)) => {
                arr.push(PdfObject::Ref(ocr_stream_id.0, ocr_stream_id.1));
                PdfObject::Array(arr)
            }
            Some(PdfObject::Ref(a, b)) => PdfObject::Array(vec![
                PdfObject::Ref(a, b),
                PdfObject::Ref(ocr_stream_id.0, ocr_stream_id.1),
            ]),
            _ => PdfObject::Ref(ocr_stream_id.0, ocr_stream_id.1),
        };

        let res_ref_opt = match doc.objects.get(&page_id) {
            Some(PdfObject::Dict(pd)) => pd.get("Resources").and_then(PdfObject::as_ref),
            _ => None,
        };
        if let Some(res_id) = res_ref_opt {
            if let Some(PdfObject::Dict(res_dict)) = doc.objects.get_mut(&res_id) {
                match res_dict.get_mut("Font") {
                    Some(PdfObject::Dict(font_dict)) => {
                        font_dict.insert(
                            "F_OCR".to_string(),
                            PdfObject::Ref(subset.font_obj_id.0, subset.font_obj_id.1),
                        );
                    }
                    _ => {
                        let mut font_dict = BTreeMap::new();
                        font_dict.insert(
                            "F_OCR".to_string(),
                            PdfObject::Ref(subset.font_obj_id.0, subset.font_obj_id.1),
                        );
                        res_dict.insert("Font".to_string(), PdfObject::Dict(font_dict));
                    }
                }
            }
        } else if let Some(PdfObject::Dict(pd)) = doc.objects.get_mut(&page_id) {
            let mut res_dict = match pd.get("Resources").cloned() {
                Some(PdfObject::Dict(d)) => d,
                _ => BTreeMap::new(),
            };
            let mut font_dict = match res_dict.get("Font").cloned() {
                Some(PdfObject::Dict(d)) => d,
                _ => BTreeMap::new(),
            };
            font_dict.insert(
                "F_OCR".to_string(),
                PdfObject::Ref(subset.font_obj_id.0, subset.font_obj_id.1),
            );
            res_dict.insert("Font".to_string(), PdfObject::Dict(font_dict));
            pd.insert("Resources".to_string(), PdfObject::Dict(res_dict));
        }

        if let Some(PdfObject::Dict(pd)) = doc.objects.get_mut(&page_id) {
            pd.insert("Contents".to_string(), new_contents);
        }
    }

    Ok(serialize_pdf(&doc.objects, &doc.trailer))
}

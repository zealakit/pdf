use std::collections::{BTreeMap, BTreeSet};

use pdf_common::cycle_guard::ObjGraphGuard;
use pdf_common::error::PdfWasmError;
use serde::{Deserialize, Serialize};

use crate::decrypt::PdfPermissions;
use crate::parser::{
    decode_pdf_text_string, decode_stream_bounded, find_subslice, Lexer, PdfObjId, PdfObject,
};
use crate::store::PdfDocContext;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfRectPt {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfPageBoxes {
    pub media_box: PdfRectPt,
    pub crop_box: PdfRectPt,
    pub bleed_box: Option<PdfRectPt>,
    pub trim_box: Option<PdfRectPt>,
    pub art_box: Option<PdfRectPt>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfPageHeuristic {
    pub index: usize,
    pub width_pt: f64,
    pub height_pt: f64,
    pub rotation: u16,
    pub media_box: PdfRectPt,
    pub crop_box: PdfRectPt,
    pub bleed_box: Option<PdfRectPt>,
    pub trim_box: Option<PdfRectPt>,
    pub art_box: Option<PdfRectPt>,
    pub char_count: usize,
    pub image_count: usize,
    pub vector_op_count: usize,
    pub is_likely_scanned: bool,
    pub has_visual_graphics: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfMetadata {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
    pub creation_date: Option<String>,
    pub mod_date: Option<String>,
    pub trapped: Option<String>,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfInspection {
    pub pdf_version: String,
    pub page_count: usize,
    pub is_encrypted: bool,
    pub requires_password: bool,
    pub encryption_algorithm: &'static str,
    pub is_authenticated: bool,
    pub access_level: &'static str,
    pub repaired: bool,
    pub permissions: PdfPermissions,
    pub has_acro_form: bool,
    pub has_xfa: bool,
    pub has_outline: bool,
    pub has_digital_signatures: bool,
    pub existing_annotation_count: usize,
    pub metadata: PdfMetadata,
    pub pages: Vec<PdfPageHeuristic>,
    pub byte_length: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfOutlineNode {
    pub id: String,
    pub title: String,
    pub page_index: Option<usize>,
    pub dest_top_pt: Option<f64>,
    pub dest_left_pt: Option<f64>,
    pub zoom: Option<f64>,
    pub children: Vec<PdfOutlineNode>,
}

pub fn get_page_boxes(ctx: &PdfDocContext, page_index: usize) -> Result<PdfPageBoxes, PdfWasmError> {
    let page_count = ctx.document.pages.len();
    let page = ctx.document.pages.get(page_index).ok_or_else(|| {
        PdfWasmError::new(
            "PDF3001_PAGE_OUT_OF_RANGE",
            pdf_common::error::PdfDomain::Extract,
            true,
            format!("Page index {page_index} out of range (pageCount={page_count})."),
            serde_json::json!({ "pageIndex": page_index, "pageCount": page_count }),
        )
    })?;
    let box_to_rect = |b: crate::parser::PdfBox| PdfRectPt {
        x: b.x,
        y: b.y,
        width: b.width,
        height: b.height,
    };
    Ok(PdfPageBoxes {
        media_box: box_to_rect(page.media_box),
        crop_box: box_to_rect(page.crop_box),
        bleed_box: page.bleed_box.map(box_to_rect),
        trim_box: page.trim_box.map(box_to_rect),
        art_box: page.art_box.map(box_to_rect),
    })
}

pub fn inspect_document(ctx: &PdfDocContext) -> Result<PdfInspection, PdfWasmError> {
    let model = &ctx.document;
    let mut total_decompressed = 0usize;

    let root_dict = model
        .trailer
        .get("Root")
        .and_then(|o| model.resolve_dict(o));

    let catalog_lang = root_dict
        .and_then(|r| r.get("Lang"))
        .and_then(|v| model.resolve(v).as_bytes())
        .map(decode_pdf_text_string);

    let mut metadata = model
        .trailer
        .get("Info")
        .and_then(|o| model.resolve_dict(o))
        .map(|info| {
            let get_str = |k: &str| {
                info.get(k)
                    .and_then(|v| model.resolve(v).as_bytes())
                    .map(decode_pdf_text_string)
            };
            let trapped = info.get("Trapped").and_then(|v| match model.resolve(v) {
                PdfObject::Name(n) => Some(n.clone()),
                PdfObject::Str(b) => Some(decode_pdf_text_string(b)),
                _ => None,
            });
            PdfMetadata {
                title: get_str("Title"),
                author: get_str("Author"),
                subject: get_str("Subject"),
                keywords: get_str("Keywords"),
                creator: get_str("Creator"),
                producer: get_str("Producer"),
                creation_date: get_str("CreationDate"),
                mod_date: get_str("ModDate"),
                trapped,
                language: catalog_lang.clone(),
            }
        })
        .unwrap_or_default();
    if metadata.language.is_none() {
        metadata.language = catalog_lang;
    }

    let acro_dict = root_dict
        .and_then(|r| r.get("AcroForm"))
        .and_then(|o| model.resolve_dict(o));
    let has_acro_form = acro_dict
        .and_then(|a| a.get("Fields"))
        .and_then(|o| model.resolve(o).as_array())
        .is_some_and(|fields| !fields.is_empty());
    let has_xfa = acro_dict.is_some_and(|a| a.contains_key("XFA"));
    let has_outline = root_dict
        .and_then(|r| r.get("Outlines"))
        .and_then(|o| model.resolve_dict(o))
        .is_some_and(|o| o.contains_key("First"));

    let is_sig_dict = |d: &BTreeMap<String, PdfObject>| -> bool {
        if d.get("FT").and_then(PdfObject::as_name) == Some("Sig") {
            if let Some(v_dict) = d.get("V").and_then(|v| model.resolve_dict(v)) {
                return v_dict.contains_key("ByteRange")
                    || v_dict.get("Type").and_then(PdfObject::as_name) == Some("Sig");
            }
            return true;
        }
        d.get("Type").and_then(PdfObject::as_name) == Some("Sig") && d.contains_key("ByteRange")
    };

    let mut has_digital_signatures = acro_dict
        .and_then(|a| a.get("Fields"))
        .and_then(|o| model.resolve(o).as_array())
        .is_some_and(|fields| {
            fields
                .iter()
                .filter_map(|f| model.resolve_dict(f))
                .any(&is_sig_dict)
        });

    let mut existing_annotation_count = 0usize;
    for p in &model.pages {
        if let Some(page_dict) = model.get_obj(p.obj_id).and_then(|o| model.resolve_dict(o)) {
            if let Some(annots) = page_dict.get("Annots").and_then(|o| model.resolve(o).as_array()) {
                for a_ref in annots {
                    if let Some(adict) = model.resolve_dict(a_ref) {
                        if is_sig_dict(adict) {
                            has_digital_signatures = true;
                            existing_annotation_count += 1;
                        } else if adict.get("Subtype").and_then(PdfObject::as_name) != Some("Widget") {
                            existing_annotation_count += 1;
                        }
                    }
                }
            }
        }
    }

    let mut pages = Vec::with_capacity(model.pages.len());
    for (idx, p) in model.pages.iter().enumerate() {
        let mut char_count = 0usize;
        let mut image_count = 0usize;
        let mut vector_op_count = 0usize;

        for (cid, sdict, raw_stream) in &p.contents {
            let decoded = decode_stream_bounded(
                sdict,
                raw_stream,
                *cid,
                &ctx.security,
                false,
                &model.limits,
                &mut total_decompressed,
            )?;
            let (c, i, v) = analyze_content_stream(&decoded, &p.image_xobject_names);
            char_count += c;
            image_count += i;
            vector_op_count += v;
        }

        let is_likely_scanned = char_count < 20 && image_count >= 1;
        let has_visual_graphics = image_count >= 1 || vector_op_count >= 40;
        let effective = p.crop_box;
        let (width_pt, height_pt) = if p.rotation == 90 || p.rotation == 270 {
            (effective.height, effective.width)
        } else {
            (effective.width, effective.height)
        };

        let box_to_rect = |b: crate::parser::PdfBox| PdfRectPt {
            x: b.x,
            y: b.y,
            width: b.width,
            height: b.height,
        };

        pages.push(PdfPageHeuristic {
            index: idx,
            width_pt,
            height_pt,
            rotation: p.rotation,
            media_box: box_to_rect(p.media_box),
            crop_box: box_to_rect(p.crop_box),
            bleed_box: p.bleed_box.map(box_to_rect),
            trim_box: p.trim_box.map(box_to_rect),
            art_box: p.art_box.map(box_to_rect),
            char_count,
            image_count,
            vector_op_count,
            is_likely_scanned,
            has_visual_graphics,
        });
    }

    Ok(PdfInspection {
        pdf_version: model.version.clone(),
        page_count: pages.len(),
        is_encrypted: ctx.security.is_encrypted,
        requires_password: ctx.security.requires_password,
        encryption_algorithm: ctx.security.encryption_algorithm(),
        is_authenticated: ctx.security.is_authenticated(),
        access_level: ctx.security.access_level(),
        repaired: model.repaired,
        permissions: ctx.security.permissions,
        has_acro_form,
        has_xfa,
        has_outline,
        has_digital_signatures,
        existing_annotation_count,
        metadata,
        pages,
        byte_length: model.byte_length,
    })
}

fn analyze_content_stream(
    stream: &[u8],
    image_xobjects: &BTreeSet<String>,
) -> (usize, usize, usize) {
    let mut char_count = 0usize;
    let mut image_count = 0usize;
    let mut vector_op_count = 0usize;

    // Count inline images (`BI ... ID`)
    let mut scan = 0usize;
    while let Some(rel) = find_subslice(&stream[scan..], b"BI") {
        let p = scan + rel;
        let before_ok = p == 0 || stream[p - 1].is_ascii_whitespace();
        let after_ok = stream.get(p + 2).is_some_and(|b| b.is_ascii_whitespace());
        if before_ok && after_ok {
            image_count += 1;
        }
        scan = p + 2;
    }

    let mut lex = Lexer::new(stream, 0);
    let mut operands: Vec<PdfObject> = Vec::new();
    while let Some(obj) = lex.parse_object(0) {
        if let PdfObject::Name(ref op) = obj {
            // Distinguish literal `/Name` from operator keyword by checking previous non-ws byte
            // Lexer returns Name for both `/Name` and bare keywords; bare keywords never start with `/`
            // in raw bytes, so check if `operands` is consumed by known operators:
            match op.as_str() {
                "Tj" | "'" | "\"" => {
                    for arg in &operands {
                        if let PdfObject::Str(bytes) = arg {
                            char_count += bytes.len().max(1);
                        }
                    }
                    operands.clear();
                    continue;
                }
                "TJ" => {
                    for arg in &operands {
                        if let PdfObject::Array(arr) = arg {
                            for item in arr {
                                if let PdfObject::Str(bytes) = item {
                                    char_count += bytes.len();
                                }
                            }
                        }
                    }
                    operands.clear();
                    continue;
                }
                "Do" => {
                    if let Some(PdfObject::Name(xname)) = operands.last() {
                        if image_xobjects.contains(xname) {
                            image_count += 1;
                        }
                    }
                    operands.clear();
                    continue;
                }
                "m" | "l" | "c" | "v" | "y" | "re" | "S" | "s" | "f" | "F" | "f*" | "B"
                | "B*" | "b" | "b*" => {
                    vector_op_count += 1;
                    operands.clear();
                    continue;
                }
                "q" | "Q" | "cm" | "BT" | "ET" | "Tf" | "Td" | "TD" | "Tm" | "T*" | "rg"
                | "RG" | "g" | "G" | "k" | "K" | "w" | "J" | "j" | "M" | "d" | "gs" | "n"
                | "W" | "W*" | "h" => {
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

    (char_count, image_count, vector_op_count)
}

pub fn extract_outline(ctx: &PdfDocContext) -> Result<Vec<PdfOutlineNode>, PdfWasmError> {
    let model = &ctx.document;
    let Some(root_dict) = model
        .trailer
        .get("Root")
        .and_then(|o| model.resolve_dict(o))
    else {
        return Ok(Vec::new());
    };
    let Some(outlines_dict) = root_dict
        .get("Outlines")
        .and_then(|o| model.resolve_dict(o))
    else {
        return Ok(Vec::new());
    };
    let Some(first_id) = outlines_dict.get("First").and_then(PdfObject::as_ref) else {
        return Ok(Vec::new());
    };

    let mut page_lookup: BTreeMap<PdfObjId, usize> = BTreeMap::new();
    for (idx, p) in model.pages.iter().enumerate() {
        page_lookup.insert(p.obj_id, idx);
    }

    let mut guard = ObjGraphGuard::new(model.limits.max_object_depth);
    let mut counter = 0usize;
    walk_outline_siblings(ctx, first_id, 0, &page_lookup, &mut guard, &mut counter)
}

fn walk_outline_siblings(
    ctx: &PdfDocContext,
    start_id: PdfObjId,
    depth: usize,
    page_lookup: &BTreeMap<PdfObjId, usize>,
    guard: &mut ObjGraphGuard,
    counter: &mut usize,
) -> Result<Vec<PdfOutlineNode>, PdfWasmError> {
    let model = &ctx.document;
    let mut nodes = Vec::new();
    let mut cur = Some(start_id);

    while let Some(id) = cur {
        guard.enter(id.0, id.1, depth)?;
        let Some(dict) = model.get_obj(id).and_then(|o| model.resolve_dict(o)) else {
            break;
        };
        let title = dict
            .get("Title")
            .and_then(|o| model.resolve(o).as_bytes())
            .map(decode_pdf_text_string)
            .unwrap_or_default();

        let dest_arr = dict
            .get("Dest")
            .and_then(|o| model.resolve(o).as_array())
            .or_else(|| {
                dict.get("A")
                    .and_then(|o| model.resolve_dict(o))
                    .and_then(|a| a.get("D"))
                    .and_then(|o| model.resolve(o).as_array())
            });

        let (page_index, dest_left_pt, dest_top_pt, zoom) = parse_dest(dest_arr, page_lookup);

        let children = if let Some(child_id) = dict.get("First").and_then(PdfObject::as_ref) {
            walk_outline_siblings(ctx, child_id, depth + 1, page_lookup, guard, counter)?
        } else {
            Vec::new()
        };

        *counter += 1;
        nodes.push(PdfOutlineNode {
            id: format!("outline-{}-{}-{}", id.0, id.1, *counter),
            title,
            page_index,
            dest_top_pt,
            dest_left_pt,
            zoom,
            children,
        });

        cur = dict.get("Next").and_then(PdfObject::as_ref);
    }

    Ok(nodes)
}

fn parse_dest(
    arr: Option<&[PdfObject]>,
    page_lookup: &BTreeMap<PdfObjId, usize>,
) -> (Option<usize>, Option<f64>, Option<f64>, Option<f64>) {
    let Some(a) = arr else {
        return (None, None, None, None);
    };
    let page_index = a.first().and_then(|o| match o {
        PdfObject::Ref(obj, gen) => page_lookup.get(&(*obj, *gen)).copied(),
        PdfObject::Int(i) => usize::try_from(*i).ok(),
        _ => None,
    });
    let mode = a.get(1).and_then(PdfObject::as_name);
    match mode {
        Some("XYZ") => {
            let left = a.get(2).and_then(PdfObject::as_f64);
            let top = a.get(3).and_then(PdfObject::as_f64);
            let zoom = a.get(4).and_then(PdfObject::as_f64);
            (page_index, left, top, zoom)
        }
        Some("FitH") | Some("FitBH") => {
            let top = a.get(2).and_then(PdfObject::as_f64);
            (page_index, None, top, None)
        }
        _ => (page_index, None, None, None),
    }
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageFilterOpts {
    pub pages: Option<Vec<usize>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfPointOut {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PdfAnnotationOutput {
    #[serde(rename_all = "camelCase")]
    Highlight {
        id: String,
        page_uid: String,
        page_index: usize,
        rects_pt: Vec<PdfRectPt>,
        color: String,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Underline {
        id: String,
        page_uid: String,
        page_index: usize,
        rects_pt: Vec<PdfRectPt>,
        color: String,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Strikeout {
        id: String,
        page_uid: String,
        page_index: usize,
        rects_pt: Vec<PdfRectPt>,
        color: String,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Note {
        id: String,
        page_uid: String,
        page_index: usize,
        point_pt: PdfPointOut,
        content: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        author: Option<String>,
        color: String,
    },
    #[serde(rename_all = "camelCase")]
    FreeText {
        id: String,
        page_uid: String,
        page_index: usize,
        rect_pt: PdfRectPt,
        text: String,
        font_size_pt: f64,
        color: String,
    },
    #[serde(rename_all = "camelCase")]
    Ink {
        id: String,
        page_uid: String,
        page_index: usize,
        strokes: Vec<Vec<PdfPointOut>>,
        stroke_width_pt: f64,
        color: String,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Rect {
        id: String,
        page_uid: String,
        page_index: usize,
        start_pt: PdfPointOut,
        end_pt: PdfPointOut,
        stroke_width_pt: f64,
        stroke_color: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        fill_color: Option<String>,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Ellipse {
        id: String,
        page_uid: String,
        page_index: usize,
        start_pt: PdfPointOut,
        end_pt: PdfPointOut,
        stroke_width_pt: f64,
        stroke_color: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        fill_color: Option<String>,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Arrow {
        id: String,
        page_uid: String,
        page_index: usize,
        start_pt: PdfPointOut,
        end_pt: PdfPointOut,
        stroke_width_pt: f64,
        stroke_color: String,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Line {
        id: String,
        page_uid: String,
        page_index: usize,
        start_pt: PdfPointOut,
        end_pt: PdfPointOut,
        stroke_width_pt: f64,
        stroke_color: String,
        opacity: f64,
    },
    #[serde(rename_all = "camelCase")]
    Stamp {
        id: String,
        page_uid: String,
        page_index: usize,
        rect_pt: PdfRectPt,
        label: String,
        color: String,
    },
    #[serde(rename_all = "camelCase")]
    Signature {
        id: String,
        page_uid: String,
        page_index: usize,
        rect_pt: PdfRectPt,
        #[serde(skip_serializing_if = "Option::is_none")]
        signer_name: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        signed_at_iso: Option<String>,
    },
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfPageImageInfo {
    pub image_id: String,
    pub page_index: usize,
    pub name: String,
    pub rect_pt: PdfRectPt,
    pub width_px: usize,
    pub height_px: usize,
    pub color_space: String,
    pub bits_per_component: usize,
}

fn color_from_dict(d: &BTreeMap<String, PdfObject>, key: &str) -> Option<String> {
    let arr = d.get(key)?.as_array()?;
    if arr.len() >= 3 {
        let r = (arr[0].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
        let g = (arr[1].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
        let b = (arr[2].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
        Some(format!("#{r:02x}{g:02x}{b:02x}"))
    } else {
        None
    }
}

fn rect_from_dict(d: &BTreeMap<String, PdfObject>) -> PdfRectPt {
    if let Some(arr) = d.get("Rect").and_then(PdfObject::as_array) {
        if arr.len() >= 4 {
            let x0 = arr[0].as_f64().unwrap_or(0.0);
            let y0 = arr[1].as_f64().unwrap_or(0.0);
            let x1 = arr[2].as_f64().unwrap_or(0.0);
            let y1 = arr[3].as_f64().unwrap_or(0.0);
            return PdfRectPt {
                x: x0.min(x1),
                y: y0.min(y1),
                width: (x1 - x0).abs(),
                height: (y1 - y0).abs(),
            };
        }
    }
    PdfRectPt {
        x: 0.0,
        y: 0.0,
        width: 0.0,
        height: 0.0,
    }
}

fn resolve_target_pages(
    page_count: usize,
    pages: Option<&[usize]>,
) -> Result<Vec<usize>, PdfWasmError> {
    match pages {
        Some(list) => {
            for &idx in list {
                if idx >= page_count {
                    return Err(PdfWasmError::page_out_of_range(idx, page_count));
                }
            }
            Ok(list.to_vec())
        }
        None => Ok((0..page_count).collect()),
    }
}

pub fn get_annotations(
    ctx: &PdfDocContext,
    opts: &PageFilterOpts,
) -> Result<Vec<PdfAnnotationOutput>, PdfWasmError> {
    let model = &ctx.document;
    let target_pages = resolve_target_pages(model.pages.len(), opts.pages.as_deref())?;
    let mut out = Vec::new();

    for pidx in target_pages {
        let page = &model.pages[pidx];
        let Some(page_dict) = model.get_obj(page.obj_id).and_then(|o| model.resolve_dict(o)) else {
            continue;
        };
        let Some(annots) = page_dict.get("Annots").and_then(|o| model.resolve(o).as_array()) else {
            continue;
        };
        let page_uid = format!("p{pidx}");
        for (a_idx, a_obj) in annots.iter().enumerate() {
            let obj_ref = a_obj.as_ref();
            let Some(adict) = model.resolve_dict(a_obj) else {
                continue;
            };
            let subtype = adict.get("Subtype").and_then(PdfObject::as_name).unwrap_or("");
            let id = adict
                .get("NM")
                .and_then(|o| model.resolve(o).as_bytes())
                .map(decode_pdf_text_string)
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| match obj_ref {
                    Some((o, g)) => format!("existing_p{pidx}_{o}_{g}"),
                    None => format!("existing_p{pidx}_inline_{a_idx}"),
                });
            let color = color_from_dict(adict, "C").unwrap_or_else(|| "#facc15".to_string());
            let opacity = adict
                .get("CA")
                .and_then(PdfObject::as_f64)
                .unwrap_or(1.0);
            let rect = rect_from_dict(adict);

            match subtype {
                "Highlight" => out.push(PdfAnnotationOutput::Highlight {
                    id,
                    page_uid: page_uid.clone(),
                    page_index: pidx,
                    rects_pt: vec![rect],
                    color,
                    opacity,
                }),
                "Underline" => out.push(PdfAnnotationOutput::Underline {
                    id,
                    page_uid: page_uid.clone(),
                    page_index: pidx,
                    rects_pt: vec![rect],
                    color,
                    opacity,
                }),
                "StrikeOut" => out.push(PdfAnnotationOutput::Strikeout {
                    id,
                    page_uid: page_uid.clone(),
                    page_index: pidx,
                    rects_pt: vec![rect],
                    color,
                    opacity,
                }),
                "Text" => {
                    let content = adict
                        .get("Contents")
                        .and_then(|o| model.resolve(o).as_bytes())
                        .map(decode_pdf_text_string)
                        .unwrap_or_default();
                    let author = adict
                        .get("T")
                        .and_then(|o| model.resolve(o).as_bytes())
                        .map(decode_pdf_text_string);
                    out.push(PdfAnnotationOutput::Note {
                        id,
                        page_uid: page_uid.clone(),
                        page_index: pidx,
                        point_pt: PdfPointOut { x: rect.x, y: rect.y },
                        content,
                        author,
                        color,
                    });
                }
                "FreeText" => {
                    let text = adict
                        .get("Contents")
                        .and_then(|o| model.resolve(o).as_bytes())
                        .map(decode_pdf_text_string)
                        .unwrap_or_default();
                    out.push(PdfAnnotationOutput::FreeText {
                        id,
                        page_uid: page_uid.clone(),
                        page_index: pidx,
                        rect_pt: rect,
                        text,
                        font_size_pt: 12.0,
                        color,
                    });
                }
                "Ink" => {
                    let mut strokes = Vec::new();
                    if let Some(list) = adict.get("InkList").and_then(|o| model.resolve(o).as_array()) {
                        for item in list {
                            if let Some(coords) = model.resolve(item).as_array() {
                                let mut pts = Vec::new();
                                for pair in coords.as_chunks::<2>().0 {
                                    if let (Some(x), Some(y)) = (pair[0].as_f64(), pair[1].as_f64()) {
                                        pts.push(PdfPointOut { x, y });
                                    }
                                }
                                if !pts.is_empty() {
                                    strokes.push(pts);
                                }
                            }
                        }
                    }
                    out.push(PdfAnnotationOutput::Ink {
                        id,
                        page_uid: page_uid.clone(),
                        page_index: pidx,
                        strokes,
                        stroke_width_pt: 2.0,
                        color,
                        opacity,
                    });
                }
                "Square" => out.push(PdfAnnotationOutput::Rect {
                    id,
                    page_uid: page_uid.clone(),
                    page_index: pidx,
                    start_pt: PdfPointOut { x: rect.x, y: rect.y },
                    end_pt: PdfPointOut {
                        x: rect.x + rect.width,
                        y: rect.y + rect.height,
                    },
                    stroke_width_pt: 1.5,
                    stroke_color: color,
                    fill_color: color_from_dict(adict, "IC"),
                    opacity,
                }),
                "Circle" => out.push(PdfAnnotationOutput::Ellipse {
                    id,
                    page_uid: page_uid.clone(),
                    page_index: pidx,
                    start_pt: PdfPointOut { x: rect.x, y: rect.y },
                    end_pt: PdfPointOut {
                        x: rect.x + rect.width,
                        y: rect.y + rect.height,
                    },
                    stroke_width_pt: 1.5,
                    stroke_color: color,
                    fill_color: color_from_dict(adict, "IC"),
                    opacity,
                }),
                "Line" => {
                    let (start_pt, end_pt) = if let Some(l) = adict.get("L").and_then(PdfObject::as_array) {
                        if l.len() >= 4 {
                            (
                                PdfPointOut {
                                    x: l[0].as_f64().unwrap_or(rect.x),
                                    y: l[1].as_f64().unwrap_or(rect.y),
                                },
                                PdfPointOut {
                                    x: l[2].as_f64().unwrap_or(rect.x + rect.width),
                                    y: l[3].as_f64().unwrap_or(rect.y + rect.height),
                                },
                            )
                        } else {
                            (
                                PdfPointOut { x: rect.x, y: rect.y },
                                PdfPointOut { x: rect.x + rect.width, y: rect.y + rect.height },
                            )
                        }
                    } else {
                        (
                            PdfPointOut { x: rect.x, y: rect.y },
                            PdfPointOut { x: rect.x + rect.width, y: rect.y + rect.height },
                        )
                    };
                    let has_arrow = adict
                        .get("LE")
                        .and_then(PdfObject::as_array)
                        .is_some_and(|le| {
                            le.iter().any(|item| {
                                matches!(
                                    item.as_name(),
                                    Some("OpenArrow") | Some("ClosedArrow")
                                )
                            })
                        });
                    if has_arrow {
                        out.push(PdfAnnotationOutput::Arrow {
                            id,
                            page_uid: page_uid.clone(),
                            page_index: pidx,
                            start_pt,
                            end_pt,
                            stroke_width_pt: 1.5,
                            stroke_color: color,
                            opacity,
                        });
                    } else {
                        out.push(PdfAnnotationOutput::Line {
                            id,
                            page_uid: page_uid.clone(),
                            page_index: pidx,
                            start_pt,
                            end_pt,
                            stroke_width_pt: 1.5,
                            stroke_color: color,
                            opacity,
                        });
                    }
                }
                "Stamp" => {
                    let label = adict
                        .get("Contents")
                        .and_then(|o| model.resolve(o).as_bytes())
                        .map(decode_pdf_text_string)
                        .or_else(|| {
                            adict
                                .get("Name")
                                .and_then(PdfObject::as_name)
                                .map(str::to_string)
                        })
                        .unwrap_or_else(|| "STAMP".to_string());
                    out.push(PdfAnnotationOutput::Stamp {
                        id,
                        page_uid: page_uid.clone(),
                        page_index: pidx,
                        rect_pt: rect,
                        label,
                        color,
                    });
                }
                "Widget" if adict.get("FT").and_then(PdfObject::as_name) == Some("Sig") => {
                    let signer_name = adict
                        .get("T")
                        .and_then(|o| model.resolve(o).as_bytes())
                        .map(decode_pdf_text_string);
                    let signed_at_iso = adict
                        .get("M")
                        .and_then(|o| model.resolve(o).as_bytes())
                        .map(decode_pdf_text_string);
                    out.push(PdfAnnotationOutput::Signature {
                        id,
                        page_uid: page_uid.clone(),
                        page_index: pidx,
                        rect_pt: rect,
                        signer_name,
                        signed_at_iso,
                    });
                }
                _ => {}
            }
        }
    }
    Ok(out)
}

pub fn get_page_images(
    ctx: &PdfDocContext,
    opts: &PageFilterOpts,
) -> Result<Vec<PdfPageImageInfo>, PdfWasmError> {
    let model = &ctx.document;
    let target_pages = resolve_target_pages(model.pages.len(), opts.pages.as_deref())?;
    let mut out = Vec::new();
    let mut total_decompressed = 0usize;

    for pidx in target_pages {
        let page = &model.pages[pidx];
        let Some(page_dict) = model.get_obj(page.obj_id).and_then(|o| model.resolve_dict(o)) else {
            continue;
        };
        let Some(xobjs) = page_dict
            .get("Resources")
            .and_then(|o| model.resolve_dict(o))
            .and_then(|r| r.get("XObject"))
            .and_then(|o| model.resolve_dict(o))
        else {
            continue;
        };

        let mut placements: BTreeMap<String, PdfRectPt> = BTreeMap::new();
        for (cid, sdict, raw_stream) in &page.contents {
            if let Ok(decoded) = decode_stream_bounded(
                sdict,
                raw_stream,
                *cid,
                &ctx.security,
                false,
                &model.limits,
                &mut total_decompressed,
            ) {
                let mut lex = Lexer::new(&decoded, 0);
                let mut operands: Vec<PdfObject> = Vec::new();
                let mut ctm_stack: Vec<[f64; 6]> = vec![[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]];
                while let Some(obj) = lex.parse_object(0) {
                    if let PdfObject::Name(ref op) = obj {
                        match op.as_str() {
                            "q" => {
                                let top = *ctm_stack.last().unwrap_or(&[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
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
                                let cur = *ctm_stack.last().unwrap_or(&[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                                if let Some(top) = ctm_stack.last_mut() {
                                    *top = [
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
                            "Do" => {
                                if let Some(PdfObject::Name(xname)) = operands.last() {
                                    let ctm = *ctm_stack.last().unwrap_or(&[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
                                    placements.entry(xname.clone()).or_insert(PdfRectPt {
                                        x: ctm[4],
                                        y: ctm[5],
                                        width: ctm[0].hypot(ctm[1]),
                                        height: ctm[2].hypot(ctm[3]),
                                    });
                                }
                                operands.clear();
                                continue;
                            }
                            _ => {}
                        }
                    }
                    operands.push(obj);
                    if operands.len() > 32 {
                        operands.drain(..16);
                    }
                }
            }
        }

        for (name, val) in xobjs {
            let Some(xdict) = model.resolve_dict(val) else {
                continue;
            };
            if xdict.get("Subtype").and_then(PdfObject::as_name) != Some("Image") {
                continue;
            }
            let width_px = xdict.get("Width").and_then(PdfObject::as_i64).unwrap_or(0).max(0) as usize;
            let height_px = xdict.get("Height").and_then(PdfObject::as_i64).unwrap_or(0).max(0) as usize;
            let bits_per_component = xdict
                .get("BitsPerComponent")
                .and_then(PdfObject::as_i64)
                .unwrap_or(8)
                .max(1) as usize;
            let color_space = match xdict.get("ColorSpace") {
                Some(PdfObject::Name(cs)) => cs.clone(),
                Some(PdfObject::Array(arr)) => arr
                    .first()
                    .and_then(PdfObject::as_name)
                    .unwrap_or("DeviceRGB")
                    .to_string(),
                _ => "DeviceRGB".to_string(),
            };
            let rect_pt = placements.get(name).cloned().unwrap_or(PdfRectPt {
                x: 0.0,
                y: 0.0,
                width: width_px as f64,
                height: height_px as f64,
            });
            out.push(PdfPageImageInfo {
                image_id: format!("img_p{pidx}_{name}"),
                page_index: pidx,
                name: name.clone(),
                rect_pt,
                width_px,
                height_px,
                color_space,
                bits_per_component,
            });
        }
    }
    Ok(out)
}

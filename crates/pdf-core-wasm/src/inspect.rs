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
pub struct PdfPageHeuristic {
    pub index: usize,
    pub width_pt: f64,
    pub height_pt: f64,
    pub rotation: u16,
    pub media_box: PdfRectPt,
    pub crop_box: PdfRectPt,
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
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PdfInspection {
    pub pdf_version: String,
    pub page_count: usize,
    pub is_encrypted: bool,
    pub requires_password: bool,
    pub repaired: bool,
    pub permissions: PdfPermissions,
    pub has_acro_form: bool,
    pub has_xfa: bool,
    pub has_outline: bool,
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

pub fn inspect_document(ctx: &PdfDocContext) -> Result<PdfInspection, PdfWasmError> {
    let model = &ctx.document;
    let mut total_decompressed = 0usize;

    let metadata = model
        .trailer
        .get("Info")
        .and_then(|o| model.resolve_dict(o))
        .map(|info| {
            let get_str = |k: &str| {
                info.get(k)
                    .and_then(|v| model.resolve(v).as_bytes())
                    .map(decode_pdf_text_string)
            };
            PdfMetadata {
                title: get_str("Title"),
                author: get_str("Author"),
                subject: get_str("Subject"),
                keywords: get_str("Keywords"),
                creator: get_str("Creator"),
                producer: get_str("Producer"),
                creation_date: get_str("CreationDate"),
                mod_date: get_str("ModDate"),
            }
        })
        .unwrap_or_default();

    let root_dict = model
        .trailer
        .get("Root")
        .and_then(|o| model.resolve_dict(o));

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

        pages.push(PdfPageHeuristic {
            index: idx,
            width_pt,
            height_pt,
            rotation: p.rotation,
            media_box: PdfRectPt {
                x: p.media_box.x,
                y: p.media_box.y,
                width: p.media_box.width,
                height: p.media_box.height,
            },
            crop_box: PdfRectPt {
                x: p.crop_box.x,
                y: p.crop_box.y,
                width: p.crop_box.width,
                height: p.crop_box.height,
            },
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
        repaired: model.repaired,
        permissions: ctx.security.permissions,
        has_acro_form,
        has_xfa,
        has_outline,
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

use std::collections::{BTreeMap, BTreeSet};

use pdf_common::error::PdfWasmError;
use serde::Deserialize;

use crate::decrypt::require_permission;
use crate::fonts::{
    check_glyph_coverage_and_subset, encode_text_as_hex_gids, resolve_font_bytes,
};
use crate::inspect::PdfRectPt;
use crate::manipulate::{serialize_pdf, strip_dangerous_actions};
use crate::parser::{PdfObjId, PdfObject};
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
    Highlight {
        id: String,
        page_index: usize,
        rects_pt: Vec<PdfRectPt>,
        color: String,
        opacity: f64,
    },
    Underline {
        id: String,
        page_index: usize,
        rects_pt: Vec<PdfRectPt>,
        color: String,
        opacity: f64,
    },
    Strikeout {
        id: String,
        page_index: usize,
        rects_pt: Vec<PdfRectPt>,
        color: String,
        opacity: f64,
    },
    Note {
        id: String,
        page_index: usize,
        point_pt: PdfPoint,
        content: String,
        author: Option<String>,
        color: String,
    },
    FreeText {
        id: String,
        page_index: usize,
        rect_pt: PdfRectPt,
        text: String,
        font_size_pt: f64,
        color: String,
    },
    Ink {
        id: String,
        page_index: usize,
        strokes: Vec<Vec<PdfPoint>>,
        stroke_width_pt: f64,
        color: String,
        opacity: f64,
    },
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
    Arrow {
        id: String,
        page_index: usize,
        start_pt: PdfPoint,
        end_pt: PdfPoint,
        stroke_width_pt: f64,
        stroke_color: String,
        opacity: f64,
    },
    Line {
        id: String,
        page_index: usize,
        start_pt: PdfPoint,
        end_pt: PdfPoint,
        stroke_width_pt: f64,
        stroke_color: String,
        opacity: f64,
    },
    Stamp {
        id: String,
        page_index: usize,
        rect_pt: PdfRectPt,
        label: String,
        color: String,
    },
    Image {
        id: String,
        page_index: usize,
        rect_pt: PdfRectPt,
        image_bytes: Vec<u8>,
    },
    Signature {
        id: String,
        page_index: usize,
        rect_pt: PdfRectPt,
        image_bytes: Option<Vec<u8>>,
        strokes: Option<Vec<Vec<PdfPoint>>>,
        signer_name: Option<String>,
        signed_at_iso: Option<String>,
    },
    MeasureDistance {
        id: String,
        page_index: usize,
        points_pt: Vec<PdfPoint>,
        label_text: String,
        color: String,
    },
    MeasureArea {
        id: String,
        page_index: usize,
        points_pt: Vec<PdfPoint>,
        label_text: String,
        color: String,
    },
}

impl PdfAnnotationInput {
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

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyEditsOpts {
    pub page_order: Option<Vec<usize>>,
    pub page_rotations: Option<BTreeMap<usize, i32>>,
    pub annotations: Option<Vec<PdfAnnotationInput>>,
    pub flatten: Option<bool>,
    pub fonts: Option<BTreeMap<String, Vec<u8>>>,
    pub strip_dangerous_actions: Option<bool>,
}

fn parse_hex_rgb(hex: &str) -> (f64, f64, f64) {
    let clean = hex.trim().trim_start_matches('#');
    if clean.len() >= 6 {
        let r = u8::from_str_radix(&clean[0..2], 16).unwrap_or(0) as f64 / 255.0;
        let g = u8::from_str_radix(&clean[2..4], 16).unwrap_or(0) as f64 / 255.0;
        let b = u8::from_str_radix(&clean[4..6], 16).unwrap_or(0) as f64 / 255.0;
        (r, g, b)
    } else {
        (0.0, 0.0, 0.0)
    }
}

pub fn apply_edits_and_export(
    ctx: &PdfDocContext,
    opts: &ApplyEditsOpts,
) -> Result<Vec<u8>, PdfWasmError> {
    require_permission(&ctx.security, |p| p.can_annotate, "applyEditsAndExport")?;
    let model = &ctx.document;
    let page_count = model.pages.len();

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

    let mut objects = model.objects.clone();
    let trailer = model.trailer.clone();
    let mut next_id = objects.keys().map(|(o, _)| *o).max().unwrap_or(1) + 1;

    let empty_fonts = BTreeMap::new();
    let custom_fonts = opts.fonts.as_ref().unwrap_or(&empty_fonts);
    let font_bytes = resolve_font_bytes(custom_fonts, "default");
    let subset_font = check_glyph_coverage_and_subset(
        font_bytes,
        "default",
        &needed_chars,
        &mut objects,
        &mut next_id,
    )?;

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

    let flatten = opts.flatten.unwrap_or(false);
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
            let mut annot_refs = Vec::new();
            for ann in anns {
                let aid = (next_id, 0);
                next_id += 1;
                let adict = build_annot_dict(ann, page.obj_id);
                objects.insert(aid, PdfObject::Dict(adict));
                annot_refs.push(PdfObject::Ref(aid.0, 0));
            }
            if let Some(PdfObject::Dict(ref mut pd)) = objects.get_mut(&page.obj_id) {
                let mut existing = match pd.get("Annots").cloned() {
                    Some(PdfObject::Array(a)) => a,
                    _ => Vec::new(),
                };
                existing.extend(annot_refs);
                pd.insert("Annots".to_string(), PdfObject::Array(existing));
            }
        }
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

    if opts.strip_dangerous_actions.unwrap_or(true) {
        strip_dangerous_actions(&mut objects, &trailer);
    }

    Ok(serialize_pdf(&objects, &trailer))
}

fn build_annot_dict(ann: &PdfAnnotationInput, page_id: PdfObjId) -> BTreeMap<String, PdfObject> {
    let mut d = BTreeMap::new();
    d.insert("Type".to_string(), PdfObject::Name("Annot".to_string()));
    d.insert("P".to_string(), PdfObject::Ref(page_id.0, page_id.1));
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

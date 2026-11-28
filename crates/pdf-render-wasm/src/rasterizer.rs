use std::collections::BTreeSet;

use pdf_common::error::PdfWasmError;
use pdf_core_wasm::inspect::PdfRectPt;
use pdf_core_wasm::ocg::resolve_hidden_oc_keys_for_page;
use pdf_core_wasm::parser::{decode_stream_bounded, parse_pdf_document, Lexer, PdfBox, PdfObject};
use pdf_core_wasm::ResolvedLimits;
use serde::{Deserialize, Serialize};
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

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
        Some(hex) if hex.starts_with('#') && hex.len() >= 7 => {
            let r = u8::from_str_radix(&hex[1..3], 16).unwrap_or(255);
            let g = u8::from_str_radix(&hex[3..5], 16).unwrap_or(255);
            let b = u8::from_str_radix(&hex[5..7], 16).unwrap_or(255);
            Color::from_rgba8(r, g, b, 255)
        }
        _ => Color::WHITE,
    }
}

pub fn render_pdf_page(
    pdf_bytes: &[u8],
    page_index: usize,
    opts: &RenderOpts,
) -> Result<(Vec<u8>, RenderMeta), PdfWasmError> {
    let limits = ResolvedLimits::default();
    let (doc, sec) = parse_pdf_document(pdf_bytes, opts.password.as_deref(), &limits)?;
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

    // Transform PDF user space (origin bottom-left) -> top-left pixel space
    let xform = Transform::from_translate(-target_rect.x as f32, -(target_rect.y + target_rect.height) as f32)
        .post_scale(px_scale as f32, -(px_scale as f32));

    let hidden_oc_keys = resolve_hidden_oc_keys_for_page(
        &doc,
        page_index,
        opts.hidden_layer_ids.as_deref(),
        opts.visible_layer_ids.as_deref(),
    );

    let mut total_decompressed = 0usize;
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
        paint_content_stream(&decoded, xform, &hidden_oc_keys, &mut pixmap);
    }

    if opts.render_annotations.unwrap_or(true) {
        if let Some(pdict) = doc.get_obj(page.obj_id).and_then(|o| doc.resolve_dict(o)) {
            if let Some(annots) = pdict.get("Annots").and_then(|o| doc.resolve(o).as_array()) {
                for a in annots {
                    if let Some(adict) = doc.resolve_dict(a) {
                        if let Some(rect) = adict.get("Rect").and_then(|o| doc.resolve(o).as_array()) {
                            if rect.len() >= 4 {
                                let x0 = rect[0].as_f64().unwrap_or(0.0) as f32;
                                let y0 = rect[1].as_f64().unwrap_or(0.0) as f32;
                                let x1 = rect[2].as_f64().unwrap_or(0.0) as f32;
                                let y1 = rect[3].as_f64().unwrap_or(0.0) as f32;
                                if let Some(r) = tiny_skia::Rect::from_ltrb(
                                    x0.min(x1),
                                    y0.min(y1),
                                    x0.max(x1),
                                    y0.max(y1),
                                ) {
                                    let mut pb = PathBuilder::new();
                                    pb.push_rect(r);
                                    if let Some(path) = pb.finish() {
                                        let mut paint = Paint::default();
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

fn paint_content_stream(
    stream: &[u8],
    base_xform: Transform,
    hidden_oc_keys: &BTreeSet<String>,
    pixmap: &mut Pixmap,
) {
    let mut lex = Lexer::new(stream, 0);
    let mut operands: Vec<PdfObject> = Vec::new();
    let mut pb = PathBuilder::new();
    let mut fill_color = Color::BLACK;
    let mut stroke_color = Color::BLACK;
    let mut line_width = 1.0f32;
    let mut oc_hidden_stack: Vec<bool> = Vec::new();

    while let Some(obj) = lex.parse_object(0) {
        if let PdfObject::Name(ref op) = obj {
            let is_hidden = oc_hidden_stack.iter().any(|&h| h);
            match op.as_str() {
                "BDC" if operands.len() >= 2 => {
                    let hidden = matches!(
                        (&operands[operands.len() - 2], &operands[operands.len() - 1]),
                        (PdfObject::Name(tag), PdfObject::Name(key))
                            if tag == "OC" && hidden_oc_keys.contains(key)
                    );
                    oc_hidden_stack.push(hidden);
                    operands.clear();
                    continue;
                }
                "BMC" => {
                    oc_hidden_stack.push(false);
                    operands.clear();
                    continue;
                }
                "EMC" => {
                    oc_hidden_stack.pop();
                    operands.clear();
                    continue;
                }
                "rg" if operands.len() >= 3 => {
                    let r = operands[operands.len() - 3].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    let g = operands[operands.len() - 2].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    let b = operands[operands.len() - 1].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    fill_color = Color::from_rgba(r, g, b, 1.0).unwrap_or(Color::BLACK);
                    operands.clear();
                    continue;
                }
                "RG" if operands.len() >= 3 => {
                    let r = operands[operands.len() - 3].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    let g = operands[operands.len() - 2].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    let b = operands[operands.len() - 1].as_f64().unwrap_or(0.0).clamp(0.0, 1.0) as f32;
                    stroke_color = Color::from_rgba(r, g, b, 1.0).unwrap_or(Color::BLACK);
                    operands.clear();
                    continue;
                }
                "w" if !operands.is_empty() => {
                    line_width = operands[operands.len() - 1].as_f64().unwrap_or(1.0) as f32;
                    operands.clear();
                    continue;
                }
                "m" if operands.len() >= 2 => {
                    let x = operands[operands.len() - 2].as_f64().unwrap_or(0.0) as f32;
                    let y = operands[operands.len() - 1].as_f64().unwrap_or(0.0) as f32;
                    pb.move_to(x, y);
                    operands.clear();
                    continue;
                }
                "l" if operands.len() >= 2 => {
                    let x = operands[operands.len() - 2].as_f64().unwrap_or(0.0) as f32;
                    let y = operands[operands.len() - 1].as_f64().unwrap_or(0.0) as f32;
                    pb.line_to(x, y);
                    operands.clear();
                    continue;
                }
                "re" if operands.len() >= 4 => {
                    let x = operands[operands.len() - 4].as_f64().unwrap_or(0.0) as f32;
                    let y = operands[operands.len() - 3].as_f64().unwrap_or(0.0) as f32;
                    let w = operands[operands.len() - 2].as_f64().unwrap_or(0.0) as f32;
                    let h = operands[operands.len() - 1].as_f64().unwrap_or(0.0) as f32;
                    if let Some(r) = tiny_skia::Rect::from_xywh(x, y, w.abs().max(0.1), h.abs().max(0.1)) {
                        pb.push_rect(r);
                    }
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
                            paint.set_color(stroke_color);
                            let stroke = Stroke {
                                width: line_width.max(0.5),
                                ..Default::default()
                            };
                            pixmap.stroke_path(&path, &paint, &stroke, base_xform, None);
                        }
                    }
                    operands.clear();
                    continue;
                }
                "f" | "F" | "f*" => {
                    if let Some(path) = core::mem::take(&mut pb).finish() {
                        if !is_hidden {
                            let mut paint = Paint::default();
                            paint.set_color(fill_color);
                            let rule = if op == "f*" {
                                FillRule::EvenOdd
                            } else {
                                FillRule::Winding
                            };
                            pixmap.fill_path(&path, &paint, rule, base_xform, None);
                        }
                    }
                    operands.clear();
                    continue;
                }
                "B" | "B*" => {
                    if let Some(path) = core::mem::take(&mut pb).finish() {
                        if !is_hidden {
                            let mut fpaint = Paint::default();
                            fpaint.set_color(fill_color);
                            pixmap.fill_path(&path, &fpaint, FillRule::Winding, base_xform, None);
                            let mut spaint = Paint::default();
                            spaint.set_color(stroke_color);
                            pixmap.stroke_path(
                                &path,
                                &spaint,
                                &Stroke {
                                    width: line_width.max(0.5),
                                    ..Default::default()
                                },
                                base_xform,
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
                _ => {}
            }
        }
        operands.push(obj);
        if operands.len() > 64 {
            operands.drain(..32);
        }
    }
}
